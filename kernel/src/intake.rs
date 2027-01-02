//! Files put in for a run are taken in: read into the store, told to the
//! kernel, and moved out of the way.
//!
//! The directory is looked at now and then. A file is taken in once it has
//! stood unchanged from one look to the next, so that one still being
//! written is left alone. What it is taken for goes by the end of its name.
//! The kernel is asked first whether a rule would let a file of that kind
//! and length in at all; only then is it read, at most as far as that rule
//! allows. A file that is refused is left where it is, and is not asked
//! about again until it has changed. One that is not, once read, what it
//! was when it was looked at is looked at anew.
//!
//! Only files are taken: not a link, not a directory, nothing whose name
//! begins with a dot, and nothing that is empty.
//!
//! A rule can name a converter: a program the run is given under that name,
//! which makes of the file something else, and it is that which comes in.
//! The file is read into the store as any other; a copy is put where the
//! converter reads it, the converter is run confined to that and to the
//! one place it writes, with no network and for no longer than it is
//! given, and what it wrote is read into the store, at most as much as the
//! rule allows. The kernel is then told of both. A converter that fails,
//! takes too long, writes nothing or writes too much is a file not taken,
//! on the record. One file is converted at a time, and no actor is served
//! meanwhile; after one conversion the run looks to everything else it
//! looks to before the next. Each conversion has a place of its own, made
//! for it and cleared after it, so that what one converter left has no
//! part in the next. None is begun for an actor that is not there.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;

use crate::broker::{Broker, Spawn};
use crate::error::Error;
use crate::journal::Journal;
use crate::kernel::SystemState;
use crate::model::{is_converter_name, is_file_name};
use crate::policy::{Made, Policy};
use crate::store::{Converting, Taken, Things};

/// How long between two looks at the directory.
const EVERY: Duration = Duration::from_millis(500);

/// What a file is known by without reading it: its length, when it was
/// last changed, and on Unix which file it is and when that last changed.
type Stamp = (u64, Option<SystemTime>, (u64, i64, i64));

fn stamp(found: &fs::Metadata) -> Stamp {
    #[cfg(unix)]
    let which = {
        use std::os::unix::fs::MetadataExt;
        (found.ino(), found.ctime(), found.ctime_nsec())
    };
    #[cfg(not(unix))]
    let which = (0, 0, 0);
    (found.len(), found.modified().ok(), which)
}

/// The name the watchdog knows a converter's process by: no actor has it.
const CONVERTING: &str = "@convert";
/// How long a converter is given unless the run says otherwise, and the bounds of what it can say.
const WAIT: Duration = Duration::from_secs(30);
const WAITS: std::ops::RangeInclusive<u64> = 100..=600_000;

/// One program that makes of a file something else.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Converter {
    program: PathBuf,
    args: Vec<OsString>,
    /// How long it may take.
    wait: Duration,
    /// What it may read besides the file it is given, when it is confined.
    reads: Vec<PathBuf>,
    /// How much of the machine each process of it may take.
    limits: pscript_confine::Limits,
}

/// The converters a run is given, by name, and whether they are confined.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Converters {
    by: BTreeMap<String, Converter>,
    confined: bool,
}

impl Converters {
    /// Read `"converters"` of a run's description: a table of names, each
    /// with a `program`, and if wanted `args`, `wait_ms` and `reads`.
    /// `program` finds a program by its name as an actor's is found, and
    /// `placed` a path. The policy's rules and the table must name the same
    /// converters: one the policy names and the run does not have would
    /// refuse every file, and one the run has and no rule names is not run.
    pub fn read(
        given: Option<&Value>,
        policy: &Policy,
        confined: bool,
        program: &dyn Fn(&str) -> Result<PathBuf, String>,
        placed: &dyn Fn(&str) -> PathBuf,
    ) -> Result<Converters, String> {
        let empty = serde_json::Map::new();
        let table = match given {
            None | Some(Value::Null) => &empty,
            Some(Value::Object(table)) => table,
            Some(_) => return Err("\"converters\" must be a table".into()),
        };
        // The most any rule lets a converter of this name make.
        let makes = |name: &str| {
            let made = policy.files_in.iter().filter_map(|rule| rule.made.as_ref());
            let most = made
                .filter(|made| made.by == name)
                .map(|made| made.max_bytes);
            u64::try_from(most.max().unwrap_or(0)).unwrap_or(0)
        };
        let mut by = BTreeMap::new();
        for (name, converter) in table {
            let what = format!("converter {name:?}");
            let keys = ["program", "args", "wait_ms", "reads", "limits"];
            let converter = converter
                .as_object()
                .filter(|table| table.keys().all(|key| keys.contains(&key.as_str())))
                .filter(|_| is_converter_name(name))
                .ok_or_else(|| format!("{what} must be a table of program, args, wait_ms, reads and limits, under a converter's name"))?;
            let texts = |key: &str| -> Result<Vec<&str>, String> {
                match converter.get(key) {
                    None => Ok(Vec::new()),
                    Some(list) => list
                        .as_array()
                        .and_then(|list| list.iter().map(Value::as_str).collect())
                        .ok_or_else(|| format!("{what}: {key:?} must be a list of texts")),
                }
            };
            let named = converter
                .get("program")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| format!("{what} needs \"program\", as text"))?;
            let wait = match converter.get("wait_ms") {
                None => WAIT,
                Some(wait) => wait
                    .as_u64()
                    .filter(|wait| WAITS.contains(wait))
                    .map(Duration::from_millis)
                    .ok_or_else(|| {
                        format!(
                            "{what}: \"wait_ms\" must be a whole number from {} to {}",
                            WAITS.start(),
                            WAITS.end()
                        )
                    })?,
            };
            let reads = texts("reads")?
                .into_iter()
                .map(|path| {
                    if path.is_empty() || path.contains('\0') {
                        return Err(format!(
                            "{what}: \"reads\" names places, and this names none"
                        ));
                    }
                    let path = placed(path);
                    path.canonicalize()
                        .map_err(|_| format!("{what}: \"reads\": {} is not there", path.display()))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let args = texts("args")?;
            if named.contains('\0') || args.iter().any(|arg| arg.contains('\0')) {
                return Err(format!(
                    "{what}: a word a program is started with holds no NUL"
                ));
            }
            let converter = Converter {
                program: program(named).map_err(|why| format!("{what}: {why}"))?,
                args: args.into_iter().map(OsString::from).collect(),
                wait,
                reads,
                // Held to limits whatever the run says: it takes apart a file from outside.
                limits: crate::limits::read(
                    &what,
                    converter.get("limits"),
                    crate::limits::of_a_converter(wait, makes(name)),
                )?,
            };
            by.insert(name.clone(), converter);
        }
        let wanted = |name: &str| {
            policy
                .files_in
                .iter()
                .any(|rule| rule.made.as_ref().is_some_and(|made| made.by == name))
        };
        if let Some(made) = policy
            .files_in
            .iter()
            .filter_map(|rule| rule.made.as_ref())
            .find(|made| !by.contains_key(&made.by))
        {
            return Err(format!(
                "the policy has files made by {:?}, and the run names no such converter",
                made.by
            ));
        }
        if let Some(name) = by.keys().find(|name| !wanted(name)) {
            return Err(format!(
                "the run names a converter {name:?} that no rule of the policy has files made by"
            ));
        }
        Ok(Converters { by, confined })
    }

    /// Where their programs are, and what they are let read besides the
    /// file they are given: held against what the run keeps, as what an
    /// actor is given is.
    pub fn programs(&self) -> impl Iterator<Item = &PathBuf> {
        self.by.values().map(|converter| &converter.program)
    }

    pub fn reads(&self) -> impl Iterator<Item = &PathBuf> {
        self.by
            .values()
            .flat_map(|converter| converter.reads.iter())
    }

    /// What each is held to, by a name that is no actor's.
    pub fn limits(&self) -> impl Iterator<Item = (String, pscript_confine::Limits)> + '_ {
        self.by
            .iter()
            .map(|(name, converter)| (format!("the converter {name}"), converter.limits))
    }

    /// What is said of them where a run says what it does.
    pub fn told(&self) -> Option<String> {
        let names: Vec<&str> = self.by.keys().map(String::as_str).collect();
        (!names.is_empty()).then(|| {
            format!(
                "converters: {}; {}",
                names.join(", "),
                match (self.confined, self.reads().count()) {
                    (false, _) => "NOT confined".to_string(),
                    (true, 0) => {
                        "confined to the file they are given and the one they write".to_string()
                    }
                    (true, _) => format!(
                        "confined to the file they are given, the one they write, and to read {}",
                        self.reads()
                            .map(|path| path.display().to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                }
            )
        })
    }
}

/// What was seen of the files put in, from one look to the next.
#[derive(Debug)]
pub struct Intake {
    converters: Converters,
    /// Whether a converter was run at this look: one is, and the rest wait for the next.
    converted: bool,
    /// What is to be said of places that could not be cleared.
    left: Vec<String>,
    looked: Instant,
    /// What each file was at the last look.
    seen: BTreeMap<String, Stamp>,
    /// What each file was when it was refused.
    refused: BTreeMap<String, Stamp>,
    /// What stands there and is not a file to take in: said once.
    passed: std::collections::BTreeSet<String>,
}

impl Default for Intake {
    fn default() -> Self {
        Intake::with(Converters::default())
    }
}

impl Intake {
    /// One that has these converters to run.
    pub fn with(converters: Converters) -> Self {
        Intake {
            converters,
            converted: false,
            left: Vec::new(),
            looked: Instant::now(),
            seen: BTreeMap::new(),
            refused: BTreeMap::new(),
            passed: Default::default(),
        }
    }
}

/// How taking one file in went.
enum Went {
    /// Taken in, for this actor.
    In(String),
    /// Refused, and why: it is not asked about again until it changes.
    Refused(String),
    /// Not as it was when it was looked at: it is looked at anew.
    Changed,
    /// The kernel is taking nothing now.
    Closed,
}

/// What a file is taken for, by the end of its name.
pub fn kind_of(name: &str) -> &'static str {
    let end = name.rsplit_once('.').map_or("", |(_, end)| end);
    match end.to_ascii_lowercase().as_str() {
        "txt" | "text" | "log" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pala" => "application/vnd.pala",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "ogg" | "oga" => "audio/ogg",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

impl Intake {
    /// Look at the directory if it is time to, and take in what stands
    /// there unchanged since the last look. `say` is told what was taken
    /// in, what was refused, and what is not a file to take in.
    pub fn look<J: Journal>(
        &mut self,
        broker: &mut Broker<J>,
        things: &Things,
        say: &dyn Fn(String),
    ) {
        let ready = broker.kernel().system() == SystemState::Running
            && !broker.kernel().policy().files_in.is_empty();
        if !ready || self.looked.elapsed() < EVERY {
            return;
        }
        self.looked = Instant::now();
        let Ok(entries) = fs::read_dir(things.files_in()) else {
            return;
        };
        let mut now = BTreeMap::new();
        let mut passed = std::collections::BTreeSet::new();
        for entry in entries.flatten() {
            let shown = entry.file_name().to_string_lossy().into_owned();
            let name = entry.file_name().into_string().ok();
            let found = fs::symlink_metadata(entry.path()).ok();
            let file = found.as_ref().is_some_and(fs::Metadata::is_file);
            match (name, found) {
                // What the run keeps there itself, and what a person hides.
                (Some(name), _) if name == "taken" || name.starts_with('.') => {}
                // One that is empty is taken to be one not written yet.
                (Some(name), Some(found)) if file && is_file_name(&name) => {
                    if found.len() > 0 {
                        now.insert(name, stamp(&found));
                    }
                }
                _ => {
                    if !self.passed.contains(&shown) {
                        let why = if file {
                            "its name is not one a file can have everywhere"
                        } else {
                            "it is not a file"
                        };
                        say(format!("not taken in: {shown}: {why}"));
                    }
                    passed.insert(shown);
                }
            }
        }
        self.passed = passed;
        let before = std::mem::replace(&mut self.seen, now.clone());
        self.refused
            .retain(|name, stamp| now.get(name) == Some(stamp));
        self.converted = false;
        for (name, stamp) in now {
            if before.get(&name) != Some(&stamp) || self.refused.contains_key(&name) {
                continue;
            }
            // A conversion can be long: after one, the run is let look to
            // everything else it looks to before the next file is taken up.
            if self.converted {
                break;
            }
            let went = self.take(broker, things, &name, &stamp);
            for left in self.left.drain(..) {
                say(left);
            }
            match went {
                Went::In(to) => {
                    self.seen.remove(&name);
                    match things.taken_in(&name) {
                        Ok(()) => say(format!("taken in: {name}, for {to:?}")),
                        // Left where it is, it would be taken in again at the next look.
                        Err(why) => {
                            say(format!("taken in: {name}, for {to:?}; it could not be moved out of the way ({why})"));
                            self.refused.insert(name, stamp);
                        }
                    }
                }
                Went::Refused(why) => {
                    say(format!("not taken in: {name}: {why}"));
                    self.refused.insert(name, stamp);
                }
                Went::Changed => {
                    self.seen.remove(&name);
                }
                Went::Closed => return,
            }
        }
    }

    /// Have one file read into the store and told to the kernel.
    fn take<J: Journal>(
        &mut self,
        broker: &mut Broker<J>,
        things: &Things,
        name: &str,
        was: &Stamp,
    ) -> Went {
        let went = |arrived: Result<String, Error>| match arrived {
            Ok(to) => Went::In(to),
            Err(Error::Denied { reason, .. }) => Went::Refused(reason),
            Err(_) => Went::Closed,
        };
        let kind = kind_of(name);
        let length = i64::try_from(was.0).unwrap_or(i64::MAX);
        // Asked of a file that has not been read: a refusal is the kernel's, on the record.
        let Some(rule) = broker.kernel().policy().file_in_rule(kind, length) else {
            return went(broker.arrive(name, "", kind, length));
        };
        let limit = broker.kernel().policy().files_in[rule].max_bytes;
        // A long reading is a long silence: the kernel says that it is alive as it reads.
        let taken = things.take_in(name, u64::try_from(limit).unwrap_or(0), &mut || {
            broker.beat()
        });
        // What was read is what was looked at only if the file still stands as it did.
        let still = fs::symlink_metadata(things.files_in().join(name))
            .is_ok_and(|found| stamp(&found) == *was);
        match taken {
            Ok(Taken::Kept { digest, size, new }) => {
                let size = i64::try_from(size).unwrap_or(i64::MAX);
                let made = broker.kernel().policy().files_in[rule].made.clone();
                // What a file was made from is nobody's: only what was made of it comes in.
                let came_in = made.is_none();
                let arrived = match made {
                    _ if !(still && size == length) => Went::Changed,
                    None => went(broker.arrive(name, &digest, kind, size)),
                    Some(made) => {
                        let came = (digest.as_str(), kind, size);
                        self.convert(broker, things, name, (rule, &made), came)
                    }
                };
                // What a file was made from is not kept, whether this run read it in or one before
                // it that was cut off.
                let kept = came_in && matches!(arrived, Went::In(_));
                if !kept && (new || !came_in) && !broker.kernel().held(&digest) {
                    things.forget(&digest);
                }
                arrived
            }
            // It stands as it did and cannot be opened or read.
            Ok(Taken::NotAFile) if still => Went::Refused("it could not be read".into()),
            // It was not, when it was read, what it was when it was looked at.
            Ok(Taken::TooLarge | Taken::BadName | Taken::NotAFile) => Went::Changed,
            Err(why) => Went::Refused(format!("it could not be read into the store ({why})")),
        }
    }

    /// Have a file's converter make of it what its rule says, read that
    /// into the store, and tell the kernel of both.
    fn convert<J: Journal>(
        &mut self,
        broker: &mut Broker<J>,
        things: &Things,
        name: &str,
        (rule, made): (usize, &Made),
        came: (&str, &str, i64),
    ) -> Went {
        // Whatever goes wrong is the kernel's to record, in these words.
        let refuse = |broker: &mut Broker<J>, why: &str| match broker.refuse_file(name, came.1, why)
        {
            Error::Denied { reason, .. } => Went::Refused(reason),
            _ => Went::Closed,
        };
        let Some(converter) = self.converters.by.get(&made.by).cloned() else {
            return refuse(broker, "its converter is not one the run has");
        };
        // Not begun for an actor that is not there to take what would be made.
        if !broker.kernel().takes_files(rule) {
            return refuse(broker, "the actor it is for is not there to take it");
        }
        let place = match things.to_convert(came.0, &mut || broker.beat()) {
            Ok(place) => place,
            Err(_) => return refuse(broker, "it could not be put where its converter reads it"),
        };
        self.converted = true;
        let went = self.converted_at(broker, things, name, made, came, &converter, &place);
        if !things.converted(&place, &mut || broker.beat()) {
            self.left.push(format!(
                "what the converter of {name} left could not all be cleared away: {}",
                place.dir.display()
            ));
        }
        went
    }

    /// Run a converter in the place made for it, and tell the kernel what it made.
    #[allow(clippy::too_many_arguments)]
    fn converted_at<J: Journal>(
        &mut self,
        broker: &mut Broker<J>,
        things: &Things,
        name: &str,
        made: &Made,
        came: (&str, &str, i64),
        converter: &Converter,
        place: &Converting,
    ) -> Went {
        let refuse = |broker: &mut Broker<J>, why: &str| match broker.refuse_file(name, came.1, why)
        {
            Error::Denied { reason, .. } => Went::Refused(reason),
            _ => Went::Closed,
        };
        let mut args = converter.args.clone();
        args.extend([
            place.from.clone().into_os_string(),
            place.to.clone().into_os_string(),
        ]);
        let mut reads = vec![place.reads.clone()];
        reads.extend(converter.reads.iter().cloned());
        let spawn = Spawn {
            actor: CONVERTING.into(),
            program: converter.program.clone(),
            args,
            env: Vec::new(),
            dir: Some(place.writes.clone()),
            confine: self.converters.confined.then(|| pscript_confine::Spec {
                reads,
                writes: vec![place.writes.clone()],
                apart: CONVERTING.into(),
            }),
            limits: converter.limits,
        };
        match broker.run_once(&spawn, converter.wait) {
            Ok(Some(0)) => {}
            // What the launcher ends with when it is the launcher that failed.
            Ok(Some(124)) => {
                return refuse(broker, "its converter could not be confined or limited")
            }
            Ok(Some(125 | 126)) => return refuse(broker, "its converter could not be started"),
            Ok(Some(_)) => return refuse(broker, "its converter failed"),
            Ok(None) => return refuse(broker, "its converter took too long"),
            Err(_) => return refuse(broker, "its converter could not be started"),
        }
        let limit = u64::try_from(made.max_bytes).unwrap_or(0);
        match things.take_made(place, limit, &mut || broker.beat()) {
            Ok(Taken::Kept { digest, size, new }) => {
                let size = i64::try_from(size).unwrap_or(i64::MAX);
                let arrived = broker.arrive_made(name, (&digest, &made.makes, size), came);
                if arrived.is_err() && new && !broker.kernel().held(&digest) {
                    things.forget(&digest);
                }
                match arrived {
                    Ok(to) => Went::In(to),
                    Err(Error::Denied { reason, .. }) => Went::Refused(reason),
                    Err(_) => Went::Closed,
                }
            }
            Ok(Taken::TooLarge) => refuse(broker, "its converter made more than its rule allows"),
            Ok(Taken::BadName | Taken::NotAFile) => refuse(broker, "its converter made nothing"),
            Err(_) => refuse(
                broker,
                "what its converter made could not be read into the store",
            ),
        }
    }
}
