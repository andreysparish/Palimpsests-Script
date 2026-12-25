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

use std::collections::BTreeMap;
use std::fs;
use std::time::{Duration, Instant, SystemTime};

use crate::broker::Broker;
use crate::error::Error;
use crate::journal::Journal;
use crate::kernel::SystemState;
use crate::model::is_file_name;
use crate::store::{Taken, Things};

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

/// What was seen of the files put in, from one look to the next.
#[derive(Debug)]
pub struct Intake {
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
        Intake {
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
        for (name, stamp) in now {
            if before.get(&name) != Some(&stamp) || self.refused.contains_key(&name) {
                continue;
            }
            match self.take(broker, things, &name, &stamp) {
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
                let arrived = if still && size == length {
                    went(broker.arrive(name, &digest, kind, size))
                } else {
                    Went::Changed
                };
                if !matches!(arrived, Went::In(_)) && new && !broker.kernel().held(&digest) {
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
}
