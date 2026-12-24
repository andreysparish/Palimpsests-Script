//! The watchdog as a process of its own, and the kernel's line to it.
//!
//! The full manual stop must work when the kernel does not: when it hangs,
//! when it dies, when it waits on something that never comes. So the stop is
//! given to a second, small process that does one thing. It knows the
//! processes of the actors, and on a stop it ends them.
//!
//! What makes it stop everything:
//!
//! - a file named `stop` appears in its directory. That file is the
//!   operator's control: creating it needs no kernel, no pipe and no program
//!   of ours. Its first line, if any, is who stopped;
//! - the kernel process says nothing for longer than the agreed time. A
//!   kernel that is working says something at least four times in it;
//! - the kernel process is gone, or sends what cannot be read;
//! - the kernel asks, having been told to stop by its own operator.
//!
//! What a stop is: every registered process that is not a fallback or
//! operator actor is ended, with its process group; the `stop` file is made
//! if it is not there; a report is written next to it; the kernel is told,
//! if it listens. The stop does not wait for the kernel at any point, nor
//! for anything in the `stop` file. The report says which processes were
//! signalled and which could not be, and whether the latch was written.
//!
//! The `stop` file is the latch. While it is there no watchdog will serve,
//! so no run with a watchdog can begin; removing it permits a start and
//! starts nothing. Who may make or remove it is decided by the permissions
//! of the directory.
//!
//! The kernel's side holds the other end. The watchdog answers every beat;
//! if it is lost — its process is gone, or it does not answer within the
//! agreed silence — the kernel stops everything itself and writes the
//! `stop` file: nothing runs without the stop within reach.
//!
//! A process is ended by its id. While the kernel process lives the id
//! cannot come to mean another process: the kernel process is the parent,
//! and it collects an ended actor only after the watchdog has confirmed
//! forgetting it. Once the kernel process is gone nothing holds the ids;
//! where the system shows when a process started (Linux), an id that has
//! come to mean a later process is left alone.
//!
//! Not here yet:
//!
//! - the report of a stop made while the kernel was down stays a file; it is
//!   not put on the journal by the next run;
//! - an actor that is not confined by the operating system (see
//!   `pscript-confine`) can make the `stop` file — which only
//!   stops — and, where it can write to the directory, remove it. What it
//!   started outside its process group (a new session) is not ended; on
//!   Linux a confined actor cannot leave its group, elsewhere it can. And
//!   ending a process needs a process to be started: an actor that fills the
//!   system's process table delays the stop until one can be; the stop is
//!   tried again until then, and the report says what was not signalled;
//! - where the system does not show when a process started, an id that was
//!   reused after the kernel process died could be signalled.

use std::fs;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::canon;
use crate::wire::{read_frame, write_frame};

/// The name of the file that stops everything and keeps it stopped.
pub const STOP_FILE: &str = "stop";
/// The shortest and the longest silence that may be agreed on.
pub const MIN_SILENCE: Duration = Duration::from_millis(100);
pub const MAX_SILENCE: Duration = Duration::from_secs(600);

/// The largest frame either side sends the other.
const MAX_FRAME: usize = 1 << 20;
/// How often the watchdog looks for the `stop` file.
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// How many frames may wait to be written to the other side.
const WAITING: usize = 256;
/// How long the kernel's side waits for the watchdog to answer.
const ANSWER_WAIT: Duration = Duration::from_secs(5);
/// How much of the `stop` file is read for a name, and how long that may take.
const NAME_BYTES: u64 = 4096;
const NAME_WAIT: Duration = Duration::from_millis(500);

/// Who stopped, when nobody is named.
const UNNAMED: &str = "(unnamed)";
/// Who stopped, when the watchdog decided it.
const WATCHDOG: &str = "(watchdog)";

/// What came of trying to end a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signalled {
    /// The signal was sent to the process, its group, or both.
    Yes,
    /// Nothing by that id took the signal: it is gone already, or may not be signalled.
    No,
    /// The signal could not be sent at all; it is worth trying again.
    NotTried,
}

/// End a process and its process group, where the system has such groups.
///
/// Ids below 2 are never touched: on some systems they name every process.
pub(crate) fn end_tree(pid: u32) -> Signalled {
    if pid < 2 || i32::try_from(pid).is_err() {
        return Signalled::No;
    }
    let run = |program: &Path, args: &[&str]| {
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    };
    #[cfg(unix)]
    let ended = {
        // An actor leads a process group of its own; a negative id names the group.
        let program = ["/bin/kill", "/usr/bin/kill"]
            .into_iter()
            .map(Path::new)
            .find(|path| path.exists())
            .unwrap_or(Path::new("kill"));
        let (group, alone) = (format!("-{pid}"), pid.to_string());
        [
            run(program, &["-KILL", "--", &group]),
            run(program, &["-KILL", "--", &alone]),
        ]
    };
    #[cfg(windows)]
    let ended = {
        let program = std::env::var_os("SystemRoot")
            .map(|root| PathBuf::from(root).join("System32").join("taskkill.exe"))
            .filter(|path| path.exists())
            .unwrap_or_else(|| PathBuf::from("taskkill"));
        [run(&program, &["/F", "/T", "/PID", &pid.to_string()])]
    };
    #[cfg(not(any(unix, windows)))]
    let ended = {
        let _ = run;
        [Err::<std::process::ExitStatus, ()>(())]
    };
    if ended
        .iter()
        .any(|done| done.as_ref().is_ok_and(|status| status.success()))
    {
        Signalled::Yes
    } else if ended.iter().any(Result::is_err) {
        Signalled::NotTried
    } else {
        Signalled::No
    }
}

/// When a process started, where the system shows it: what tells a process
/// from a later one that was given the same id.
fn started_at(pid: u32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // After the name, which is in brackets and may hold anything, the 20th field.
        let after_name = &stat[stat.rfind(')')? + 1..];
        after_name.split_whitespace().nth(19).map(str::to_string)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

/// Make a new or changed entry in a directory survive a loss of power.
fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    let _ = fs::File::open(dir).and_then(|dir| dir.sync_all());
    #[cfg(not(unix))]
    let _ = dir;
}

/// Write the `stop` file if nothing is there. Says whether the latch is in place.
pub(crate) fn latch(dir: &Path, operator: &str, via: &str) -> bool {
    let _ = fs::create_dir_all(dir); // a directory that was taken away is put back
    let path = dir.join(STOP_FILE);
    if present(&path) {
        return true;
    }
    let made = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut file| {
            file.write_all(format!("{operator}\n{via}\n").as_bytes())?;
            file.sync_all()
        });
    sync_dir(dir);
    made.is_ok() || present(&path)
}

/// Whether there is anything at the path, whatever it is. A path that
/// cannot be looked at, other than for not being there, counts as there:
/// a stop that cannot be seen to be absent is a stop.
pub fn present(path: &Path) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    !matches!(fs::symlink_metadata(path), Err(error) if matches!(error.kind(), NotFound | NotADirectory))
}

// ---- the watchdog's side ------------------------------------------------------

/// What the watchdog process is started with.
#[derive(Debug, Clone)]
pub struct Config {
    /// Where the `stop` file is looked for, and where reports are written.
    pub dir: PathBuf,
    /// How long the kernel may say nothing.
    pub silence: Duration,
}

/// How the watchdog's life ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The kernel said goodbye and nothing was stopped.
    Quiet = 0,
    /// Everything was stopped.
    Stopped = 1,
    /// A stop was already in effect when it started; it served nothing.
    Latched = 3,
}

enum Said {
    Frame(Value),
    /// What came cannot be read.
    Broken,
    /// The kernel's end closed.
    Gone,
}

struct Handle {
    actor: String,
    pid: u32,
    /// A full stop leaves it running.
    stays: bool,
    started: Option<String>,
}

struct Dog {
    dir: PathBuf,
    handles: Vec<Handle>,
    latched: bool,
    /// Processes a full stop left running. They run only as long as the kernel is there.
    left: Vec<Handle>,
    /// Processes a stop could not signal yet: tried again until it can.
    owed: Vec<Handle>,
    out: SyncSender<Vec<u8>>,
}

impl Dog {
    /// Tell the kernel, if it listens. Never waits for it.
    fn say(&self, what: &Value) {
        let _ = self.out.try_send(what.to_string().into_bytes());
    }

    /// End one process, unless its id has come to mean a later one.
    fn end(handle: &Handle) -> Signalled {
        match (&handle.started, started_at(handle.pid)) {
            (Some(then), Some(now)) if *then != now => Signalled::No,
            _ => end_tree(handle.pid),
        }
    }

    /// End processes, and say which were signalled and which were not.
    fn end_all(&mut self, handles: Vec<Handle>) -> (Vec<String>, Vec<String>) {
        let (mut killed, mut failed) = (Vec::new(), Vec::new());
        for handle in handles {
            match Self::end(&handle) {
                Signalled::Yes => killed.push(handle.actor),
                Signalled::No => failed.push(handle.actor),
                Signalled::NotTried => {
                    failed.push(handle.actor.clone());
                    self.owed.push(handle);
                }
            }
        }
        (killed, failed)
    }

    /// Stop everything. Happens once; after it the watchdog only refuses.
    ///
    /// `spare` says whether the processes that stay through a full stop are
    /// left running: they are when the stop was asked for and the kernel is
    /// there to hold them, and not when the kernel is the one that failed.
    ///
    /// `name` is asked for who stopped only after every process has been
    /// signalled: the stop waits for nothing.
    fn stop(&mut self, name: impl FnOnce() -> String, via: &str, spare: bool) {
        if self.latched {
            return;
        }
        self.latched = true; // first, so nothing is registered while the rest runs
        let (stay, end): (Vec<Handle>, Vec<Handle>) = self
            .handles
            .drain(..)
            .partition(|handle| spare && handle.stays);
        let (killed, failed) = self.end_all(end);
        let left_running: Vec<String> = stay.iter().map(|handle| handle.actor.clone()).collect();
        self.left = stay;
        let operator = name();
        // The latch outlives this process.
        let latch_written = latch(&self.dir, &operator, via);
        let wall_clock_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_millis()).ok())
            .unwrap_or(-1);
        let report = json!({
            "operator": operator,
            "via": via,
            "killed": killed,
            "failed": failed,
            "left_running": left_running,
            "latch_written": latch_written,
            "wall_clock_ms": wall_clock_ms,
        });
        let mut event = report.clone();
        event["ev"] = json!("full_stop");
        event["report_written"] = json!(self.write_report(&report));
        self.say(&event);
    }

    /// The kernel is gone, broken or silent. Nothing may run without it:
    /// everything is stopped, and after a full stop what that stop left
    /// running is ended too, with a report of its own.
    fn kernel_lost(&mut self, via: &str) {
        if !self.latched {
            return self.stop(|| WATCHDOG.to_string(), via, false);
        }
        if self.left.is_empty() {
            return;
        }
        let left = std::mem::take(&mut self.left);
        let (killed, failed) = self.end_all(left);
        let wall_clock_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_millis()).ok())
            .unwrap_or(-1);
        self.write_report(&json!({
            "operator": WATCHDOG,
            "via": via,
            "after_full_stop": true,
            "killed": killed,
            "failed": failed,
            "left_running": [],
            "wall_clock_ms": wall_clock_ms,
        }));
    }

    /// Try again to end what a stop could not signal.
    fn settle(&mut self) {
        self.owed
            .retain(|handle| Self::end(handle) == Signalled::NotTried);
    }

    /// Keep what was done where it can be found, under the first free name.
    fn write_report(&self, report: &Value) -> bool {
        for n in 1..=10_000 {
            let path = self.dir.join(format!("full-stop-{n}.json"));
            let made = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path);
            match made {
                Ok(mut file) => {
                    let written = file
                        .write_all(report.to_string().as_bytes())
                        .and_then(|()| file.sync_all());
                    sync_dir(&self.dir);
                    return written.is_ok();
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return false,
            }
        }
        false
    }

    /// Who the `stop` file says stopped. Read aside and with a limit of time:
    /// what is under that name may be something that never answers.
    fn named(dir: &Path) -> String {
        let path = dir.join(STOP_FILE);
        if !fs::symlink_metadata(&path).is_ok_and(|there| there.is_file()) {
            return UNNAMED.to_string();
        }
        let (tell, told) = channel();
        let reader = thread::Builder::new().spawn(move || {
            let mut text = Vec::new();
            let read =
                fs::File::open(path).and_then(|file| file.take(NAME_BYTES).read_to_end(&mut text));
            let _ = tell.send(read.map(|_| text));
        });
        if reader.is_err() {
            // No thread can be started, as when the system is full of them: the stop goes on unnamed.
            return UNNAMED.to_string();
        }
        let text = match told.recv_timeout(NAME_WAIT) {
            Ok(Ok(text)) => text,
            _ => return UNNAMED.to_string(),
        };
        let name = std::str::from_utf8(&text)
            .ok()
            .and_then(|text| text.lines().next())
            .unwrap_or("")
            .trim();
        let fit = !name.is_empty() && canon::is_text(name) && !name.chars().any(char::is_control);
        (if fit { name } else { UNNAMED }).to_string()
    }

    /// Do what the kernel asked. `None` when it cannot be understood.
    fn heed(&mut self, said: &Value) -> Option<bool> {
        let text = |key: &str| said[key].as_str().filter(|text| canon::is_text(text));
        match said["op"].as_str()? {
            "beat" => self.say(&json!({"ev": "beat"})),
            // Answered in turn, so after anything that was said about a stop made before it.
            "ask" => self.say(&json!({"ev": "state", "latched": self.latched})),
            "register" => {
                let (actor, stays) = (text("actor")?, said["stays"].as_bool()?);
                let pid = said["pid"]
                    .as_u64()
                    .and_then(|pid| u32::try_from(pid).ok())
                    .filter(|&pid| pid >= 2 && i32::try_from(pid).is_ok())?;
                if self.handles.iter().any(|known| known.actor == actor) {
                    return None;
                }
                let handle = Handle {
                    actor: actor.to_string(),
                    pid,
                    stays,
                    started: started_at(pid),
                };
                if self.latched {
                    // It came too late to be stopped with the others; it is stopped now.
                    // Nothing new is taken up after a stop, whatever it is.
                    if Self::end(&handle) == Signalled::NotTried {
                        self.owed.push(handle);
                    }
                    self.say(&json!({"ev": "refused", "actor": actor}));
                } else {
                    self.handles.push(handle);
                    self.say(&json!({"ev": "registered", "actor": actor}));
                }
            }
            "gone" => {
                let actor = text("actor")?;
                self.handles.retain(|known| known.actor != actor);
                self.left.retain(|known| known.actor != actor);
                self.owed.retain(|known| known.actor != actor);
                self.say(&json!({"ev": "gone", "actor": actor}));
            }
            "stop" => {
                let (operator, via) = (text("operator")?, text("via")?);
                let operator = operator.to_string();
                self.stop(|| operator, via, true);
            }
            "bye" => return Some(true),
            _ => return None,
        }
        Some(false)
    }
}

/// The whole life of the watchdog process: serve the kernel on `input` and
/// `output` until it says goodbye or is gone.
pub fn serve(
    config: &Config,
    input: impl Read + Send + 'static,
    output: impl Write + Send + 'static,
) -> Ended {
    let (out, outbox) = sync_channel::<Vec<u8>>(WAITING);
    let writer = thread::spawn(move || {
        let mut output = output;
        while let Ok(frame) = outbox.recv() {
            if write_frame(&mut output, &frame, MAX_FRAME).is_err() {
                break; // the kernel does not listen any more; nothing here waits on that
            }
        }
    });
    let mut dog = Dog {
        dir: config.dir.clone(),
        handles: Vec::new(),
        latched: false,
        left: Vec::new(),
        owed: Vec::new(),
        out,
    };
    let finish = |dog: Dog, ended: Ended| {
        drop(dog); // closes the outbox, so what was said is written before the end
        let _ = writer.join();
        ended
    };
    if present(&dog.dir.join(STOP_FILE)) {
        dog.say(&json!({"ev": "latched"}));
        return finish(dog, Ended::Latched);
    }
    let (tell, told) = channel::<Said>();
    thread::spawn(move || {
        let mut input = BufReader::new(input);
        loop {
            let said = match read_frame(&mut input, MAX_FRAME) {
                Ok(Some(frame)) => serde_json::from_slice(&frame).map_or(Said::Broken, Said::Frame),
                Ok(None) => Said::Gone,
                Err(_) => Said::Broken,
            };
            let last = !matches!(said, Said::Frame(_));
            if tell.send(said).is_err() || last {
                break;
            }
        }
    });
    dog.say(&json!({"ev": "ready"}));
    let mut heard = Instant::now();
    loop {
        match told.recv_timeout(LOOK_EVERY) {
            Ok(Said::Frame(said)) => {
                heard = Instant::now();
                match dog.heed(&said) {
                    Some(false) => {}
                    Some(true) if dog.handles.is_empty() && dog.left.is_empty() => break,
                    // A goodbye that leaves processes behind is a kernel that is gone.
                    Some(true) => {
                        dog.kernel_lost("kernel-gone");
                        break;
                    }
                    None => {
                        dog.kernel_lost("kernel-broken");
                        break;
                    }
                }
            }
            Ok(Said::Broken) => {
                dog.kernel_lost("kernel-broken");
                break;
            }
            Ok(Said::Gone) | Err(RecvTimeoutError::Disconnected) => {
                dog.kernel_lost("kernel-gone");
                break;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !dog.latched && present(&dog.dir.join(STOP_FILE)) {
            let dir = dog.dir.clone();
            dog.stop(move || Dog::named(&dir), "stop-file", true);
        }
        if heard.elapsed() > config.silence {
            dog.kernel_lost("kernel-silent");
        }
        dog.settle();
    }
    // What could not be signalled is tried for a while yet before the end.
    for _ in 0..250 {
        dog.settle();
        if dog.owed.is_empty() {
            break;
        }
        thread::sleep(LOOK_EVERY);
    }
    let ended = if dog.latched {
        Ended::Stopped
    } else {
        Ended::Quiet
    };
    finish(dog, ended)
}

// ---- the kernel's side --------------------------------------------------------

/// What a broker needs to run with a watchdog process.
#[derive(Debug, Clone)]
pub struct Watch {
    /// The watchdog program.
    pub program: PathBuf,
    /// The directory of the `stop` file and the reports. It is made if missing.
    pub dir: PathBuf,
    /// How long the kernel may say nothing before everything is stopped. The
    /// broker must be stepped, or an operator call made, at least four times
    /// in it.
    pub silence: Duration,
    /// The program every actor's program is started through (`pscript-launch`):
    /// it holds the actor's program back until the watchdog has the process.
    pub launcher: PathBuf,
}

/// A stop the watchdog made.
pub(crate) struct Stopped {
    pub operator: String,
    pub via: String,
    /// Whether the `stop` file is in place, as far as the watchdog could tell.
    pub latched: bool,
}

#[derive(Default)]
struct Notice {
    /// The watchdog stopped everything.
    stopped: Option<Stopped>,
    /// How many beats it has answered.
    beats: u64,
    /// The watchdog's end closed, or it sent what cannot be read.
    lost: bool,
}

/// The kernel's line to its watchdog.
pub(crate) struct Link {
    process: Child,
    orders: Option<SyncSender<Vec<u8>>>,
    answers: Receiver<Value>,
    notice: Arc<Mutex<Notice>>,
    dir: PathBuf,
    silence: Duration,
    beat_every: Duration,
    last_beat: Instant,
    /// How many answered beats have been seen, and since when one is waited for.
    beats: u64,
    unanswered: Option<Instant>,
    lost: bool,
    /// It was seen out with a goodbye: its being gone is not a loss.
    ended: bool,
}

impl Link {
    /// Start the watchdog and wait until it serves. `wake` is called, from
    /// another thread, whenever the watchdog has stopped everything or is lost.
    pub fn open(watch: &Watch, wake: impl Fn() + Send + 'static) -> Result<Link, String> {
        if watch.silence < MIN_SILENCE || watch.silence > MAX_SILENCE {
            return Err(format!(
                "the silence must be between {} ms and {} ms",
                MIN_SILENCE.as_millis(),
                MAX_SILENCE.as_millis()
            ));
        }
        fs::create_dir_all(&watch.dir)
            .map_err(|error| format!("cannot make the watchdog's directory: {error}"))?;
        let mut command = Command::new(&watch.program);
        command
            .arg("--dir")
            .arg(&watch.dir)
            .arg("--silence-ms")
            .arg(watch.silence.as_millis().to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // A group of its own: what ends the kernel's group, such as an
        // interrupt from the keyboard, must leave the watchdog to do its work.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut process = command
            .spawn()
            .map_err(|error| format!("cannot start the watchdog: {error}"))?;
        let (Some(input), Some(output)) = (process.stdin.take(), process.stdout.take()) else {
            let _ = process.kill();
            let _ = process.wait();
            return Err("the watchdog has no pipes".into());
        };
        let (orders, waiting) = sync_channel::<Vec<u8>>(WAITING);
        thread::spawn(move || {
            let mut input = BufWriter::new(input);
            while let Ok(order) = waiting.recv() {
                if write_frame(&mut input, &order, MAX_FRAME).is_err() {
                    break;
                }
            }
        });
        let (answer, answers) = channel::<Value>();
        let notice = Arc::new(Mutex::new(Notice::default()));
        let noted = Arc::clone(&notice);
        thread::spawn(move || {
            let mut output = BufReader::new(output);
            loop {
                let said = match read_frame(&mut output, MAX_FRAME) {
                    Ok(Some(frame)) => serde_json::from_slice::<Value>(&frame).ok(),
                    Ok(None) | Err(_) => None,
                };
                let mut notice = noted
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let Some(said) = said else {
                    notice.lost = true;
                    drop(notice);
                    wake();
                    break;
                };
                if said["ev"] == "full_stop" {
                    let text = |key: &str| said[key].as_str().unwrap_or(UNNAMED).to_string();
                    notice.stopped = Some(Stopped {
                        operator: text("operator"),
                        via: text("via"),
                        latched: said["latch_written"] == true,
                    });
                    drop(notice);
                    wake();
                } else if said["ev"] == "beat" {
                    notice.beats += 1;
                } else {
                    drop(notice);
                    let _ = answer.send(said);
                }
            }
        });
        let mut link = Link {
            process,
            orders: Some(orders),
            answers,
            notice,
            dir: watch.dir.clone(),
            silence: watch.silence,
            beat_every: watch.silence / 4,
            last_beat: Instant::now(),
            beats: 0,
            unanswered: None,
            lost: false,
            ended: false,
        };
        match link.answer(|said| said["ev"] == "ready" || said["ev"] == "latched") {
            Some(said) if said["ev"] == "ready" => Ok(link),
            Some(_) => {
                link.fail();
                Err(format!(
                    "a full stop is in effect: remove {} to permit a start",
                    watch.dir.join(STOP_FILE).display()
                ))
            }
            None => Err("the watchdog did not begin to serve".into()),
        }
    }

    /// The watchdog's process, for a test to end it.
    #[cfg(feature = "harness")]
    pub fn id(&self) -> u32 {
        self.process.id()
    }

    /// The longest the kernel may go without saying something.
    pub fn beat_every(&self) -> Duration {
        self.beat_every
    }

    /// The watchdog is of no use any more. It is ended for certain, so that
    /// nothing it knew can be acted on later.
    fn fail(&mut self) {
        self.lost = true;
        self.orders = None;
        let _ = self.process.kill();
        let _ = self.process.wait();
    }

    /// Whether the watchdog is lost: its end closed, or a beat has gone
    /// unanswered for as long as the kernel itself may be silent. One found
    /// lost is ended.
    pub fn lost(&mut self) -> bool {
        if self.lost {
            return true;
        }
        let (closed, beats) = {
            let notice = self.note();
            (notice.lost, notice.beats)
        };
        if beats != self.beats {
            self.beats = beats;
            self.unanswered = None;
        }
        let silent = self
            .unanswered
            .is_some_and(|since| since.elapsed() > self.silence);
        if closed || silent {
            self.fail();
        }
        self.lost
    }

    /// Set the latch from the kernel's side, when the watchdog cannot have.
    pub fn latch(&self, operator: &str, via: &str) -> bool {
        latch(&self.dir, operator, via)
    }

    fn note(&self) -> std::sync::MutexGuard<'_, Notice> {
        self.notice
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The stop the watchdog made, if it made one. Told once.
    pub fn stopped(&mut self) -> Option<Stopped> {
        self.note().stopped.take()
    }

    fn order(&mut self, order: &Value) -> bool {
        let sent = self
            .orders
            .as_ref()
            .is_some_and(|orders| orders.try_send(order.to_string().into_bytes()).is_ok());
        if sent {
            self.last_beat = Instant::now();
        } else if !self.lost {
            self.fail(); // it does not read what it is sent
        }
        sent
    }

    /// Wait for an answer of the kind wanted. Without one the watchdog is lost.
    fn answer(&mut self, wanted: impl Fn(&Value) -> bool) -> Option<Value> {
        let started = Instant::now();
        while !self.lost {
            let left = ANSWER_WAIT.saturating_sub(started.elapsed());
            match self.answers.recv_timeout(left) {
                Ok(said) if wanted(&said) => return Some(said),
                // An answer to something earlier; a stream of them is not waited out.
                Ok(_) if !left.is_zero() => {}
                Ok(_) | Err(_) => self.fail(),
            }
        }
        None
    }

    /// Say something if nothing has been said for a while.
    pub fn beat(&mut self) {
        if !self.lost
            && self.last_beat.elapsed() >= self.beat_every
            && self.order(&json!({"op": "beat"}))
            && self.unanswered.is_none()
        {
            self.unanswered = Some(Instant::now());
        }
    }

    /// Give the watchdog a process to stop. An error when it would not take it.
    pub fn register(&mut self, actor: &str, pid: u32, stays: bool) -> Result<(), String> {
        self.order(&json!({"op": "register", "actor": actor, "pid": pid, "stays": stays}));
        let said = self.answer(|said| {
            said["actor"] == actor && (said["ev"] == "registered" || said["ev"] == "refused")
        });
        match said {
            Some(said) if said["ev"] == "registered" => Ok(()),
            Some(_) => Err("a full stop is in effect".into()),
            None => Err("the watchdog is lost".into()),
        }
    }

    /// Have the watchdog forget a process that has been ended. When this
    /// returns, the watchdog will never act on that process: it has confirmed
    /// forgetting it, or it has been ended itself.
    pub fn forget(&mut self, actor: &str) {
        if self.lost() {
            return;
        }
        self.order(&json!({"op": "gone", "actor": actor}));
        self.answer(|said| said["ev"] == "gone" && said["actor"] == actor);
    }

    /// Have the watchdog stop everything too, so that its latch is set.
    pub fn stop(&mut self, operator: &str, via: &str) {
        if !self.lost() {
            self.order(&json!({"op": "stop", "operator": operator, "via": via}));
        }
    }

    /// Ask the watchdog whether it has stopped everything. Its answer comes
    /// after its word of any stop it made before the question, so a `true`
    /// here means that `stopped` has that stop to give. A watchdog that
    /// does not answer is lost.
    pub fn has_stopped(&mut self) -> bool {
        if self.lost() || self.ended {
            return false;
        }
        self.order(&json!({"op": "ask"}));
        self.answer(|said| said["ev"] == "state")
            .is_some_and(|said| said["latched"] == true)
    }

    /// If the `stop` file is there, wait for the watchdog to say that it has
    /// stopped everything: it is about to. One that does not say so is lost.
    pub fn settle_stop(&mut self) {
        if !present(&self.dir.join(STOP_FILE)) {
            return;
        }
        let started = Instant::now();
        while self.note().stopped.is_none() && !self.lost() {
            if started.elapsed() > ANSWER_WAIT {
                self.fail();
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Whether the watchdog was seen out with a goodbye.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Say goodbye and see the watchdog out.
    pub fn end(&mut self) {
        self.ended = true;
        if !self.lost() {
            self.order(&json!({"op": "bye"}));
        }
        self.orders = None;
        let started = Instant::now();
        while started.elapsed() < ANSWER_WAIT {
            if !matches!(self.process.try_wait(), Ok(None)) {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        self.fail();
    }
}
