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
//! Not here yet:
//!
//! - a process is not confined by the operating system, so an actor can
//!   still do anything its user can outside the kernel;
//! - ending a process ends what it started only where the system has
//!   process groups (not on Windows);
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

use crate::error::Error;
use crate::journal::Journal;
use crate::kernel::{ActorState, Kernel, SystemState};
use crate::policy::StopLevel;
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
}

struct Channel {
    actor: String,
    process: Child,
    answers: Option<SyncSender<Vec<u8>>>,
    open: bool,
}

impl Channel {
    fn close(&mut self) {
        self.open = false;
        self.answers = None; // the writing thread ends, and with it the actor's input
        end_group(&self.process);
        let _ = self.process.kill();
        let _ = self.process.wait();
        // Once more, for anything it started in the moment it was being ended.
        end_group(&self.process);
    }
}

/// End everything the process started, where the system can name that.
#[cfg(unix)]
fn end_group(process: &Child) {
    // The process leads a group of its own; a negative id names the group.
    let group = format!("-{}", process.id());
    let ended = Command::new("kill")
        .args(["-KILL", "--", &group])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = ended;
}

#[cfg(not(unix))]
fn end_group(_: &Child) {}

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
}

impl<J: Journal> Broker<J> {
    /// Start one process per actor and take its pipes. Every name must be an
    /// actor of the kernel, and none may be given twice. The kernel is not
    /// started here; the operator does that, with `start`.
    pub fn new(kernel: Kernel<J>, spawns: Vec<Spawn>) -> Result<Self, String> {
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
        let mut broker = Broker {
            kernel,
            channels: Vec::new(),
            arrivals,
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
                    let closed = matches!(arrival, Arrival::Closed);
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
        let done = self.kernel.operator_stop(operator, target, level, why);
        self.enforce();
        done
    }

    pub fn operator_resume(&mut self, operator: &str, target: &str) -> Result<(), Error> {
        self.kernel.operator_resume(operator, target)
    }

    pub fn approve(&mut self, hold: i64, operator: &str) -> Result<(), Error> {
        self.kernel.approve(hold, operator)
    }

    pub fn reject(&mut self, hold: i64, operator: &str) -> Result<(), Error> {
        self.kernel.reject(hold, operator)
    }

    pub fn replace(
        &mut self,
        hold: i64,
        operator: &str,
        body: Map<String, Value>,
    ) -> Result<(), Error> {
        self.kernel.replace(hold, operator, body)
    }

    pub fn recover_journal(&mut self, operator: &str, journal: Option<J>) -> Result<(), Error> {
        let done = self.kernel.recover_journal(operator, journal);
        self.enforce(); // a stop owed from the outage may have been applied
        done
    }

    /// Stop everything now, and end the processes of all but the fallback and operator actors.
    pub fn full_stop(&mut self, operator: &str, via: &str) {
        self.kernel.full_stop(operator, via);
        self.enforce();
    }

    pub fn reset_full_stop(&mut self, operator: &str, journal: Option<J>) -> Result<(), Error> {
        self.kernel.reset_full_stop(operator, journal)
    }

    // ---- the actors' side -------------------------------------------------------

    /// Make the processes follow the kernel: an actor that is stopped or
    /// killed has no process, and after a full stop only the fallback and
    /// operator actors have one.
    fn enforce(&mut self) {
        let ended = self.kernel.system() == SystemState::FullStop;
        for channel in self.channels.iter_mut().filter(|channel| channel.open) {
            let gone = match self.kernel.state_of(&channel.actor) {
                Some(ActorState::Stopped | ActorState::Killed) => true,
                _ => ended && !self.kernel.is_protected(&channel.actor),
            };
            if gone {
                channel.close();
            }
        }
    }

    /// Wait up to `wait` for something to arrive from an actor, and deal with
    /// it: answer a request, or note that an actor's pipe has closed.
    pub fn step(&mut self, wait: Duration) -> Step {
        let (index, arrival) = match self.arrivals.recv_timeout(wait) {
            Ok(arrival) => arrival,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return Step::Quiet,
        };
        let channel = &mut self.channels[index];
        let Arrival::Request(frame) = arrival else {
            channel.close();
            return Step::Ended;
        };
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
            channel.close();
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
        self.channels.iter_mut().for_each(Channel::close);
    }
}

impl<J: Journal> Drop for Broker<J> {
    /// No actor outlives the broker that started it.
    fn drop(&mut self) {
        self.close();
    }
}
