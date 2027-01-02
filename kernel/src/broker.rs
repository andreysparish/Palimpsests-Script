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
//! A process that ends without the kernel having ended it — it exited, it
//! closed its pipe, it sent what is not a frame, it stopped taking answers
//! — is told to the kernel, which records the exit and holds the actor
//! stopped. A new run begins with a process for every actor again: `start`
//! starts the ones that are gone, and with a watchdog a new watchdog, which
//! will not serve while the `stop` file is there.
//!
//! An actor's process starts with an empty environment (plus what is given
//! for it), and its error output goes nowhere.
//!
//! A broker made with `watched` runs with a watchdog process (see `watch`):
//! every actor's program is started through `pscript-launch`, which holds
//! it back until the watchdog has its process, so that no actor's program
//! ever runs that the watchdog cannot stop;
//! and a stop the watchdog makes on its own becomes the kernel's full stop
//! at the broker's next step. Such a broker must be stepped, or an operator
//! call made, several times within the agreed silence: a kernel that says
//! nothing is taken for hung, and everything is stopped. If the watchdog is
//! lost, the broker stops everything itself.
//!
//! Not here yet:
//!
//! - a process is confined by the operating system only where `Spawn` says
//!   how and the system has a way (see `pscript-confine`); otherwise an
//!   actor can still do anything its user can outside the kernel;
//! - what an actor's exit means for the others is not decided here: the exit
//!   is recorded and the actor is stopped, and nothing else follows from it,
//!   not even when the actor was a fallback.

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
use crate::watch::{end_tree, Link, Signalled, Watch};
use crate::wire;

/// How many requests may wait for the kernel, over all actors.
const WAITING_REQUESTS: usize = 64;
/// How many requests one actor may have that are not yet answered and read.
const IN_FLIGHT: usize = 16;
/// How often the processes are looked at for having ended by themselves.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// How long a closing broker goes on trying to signal what it could not.
const LAST_TRIES: Duration = Duration::from_secs(2);

/// What to run for an actor.
#[derive(Debug, Clone)]
pub struct Spawn {
    pub actor: String,
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// The whole environment of the process: it gets nothing else.
    pub env: Vec<(OsString, OsString)>,
    /// The directory the process starts in; the broker's own if `None`.
    pub dir: Option<PathBuf>,
    /// What the operating system is to leave the process with; everything
    /// its user has if `None`. Only a broker with a watchdog can confine:
    /// it is the launcher that does it.
    pub confine: Option<pscript_confine::Spec>,
    /// How much of the machine each process of it may take; as much as the
    /// system lets it if none is said. The launcher holds it to them too.
    pub limits: pscript_confine::Limits,
}

/// How an actor's process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// By itself, with this exit code.
    Exit(i32),
    /// By a signal that was not the kernel's.
    Signal(i32),
    /// It was running when the kernel ended it.
    Ended,
}

impl How {
    /// Whether the process failed: it ended by itself, and not with 0.
    pub fn failed(self) -> bool {
        !matches!(self, How::Exit(0) | How::Ended)
    }
}

impl std::fmt::Display for How {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            How::Exit(code) => write!(f, "exit {code}"),
            How::Signal(signal) => write!(f, "signal {signal}"),
            How::Ended => write!(f, "ended by the kernel"),
        }
    }
}

/// The byte that lets a held-back actor's program begin.
pub const GO: u8 = b'G';

enum Arrival {
    Request(Vec<u8>),
    /// The actor's channel is over, and why: its side closed, or it sent
    /// what is not a frame.
    Closed(&'static str),
    /// The watchdog has something to tell; it is not from any actor.
    Watchdog,
}

struct Channel {
    actor: String,
    process: Child,
    answers: Option<SyncSender<Vec<u8>>>,
    open: bool,
    /// Ended, but its process group could not be signalled yet.
    unsignalled: bool,
    /// It ended by itself and what it left behind has been signalled.
    orphans_ended: bool,
    /// Which process of this actor it is: what arrives from an earlier one is not its.
    life: u64,
    /// How the process ended, once it has been collected.
    how: Option<How>,
    /// It was seen to have ended before the kernel did anything to end it.
    by_itself: bool,
}

impl Channel {
    /// End the process. With a watchdog, the process is collected only once
    /// the watchdog will never act on its id again.
    ///
    /// If the signal to its process group could not even be sent, the process
    /// is left as it is — not collected, and still the watchdog's to end —
    /// and the signal is tried again with `retry`.
    fn close(&mut self, link: Option<&mut Link>) {
        if !self.open {
            return;
        }
        self.open = false;
        // Gone already, by a signal from elsewhere, though its pipe's closing
        // has not been dealt with yet: that is not the kernel's doing.
        self.by_itself = self.by_itself || self.exited();
        self.answers = None; // the writing thread ends, and with it the actor's input
                             // Where ending a process gives it an exit code like any other, it is
                             // asked first whether it had ended by itself.
        #[cfg(not(unix))]
        if let Ok(Some(status)) = self.process.try_wait() {
            self.how = Some(status.code().map_or(How::Ended, How::Exit));
        }
        let first = end_tree(self.process.id());
        let _ = self.process.kill();
        // Once more, for anything it started in the moment it was being ended.
        let second = end_tree(self.process.id());
        if first == Signalled::NotTried && second == Signalled::NotTried {
            self.unsignalled = true;
        } else {
            self.finish(link);
        }
    }

    /// Have the watchdog forget the process, then collect it.
    fn finish(&mut self, link: Option<&mut Link>) {
        self.unsignalled = false;
        if let Some(link) = link {
            link.forget(&self.actor);
        }
        let status = self.process.wait();
        if self.how.is_none() {
            let by_itself = self.by_itself;
            self.how = Some(status.map_or(How::Ended, |status| how(status, by_itself)));
        }
    }

    /// Try again to signal the group of a process that was ended. `last`
    /// says that there will be no other try.
    fn retry(&mut self, link: Option<&mut Link>, last: bool) {
        if self.unsignalled && (end_tree(self.process.id()) != Signalled::NotTried || last) {
            self.finish(link);
        }
    }

    /// Whether the process has ended and nobody has been told: it can have
    /// ended while something it started still holds its pipes open.
    fn exited(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            // Looked at without collecting it: collected, its id would be free
            // while the watchdog still holds it.
            std::fs::read_to_string(format!("/proc/{}/stat", self.process.id())).is_ok_and(|stat| {
                stat.rfind(')')
                    .is_some_and(|at| stat[at + 1..].trim_start().starts_with('Z'))
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }
}

/// How a collected process ended. A process the kernel ended was killed;
/// one that had ended by itself keeps its own exit code through that. The
/// kernel's is the signal that cannot be caught, and something else can send
/// the same: `by_itself` says the process was gone before the kernel sent it.
#[cfg(unix)]
fn how(status: std::process::ExitStatus, by_itself: bool) -> How {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => How::Exit(code),
        (None, Some(signal)) if signal != 9 || by_itself => How::Signal(signal),
        _ => How::Ended,
    }
}

#[cfg(not(unix))]
fn how(_: std::process::ExitStatus, _: bool) -> How {
    How::Ended // it had not ended when it was asked, just before it was ended
}

fn command(spawn: &Spawn, launcher: Option<&PathBuf>) -> Command {
    let mut command = match launcher {
        Some(launcher) => {
            let mut command = Command::new(launcher);
            for limit in spawn.limits.words() {
                command.arg("--limit").arg(limit);
            }
            if let Some(spec) = &spawn.confine {
                command.arg("--confine");
                if !spec.apart.is_empty() {
                    command.arg("--as").arg(&spec.apart);
                }
                for path in &spec.reads {
                    command.arg("--read").arg(path);
                }
                for path in &spec.writes {
                    command.arg("--write").arg(path);
                }
                command.arg("--");
            }
            command.arg(&spawn.program);
            command
        }
        None => Command::new(&spawn.program),
    };
    if let Some(dir) = &spawn.dir {
        command.current_dir(dir);
    }
    command.args(&spawn.args).env_clear();
    // Without this a process cannot be started at all on Windows.
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    // Nor does the system make a confined process without knowing where
    // the user's local application data is. The confined process is given
    // the same variable, and so learns that path, which it cannot use: it
    // is not told of a place of its own.
    #[cfg(windows)]
    if let (Some(_), Some(local)) = (&spawn.confine, std::env::var_os("LOCALAPPDATA")) {
        command.env("LOCALAPPDATA", local);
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
    arrivals: Receiver<(usize, u64, Arrival)>,
    /// Kept so that processes and a watchdog started later can report here too.
    sender: SyncSender<(usize, u64, Arrival)>,
    spawns: Vec<Spawn>,
    watch: Option<Watch>,
    /// How many processes have been started in all.
    lives: u64,
    link: Option<Link>,
    /// The watchdog's stop, or its loss, has been made the kernel's full stop.
    followed: bool,
    /// A stop whose latch could not be written: by whom and how it was made.
    unlatched: Option<(String, String)>,
    /// The latch for the stop that ended this run has been written, or tried:
    /// it is not written again after the operator has removed it.
    latch_tried: bool,
    /// When the processes were last looked at for having ended.
    looked: Instant,
    /// `close` was called: this broker starts nothing more.
    closed: bool,
    /// Where things are kept, in a run that keeps them.
    things: Option<std::sync::Arc<crate::store::Things>>,
    /// What the run keeps to be read, if it keeps any.
    shelf: Option<Box<crate::shelf::Shelf>>,
    /// The program that says where a question lies among what is kept, in a run that has one.
    embedder: Option<crate::embed::Embedder>,
    /// What is to be said to whoever runs this, of what was done for an actor.
    said: std::cell::RefCell<Vec<String>>,
    /// For how many questions, one after another, the embedder has not answered.
    unanswered: std::cell::Cell<u32>,
}

/// After so many questions one after another that the embedder did not answer for, it is not
/// asked again in the run: each asking is a program started and waited for, with no actor served.
const UNANSWERED_AT_MOST: u32 = 3;

/// What a search is made with: the watchdog is told that the kernel is alive, and the embedder,
/// if the run has one, says where the question lies.
struct Searching<'a> {
    link: &'a std::cell::RefCell<&'a mut Option<Link>>,
    watch: Option<&'a Watch>,
    embedder: Option<&'a crate::embed::Embedder>,
    said: &'a std::cell::RefCell<Vec<String>>,
    unanswered: &'a std::cell::Cell<u32>,
}

impl crate::shelf::Aid for Searching<'_> {
    fn beat(&mut self) {
        if let Some(link) = self.link.borrow_mut().as_mut() {
            link.beat();
        }
    }

    fn embed(&mut self, question: &str) -> Option<Vec<f32>> {
        let embedder = self.embedder?;
        if self.unanswered.get() >= UNANSWERED_AT_MOST {
            return None;
        }
        let (link, watch) = (self.link, self.watch);
        let mut run = |spawn: &Spawn, wait: Duration| {
            run_once_with(watch, &mut link.borrow_mut(), spawn, wait)
        };
        let mut beat = || {
            if let Some(link) = link.borrow_mut().as_mut() {
                link.beat();
            }
        };
        let kind = crate::embed::Kind::Query;
        match embedder.embed(&[question], kind, &mut run, &mut beat) {
            Ok(mut rows) => {
                self.unanswered.set(0);
                rows.pop()
            }
            Err(why) => {
                self.unanswered.set(self.unanswered.get() + 1);
                let mut said = self.said.borrow_mut();
                said.push(format!(
                    "knowledge: the embedder did not answer for a question ({why}): it was searched for by words alone"
                ));
                if self.unanswered.get() >= UNANSWERED_AT_MOST {
                    said.push(format!(
                        "knowledge: the embedder did not answer for {UNANSWERED_AT_MOST} questions one after another: it is not asked again in this run, and what is asked is searched for by words alone"
                    ));
                }
                None
            }
        }
    }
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
        let mut broker = Broker {
            kernel,
            channels: Vec::new(),
            arrivals,
            sender,
            spawns,
            watch: watch.cloned(),
            lives: 0,
            link: None,
            followed: false,
            unlatched: None,
            latch_tried: false,
            looked: Instant::now(),
            closed: false,
            things: None,
            shelf: None,
            embedder: None,
            said: Default::default(),
            unanswered: Default::default(),
        };
        broker.link = broker.watchdog()?;
        for index in 0..broker.spawns.len() {
            // On any failure the broker is dropped here, which ends the processes already started.
            let channel = broker.launch(index)?;
            broker.channels.push(channel);
        }
        Ok(broker)
    }

    /// Start a watchdog, if this broker runs with one.
    fn watchdog(&self) -> Result<Option<Link>, String> {
        let Some(watch) = &self.watch else {
            return Ok(None);
        };
        let wake = self.sender.clone();
        // If the place is taken the broker is busy, and looks at the watchdog anyway.
        Link::open(watch, move || {
            let _ = wake.try_send((usize::MAX, 0, Arrival::Watchdog));
        })
        .map(Some)
    }

    /// Start the process of one actor, give it to the watchdog, and listen to it.
    fn launch(&mut self, index: usize) -> Result<Channel, String> {
        let spawn = &self.spawns[index];
        let actor = &spawn.actor;
        let launcher = self.watch.as_ref().map(|watch| &watch.launcher);
        if launcher.is_none() && (spawn.confine.is_some() || !spawn.limits.is_none()) {
            return Err(format!(
                "the process of {:?} is to be confined, or limited, and that takes a watchdog",
                spawn.actor
            ));
        }
        let mut process = command(spawn, launcher)
            .spawn()
            .map_err(|error| format!("cannot start the process of {actor:?}: {error}"))?;
        let pipes = (process.stdin.take(), process.stdout.take());
        self.lives += 1;
        let life = self.lives;
        let mut channel = Channel {
            actor: actor.clone(),
            process,
            answers: None,
            open: true,
            unsignalled: false,
            orphans_ended: false,
            life,
            how: None,
            by_itself: false,
        };
        let (Some(mut input), Some(output)) = pipes else {
            channel.close(self.link.as_mut());
            return Err(format!("the process of {actor:?} has no pipes"));
        };
        if let Some(link) = self.link.as_mut() {
            // Before the actor is listened to: the watchdog can stop it from here on.
            let (pid, stays) = (channel.process.id(), self.kernel.is_protected(actor));
            if let Err(why) = link.register(actor, pid, stays) {
                channel.close(self.link.as_mut());
                return Err(format!(
                    "cannot give the process of {actor:?} to the watchdog: {why}"
                ));
            }
        }
        if self.watch.is_some() {
            // Only now may the actor's program begin: until this byte it is
            // held back, and it never begins if the kernel is gone before.
            use std::io::Write as _;
            if input.write_all(&[GO]).and_then(|()| input.flush()).is_err() {
                channel.close(self.link.as_mut());
                return Err(format!("the process of {actor:?} would not be started"));
            }
        }
        // A request takes a place before it is passed on, and gives it
        // back when its answer has been written to the actor.
        let (take_place, places) = sync_channel::<()>(IN_FLIGHT);
        let from_reader = self.sender.clone();
        thread::spawn(move || {
            let mut output = BufReader::new(output);
            loop {
                let arrival = match wire::read_frame(&mut output, wire::MAX_REQUEST) {
                    Ok(Some(frame)) => Arrival::Request(frame),
                    Ok(None) => Arrival::Closed("closed"),
                    Err(_) => Arrival::Closed("unreadable"),
                };
                let closed = !matches!(arrival, Arrival::Request(_));
                if !closed && take_place.send(()).is_err() {
                    break;
                }
                if from_reader.send((index, life, arrival)).is_err() || closed {
                    break;
                }
            }
        });
        let (answers, waiting) = sync_channel::<Vec<u8>>(IN_FLIGHT);
        thread::spawn(move || {
            let mut input = BufWriter::new(input);
            let mut taken = true;
            while let Ok(answer) = waiting.recv() {
                // An actor that takes no answers any more is not answered,
                // and that is all: what it has sent is still dealt with, in
                // order, until its own side closes. So what an actor sent
                // before it ended is never left out because it ended.
                taken = taken && wire::write_frame(&mut input, &answer, wire::MAX_ANSWER).is_ok();
                if places.recv().is_err() {
                    break;
                }
            }
        });
        channel.answers = Some(answers);
        Ok(channel)
    }

    /// Have a process for every actor again, and with a watchdog one that
    /// serves: what a new run needs after a run that a full stop ended, or
    /// after processes ended on their own.
    fn renew(&mut self) -> Result<(), String> {
        // What an ended process started must be ended before the actor gets a new one.
        for channel in &mut self.channels {
            channel.retry(self.link.as_mut(), false);
            if channel.unsignalled {
                return Err(format!(
                    "what the process of {:?} started could not be ended yet; no new run until it is",
                    channel.actor
                ));
            }
        }
        let spent = self
            .link
            .as_mut()
            .is_some_and(|link| self.followed || link.ended() || link.lost());
        if spent {
            // Refused while the `stop` file is there: removing it is the operator's to do.
            // Until there is a new watchdog the old one goes on holding what the stop left running.
            let mut new = self.watchdog()?;
            // The processes a full stop left running are given to the new
            // watchdog before the old one lets go of them: they are never
            // held by neither.
            let mut refused = None;
            for channel in self.channels.iter().filter(|channel| channel.open) {
                let (pid, stays) = (
                    channel.process.id(),
                    self.kernel.is_protected(&channel.actor),
                );
                let given = new
                    .as_mut()
                    .map_or(Ok(()), |link| link.register(&channel.actor, pid, stays));
                if let Err(why) = given {
                    refused = Some(format!(
                        "cannot give the process of {:?} to the watchdog: {why}",
                        channel.actor
                    ));
                    break;
                }
            }
            if let Some(why) = refused {
                if let Some(new) = new.as_mut() {
                    new.end();
                }
                return Err(why);
            }
            if let Some(old) = self.link.as_mut() {
                for channel in self.channels.iter().filter(|channel| channel.open) {
                    old.forget(&channel.actor);
                }
                old.end();
            }
            self.link = new;
            self.followed = false;
            self.latch_tried = false;
        }
        for index in 0..self.channels.len() {
            if !self.channels[index].open {
                self.channels[index] = self.launch(index)?;
            }
        }
        Ok(())
    }

    /// Have the actors' `put` and `drop` served: with where things are kept.
    /// Have the run's texts to be read at hand, to answer what actors ask of them.
    pub fn keep_shelf(&mut self, shelf: crate::shelf::Shelf) {
        self.shelf = Some(Box::new(shelf));
    }

    /// Have an embedder say where every passage of what is kept lies, and where each question
    /// does from now on. It is started as a converter is, once for some hundreds of passages, and
    /// no actor is served meanwhile. Fails if it does not answer: nothing is found by meaning then.
    pub fn keep_embedder(
        &mut self,
        embedder: crate::embed::Embedder,
        stop: &dyn Fn() -> bool,
        say: &dyn Fn(String),
    ) -> Result<(), String> {
        let Some(mut shelf) = self.shelf.take() else {
            return Err(
                "an embedder is for what a run keeps to be read, and this run keeps nothing".into(),
            );
        };
        let link = std::cell::RefCell::new(&mut self.link);
        let watch = self.watch.as_ref();
        let mut run = |spawn: &Spawn, wait: Duration| {
            run_once_with(watch, &mut link.borrow_mut(), spawn, wait)
        };
        let mut beat = || {
            if let Some(link) = link.borrow_mut().as_mut() {
                link.beat();
            }
        };
        let embedded = shelf.embed_with(&embedder, &mut run, &mut beat, stop, say);
        self.shelf = Some(shelf);
        self.embedder = embedded.is_ok().then_some(embedder);
        embedded
    }

    /// What there is to say of what was done for the actors since this was last asked.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.said.borrow_mut())
    }

    pub fn keep_things(&mut self, things: std::sync::Arc<crate::store::Things>) {
        self.things = Some(things);
    }

    /// The kernel, to look at.
    pub fn kernel(&self) -> &Kernel<J> {
        &self.kernel
    }

    /// Whether an actor's process is still there and its pipe open.
    /// How the last process of an actor ended, if it has ended and been collected.
    pub fn how(&self, actor: &str) -> Option<How> {
        self.channels
            .iter()
            .find(|channel| channel.actor == actor)
            .and_then(|channel| channel.how)
    }

    pub fn is_open(&self, actor: &str) -> bool {
        self.channels
            .iter()
            .any(|channel| channel.actor == actor && channel.open)
    }

    // ---- what an operator does --------------------------------------------------
    //
    // Each of these is the kernel's call of the same name, after which the
    // processes are made to follow what was decided.

    /// Begin a run. Actors whose process is gone get a new one first, and a
    /// watchdog that has made its stop is replaced by a new one — which is
    /// refused while the `stop` file is there.
    pub fn start(&mut self) -> Result<(), Error> {
        let unheard = !self.followed;
        if let Some(link) = self.link.as_mut().filter(|link| unheard && !link.ended()) {
            // A stop made a moment ago, which the watchdog has not told of yet, is waited for.
            link.settle_stop();
        }
        self.pulse();
        if self.closed {
            return Err(Error::Script(
                "the broker is closed; it starts nothing more".into(),
            ));
        }
        if self.unlatched.is_some() {
            return Err(Error::Script(
                "the last stop could not be latched in the watchdog's directory; no start until it is"
                    .into(),
            ));
        }
        let startable = !self.kernel.latched()
            && matches!(
                self.kernel.system(),
                SystemState::Ready | SystemState::FullStop
            );
        if startable {
            self.renew().map_err(Error::Script)?;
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

    /// A model's file an actor works from is named on the record: see `Kernel::name_model`.
    pub fn name_model(
        &mut self,
        actor: &str,
        name: &str,
        digest: &str,
        size: i64,
        checked: &str,
        from: Option<&str>,
    ) -> Result<(), Error> {
        self.pulse();
        self.kernel
            .name_model(actor, name, digest, size, checked, from)
    }

    /// A file has come in for the run: see `Kernel::arrive`.
    pub fn arrive(
        &mut self,
        name: &str,
        digest: &str,
        kind: &str,
        size: i64,
    ) -> Result<String, Error> {
        self.pulse();
        self.kernel.arrive(name, digest, kind, size)
    }

    /// A file was made into something else before it came in: see `Kernel::arrive_made`.
    pub fn arrive_made(
        &mut self,
        name: &str,
        made: (&str, &str, i64),
        from: (&str, &str, i64),
    ) -> Result<String, Error> {
        self.pulse();
        self.kernel.arrive_made(name, made.0, made.1, made.2, from)
    }

    /// A file that came in was not taken: see `Kernel::refuse_file`.
    pub fn refuse_file(&mut self, name: &str, kind: &str, reason: &str) -> Error {
        self.pulse();
        self.kernel.refuse_file(name, kind, reason)
    }

    /// Run a program that is no actor to its end, or for as long as `wait`,
    /// and give the code it ended with: `None` if it had to be ended. The
    /// kernel serves no actor meanwhile, and says that it is alive.
    ///
    /// It is started as an actor's program is: through the launcher, held
    /// back until the watchdog has its process, so that a full stop ends it
    /// too, and confined if `spawn` says how. It is given no input, and what
    /// it writes to its output goes nowhere.
    pub fn run_once(&mut self, spawn: &Spawn, wait: Duration) -> Result<Option<i32>, String> {
        run_once_with(self.watch.as_ref(), &mut self.link, spawn, wait)
    }
}

/// `Broker::run_once`, with the broker's watchdog and its link to it.
fn run_once_with(
    watch: Option<&Watch>,
    link: &mut Option<Link>,
    spawn: &Spawn,
    wait: Duration,
) -> Result<Option<i32>, String> {
    {
        let name = spawn.actor.as_str();
        let launcher = watch.map(|watch| &watch.launcher);
        if (spawn.confine.is_some() || !spawn.limits.is_none()) && launcher.is_none() {
            return Err(format!(
                "{name:?} is to be confined, or limited, and that takes a watchdog"
            ));
        }
        // What it prints goes nowhere: nothing reads it, and it must not wait to be read.
        let mut process = command(spawn, launcher)
            .stdout(Stdio::null())
            .spawn()
            .map_err(|error| format!("cannot start {name:?}: {error}"))?;
        let input = process.stdin.take();
        let mut started = match link.as_mut() {
            Some(link) => link
                .register(name, process.id(), false)
                .map_err(|why| format!("cannot give {name:?} to the watchdog: {why}")),
            None => Ok(()),
        };
        if let (Ok(()), true, Some(mut input)) = (&started, watch.is_some(), input) {
            use std::io::Write as _;
            if input.write_all(&[GO]).and_then(|()| input.flush()).is_err() {
                started = Err(format!("{name:?} would not be started"));
            }
        }
        let until = Instant::now() + wait;
        let mut code = None;
        while started.is_ok() && code.is_none() && Instant::now() < until {
            match process.try_wait() {
                // Ended by something other than itself: by a signal, which has no code.
                Ok(Some(status)) => {
                    code = Some(status.code().unwrap_or(-1));
                    // It is gone: the watchdog is told so before anything else is done.
                    if let Some(link) = link.as_mut() {
                        link.forget(name);
                    }
                }
                Ok(None) => {
                    if link
                        .as_mut()
                        .is_some_and(|link| link.ended() || link.lost())
                    {
                        break;
                    }
                    if let Some(link) = link.as_mut() {
                        link.beat();
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
        // Whatever it started goes with it; and it too, if it has not ended.
        end_tree(process.id());
        if code.is_none() {
            let _ = process.kill();
            end_tree(process.id());
        }
        // One that ended by itself was forgotten as it was seen to end.
        if let (None, Some(link)) = (code, link.as_mut()) {
            link.forget(name);
        }
        let _ = process.wait();
        started.map(|()| code)
    }
}

impl<J: Journal> Broker<J> {
    /// Say that the kernel is alive, while something long is done for it.
    pub fn beat(&mut self) {
        if let Some(link) = self.link.as_mut() {
            link.beat();
        }
    }

    pub fn approve(&mut self, hold: i64, operator: &str) -> Result<(), Error> {
        self.let_go(hold, operator, None)
    }

    /// Approve what is held and vouch for it: these marks are taken off it.
    pub fn vouch(&mut self, hold: i64, operator: &str, off: &[String]) -> Result<(), Error> {
        self.let_go(hold, operator, Some(off))
    }

    fn let_go(&mut self, hold: i64, operator: &str, off: Option<&[String]>) -> Result<(), Error> {
        self.pulse();
        // A thing that waits to be written out is made ready first: that is the long part,
        // and the kernel is said to be alive through it. Whether it leaves is the kernel's to say.
        let waits = self
            .kernel
            .leaving()
            .into_iter()
            .find(|held| held.0 == hold);
        let digest = waits.map(|(_, thing)| thing.digest.clone());
        let ready = digest.zip(self.things.clone());
        if let Some((digest, things)) = &ready {
            let link = &mut self.link;
            let _ = things.ready(digest, &mut || {
                if let Some(link) = link.as_mut() {
                    link.beat();
                }
            });
        }
        let done = match off {
            Some(off) => self.kernel.vouch(hold, operator, off),
            None => self.kernel.approve(hold, operator),
        };
        if let (Err(_), Some((digest, things))) = (&done, &ready) {
            things.unready(digest);
        }
        done
    }

    /// Where a thing is kept, in a run that keeps things: for an operator to read it there.
    pub fn thing_at(&self, digest: &str) -> Option<std::path::PathBuf> {
        self.things.as_ref().map(|things| things.kept_at(digest))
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
        self.follow(operator, via);
    }

    /// The kernel has made a full stop: the watchdog is told, its latch is
    /// set, and the processes are made to follow.
    fn follow(&mut self, operator: &str, via: &str) {
        self.followed = self.link.is_some();
        if let Some(link) = self.link.as_mut() {
            link.stop(operator, via);
            // The latch is not left to the watchdog's next moment: it is set here and now.
            self.latch_tried = true;
            if !link.latch(operator, via) {
                self.unlatched = Some((operator.to_string(), via.to_string()));
            }
        }
        self.enforce();
    }

    /// The run is over, and how it ended: its last record. Said when every
    /// actor's process has ended.
    pub fn end_run(&mut self, how: &str) -> Result<(), Error> {
        self.kernel.end_run(how)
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

    /// Say something to the watchdog if it is time, follow what it has done,
    /// and finish what could not be finished before.
    fn pulse(&mut self) {
        if let Some(link) = self.link.as_mut() {
            link.beat();
        }
        if self.heed() {
            self.close_ended();
            self.heed();
        }
        // A latch that could not be written is tried again.
        if let (Some((operator, via)), Some(link)) = (&self.unlatched, self.link.as_ref()) {
            if link.latch(operator, via) {
                self.unlatched = None;
            }
        }
        if self.looked.elapsed() < LOOK_EVERY {
            return;
        }
        self.looked = Instant::now();
        for index in 0..self.channels.len() {
            self.channels[index].retry(self.link.as_mut(), false);
            // A process that has ended while something it started holds its
            // pipes open: that is ended, so the pipes close. The actor's exit
            // is told when they have, after everything it sent before it ended.
            let channel = &mut self.channels[index];
            if channel.open && !channel.orphans_ended && channel.exited() {
                channel.orphans_ended = end_tree(channel.process.id()) != Signalled::NotTried;
            }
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
        let latch = |link: &Link, operator: &str, via: &str| {
            (!link.latch(operator, via)).then(|| (operator.to_string(), via.to_string()))
        };
        if self.followed {
            if lost && !self.latch_tried {
                // If it was lost before it set the latch.
                self.latch_tried = true;
                self.unlatched = latch(link, "(kernel)", "watchdog-lost");
            }
            return false;
        }
        let (operator, via) = match stopped {
            Some(stopped) => {
                self.latch_tried = true;
                if !stopped.latched {
                    self.unlatched = latch(link, &stopped.operator, &stopped.via);
                }
                (stopped.operator, format!("watchdog:{}", stopped.via))
            }
            None if lost => {
                // The watchdog cannot have set the latch; the stop is held all the same.
                self.latch_tried = true;
                self.unlatched = latch(link, "(kernel)", "watchdog-lost");
                ("(kernel)".to_string(), "watchdog-lost".to_string())
            }
            None => return false,
        };
        self.followed = true;
        // Whatever state the kernel is in, a stop it has not latched is not its own yet.
        if !self.kernel.latched() {
            self.kernel.full_stop(&operator, &via);
        }
        true
    }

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

    /// A channel is over. If the kernel had not ended the process, it ended
    /// by itself: the kernel is told, and records it if it is serving.
    fn gone(&mut self, index: usize, why: &'static str) {
        if !self.channels[index].open {
            return;
        }
        // What follows from a fallback's exit depends on who is still
        // there. An actor whose process has ended already, and whose exit
        // has not been told yet, is not: it is told first.
        if self.kernel.is_protected(&self.channels[index].actor) {
            for other in 0..self.channels.len() {
                let channel = &self.channels[other];
                if channel.open && !self.kernel.is_protected(&channel.actor) && channel.exited() {
                    self.gone(other, "closed");
                }
            }
        }
        // A process the watchdog ended did not end by itself. The watchdog
        // signals before it tells, so it is asked: if it has made its stop,
        // that stop comes first, and ends this process's channel as the
        // kernel's own doing.
        if !self.followed && self.link.as_mut().is_some_and(Link::has_stopped) {
            self.pulse();
        }
        let channel = &mut self.channels[index];
        if !channel.open {
            return;
        }
        // Where a process's pipes close a moment before it is seen to have
        // ended, that moment is given, so that its own exit code is the one kept.
        #[cfg(not(unix))]
        {
            let started = Instant::now();
            while started.elapsed() < Duration::from_millis(50)
                && matches!(channel.process.try_wait(), Ok(None))
            {
                thread::sleep(Duration::from_millis(1));
            }
        }
        // Its pipes close a moment before a process is seen to have ended. A
        // process killed from outside, or by the system for want of memory,
        // was ended by the same signal the kernel ends with: seen gone before
        // the kernel sends its own, it is not written down as the kernel's.
        #[cfg(target_os = "linux")]
        {
            let started = Instant::now();
            while !channel.exited() && started.elapsed() < Duration::from_millis(50) {
                thread::sleep(Duration::from_millis(1));
            }
            channel.by_itself = channel.exited();
        }
        channel.close(self.link.as_mut());
        let why = match channel.how {
            Some(how) => format!("{why}: {how}"),
            None => why.to_string(),
        };
        // Not serving, the kernel has nothing to record this in; the processes are what matters then.
        let actor = channel.actor.clone();
        let latched = self.kernel.latched();
        let _ = self.kernel.actor_exit(&actor, &why);
        // A fallback that ended with actors still there is a full stop the
        // kernel made by itself: the watchdog and the processes follow it.
        if !latched && self.kernel.latched() {
            let (operator, via) = crate::kernel::FALLBACK_ENDED;
            self.follow(operator, via);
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
                Ok((_, _, Arrival::Watchdog)) | Err(RecvTimeoutError::Timeout) => {
                    if started.elapsed() >= wait {
                        self.pulse();
                        return Step::Quiet;
                    }
                }
                // From a process that has since been replaced: not this channel's.
                Ok((index, life, _)) if self.channels[index].life != life => {}
                Ok((index, _, arrival)) => break (index, arrival),
                Err(RecvTimeoutError::Disconnected) => return Step::Quiet,
            }
        };
        let frame = match arrival {
            Arrival::Request(frame) => frame,
            Arrival::Closed(why) => {
                self.gone(index, why);
                self.enforce();
                return Step::Ended;
            }
            Arrival::Watchdog => return Step::Quiet,
        };
        let channel = &mut self.channels[index];
        if !channel.open {
            return Step::Ended; // it was waiting when its actor was ended; nobody is there to answer
        }
        // Said from wherever something long is done for the actor: a file read, a search made.
        let link = std::cell::RefCell::new(&mut self.link);
        let alive = || {
            if let Some(link) = link.borrow_mut().as_mut() {
                link.beat();
            }
        };
        let mut beat = alive;
        let mut searching = Searching {
            link: &link,
            watch: self.watch.as_ref(),
            embedder: self.embedder.as_ref(),
            said: &self.said,
            unanswered: &self.unanswered,
        };
        let things = self
            .things
            .as_deref()
            .map(|things| (things, &mut beat as &mut dyn FnMut()));
        let shelf = self
            .shelf
            .as_deref()
            .map(|shelf| (shelf, &mut searching as &mut dyn crate::shelf::Aid));
        let answer = wire::serve_with(&mut self.kernel, things, shelf, &channel.actor, &frame);
        let sent = channel
            .answers
            .as_ref()
            .map(|answers| answers.try_send(answer));
        if !matches!(sent, Some(Ok(()))) {
            // Cannot happen while requests take their places; if it does, the channel is over.
            self.gone(index, "unanswerable");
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

    /// End every process, and the watchdog. The kernel can still be looked
    /// at after; nothing can be started with this broker again.
    pub fn close(&mut self) {
        self.closed = true;
        for channel in &mut self.channels {
            channel.close(self.link.as_mut());
        }
        // What could not be signalled is tried for a while yet, then let go.
        let started = Instant::now();
        while self.channels.iter().any(|channel| channel.unsignalled) {
            let last = started.elapsed() > LAST_TRIES;
            for channel in &mut self.channels {
                channel.retry(self.link.as_mut(), last);
            }
            if !last {
                thread::sleep(Duration::from_millis(20));
            }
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
