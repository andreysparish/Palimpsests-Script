//! The process boundary: each actor is a process of its own, and reaches the
//! kernel over the pipes of that process and nothing else.
//!
//! The broker starts the actors, reads their requests, and has the kernel
//! answer each one as the actor whose pipe it came in on. The kernel itself
//! stays on one thread and sees one request at a time, in the order they
//! arrive.
//!
//! What an actor cannot do from the other side of its pipe:
//!
//! - call as another actor: there is nowhere in a request to say who is
//!   calling;
//! - do what an operator does: those calls are not on the wire. They are
//!   made here, in the process that holds the broker;
//! - hold the kernel up, or another actor: each actor may have a fixed
//!   number of requests not yet answered and read. One that sends more, or
//!   does not read its answers, waits — it stalls itself and nobody else.
//!   One that sends what is not a frame is ended.
//!
//! What the broker does to a process when the kernel stops its actor:
//! stopped and killed actors have their process ended, and so do all but
//! the fallback and operator actors on a full stop. A paused, holding or
//! switched actor keeps its process; its calls are refused until an
//! operator resumes it. What an actor sent before its process ended on its
//! own is still acted on, in order; what was waiting when the kernel ended
//! it is dropped.
//!
//! An actor's process starts with an empty environment (plus what is given
//! for it), and its error output goes nowhere.
//!
//! A broker made with `watched` runs with a watchdog process (see `watch`):
//! every actor's process is given to it before the actor can do anything,
//! and a stop the watchdog makes on its own becomes the kernel's full stop
//! at the broker's next step. Such a broker must be stepped, or an operator
//! call made, several times within the agreed silence: a kernel that says
//! nothing is taken for hung, and everything is stopped. If the watchdog is
//! lost, the broker stops everything itself.
//!
//! Not here yet:
//!
//! - a process is not confined by the operating system, so an actor can
//!   still do anything its user can outside the kernel;
//! - an actor that exits is seen by the broker and not put on the journal;
//! - after a full stop the processes are gone, and a new run needs a new
//!   broker.

use std::ffi::OsString;
use std::io::{BufReader, BufWriter};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::canon;
use crate::error::Error;
use crate::journal::Journal;
use crate::kernel::{ActorState, Kernel, SystemState};
use crate::policy::StopLevel;
use crate::watch::{end_tree, Link, Watch};
use crate::wire;

/// How many requests may wait for the kernel, over all actors.
const WAITING_REQUESTS: usize = 64;
/// How many requests one actor may have that are not yet answered and read.
const IN_FLIGHT: usize = 16;

/// What to run for an actor.
#[derive(Debug, Clone)]
pub struct Spawn {
    pub actor: String,
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// The whole environment of the process: it gets nothing else.
    pub env: Vec<(OsString, OsString)>,
}

enum Arrival {
    Request(Vec<u8>),
    /// The actor's side of a pipe closed, or sent what is not a frame.
    Closed,
    /// The watchdog has something to tell; it is not from any actor.
    Watchdog,
}

struct Channel {
    actor: String,
    process: Child,
    answers: Option<SyncSender<Vec<u8>>>,
    open: bool,
}

impl Channel {
    /// End the process. With a watchdog, the process is collected only once
    /// the watchdog will never act on its id again.
    fn close(&mut self, link: Option<&mut Link>) {
        if !self.open {
            return;
        }
        self.open = false;
        self.answers = None; // the writing thread ends, and with it the actor's input
        end_tree(self.process.id());
        let _ = self.process.kill();
        // Once more, for anything it started in the moment it was being ended.
        end_tree(self.process.id());
        if let Some(link) = link {
            link.forget(&self.actor);
        }
        let _ = self.process.wait();
    }
}

fn command(spawn: &Spawn) -> Command {
    let mut command = Command::new(&spawn.program);
    command.args(&spawn.args).env_clear();
    // Without this a process cannot be started at all on Windows.
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    command.envs(spawn.env.iter().map(|(key, value)| (key, value)));
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
}

/// What one step of the broker did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// A request was answered.
    Answered,
    /// An actor's pipe closed, or what came was from an actor already ended.
    Ended,
    /// Nothing arrived in the time given.
    Quiet,
}

pub struct Broker<J: Journal> {
    kernel: Kernel<J>,
    channels: Vec<Channel>,
    arrivals: Receiver<(usize, Arrival)>,
    link: Option<Link>,
    /// The watchdog's stop, or its loss, has been made the kernel's full stop.
    followed: bool,
}

impl<J: Journal> Broker<J> {
    /// Start one process per actor and take its pipes. Every name must be an
    /// actor of the kernel, and none may be given twice. The kernel is not
    /// started here; the operator does that, with `start`.
    pub fn new(kernel: Kernel<J>, spawns: Vec<Spawn>) -> Result<Self, String> {
        Self::build(kernel, spawns, None)
    }

    /// The same, with a watchdog process that can stop every actor without
    /// the kernel. Refused while a full stop is in effect in its directory.
    pub fn watched(kernel: Kernel<J>, spawns: Vec<Spawn>, watch: &Watch) -> Result<Self, String> {
        Self::build(kernel, spawns, Some(watch))
    }

    fn build(kernel: Kernel<J>, spawns: Vec<Spawn>, watch: Option<&Watch>) -> Result<Self, String> {
        for (n, spawn) in spawns.iter().enumerate() {
            if !kernel.is_actor(&spawn.actor) {
                return Err(format!("{:?} is not an actor of this kernel", spawn.actor));
            }
            if spawns[..n]
                .iter()
                .any(|earlier| earlier.actor == spawn.actor)
            {
                return Err(format!("{:?} is given two processes", spawn.actor));
            }
        }
        let (sender, arrivals) = sync_channel(WAITING_REQUESTS);
        let link = match watch {
            None => None,
            Some(watch) => {
                let wake = sender.clone();
                // If the place is taken the broker is busy, and looks at the watchdog anyway.
                Some(Link::open(watch, move || {
                    let _ = wake.try_send((usize::MAX, Arrival::Watchdog));
                })?)
            }
        };
        let mut broker = Broker {
            kernel,
            channels: Vec::new(),
            arrivals,
            link,
            followed: false,
        };
        for (index, spawn) in spawns.iter().enumerate() {
            let actor = &spawn.actor;
            // On any failure the broker is dropped here, which ends the processes already started.
            let mut process = command(spawn)
                .spawn()
                .map_err(|error| format!("cannot start the process of {actor:?}: {error}"))?;
            let pipes = (process.stdin.take(), process.stdout.take());
            broker.channels.push(Channel {
                actor: actor.clone(),
                process,
                answers: None,
                open: true,
            });
            let (Some(input), Some(output)) = pipes else {
                return Err(format!("the process of {actor:?} has no pipes"));
            };
            if let Some(link) = broker.link.as_mut() {
                // Before the actor is listened to: the watchdog can stop it from here on.
                let (pid, stays) = (
                    broker.channels[index].process.id(),
                    broker.kernel.is_protected(actor),
                );
                link.register(actor, pid, stays).map_err(|why| {
                    format!("cannot give the process of {actor:?} to the watchdog: {why}")
                })?;
            }
            // A request takes a place before it is passed on, and gives it
            // back when its answer has been written to the actor.
            let (take_place, places) = sync_channel::<()>(IN_FLIGHT);
            let from_reader = sender.clone();
            thread::spawn(move || {
                let mut output = BufReader::new(output);
                loop {
                    let arrival = match wire::read_frame(&mut output, wire::MAX_REQUEST) {
                        Ok(Some(frame)) => Arrival::Request(frame),
                        Ok(None) | Err(_) => Arrival::Closed,
                    };
                    let closed = !matches!(arrival, Arrival::Request(_));
                    if !closed && take_place.send(()).is_err() {
                        break;
                    }
                    if from_reader.send((index, arrival)).is_err() || closed {
                        break;
                    }
                }
            });
            let (answers, waiting) = sync_channel::<Vec<u8>>(IN_FLIGHT);
            let from_writer = sender.clone();
            thread::spawn(move || {
                let mut input = BufWriter::new(input);
                while let Ok(answer) = waiting.recv() {
                    if wire::write_frame(&mut input, &answer, wire::MAX_ANSWER).is_err() {
                        // The actor cannot be answered any more: its channel is over.
                        let _ = from_writer.send((index, Arrival::Closed));
                        break;
                    }
                    if places.recv().is_err() {
                        break;
                    }
                }
            });
            broker.channels[index].answers = Some(answers);
        }
        Ok(broker)
    }

    /// The kernel, to look at.
    pub fn kernel(&self) -> &Kernel<J> {
        &self.kernel
    }

    /// Whether an actor's process is still there and its pipe open.
    pub fn is_open(&self, actor: &str) -> bool {
        self.channels
            .iter()
            .any(|channel| channel.actor == actor && channel.open)
    }

    // ---- what an operator does --------------------------------------------------
    //
    // Each of these is the kernel's call of the same name, after which the
    // processes are made to follow what was decided.

    /// Begin a run. Refused if any actor's process is gone: processes are
    /// started once, with the broker, and a new run needs a new broker.
    pub fn start(&mut self) -> Result<(), Error> {
        let unheard = !self.followed;
        if let Some(link) = self.link.as_mut().filter(|link| unheard && !link.ended()) {
            // A stop made a moment ago, which the watchdog has not told of yet, is waited for.
            link.settle_stop();
        }
        self.pulse();
        if self.followed {
            // The watchdog serves one run to its stop, and a stop is latched outside the kernel.
            return Err(Error::Script(
                "a full stop was made with the watchdog; a new run needs a new broker".into(),
            ));
        }
        if let Some(channel) = self.channels.iter().find(|channel| !channel.open) {
            return Err(Error::Script(format!(
                "the process of {:?} is gone; a new run needs a new broker",
                channel.actor
            )));
        }
        self.kernel.start()
    }

    pub fn operator_stop(
        &mut self,
        operator: &str,
        target: &str,
        level: StopLevel,
        why: &str,
    ) -> Result<(), Error> {
        self.pulse();
        let done = self.kernel.operator_stop(operator, target, level, why);
        self.enforce();
        done
    }

    pub fn operator_resume(&mut self, operator: &str, target: &str) -> Result<(), Error> {
        self.pulse();
        self.kernel.operator_resume(operator, target)
    }

    pub fn approve(&mut self, hold: i64, operator: &str) -> Result<(), Error> {
        self.pulse();
        self.kernel.approve(hold, operator)
    }

    pub fn reject(&mut self, hold: i64, operator: &str) -> Result<(), Error> {
        self.pulse();
        self.kernel.reject(hold, operator)
    }

    pub fn replace(
        &mut self,
        hold: i64,
        operator: &str,
        body: Map<String, Value>,
    ) -> Result<(), Error> {
        self.pulse();
        // What replaces a message must fit where the message itself had to fit:
        // otherwise it could be recorded as delivered and be too large to deliver.
        if canon::canonical(&body).len() > wire::MAX_REQUEST {
            return Err(Error::Script(
                "the replacement is larger than a message may be".into(),
            ));
        }
        self.kernel.replace(hold, operator, body)
    }

    pub fn recover_journal(&mut self, operator: &str, journal: Option<J>) -> Result<(), Error> {
        self.pulse();
        let done = self.kernel.recover_journal(operator, journal);
        self.enforce(); // a stop owed from the outage may have been applied
        done
    }

    pub fn repair_journal(
        &mut self,
        operator: &str,
        repair: impl FnOnce(&mut J) -> Result<(), String>,
    ) -> Result<(), Error> {
        self.pulse();
        self.kernel.repair_journal(operator, repair)
    }

    /// Stop everything now, and end the processes of all but the fallback and operator actors.
    /// With a watchdog, it stops everything too, and its latch is set.
    pub fn full_stop(&mut self, operator: &str, via: &str) {
        self.kernel.full_stop(operator, via);
        self.followed = self.link.is_some();
        if let Some(link) = self.link.as_mut() {
            link.stop(operator, via);
            // The latch is not left to the watchdog's next moment: it is set here and now.
            link.latch(operator, via);
        }
        self.enforce();
    }

    pub fn reset_full_stop(&mut self, operator: &str, journal: Option<J>) -> Result<(), Error> {
        self.pulse();
        self.kernel.reset_full_stop(operator, journal)
    }

    /// The watchdog's process, for a test to end it.
    #[cfg(feature = "harness")]
    pub fn watchdog_pid(&self) -> Option<u32> {
        self.link.as_ref().map(Link::id)
    }

    // ---- the watchdog -------------------------------------------------------------

    /// Say something to the watchdog if it is time, and follow what it has done.
    fn pulse(&mut self) {
        if let Some(link) = self.link.as_mut() {
            link.beat();
        }
        if self.heed() {
            self.close_ended();
            self.heed();
        }
    }

    /// Make a stop the watchdog made, or the loss of the watchdog, the
    /// kernel's own full stop. Says whether it did.
    fn heed(&mut self) -> bool {
        let Some(link) = self.link.as_mut() else {
            return false;
        };
        if link.ended() {
            return false;
        }
        // Looked at even when not acted on, so that a lost watchdog is ended.
        let (stopped, lost) = (link.stopped(), link.lost());
        if self.followed {
            if lost {
                link.latch("(kernel)", "watchdog-lost"); // if it was lost before it set the latch
            }
            return false;
        }
        let (operator, via) = match stopped {
            Some(stopped) => {
                if !stopped.latched {
                    link.latch(&stopped.operator, &stopped.via);
                }
                (stopped.operator, format!("watchdog:{}", stopped.via))
            }
            None if lost => {
                // The watchdog cannot have set the latch; the stop is held all the same.
                link.latch("(kernel)", "watchdog-lost");
                ("(kernel)".to_string(), "watchdog-lost".to_string())
            }
            None => return false,
        };
        self.followed = true;
        if self.kernel.system() != SystemState::FullStop {
            self.kernel.full_stop(&operator, &via);
        }
        true
    }

    // ---- the actors' side -------------------------------------------------------

    /// Make the processes follow the kernel: an actor that is stopped or
    /// killed has no process, and after a full stop only the fallback and
    /// operator actors have one.
    fn enforce(&mut self) {
        self.close_ended();
        // Ending a process can be what shows that the watchdog is lost.
        if self.heed() {
            self.close_ended();
        }
    }

    fn close_ended(&mut self) {
        let ended = self.kernel.system() == SystemState::FullStop;
        for channel in self.channels.iter_mut().filter(|channel| channel.open) {
            let gone = match self.kernel.state_of(&channel.actor) {
                Some(ActorState::Stopped | ActorState::Killed) => true,
                _ => ended && !self.kernel.is_protected(&channel.actor),
            };
            if gone {
                channel.close(self.link.as_mut());
            }
        }
    }

    /// Wait up to `wait` for something to arrive from an actor, and deal with
    /// it: answer a request, or note that an actor's pipe has closed.
    pub fn step(&mut self, wait: Duration) -> Step {
        let started = Instant::now();
        let (index, arrival) = loop {
            self.pulse();
            let left = wait.saturating_sub(started.elapsed());
            // With a watchdog, never so long that the kernel seems to have gone silent.
            let slice = self
                .link
                .as_ref()
                .map_or(left, |link| left.min(link.beat_every()));
            match self.arrivals.recv_timeout(slice) {
                Ok((_, Arrival::Watchdog)) | Err(RecvTimeoutError::Timeout) => {
                    if started.elapsed() >= wait {
                        self.pulse();
                        return Step::Quiet;
                    }
                }
                Ok(arrival) => break arrival,
                Err(RecvTimeoutError::Disconnected) => return Step::Quiet,
            }
        };
        let Arrival::Request(frame) = arrival else {
            self.channels[index].close(self.link.as_mut());
            self.enforce();
            return Step::Ended;
        };
        let channel = &mut self.channels[index];
        if !channel.open {
            return Step::Ended; // it was waiting when its actor was ended; nobody is there to answer
        }
        let answer = wire::serve(&mut self.kernel, &channel.actor, &frame);
        let sent = channel
            .answers
            .as_ref()
            .map(|answers| answers.try_send(answer));
        if !matches!(sent, Some(Ok(()))) {
            // Cannot happen while requests take their places; if it does, the channel is over.
            channel.close(self.link.as_mut());
        }
        self.enforce();
        Step::Answered
    }

    /// Deal with what arrives until every one of these actors' pipes has
    /// closed, or `limit` has passed. Gives whether they all closed.
    pub fn run_until_ended(&mut self, actors: &[&str], limit: Duration) -> bool {
        let started = Instant::now();
        while actors.iter().any(|actor| self.is_open(actor)) {
            if started.elapsed() > limit {
                return false;
            }
            self.step(Duration::from_millis(20));
        }
        true
    }

    /// End every process. The kernel can still be looked at after.
    pub fn close(&mut self) {
        for channel in &mut self.channels {
            channel.close(self.link.as_mut());
        }
        if let Some(link) = self.link.as_mut() {
            link.end();
        }
    }
}

impl<J: Journal> Drop for Broker<J> {
    /// No actor outlives the broker that started it.
    fn drop(&mut self) {
        self.close();
    }
}
