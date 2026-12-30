//! One run from beginning to end: a policy, the actors as processes, a
//! journal in a file, and the watchdog.
//!
//! A run is described by one table (JSON):
//!
//! ```text
//! {"policy":   { … the policy … },
//!  "actors":   [{"manifest": { … }, "program": "…", "args": ["…"], "env": {"NAME": "value"}}, …],
//!  "journal":  "run.pala",
//!  "watchdog": {"dir": "watch", "silence_ms": 2000, "program": "pscript-watchdog"}}
//! ```
//!
//! Paths that are not absolute are taken from where the description is,
//! and that is also the directory every actor's process starts in. A
//! program named without a directory is looked for on the `PATH` of whoever
//! starts the run, once, before anything starts; an actor's own `PATH` (in
//! its `env`) plays no part in that. `args` and `env` may be left out, and
//! so may the watchdog's `program`: it is then looked for beside the program
//! that is running, where `pscript-launch` must be too. A key that is not
//! known is refused, so that nothing is thought to be set that is not.
//!
//! What happens, in order: the description, the policy and the manifests
//! are read and checked, and every program is looked for; with anything
//! wrong nothing is made and nothing starts. Then the journal is begun, or
//! continued if the file is there; the watchdog and every actor's process
//! are started; the run begins. A start that fails from here on has left an
//! opening in the journal. The run goes on until no actor has a process any
//! more.
//!
//! After a full stop nothing is left running: the fallback and operator
//! actors, which a full stop spares, are ended as the run closes. That is
//! the state a run of programs alone is safe in. When every actor's process
//! has ended, however the run came to that, its last record says how.
//!
//! What the journal names by its digest (a message's body, a patch, a
//! tool's arguments and result) is kept beside the journal, in a directory
//! of its own, unless the run says not to: see `bodies`.
//!
//! The operator's stop is the `stop` file in the watchdog's directory. A
//! run there can begin again only once that file has been removed.
//!
//! There is always a watchdog: nothing runs without the stop within reach.
//!
//! A run is asked to end in order by the `end` file in the same directory:
//! every actor is stopped, as by an operator and on the record, the
//! processes are ended, and the program ends with 6. Nothing is latched,
//! so the run can be begun again; that is the difference from a full stop,
//! and from the program being ended from outside. It is for a machine
//! being shut down. A full stop or a failing journal that comes while the
//! run is ending is what it ended by. The file is
//! removed when it has been heeded, and one left from before is removed
//! when a run begins. An actor that is not confined can make the file, as
//! it can make the `stop` file.
//!
//! An actor may be said to work from models' files (`models`): each is held
//! to what the description says of it before the run begins, and named on
//! the record once it has: see `weights`.
//!
//! An actor that a rule paused is set going again by the `resume` file in
//! the same directory, which holds who asks: see `again`.
//!
//! While a run goes on, the file `running` is in that directory. It is made
//! before any actor is started and removed when the run has come to an end
//! it can tell of: every process ended, a full stop with the `stop` file
//! in place, or being asked to end. No run begins while it is there. So a
//! run is held off, until an operator has removed a file, after each of
//! these: a full stop (`stop`); the journal failing (`running`); the run's
//! program being ended or failing (`running`, and `stop` if the watchdog
//! outlived it); the machine losing power in the middle of a run
//! (`running`). After a run that ended by itself, also with an actor's
//! process having failed, or was asked to end, nothing holds the next off.
//!
//! What is said on the output never holds the run up: lines that cannot be
//! written in time are left out, and their number is said.
//!
//! Not here yet:
//!
//! - no limit on how long a run may take;
//! - no way for an operator to stop or resume one actor, or to repair the
//!   journal, while the run goes on. (What is held is answered with a
//!   file: `held`.)
//!
//! Where the system has a way to confine a process (Linux, macOS and
//! Windows, see the `pscript-confine` crate), every actor's process is confined before its
//! program begins: it may read and run the system's programs, its own
//! program, and the paths in its `"reads"`; read and write the paths in its
//! `"writes"`; and has no network. Nothing else of the file system is open
//! to it: not the journal, not the watchdog's directory, not the
//! description; a path that takes in the journal or its head file (under
//! any of its names), or touches the watchdog's directory, or is to be
//! written and takes in a program of the run, is refused. The paths are
//! taken as they really are when the run is read, and a process whose path
//! leads elsewhere by the time it starts does not begin. What is confined
//! and what is not is set out in `pscript-confine`. `"confine": "none"` turns that off, and
//! `"confine": "required"` refuses a run on a system that has no way; what
//! is in effect is said when the run begins. Elsewhere `"reads"` and
//! `"writes"` are read and checked, and change nothing.
//!
//! The journal keeps a head file (see `head`): beside the journal, named
//! after it with `.head` added, or where `"journal_head"` in the description
//! says. A journal that is there without it, or that is not what it says, is
//! not continued. With `"journal_key"`, the file of a key (see `key`), the
//! head file's marks are made with that key, and a journal and head file
//! written by someone who cannot read it are refused; no actor is given a
//! path that takes the key in. A journal is kept with a key from its first
//! record or not at all. The id of each opening of the journal is made from the
//! time, the process and the keys the standard library draws for its hash
//! maps, which it takes from the system's randomness where the system has
//! any.

use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, io};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::bodies::Bodies;
use crate::broker::{Broker, Spawn};
use crate::head::{self, Keyed};
use crate::journal::{Fields, Journal};
use crate::kernel::{Kernel, SystemState};
use crate::key::Key;
use crate::model::{parse_manifest, ActorManifest};
use crate::pala::{
    event_of, give_keyed_head, set_aside_torn_tail, set_aside_torn_tail_with_keyed_head,
    verify_chain, verify_file, verify_file_with_keyed_head, Agreement, PalaJournal, UNMARKED,
};
use crate::policy::{check, parse_policy, Policy, StopLevel, ALL};
use crate::profile;
use crate::store::Things;
use crate::watch::{Watch, MAX_SILENCE, MIN_SILENCE, STOP_FILE};

mod kept;
pub use kept::{give, kept, set_aside, verify, Check, With};

/// How a run ended, as the number the program ends with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Every actor's process ended, and nothing stopped the run.
    Done = 0,
    /// Nothing was started: the description, the policy or the journal would not do.
    Refused = 1,
    /// A full stop ended the run.
    FullStop = 3,
    /// The journal could not be written; the run was ended.
    JournalDown = 4,
    /// Every actor's process ended and nothing stopped the run, but a
    /// process ended by itself with a failure.
    ActorFailed = 5,
    /// The run was asked to end, by the `end` file, and did. Nothing is
    /// latched: it may be begun again.
    Asked = 6,
}

/// The file in the watchdog's directory that asks a run to end in order:
/// every actor is stopped, on the record, and the run ends without a full
/// stop, so that it may be begun again. It is for what ends a run from
/// outside without anything being wrong: the machine being shut down.
pub const END_FILE: &str = "end";
/// The file in the watchdog's directory that says a run is going on, or
/// did not come to an end it could tell of. It is made, and written through
/// to the disk, before any actor is started; it is removed when the run has
/// ended in order; and no run begins while it is there. So whatever ends a
/// run without its knowing — its program killed together with the watchdog,
/// the machine losing power, the journal failing — leaves it, and the next
/// run waits for someone to look.
pub const RUNNING_FILE: &str = "running";

/// How many lines may wait to be written out.
const LINES: usize = 1024;
/// How long the end of a run waits for its last lines to be written out.
const LAST_LINES: Duration = Duration::from_secs(2);

/// Where lines are said without waiting: they are written out by a thread
/// of their own, and a line there is no room for is left out and counted.
#[derive(Clone)]
struct Lines {
    queue: SyncSender<String>,
    left_out: Arc<AtomicU64>,
}

impl Lines {
    fn new(mut out: impl Write + Send + 'static) -> (Lines, Receiver<()>) {
        let (queue, lines) = sync_channel::<String>(LINES);
        let (done, ended) = sync_channel(1);
        let left_out = Arc::new(AtomicU64::new(0));
        let count = Arc::clone(&left_out);
        std::thread::spawn(move || {
            let mut write = |line: &str| {
                let missed = count.swap(0, Ordering::Relaxed);
                if missed > 0 {
                    let _ = writeln!(
                        out,
                        "({missed} line(s) left out: they were not read in time)"
                    );
                }
                let _ = writeln!(out, "{line}").and_then(|()| out.flush());
            };
            while let Ok(line) = lines.recv() {
                write(&line);
            }
            let _ = done.send(());
        });
        (Lines { queue, left_out }, ended)
    }

    fn say(&self, line: String) {
        if let Err(TrySendError::Full(_)) = self.queue.try_send(line) {
            self.left_out.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// A journal that also says what it records, one line an event.
struct Told {
    journal: PalaJournal,
    /// Where what the records name by its digest is kept, if it is kept.
    bodies: Option<Bodies>,
    /// Where things are kept, in a run that keeps them.
    things: Option<std::sync::Arc<Things>>,
    out: Option<Lines>,
    /// Where it is said that something could not be kept, shown or not.
    told: Lines,
}

impl Journal for Told {
    fn append(&mut self, ts_ns: i64, kind: &str, fields: Fields) -> Result<(), String> {
        let line = self
            .out
            .is_some()
            .then(|| format!("{kind} {}", Value::Object(fields.clone())));
        self.journal.append(ts_ns, kind, fields)?;
        // Said only once it is kept, and never waited for: what is shown is not what is kept.
        if let (Some(out), Some(line)) = (&self.out, line) {
            out.say(line);
        }
        Ok(())
    }

    fn keep(&mut self, digest: &str, body: &Value) -> Result<(), String> {
        let kept = match &self.bodies {
            Some(bodies) => bodies.keep(digest, body),
            None => Ok(()),
        };
        // The kernel takes this for the journal failing; why is said here.
        if let Err(why) = &kept {
            self.told
                .say(format!("what a record names could not be kept: {why}"));
        }
        kept
    }

    fn give(&mut self, actor: &str, digest: &str) -> Result<(), String> {
        let given = match &self.things {
            // It was put there before the kernel was asked: here it is only looked for.
            Some(things) => things.given(actor, digest),
            None => Err("the run keeps no things".into()),
        };
        if let Err(why) = &given {
            self.told
                .say(format!("a thing could not be handed over: {why}"));
        }
        given
    }

    fn leave(&mut self, _actor: &str, digest: &str, name: &str) -> Result<String, String> {
        let made = match &self.things {
            Some(things) => things.leave(digest, name),
            None => Err("the run keeps no things".into()),
        };
        if let Err(why) = &made {
            self.told
                .say(format!("a thing could not be written out: {why}"));
        }
        made
    }

    fn left(&mut self, written: &str) -> Result<(), String> {
        let seen = match &self.things {
            Some(things) => things.left(written),
            None => Err("the run keeps no things".into()),
        };
        if let Err(why) = &seen {
            self.told
                .say(format!("a thing could not be written out: {why}"));
        }
        seen
    }
}

/// What a description asks for, read and checked.
struct Plan {
    policy: Policy,
    manifests: Vec<ActorManifest>,
    spawns: Vec<Spawn>,
    journal: PathBuf,
    /// The journal's head file.
    head: PathBuf,
    /// The file of the key the head file's marks are made with, if any.
    key: Option<PathBuf>,
    /// Whether the actors' processes are confined by the operating system.
    confined: bool,
    /// The models' files the actors are said to work from, and how they are checked.
    models: Vec<crate::weights::ModelFile>,
    check_models: crate::weights::Check,
    /// Where what the journal names by its digest is kept; `None` if it is not kept.
    bodies: Option<PathBuf>,
    /// Where things are kept, and the actors' directories for them; `None` if the run keeps none.
    things: Option<PathBuf>,
    watch: Watch,
    /// What is said of how the actors' processes are confined.
    confinement: String,
    /// The programs that make of a file something else before it comes in.
    converters: crate::intake::Converters,
    /// Where what is held for an operator is shown and answered; `None` if nowhere.
    held: Option<PathBuf>,
    /// The program that says where what is kept to be read lies, if the run has one.
    embedder: Option<crate::embed::Embedder>,
    /// Where the collections of texts to be read are; `None` if the run keeps none.
    knowledge: Option<PathBuf>,
}

fn table<'a>(
    value: &'a Value,
    what: &str,
    keys: &[&str],
) -> Result<&'a Map<String, Value>, String> {
    let table = value
        .as_object()
        .ok_or_else(|| format!("{what} must be a table"))?;
    match table.keys().find(|key| !keys.contains(&key.as_str())) {
        Some(key) => Err(format!("{what} has a key that is not known: {key:?}")),
        None => Ok(table),
    }
}

fn text<'a>(table: &'a Map<String, Value>, what: &str, key: &str) -> Result<&'a str, String> {
    table
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{what} needs {key:?}, as text"))
}

/// A path from the description: as given if absolute, else from where the description is.
fn placed(base: &Path, path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// A program from the description, found. Anything with a directory in it
/// is a path like any other; a bare name is looked for on the `PATH` of
/// whoever starts the run.
fn program(base: &Path, name: &str) -> Result<PathBuf, String> {
    let names = |path: PathBuf| {
        let mut with = path.clone().into_os_string();
        with.push(std::env::consts::EXE_SUFFIX);
        [path, PathBuf::from(with)]
    };
    let found = if Path::new(name).components().count() > 1 {
        names(placed(base, name))
            .into_iter()
            .find(|path| path.is_file())
    } else {
        std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .filter(|dir| dir.is_absolute())
                .flat_map(|dir| names(dir.join(name)))
                .find(|path| path.is_file())
        })
    };
    found.ok_or_else(|| format!("the program {name:?} is not found"))
}

use crate::place::really;

/// Whether two paths are names of one file: a file given under another of
/// its names is that file all the same.
fn same_file(one: &Path, other: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (one.metadata(), other.metadata()) {
            (Ok(one), Ok(other)) => one.dev() == other.dev() && one.ino() == other.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (one, other);
        false
    }
}

/// A text that can be handed to a process.
fn handable(text: &str) -> bool {
    !text.contains('\0')
}

fn plan(description: &Value, base: &Path) -> Result<Plan, String> {
    let run = table(
        description,
        "the run",
        &[
            "policy",
            "actors",
            "journal",
            "journal_head",
            "journal_key",
            "bodies",
            "things",
            "watchdog",
            "confine",
            "converters",
            "held",
            "knowledge",
            "embedder",
            "check_models",
        ],
    )?;
    // Whether the operating system is to confine every actor's process.
    let able = pscript_confine::probe();
    let confined = match run.get("confine").map(Value::as_str) {
        // Where there is a way to confine, it is used unless the run says not to.
        None => cfg!(any(target_os = "linux", target_os = "macos", windows)),
        Some(Some("required")) => true,
        Some(Some("none")) => false,
        Some(_) => return Err("\"confine\" is \"required\" or \"none\"".into()),
    };
    if confined && !able.files {
        return Err(format!(
            "the actors' processes are to be confined, and confinement is {}. A run that is to go on without it says \"confine\": \"none\"",
            able.told()
        ));
    }
    let policy = run.get("policy").ok_or("the run needs a \"policy\"")?;
    let policy = parse_policy(policy).map_err(|error| error.to_string())?;
    let actors = run
        .get("actors")
        .and_then(Value::as_array)
        .ok_or("the run needs \"actors\", a list")?;
    let (mut manifests, mut spawns, mut given) = (Vec::new(), Vec::new(), Vec::new());
    let mut models = Vec::new();
    let check_models = crate::weights::Check::read(run.get("check_models")).ok_or(
        "\"check_models\" is \"size-and-date\" or \"sha256\": how the models' files are held to what is said of them",
    )?;
    for actor in actors {
        let actor = table(
            actor,
            "an actor",
            &[
                "manifest", "program", "args", "env", "reads", "writes", "limits", "models",
            ],
        )?;
        let manifest = actor
            .get("manifest")
            .ok_or("an actor needs a \"manifest\"")?;
        let manifest = parse_manifest(manifest).map_err(|error| error.to_string())?;
        let what = format!("the actor {:?}", manifest.id);
        let args = match actor.get("args") {
            None => Vec::new(),
            Some(args) => args
                .as_array()
                .and_then(|args| args.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
                .filter(|args| args.iter().all(|arg| handable(arg)))
                .ok_or_else(|| format!("{what}: \"args\" must be a list of texts"))?
                .into_iter()
                .map(Into::into)
                .collect(),
        };
        let env = match actor.get("env") {
            None => Vec::new(),
            Some(env) => env
                .as_object()
                .and_then(|env| {
                    env.iter()
                        .map(|(name, value)| {
                            let value = value.as_str()?;
                            let fit = !name.is_empty()
                                && !name.contains('=')
                                && handable(name)
                                && handable(value);
                            fit.then(|| (name.into(), value.into()))
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .ok_or_else(|| format!("{what}: \"env\" must be a table of texts"))?,
        };
        if manifests
            .iter()
            .any(|earlier: &ActorManifest| earlier.id == manifest.id)
        {
            return Err(format!("{what} is there twice"));
        }
        // What the process may read, and what it may write: paths that are there.
        let paths = |key: &str| -> Result<Vec<PathBuf>, String> {
            let Some(paths) = actor.get(key) else {
                return Ok(Vec::new());
            };
            paths
                .as_array()
                .and_then(|paths| paths.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
                .filter(|paths| paths.iter().all(|path| !path.is_empty() && handable(path)))
                .ok_or_else(|| format!("{what}: \"{key}\" must be a list of paths"))?
                .into_iter()
                .map(|path| {
                    // As it really is, through any links: that is what is
                    // checked below, and what the process is then given.
                    let path = placed(base, path);
                    path.canonicalize()
                        .map_err(|_| format!("{what}: \"{key}\": {} is not there", path.display()))
                })
                .collect()
        };
        let spec = pscript_confine::Spec {
            reads: paths("reads")?,
            writes: paths("writes")?,
            apart: manifest.id.clone(),
        };
        models.extend(crate::weights::read(
            &what,
            &manifest.id,
            base,
            actor.get("models"),
        )?);
        given.extend(spec.reads.iter().map(|path| (path.clone(), false)));
        given.extend(spec.writes.iter().map(|path| (path.clone(), true)));
        spawns.push(Spawn {
            actor: manifest.id.clone(),
            program: program(base, text(actor, &what, "program")?)
                .map_err(|why| format!("{what}: {why}"))?,
            args,
            env,
            dir: Some(base.to_path_buf()),
            confine: confined.then_some(spec),
            limits: crate::limits::read(&what, actor.get("limits"), Default::default())?,
        });
        manifests.push(manifest);
    }
    let journal = placed(base, text(run, "the run", "journal")?);
    let head = match run.get("journal_head") {
        Some(_) => placed(base, text(run, "the run", "journal_head")?),
        None => head_beside(&journal),
    };
    if head == journal {
        return Err("\"journal_head\" is the journal itself".into());
    }
    let key = match run.get("journal_key") {
        Some(_) => Some(placed(base, text(run, "the run", "journal_key")?)),
        None => None,
    };
    if key
        .as_ref()
        .is_some_and(|key| *key == journal || *key == head)
    {
        return Err("\"journal_key\" is the journal or its head file".into());
    }
    // What the journal names by its digest is kept beside it unless the run
    // says where, or says that it is not to be kept.
    let bodies = match run.get("bodies") {
        None | Some(Value::Bool(true)) => Some(bodies_beside(&journal)),
        Some(Value::Bool(false)) => None,
        Some(Value::String(_)) => Some(placed(base, text(run, "the run", "bodies")?)),
        Some(_) => return Err("\"bodies\" is a directory, or false for nothing kept".into()),
    };
    if bodies
        .as_ref()
        .is_some_and(|dir| *dir == journal || *dir == head)
    {
        return Err("\"bodies\" is the journal or its head file".into());
    }
    // A directory of its own: the journal and its head file are not kept in it.
    if let Some(dir) = bodies.as_ref().map(|dir| really(dir)) {
        if really(&journal).starts_with(&dir) || really(&head).starts_with(&dir) {
            return Err(
                "\"bodies\" is a directory of its own: the journal or its head file lies in it"
                    .into(),
            );
        }
        if key
            .as_ref()
            .is_some_and(|key| really(key).starts_with(&dir))
        {
            return Err(
                "\"bodies\" is a directory of its own: the journal's key lies in it".into(),
            );
        }
    }
    // Things are kept only where the run says: a directory of its own, in
    // which the run makes the store and a pair of directories for each actor.
    let things = match run.get("things") {
        Some(_) => Some(placed(base, text(run, "the run", "things")?)),
        None if policy.things.is_empty() && policy.files_in.is_empty() && policy.files_out.is_empty() => {
            None
        }
        None => {
            return Err(
                "the policy lets actors have things kept: the run needs \"things\", a directory for them"
                    .into(),
            )
        }
    };
    let watchdog = run.get("watchdog").ok_or("the run needs a \"watchdog\"")?;
    let watchdog = table(watchdog, "the watchdog", &["dir", "silence_ms", "program"])?;
    let silence = watchdog
        .get("silence_ms")
        .and_then(Value::as_u64)
        .map(Duration::from_millis)
        .filter(|silence| (MIN_SILENCE..=MAX_SILENCE).contains(silence))
        .ok_or_else(|| {
            format!(
                "the watchdog needs \"silence_ms\", a whole number from {} to {}",
                MIN_SILENCE.as_millis(),
                MAX_SILENCE.as_millis()
            )
        })?;
    let beside = |name: &str| {
        let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        std::env::current_exe()
            .ok()
            .and_then(|own| Some(own.parent()?.join(&name)))
            .filter(|path| path.is_file())
            .ok_or_else(|| format!("{name} is not found beside the program that is running"))
    };
    let watch = Watch {
        program: match watchdog.get("program") {
            Some(_) => program(base, text(watchdog, "the watchdog", "program")?)
                .map_err(|why| format!("the watchdog: {why}"))?,
            None => beside("pscript-watchdog")?,
        },
        dir: placed(base, text(watchdog, "the watchdog", "dir")?),
        silence,
        launcher: beside("pscript-launch")?,
    };
    // Nor is it the watchdog's directory, in it or around it.
    if let Some(dir) = bodies.as_ref().map(|dir| really(dir)) {
        let watched = really(&watch.dir);
        if dir.starts_with(&watched) || watched.starts_with(&dir) {
            return Err(
                "\"bodies\" is a directory of its own: it is not the watchdog's, in it or around it"
                    .into(),
            );
        }
    }
    if key
        .as_ref()
        .is_some_and(|key| really(key).starts_with(really(&watch.dir)))
    {
        return Err("\"journal_key\" lies in the watchdog's directory".into());
    }
    // A place is named as it is. A name that goes up again (`..`) through
    // something that is not there yet cannot be followed to where it leads,
    // and would be held against the others as another place than it is.
    let up = |path: &Path| {
        path.components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    };
    let mut named = vec![
        (&journal, "the journal"),
        (&head, "the journal's head file"),
        (&watch.dir, "the watchdog's directory"),
    ];
    named.extend(bodies.as_ref().map(|dir| (dir, "\"bodies\"")));
    named.extend(key.as_ref().map(|key| (key, "the journal's key")));
    named.extend(things.as_ref().map(|dir| (dir, "\"things\"")));
    let held = match run.get("held") {
        Some(_) => Some(placed(base, text(run, "the run", "held")?)),
        None => None,
    };
    named.extend(held.as_ref().map(|dir| (dir, "\"held\"")));
    let knowledge = match run.get("knowledge") {
        Some(_) => Some(placed(base, text(run, "the run", "knowledge")?)),
        None => None,
    };
    named.extend(knowledge.as_ref().map(|dir| (dir, "\"knowledge\"")));
    // The program that says where what is kept lies, and where its answers are kept.
    let embedder = match run.get("embedder") {
        Some(given) if knowledge.is_some() => Some(crate::embed::Embedder::read(
            given,
            confined,
            &|name| program(base, name),
            &|path| placed(base, path),
        )?),
        Some(_) => return Err(
            "\"embedder\" goes with \"knowledge\": it says where what a run keeps to be read lies"
                .into(),
        ),
        None => None,
    };
    named.extend(
        embedder
            .as_ref()
            .map(|e| (&e.index, "the embedder's \"index\"")),
    );
    // The directories for things and for the operator are each one of its own; and what is kept
    // from the actors is not where every confined process reads.
    let real: Vec<(PathBuf, &str)> = named.iter().map(|(p, w)| (really(p), *w)).collect();
    crate::place::own("\"things\"", &real)?;
    crate::place::own("\"held\"", &real)?;
    crate::place::own("\"knowledge\"", &real)?;
    crate::place::own("the embedder's \"index\"", &real)?;
    if confined {
        crate::place::apart(&real)?;
    }
    if let Some((path, what)) = named.into_iter().find(|(path, _)| up(path)) {
        return Err(format!(
            "{what} is named with \"..\" in it ({}): a place is named as it is",
            path.display()
        ));
    }
    // What a converter is let read is held to what an actor is; and its
    // program is one of the run's, which no actor is given to write.
    let converters = crate::intake::Converters::read(
        run.get("converters"),
        &policy,
        confined,
        &|name| program(base, name),
        &|path| placed(base, path),
    )?;
    given.extend(converters.reads().map(|path| (path.clone(), false)));
    given.extend(
        embedder
            .iter()
            .flat_map(|e| e.reads())
            .map(|path| (path.clone(), false)),
    );
    // What the run itself is kept in is given to no actor, whole or in part.
    let mut programs = vec![watch.program.clone(), watch.launcher.clone()];
    programs.extend(std::env::current_exe());
    programs.extend(spawns.iter().map(|spawn: &Spawn| spawn.program.clone()));
    programs.extend(converters.programs().cloned());
    programs.extend(embedder.as_ref().map(|e| e.program().clone()));
    for (path, to_write) in given {
        if let Some(program) = programs
            .iter()
            .map(|program| really(program))
            .find(|program| to_write && program.starts_with(&path))
        {
            return Err(format!(
                "{} is given to an actor to write, and a program of the run lies there: {}",
                path.display(),
                program.display()
            ));
        }
        // The last says whether it is a directory: nothing in one is given either.
        let mut kept = vec![
            (&journal, "the journal", false),
            (&head, "the journal's head file", false),
            (&watch.dir, "the watchdog's directory", true),
        ];
        if let Some(bodies) = &bodies {
            kept.push((bodies, "what the journal names is kept", true));
        }
        if let Some(key) = &key {
            kept.push((key, "the journal's key", false));
        }
        if let Some(things) = &things {
            kept.push((things, "things are kept", true));
        }
        if let Some(held) = &held {
            kept.push((held, "what is held for an operator is shown", true));
        }
        if let Some(knowledge) = &knowledge {
            kept.push((knowledge, "the texts to be read are kept", true));
        }
        if let Some(embedder) = &embedder {
            kept.push((&embedder.index, "where those texts lie is kept", true));
        }
        for (own, what, within) in kept {
            let own = really(own);
            if own.starts_with(&path)
                || (within && path.starts_with(&own))
                || same_file(&own, &path)
            {
                return Err(format!(
                    "{} is given to {}, and {what} lies there: {}",
                    path.display(),
                    if converters.reads().any(|read| *read == path) {
                        "a converter"
                    } else if embedder
                        .iter()
                        .flat_map(|e| e.reads())
                        .any(|read| *read == path)
                    {
                        "the embedder"
                    } else {
                        "an actor"
                    },
                    own.display()
                ));
            }
        }
    }
    Ok(Plan {
        policy,
        manifests,
        spawns,
        journal,
        head,
        key,
        bodies,
        things,
        watch,
        confined,
        models,
        check_models,
        converters,
        held,
        knowledge,
        embedder,
        confinement: if confined {
            able.told()
        } else {
            "none: an actor's process can do whatever its user can".into()
        },
    })
}

fn wall_clock_ns() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_nanos()).ok())
        .unwrap_or(0)
}

/// Where a journal's head file is when nothing says otherwise: beside it,
/// under its name with `.head` added.
fn head_beside(journal: &Path) -> PathBuf {
    let mut name = journal.as_os_str().to_owned();
    name.push(".head");
    PathBuf::from(name)
}

/// Where what a journal names by its digest is kept when nothing says
/// otherwise: beside it, in a directory under its name with `.bodies` added.
fn bodies_beside(journal: &Path) -> PathBuf {
    let mut name = journal.as_os_str().to_owned();
    name.push(".bodies");
    PathBuf::from(name)
}

/// An id for one opening of the journal. The time and the process go into
/// it, and a number the standard library keys with what it drew from the
/// system's randomness, where the system has any: on the systems this runs
/// on, about 128 bits a process. An id that was used before in the same
/// journal is refused by the journal, not taken.
fn boot_id() -> [u8; 16] {
    use std::hash::{BuildHasher, RandomState};
    let mut hasher = Sha256::new();
    hasher.update(b"pscript opening");
    hasher.update(wall_clock_ns().to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(RandomState::new().hash_one(0_u8).to_le_bytes());
    let mut id = [0; 16];
    id.copy_from_slice(&hasher.finalize()[..16]);
    id
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Begin the journal, or continue the one that is there. Either way it
/// keeps its head file.
fn journal(path: &Path, head: &Path, key: Option<&Key>) -> Result<PalaJournal, String> {
    let there = std::fs::metadata(path).is_ok_and(|file| file.len() > 0);
    if !there {
        return PalaJournal::create_with_keyed_head(path, head, key, boot_id());
    }
    if !head::is_there(head) {
        return Err(format!(
            "{}: the journal's head file {} is not there. If it was removed, the journal cannot be told from one cut short. A journal begun without a head file, or one whose making was cut off after its first record, is given one with --give-head{}",
            path.display(),
            head.display(),
            if key.is_some() { ", with the key" } else { "" }
        ));
    }
    PalaJournal::open_with_keyed_head(path, head, key, boot_id()).map_err(|why| {
        if why.contains("set the torn tail aside") {
            format!(
                "{why}: pscript-run {}--set-aside {} {}",
                if key.is_some() {
                    "--key <the run's key file> "
                } else {
                    ""
                },
                path.display(),
                head.display()
            )
        } else {
            why
        }
    })
}

/// Carry out the run a description asks for, saying on `out` what happens.
/// `echo` says whether each recorded event is shown as well.
pub fn run(
    description: &Value,
    base: &Path,
    echo: bool,
    out: impl Write + Send + 'static,
) -> Ended {
    let (lines, written) = Lines::new(out);
    // Whole, so that it means the same to a process started in another directory.
    let base = std::path::absolute(base).unwrap_or_else(|_| base.to_path_buf());
    let ended = carry_out(description, &base, echo, &lines);
    drop(lines);
    // The last lines are waited for, but not for ever: nobody may be reading.
    let _ = written.recv_timeout(LAST_LINES);
    ended
}

fn carry_out(description: &Value, base: &Path, echo: bool, lines: &Lines) -> Ended {
    let say = |line: String| lines.say(line);
    let plan = match plan(description, base) {
        Ok(plan) => plan,
        Err(why) => {
            say(format!("refused: {why}"));
            return Ended::Refused;
        }
    };
    let findings = check(&plan.policy, &plan.manifests);
    if !findings.is_empty() {
        for finding in &findings {
            say(format!("{}: {}", finding.code, finding.text));
        }
        say(format!(
            "refused: {} finding(s); this policy may not run",
            findings.len()
        ));
        return Ended::Refused;
    }
    let stop_file = plan.watch.dir.join(STOP_FILE);
    let stopped = || crate::watch::present(&stop_file);
    if stopped() {
        // Said before the journal is touched: a run that is held off leaves no mark in it.
        say(format!(
            "refused: a full stop is in effect: remove {} to permit a start",
            stop_file.display()
        ));
        return Ended::Refused;
    }
    let end_file = plan.watch.dir.join(END_FILE);
    // A run that did not come to an end it could tell of left its mark.
    let running = plan.watch.dir.join(RUNNING_FILE);
    if crate::watch::present(&running) {
        say(format!(
            "refused: a run here did not end in order, or is still going: {} is there. When it is known what happened, remove it to permit a start",
            running.display()
        ));
        return Ended::Refused;
    }
    // What is kept to be read is read before the journal is touched: a run does not begin without it.
    let names = plan.policy.searches.iter().map(|r| r.collection.clone());
    let shelf = match &plan.knowledge {
        Some(dir) => match crate::shelf::Shelf::open(dir, &names.collect(), &say) {
            Ok(shelf) => Some(shelf),
            Err(why) => {
                say(format!("refused: {why}"));
                return Ended::Refused;
            }
        },
        None => None,
    };
    // A start that fails because everything was stopped meanwhile is a full stop.
    let not_started = |why: String| {
        if stopped() {
            say(format!(
                "full stop while starting ({why}). No new run until {} is removed",
                stop_file.display()
            ));
            Ended::FullStop
        } else {
            say(format!("refused: {why}"));
            Ended::Refused
        }
    };
    // The models' files are the ones the description says, or the run does not begin: found
    // out before the journal is touched, so that a run that is refused leaves no mark in it.
    for model in &plan.models {
        if plan.check_models == crate::weights::Check::Sha256 {
            say(format!(
                "reading the model's file {} whole, to reckon its SHA-256",
                model.file.display()
            ));
        }
        if let Err(why) = crate::weights::check(model, plan.check_models, || {}) {
            say(format!("refused: {why}"));
            return Ended::Refused;
        }
    }
    let digest = plan.policy.digest();
    let key = match plan.key.as_ref().map(Key::read).transpose() {
        Ok(key) => key,
        Err(why) => {
            say(format!("refused: {why}"));
            return Ended::Refused;
        }
    };
    let journal = match journal(&plan.journal, &plan.head, key.as_ref()) {
        Ok(journal) => journal.under_profile(),
        Err(why) => {
            say(format!("refused: {why}"));
            return Ended::Refused;
        }
    };
    say(format!(
        "run: policy {}, {} actor(s), journal {} at record {}, its head file marked {}",
        &digest[..16],
        plan.manifests.len(),
        plan.journal.display(),
        journal.len(),
        match &key {
            Some(key) if plan.confined => format!("with key {}", key.id_text()),
            Some(key) => format!(
                "with key {}, which the actors' processes can read: they are not confined",
                key.id_text()
            ),
            None => "without a key".into(),
        }
    ));
    say(format!("confinement: {}", plan.confinement));
    let held = plan
        .spawns
        .iter()
        .map(|spawn| (spawn.actor.clone(), spawn.limits));
    let helpers = (plan.converters.limits()).chain(plan.embedder.as_ref().map(|e| e.limits()));
    say(crate::limits::told(held.chain(helpers)));
    if let Some(told) = plan.converters.told() {
        say(told);
    }
    if let Some(embedder) = &plan.embedder {
        say(embedder.told());
    }
    let bodies = match plan.bodies.as_ref().map(Bodies::open) {
        Some(Ok(bodies)) => Some(bodies),
        Some(Err(why)) => {
            say(format!(
                "refused: what the journal names cannot be kept: {why}"
            ));
            return Ended::Refused;
        }
        None => None,
    };
    say(match &plan.bodies {
        Some(dir) => format!(
            "what the journal names by its digest is kept in {}",
            dir.display()
        ),
        None => "what the journal names by its digest is not kept".to_string(),
    });
    // The store, and each actor's two directories: what it is handed to
    // read, and where it writes what it has for the kernel to keep. They are
    // made here, and are all of the directory for things an actor is given.
    let mut spawns = plan.spawns;
    let things = match &plan.things {
        None => None,
        Some(dir) => {
            let ids: Vec<&str> = spawns.iter().map(|spawn| spawn.actor.as_str()).collect();
            let things = match Things::open(dir, &ids) {
                Ok(things) => things,
                Err(why) => {
                    say(format!("refused: things cannot be kept: {why}"));
                    return Ended::Refused;
                }
            };
            for spawn in &mut spawns {
                let boxes = (things.inbox(&spawn.actor), things.outbox(&spawn.actor));
                let (Some(Ok(inbox)), Some(Ok(outbox))) = (
                    boxes.0.map(Path::canonicalize),
                    boxes.1.map(Path::canonicalize),
                ) else {
                    say(format!(
                        "refused: {:?} has no directories for things",
                        spawn.actor
                    ));
                    return Ended::Refused;
                };
                spawn
                    .env
                    .push(("PSCRIPT_INBOX".into(), inbox.clone().into()));
                spawn
                    .env
                    .push(("PSCRIPT_OUTBOX".into(), outbox.clone().into()));
                if let Some(spec) = spawn.confine.as_mut() {
                    spec.reads.push(inbox);
                    spec.writes.push(outbox);
                }
            }
            say(format!("things are kept in {}", dir.display()));
            Some(std::sync::Arc::new(things))
        }
    };
    let told = Told {
        journal,
        bodies,
        things: things.clone(),
        out: echo.then(|| lines.clone()),
        told: lines.clone(),
    };
    let actors: Vec<String> = spawns.iter().map(|spawn| spawn.actor.clone()).collect();
    let kernel = match Kernel::new(plan.policy, plan.manifests, told, Box::new(wall_clock_ns)) {
        Ok(kernel) => kernel,
        Err(why) => {
            say(format!("refused: {why}"));
            return Ended::Refused;
        }
    };
    // From here a run is going on, and says so on the disk before any
    // actor is started. A wish for an earlier run to end is not one for this.
    if let Err(error) = mark(&plan.watch.dir, &running) {
        say(format!(
            "refused: {} cannot be made: {error}",
            running.display()
        ));
        return Ended::Refused;
    }
    let _ = fs::remove_file(&end_file).or_else(|_| fs::remove_dir(&end_file));
    let mut resume = crate::again::Resume::new(&plan.watch.dir);
    resume.clear();
    if !plan.confined {
        say(format!(
            "the actors' processes are not confined: one that writes {} sets itself and the others going again, under any name",
            resume.file().display()
        ));
    }
    // Nothing was started: the mark is taken back, unless the journal is
    // what failed, which is for someone to look at.
    let unmark = |journal_failed: bool| {
        if journal_failed {
            say(format!(
                "the journal could not be written. {} is left: no run begins here until it is removed",
                running.display()
            ));
        } else if let Err(error) = fs::remove_file(&running) {
            say(format!(
                "{} could not be removed ({error}): no run begins here until it is",
                running.display()
            ));
        }
    };
    let mut broker = match Broker::watched(kernel, spawns, &plan.watch) {
        Ok(mut broker) => {
            if let Some(things) = &things {
                broker.keep_things(things.clone());
            }
            if let Some(shelf) = shelf {
                broker.keep_shelf(shelf);
            }
            broker
        }
        Err(why) => {
            unmark(false);
            return not_started(why);
        }
    };
    // Where what is kept lies is asked before the run begins: a run does not begin without it.
    if let Some(embedder) = plan.embedder {
        let asked = || crate::watch::present(&end_file);
        if let Err(why) = broker.keep_embedder(embedder, &asked, &say) {
            broker.close();
            unmark(false);
            // Asked to end before it began: that is how it ended, unless a full stop came too.
            if why.starts_with("the run was asked to end") && !stopped() {
                say(format!("{why}: nothing was asked of any actor"));
                let _ = fs::remove_file(&end_file);
                return Ended::Asked;
            }
            return not_started(why);
        }
    }
    if let Err(why) = broker.start() {
        broker.close();
        unmark(broker.kernel().system() == SystemState::JournalDown);
        return not_started(why.to_string());
    }
    // What each actor works from is on the record before anything is asked of it; a run
    // whose record cannot say so does not go on.
    for model in &plan.models {
        let named = broker.name_model(
            &model.actor,
            &model.name,
            &model.sha256,
            model.bytes as i64,
            plan.check_models.name(),
            model.from.as_deref(),
        );
        if let Err(why) = named {
            let why = format!(
                "the model's file {} could not be named on the record: {why}",
                model.file.display()
            );
            // The run is on the record by now. Stopped in full, or with its journal out, it
            // ends as such a run does, below; nothing is asked of an actor before then.
            if matches!(
                broker.kernel().system(),
                SystemState::FullStop | SystemState::JournalDown
            ) {
                say(why);
                break;
            }
            broker.close();
            unmark(false);
            return not_started(why);
        }
    }
    let mut ended = Ended::Done;
    // Where what is held for an operator is shown: made ready once the run has begun.
    let mut held = match plan
        .held
        .as_deref()
        .map(|dir| crate::held::Held::open(dir, plan.confined, &say))
    {
        Some(Err(why)) => {
            say(format!(
                "held: nothing can be shown ({why}): what is held stays held"
            ));
            None
        }
        other => other.and_then(Result::ok),
    };
    let mut intake = crate::intake::Intake::with(plan.converters);
    while actors.iter().any(|actor| broker.is_open(actor)) {
        broker.step(Duration::from_millis(100));
        for said in broker.take_said() {
            say(said);
        }
        if let Some(things) = &things {
            intake.look(&mut broker, things, &say);
        }
        if let Some(held) = held.as_mut() {
            held.look(&mut broker, &say);
        }
        match broker.kernel().system() {
            SystemState::FullStop => {
                // Nothing is left running: the fallback and operator actors
                // a full stop spares are ended as the run closes.
                ended = Ended::FullStop;
                say(format!(
                    "full stop: every actor's process is ended. No new run until {} is removed",
                    stop_file.display()
                ));
                break;
            }
            SystemState::JournalDown => {
                // Nobody is here to repair it: the run is ended, and the file is as it was left.
                ended = Ended::JournalDown;
                break;
            }
            _ => {}
        }
        // Asked to let go on what is paused: by whoever the file names, and on the record.
        // A run that is being stopped or asked to end sets nothing going.
        if !stopped() && !crate::watch::present(&end_file) {
            for said in resume.take_said() {
                say(said);
            }
            if let Some(operator) = resume.asked() {
                let standing = |broker: &Broker<_>| -> Vec<(String, &'static str)> {
                    let states = broker.kernel().states();
                    states
                        .map(|(id, state)| (id.to_string(), state.name()))
                        .collect()
                };
                let before = standing(&broker);
                let done = broker.operator_resume(&operator, ALL);
                let now = standing(&broker);
                let going: Vec<String> = before
                    .iter()
                    .zip(&now)
                    .filter(|(was, is)| was.1 != is.1)
                    .map(|(was, _)| format!("{} (was {})", was.0, was.1))
                    .collect();
                let by = format!(
                    "asked to go on by {}, as {operator}",
                    resume.file().display()
                );
                say(match (done, going.is_empty()) {
                    (Ok(()), true) => format!("{by}: no actor was paused, and nothing is changed"),
                    (Ok(()), false) => format!("{by}: running again: {}", going.join(", ")),
                    (Err(error), true) => format!("{by}: {error}; nothing is changed"),
                    (Err(error), false) => {
                        format!("{by}: {error}; running again: {}", going.join(", "))
                    }
                });
                resume.heeded();
            }
        }
        if !crate::watch::present(&end_file) {
            continue;
        }
        // Asked to end. Every actor a stop reaches is stopped, as by an
        // operator and on the record, and its process is ended with that;
        // fallback and operator actors are ended as the run closes. A full
        // stop or a failing journal that comes in the way is what the run
        // ended by: being asked to end does not undo either.
        if stopped() {
            // The stop file is there and the kernel has not come to it yet:
            // the full stop is waited for, and is what the run ends by.
            continue;
        }
        let why = "the run was asked to end";
        let stopped = broker.operator_stop("end-file", ALL, StopLevel::Stop, why);
        ended = match (broker.kernel().system(), &stopped) {
            (SystemState::JournalDown, _) => Ended::JournalDown,
            (SystemState::FullStop, _) => Ended::FullStop,
            _ => Ended::Asked,
        };
        say(match stopped {
            Ok(()) => format!(
                "asked to end by {}: every actor is stopped",
                end_file.display()
            ),
            Err(error) => format!(
                "asked to end by {}: {error}; the processes are ended",
                end_file.display()
            ),
        });
        break;
    }
    if let Some(held) = held.take() {
        held.close(&say);
    }
    for said in broker.take_said() {
        say(said);
    }
    broker.close();
    // A full stop made while a run asked to end was being closed is the
    // stop all the same: the run did not end as it was asked to.
    if ended == Ended::Asked && stopped() {
        say(format!(
            "{} appeared while the run was ending: a full stop",
            stop_file.display()
        ));
        ended = Ended::FullStop;
    }
    // What closing did to the journal counts too.
    if broker.kernel().system() == SystemState::JournalDown {
        ended = Ended::JournalDown;
    }
    if ended == Ended::JournalDown {
        say(format!(
            "the journal could not be written: {}. The run is ended",
            plan.journal.display()
        ));
    }
    // Nor is a wish to go on that this run did not come to heed.
    resume.clear();
    for said in resume.take_said() {
        say(said);
    }
    // A wish to end that was heeded is not one for the next run.
    if crate::watch::present(&end_file) {
        if let Err(error) = fs::remove_file(&end_file).or_else(|_| fs::remove_dir(&end_file)) {
            say(format!(
                "{} could not be removed ({error}): the next run here ends as it begins until it is",
                end_file.display()
            ));
        }
    }
    if ended == Ended::Done {
        let failed: Vec<String> = actors
            .iter()
            .filter_map(|actor| Some((actor, broker.how(actor)?)))
            .filter(|(_, how)| how.failed())
            .map(|(actor, how)| format!("{actor}: {how}"))
            .collect();
        if !failed.is_empty() {
            ended = Ended::ActorFailed;
            say(format!(
                "a process ended with a failure: {}",
                failed.join("; ")
            ));
        }
    }
    // Every actor's process has ended: the run's last record says how it
    // ended. A run in whose journal that record is missing was cut off. One
    // whose journal has failed has nowhere to say it.
    let how = match ended {
        Ended::Done => Some("done"),
        Ended::ActorFailed => Some("actor-failed"),
        Ended::Asked => Some("asked"),
        Ended::FullStop => Some("full-stop"),
        _ => None,
    };
    // A run whose end is not in its journal did not end in order, whatever else ended it.
    let mut unrecorded = false;
    if let Some(Err(error)) = how.map(|how| broker.end_run(how)) {
        say(format!("the end of the run could not be recorded: {error}"));
        unrecorded = true;
        if broker.kernel().system() == SystemState::JournalDown {
            ended = Ended::JournalDown;
        }
    }
    // The run has come to an end it can tell of. After a full stop the
    // `stop` file holds the next run off; after a journal that failed, the
    // mark of this run is left to.
    let in_order = !unrecorded
        && match ended {
            Ended::FullStop => stopped(),
            Ended::JournalDown => false,
            _ => true,
        };
    if in_order {
        if let Err(error) = fs::remove_file(&running) {
            say(format!(
                "{} could not be removed ({error}): no run begins here until it is",
                running.display()
            ));
        }
    } else {
        say(format!(
            "{} is left: no run begins here until it is removed",
            running.display()
        ));
    }
    let journal = &broker.kernel().journal().journal;
    say(format!(
        "ended: {}; journal: {} record(s), head {}",
        match ended {
            Ended::Done => "every actor's process has ended",
            Ended::ActorFailed => "every actor's process has ended, not all of them well",
            Ended::FullStop => "full stop",
            Ended::Asked => "asked to end; it may be begun again",
            _ => "journal down",
        },
        journal.len(),
        &hex(&journal.head())[..16]
    ));
    ended
}

/// Make the file that says a run is going on, and have it on the disk
/// before anything else is done. It is made only if nothing is there.
fn mark(dir: &Path, path: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    writeln!(file, "{}", std::process::id())?;
    file.sync_all()?;
    // The name too, where a directory can be written through to the disk.
    if let Ok(dir) = fs::File::open(dir) {
        let _ = dir.sync_all();
    }
    Ok(())
}
