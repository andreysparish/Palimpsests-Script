//! What is held for an operator, shown where an operator can answer it.
//!
//! A rule of the policy may hold a message until an operator approves it.
//! The kernel holds it; this is how a person gets to see it and to answer
//! while a run goes on. A run that names a directory for it (`"held"`)
//! writes each held message there as a file, and looks there for answers:
//!
//! ```text
//! held/7-3fa9c2d1.json       the message: from, to, schema, labels, body
//! held/7-3fa9c2d1.approve    an answer: a file that holds the operator's name
//! held/7-3fa9c2d1.reject
//! ```
//!
//! The name is the hold's number and the beginning of the message's
//! digest, so an answer is an answer to that message and to no other: a
//! file left from a run before answers nothing in this one. What is in an
//! answer file is who answers, a name of 1 to 64 of the letters a to z
//! and A to Z, digits and `. _ - @`; the kernel records it with the
//! approval or the rejection. An answer is taken once it has been seen
//! unchanged for a moment, and it and the message's file are then removed.
//! A message answered both ways at once is answered neither way. When the
//! run ends, the files of messages that were not answered are removed, and
//! that is said.
//!
//! The directory is the operator's: no actor is given it, and a run whose
//! actors are confined does not begin with it in or around a place one of
//! them can reach. Actors that are not confined can write there as anyone
//! can, and so answer for an operator: that is said when such a run
//! begins. A name in a file is a word, not proof of who wrote it.
//!
//! What a message holds was written by a model. Its file is JSON in
//! plain ASCII with everything else escaped, who sent it and to whom
//! first and what it holds last: nothing in it is a line of its own or
//! moves a terminal's cursor, but it is to be read as what it is.
//!
//! A rule may hold a thing an actor asks to have written out, too. It is
//! shown in the same way and answered in the same way: its file says the
//! name asked for, the actor, the type, the size, the marks the actor
//! carried, the digest, and where in the run's store the bytes can be
//! read; it is named by the hold's number and the beginning of the thing's
//! digest. Nothing is written out until it is approved. One that cannot be
//! written out when it is approved is held no longer, and that is said.
//!
//! Only files this names are ever removed from the directory: a number, a
//! dash, eight letters of a digest and one of its endings.
//!
//! A third answer puts another body in a held message's place:
//! `held/7-3fa9c2d1.replace` holds `{"as": "andrii", "body": {...}}`, the
//! operator's name and the body the message is to have. The kernel checks
//! the body as it checked the one it replaces, records both digests and
//! the name, and delivers the message with the marks it had. A body that
//! will not do is refused and the message stays held; a held thing has
//! nothing put in its place. More than one answer at once is none.
//!
//! Not here: answering through anything but a file.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::broker::Broker;
use crate::journal::Journal;

/// How often the directory is looked at.
const EVERY: Duration = Duration::from_millis(300);
/// How long an answer has been seen unchanged before it is taken: one being written is not read by halves.
const SETTLED: Duration = Duration::from_millis(500);
/// The most of an answer file that is read, and the longest a name in it is.
const ANSWER_AT_MOST: u64 = 1024;
const NAME_AT_MOST: usize = 64;
/// How many letters of a message's digest are in its file's name.
const DIGEST_SHOWN: usize = 8;
/// What this writes and what it takes as an answer.
const SHOWN: &str = "json";
const PARTIAL: &str = "tmp";
const ANSWERS: [&str; 4] = ["approve", "reject", "replace", "vouch"];
/// The most of a file that vouches for what is held: a name and the marks taken off.
const VOUCH_AT_MOST: u64 = 1 << 17;
/// The most of a file that puts another message in a held one's place: what a message may be
/// and a name, written as Windows writes text, two bytes to a letter.
const REPLACEMENT_AT_MOST: u64 = 2 * (crate::wire::MAX_REQUEST as u64 + 4096);

/// The directory where held messages are shown and answered.
pub struct Held {
    dir: PathBuf,
    /// The held messages that have a file: by their number, the file's name without its ending.
    shown: BTreeMap<i64, String>,
    /// The same, by the name.
    stems: BTreeMap<String, i64>,
    /// Answers as they were last seen, and since when they have been so.
    seen: BTreeMap<String, (u64, Option<SystemTime>, Instant)>,
    /// What has been said once and is not said again.
    odd: BTreeSet<String>,
    /// Files that put nothing in a message's place, as they were when that was found: not read again
    /// until they change.
    judged: BTreeMap<String, (u64, Option<SystemTime>)>,
    looked: Instant,
}

/// Whether a text is a name an operator can answer under.
pub fn is_operator_name(name: &str) -> bool {
    (1..=NAME_AT_MOST).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
}

/// The name in an answer file: its first line, in UTF-8 or as Windows writes text (UTF-16 with its mark).
pub(crate) fn name_in(bytes: &[u8]) -> Option<String> {
    let text = text_in(bytes)?;
    let name = text.lines().next().unwrap_or("").trim();
    is_operator_name(name).then(|| name.to_string())
}

/// Text as an answer file holds it: UTF-8, or as Windows writes text (UTF-16 with its mark).
fn text_in(bytes: &[u8]) -> Option<String> {
    match bytes {
        [0xff, 0xfe, rest @ ..] if rest.len() % 2 == 0 => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16(&units).ok()
        }
        [0xff, 0xfe, ..] => None,
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

/// What a file that puts another message in a held one's place holds: who does it, and the
/// body the message is to have. `{"as": "andrii", "body": {...}}`, and nothing else in it.
fn replacement_in(bytes: &[u8]) -> Option<(String, serde_json::Map<String, serde_json::Value>)> {
    let Once(said) = serde_json::from_str(&text_in(bytes)?).ok()?;
    let mut said = match said {
        serde_json::Value::Object(said) if said.len() == 2 => said,
        _ => return None,
    };
    let name = said.get("as")?.as_str()?.to_string();
    match said.remove("body")? {
        serde_json::Value::Object(body) if is_operator_name(&name) => Some((name, body)),
        _ => None,
    }
}

/// What a file that vouches for what is held holds: who does it, and the marks taken off.
/// `{"as": "andrii", "off": ["secret"]}`, and nothing else in it.
fn vouched_in(bytes: &[u8]) -> Option<(String, Vec<String>)> {
    let Once(said) = serde_json::from_str(&text_in(bytes)?).ok()?;
    let said = match said {
        serde_json::Value::Object(said) if said.len() == 2 => said,
        _ => return None,
    };
    let name = said.get("as")?.as_str()?.to_string();
    let off: Option<Vec<String>> = (said.get("off")?.as_array()?.iter())
        .map(|label| label.as_str().map(str::to_string))
        .collect();
    off.filter(|off| is_operator_name(&name) && !off.is_empty())
        .map(|off| (name, off))
}

/// A value read from text, with no table in it that gives a key twice: readers differ on which
/// of the two they keep, and what is put in a message's place is what its writer saw.
struct Once(serde_json::Value);

impl<'de> serde::Deserialize<'de> for Once {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        use serde::de::{Error, MapAccess, SeqAccess, Visitor};
        use serde_json::Value;
        struct Reading;
        impl<'de> Visitor<'de> for Reading {
            type Value = Value;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON value")
            }
            fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
                Ok(Value::Bool(value))
            }
            fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
                Ok(value.into())
            }
            fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
                Ok(value.into())
            }
            fn visit_f64<E: Error>(self, value: f64) -> Result<Value, E> {
                let number = serde_json::Number::from_f64(value);
                number
                    .map(Value::Number)
                    .ok_or_else(|| E::custom("a number out of range"))
            }
            fn visit_str<E>(self, value: &str) -> Result<Value, E> {
                Ok(Value::String(value.to_string()))
            }
            fn visit_unit<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
                let mut items = Vec::new();
                while let Some(Once(item)) = seq.next_element()? {
                    items.push(item);
                }
                Ok(Value::Array(items))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
                let mut table = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    let Once(item) = map.next_value()?;
                    if table.insert(key, item).is_some() {
                        return Err(Error::custom("a key given twice in one table"));
                    }
                }
                Ok(Value::Object(table))
            }
        }
        from.deserialize_any(Reading).map(Once)
    }
}

/// Whether a file's name is one this gives: `<number>-<eight of a digest>.<ending>`.
fn is_ours(name: &str) -> bool {
    let Some((stem, end)) = name.rsplit_once('.') else {
        return false;
    };
    let Some((number, digest)) = stem.split_once('-') else {
        return false;
    };
    (end == SHOWN || end == PARTIAL || ANSWERS.contains(&end))
        && (1..=19).contains(&number.len())
        && number.bytes().all(|b| b.is_ascii_digit())
        && digest.len() == DIGEST_SHOWN
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// JSON with nothing in it but plain ASCII: what is not is in a string, and is written as its number.
fn plain(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if (' '..='~').contains(&c) || c == '\n' {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

/// A held message as its file shows it: who and what first, and what it holds, which a model wrote, last.
/// The line of a shown file that says which of the marks an operator may take off, vouching:
/// there only where there are any.
fn may_line(may: &[String]) -> String {
    if may.is_empty() {
        return String::new();
    }
    format!("  \"may_vouch\": {},\n", said(may))
}

fn shown_as(hold: i64, message: &crate::model::Message, digest: &str, may: &[String]) -> String {
    let labels: Vec<&String> = message.labels.iter().collect();
    // On one line: a line for each thing in it would make of a small message a file many times its size.
    let body = said(&message.body);
    plain(&format!(
        "{{\n  \"hold\": {hold},\n  \"from\": {},\n  \"to\": {},\n  \"schema\": {},\n  \"labels\": {},\n{}  \"digest\": {},\n  \"body\": {body}\n}}\n",
        said(&message.sender),
        said(&message.to),
        said(&message.schema),
        said(&labels),
        may_line(may),
        said(digest),
    ))
}

/// A thing held before it is written out, as its file shows it: what the kernel says of it, and
/// where its bytes can be read. The bytes are not put here: they are as large as a thing may be.
fn shown_out(
    hold: i64,
    thing: &crate::kernel::files::Leaving,
    at: Option<&Path>,
    may: &[String],
) -> String {
    let at = at.map(|at| at.display().to_string());
    plain(&format!(
        "{{\n  \"hold\": {hold},\n  \"file_out\": {},\n  \"from\": {},\n  \"type\": {},\n  \"size\": {},\n  \"labels\": {},\n{}  \"digest\": {},\n  \"thing\": {}\n}}\n",
        said(&thing.name),
        said(&thing.actor),
        said(&thing.kind),
        thing.size,
        said(&thing.labels),
        may_line(may),
        said(&thing.digest),
        said(&at),
    ))
}

/// What is said to whoever runs this of the marks that may be taken off: nothing, where none may.
fn vouchable(may: &[String]) -> String {
    if may.is_empty() {
        return String::new();
    }
    format!("; one who vouches for it may take off {may:?}")
}

/// A value as JSON on one line.
fn said<T: serde::Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".into())
}

impl Held {
    /// Make the directory ready: it is there, and nothing of a run before is in it.
    pub fn open(dir: &Path, confined: bool, say: &dyn Fn(String)) -> Result<Self, String> {
        let failed = |error: std::io::Error| format!("{}: {error}", dir.display());
        fs::create_dir_all(dir).map_err(failed)?;
        let mut removed = 0;
        for entry in fs::read_dir(dir).map_err(failed)?.flatten() {
            let ours = entry.file_name().to_str().is_some_and(is_ours);
            // A file or a link by that name, never a directory, and never what a link leads to.
            let plain = entry.file_type().is_ok_and(|kind| !kind.is_dir());
            if ours && plain {
                fs::remove_file(entry.path()).map_err(failed)?;
                removed += 1;
            }
        }
        if removed > 0 {
            say(format!(
                "held: {removed} file(s) of a run before removed from {}",
                dir.display()
            ));
        }
        say(format!(
            "held: what a rule holds for an operator is shown in {}; answer with a file of the name of what is shown, ending in .approve or .reject, holding your name (or in .replace, to put another body in a message's place; or in .vouch, to let it go with marks taken off, where its rule lets them be)",
            dir.display()
        ));
        if !confined {
            say("held: the actors' processes are not confined: one that writes there answers as an operator would".into());
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            shown: BTreeMap::new(),
            stems: BTreeMap::new(),
            seen: BTreeMap::new(),
            odd: BTreeSet::new(),
            judged: BTreeMap::new(),
            // The first look is at once.
            looked: Instant::now()
                .checked_sub(EVERY)
                .unwrap_or_else(Instant::now),
        })
    }

    /// Said once, however often it is come to.
    fn once(&mut self, about: &str, say: &dyn Fn(String), text: String) {
        if self.odd.insert(about.to_string()) {
            say(text);
        }
    }

    /// Remove a file of this run's; one that cannot be removed is said once.
    fn remove(&mut self, name: &str, say: &dyn Fn(String)) {
        match fs::remove_file(self.dir.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => self.once(
                &format!("left {name}"),
                say,
                format!(
                    "held: {name} could not be removed ({error}): it shows or answers nothing now"
                ),
            ),
        }
    }

    /// Show what is newly held, take the answers that are there, and take away what is held no longer.
    pub fn look<J: Journal>(&mut self, broker: &mut Broker<J>, say: &dyn Fn(String)) {
        if self.looked.elapsed() < EVERY {
            return;
        }
        self.looked = Instant::now();
        self.show(broker, say);
        self.answer(broker, say);
        // Held no longer: answered, or dropped by the kernel when its receiver could no longer take it.
        let kernel = broker.kernel();
        let held: BTreeSet<i64> = (kernel.waiting().into_iter().map(|(hold, _)| hold))
            .chain(kernel.leaving().into_iter().map(|(hold, _)| hold))
            .collect();
        let gone: Vec<i64> = self
            .shown
            .keys()
            .filter(|hold| !held.contains(hold))
            .copied()
            .collect();
        for hold in gone {
            if let Some(stem) = self.shown.remove(&hold) {
                self.stems.remove(&stem);
                self.remove(&format!("{stem}.{SHOWN}"), say);
            }
        }
    }

    fn show<J: Journal>(&mut self, broker: &Broker<J>, say: &dyn Fn(String)) {
        // What is newly held: the number, the digest its file is named by, what the file says,
        // and what is said of it to whoever runs this.
        let mut new: Vec<(i64, String, String, String)> = Vec::new();
        for (hold, message) in broker.kernel().waiting() {
            if !self.shown.contains_key(&hold) {
                let digest = message.digest();
                let told = format!(
                    "a message from {:?} to {:?} ({}), carrying {:?}",
                    message.sender,
                    message.to,
                    message.schema,
                    message.labels.iter().collect::<Vec<_>>()
                );
                let may = broker.kernel().may_vouch(hold);
                let told = told + &vouchable(&may);
                new.push((hold, shown_as(hold, message, &digest, &may), digest, told));
            }
        }
        for (hold, thing) in broker.kernel().leaving() {
            if !self.shown.contains_key(&hold) {
                let at = broker.thing_at(&thing.digest);
                let told = format!(
                    "a file {:?} ({}, {} bytes) that {:?} would have written out, carrying {:?}",
                    thing.name, thing.kind, thing.size, thing.actor, thing.labels
                );
                let may = broker.kernel().may_vouch(hold);
                let shown = shown_out(hold, thing, at.as_deref(), &may);
                new.push((hold, shown, thing.digest.clone(), told + &vouchable(&may)));
            }
        }
        for (hold, shown, digest, told) in new {
            let stem = format!("{hold}-{}", &digest[..DIGEST_SHOWN.min(digest.len())]);
            // Written whole or not at all: under another name first, one that nothing stands under.
            let (file, partial) = (
                self.dir.join(format!("{stem}.{SHOWN}")),
                self.dir.join(format!("{stem}.{PARTIAL}")),
            );
            let _ = fs::remove_file(&partial);
            let written = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&partial)
                .and_then(|mut to| to.write_all(shown.as_bytes()))
                .and_then(|()| fs::rename(&partial, &file));
            match written {
                Ok(()) => say(format!(
                    "held: {stem}.{SHOWN}, {told}: approve or reject it"
                )),
                Err(error) => {
                    let _ = fs::remove_file(&partial);
                    say(format!(
                        "held: {hold} could not be shown in {} ({error}): it stays held",
                        self.dir.display()
                    ));
                }
            }
            // Shown or not, it is not tried again every time the directory is looked at.
            self.stems.insert(stem.clone(), hold);
            self.shown.insert(hold, stem);
        }
    }

    /// The answers that stand in the directory: by the message's name, how it is answered.
    fn answers(&mut self, say: &dyn Fn(String)) -> BTreeMap<String, Vec<String>> {
        let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) => {
                let text = format!(
                    "held: {} cannot be looked into ({error}): no answer is taken while it is so",
                    self.dir.display()
                );
                self.once("the directory", say, text);
                return found;
            }
        };
        self.odd.remove("the directory");
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if let Some((stem, how)) = name.rsplit_once('.') {
                if ANSWERS.contains(&how) {
                    found
                        .entry(stem.to_string())
                        .or_default()
                        .push(how.to_string());
                }
            }
        }
        found
    }

    /// The name an answer file holds, once the file has been seen unchanged for a moment. `None`
    /// while it has not; `Some(None)` when it holds no name.
    fn name_of(&mut self, file: &str, say: &dyn Fn(String)) -> Option<Option<String>> {
        let name = self
            .settled(file, ANSWER_AT_MOST, say)?
            .and_then(|bytes| name_in(&bytes));
        if name.is_none() {
            self.once(
                file,
                say,
                format!(
                    "held: {file} does not hold a name to answer under (1 to {NAME_AT_MOST} of a-z, A-Z, digits and . _ - @): left as it is"
                ),
            );
        }
        Some(name)
    }

    /// What an answer file holds, once the file has been seen unchanged for a moment. `None`
    /// while it has not, or is no file; `Some(None)` when it is more than such a file may be,
    /// or cannot be read.
    fn settled(
        &mut self,
        file: &str,
        at_most: u64,
        say: &dyn Fn(String),
    ) -> Option<Option<Vec<u8>>> {
        let path = self.dir.join(file);
        // The file itself, not what a link by its name leads to.
        let about = fs::symlink_metadata(&path).ok()?;
        if !about.is_file() {
            self.once(
                file,
                say,
                format!("held: {file} is not a file: it answers nothing, and is left as it is"),
            );
            return None;
        }
        let now = (about.len(), about.modified().ok());
        let since = match self.seen.get(file) {
            Some((len, at, since)) if (*len, *at) == now => *since,
            _ => {
                self.seen
                    .insert(file.to_string(), (now.0, now.1, Instant::now()));
                return None;
            }
        };
        if since.elapsed() < SETTLED {
            return None;
        }
        // No more of it is read than it may be, however long it has grown since.
        let mut bytes = Vec::new();
        let read =
            fs::File::open(&path).and_then(|from| from.take(at_most + 1).read_to_end(&mut bytes));
        Some(match read {
            Ok(_) if bytes.len() as u64 <= at_most => Some(bytes),
            _ => None,
        })
    }

    /// Put another message in a held one's place, as its file says: who, and the body.
    /// `None` while the file is not to be taken yet, or is left as it is.
    fn replace<J: Journal>(
        &mut self,
        broker: &mut Broker<J>,
        hold: i64,
        file: &str,
        say: &dyn Fn(String),
    ) -> Option<(String, Result<(), crate::error::Error>)> {
        // Only a message has a body to put another in the place of. The file is one this names, and
        // left there it would stand in the way of an answer that can be taken: it is removed.
        if !(broker.kernel().waiting().iter()).any(|held| held.0 == hold) {
            say(format!(
                "held: {file}: what is held there is no message, and nothing is put in its place: removed"
            ));
            self.remove(file, say);
            return None;
        }
        let wanting = "does not say who puts what in the message's place ({\"as\": a name, \"body\": {...}}, each said once)";
        let (name, body) = self.said_in(file, REPLACEMENT_AT_MOST, replacement_in, wanting, say)?;
        let done = broker.replace(hold, &name, body);
        Some((name, done))
    }

    /// What a file that says more than a name holds, once it has settled and if it says it as
    /// it is to be said. One found wanting is said once, left as it is, and not read again until
    /// it is another.
    fn said_in<T>(
        &mut self,
        file: &str,
        at_most: u64,
        read: fn(&[u8]) -> Option<T>,
        wanting: &str,
        say: &dyn Fn(String),
    ) -> Option<T> {
        let about = fs::symlink_metadata(self.dir.join(file)).ok();
        let now = about.map(|about| (about.len(), about.modified().ok()));
        if now.is_some() && self.judged.get(file) == now.as_ref() {
            return None;
        }
        let Some(bytes) = self.settled(file, at_most, say)? else {
            let text = format!(
                "held: {file} is more than such a file may be ({at_most} bytes), or cannot be read: left as it is"
            );
            self.once(&format!("{file} large"), say, text);
            self.judged.extend(now.map(|now| (file.to_string(), now)));
            return None;
        };
        let said = read(&bytes);
        if said.is_none() {
            let text = format!("held: {file} {wanting}: left as it is");
            self.once(file, say, text);
            self.judged.extend(now.map(|now| (file.to_string(), now)));
        }
        said
    }

    /// Let what is held go with marks taken off it, as its file says: who vouches, and for which.
    /// `None` while the file is not to be taken yet, or is left as it is.
    fn vouch<J: Journal>(
        &mut self,
        broker: &mut Broker<J>,
        hold: i64,
        file: &str,
        say: &dyn Fn(String),
    ) -> Option<(String, Result<(), crate::error::Error>)> {
        let wanting = "does not say who takes which marks off ({\"as\": a name, \"off\": [marks]}, each said once)";
        let (name, off) = self.said_in(file, VOUCH_AT_MOST, vouched_in, wanting, say)?;
        let done = broker.vouch(hold, &name, &off);
        Some((name, done))
    }

    fn answer<J: Journal>(&mut self, broker: &mut Broker<J>, say: &dyn Fn(String)) {
        let found = self.answers(say);
        // What is no longer there is forgotten, so that a file by its name later is a new one.
        self.seen.retain(|file, _| {
            file.rsplit_once('.').is_some_and(|(stem, how)| {
                found
                    .get(stem)
                    .is_some_and(|ways| ways.iter().any(|w| w == how))
            })
        });
        self.judged.retain(|file, _| self.seen.contains_key(file));
        for (stem, ways) in found {
            // An answer to a message that is held, by the name its file was given.
            let Some(hold) = self.stems.get(&stem).copied() else {
                for how in ways {
                    let file = format!("{stem}.{how}");
                    let text =
                        format!("held: {file} answers no message that is held: left as it is");
                    self.once(&file, say, text);
                }
                continue;
            };
            let [how] = ways.as_slice() else {
                let text = format!(
                    "held: {stem} is answered both ways at once: neither is taken until one of the two is removed"
                );
                self.once(&format!("{stem} both"), say, text);
                continue;
            };
            self.odd.remove(&format!("{stem} both"));
            let file = format!("{stem}.{how}");
            let (name, done, did) = if how == "replace" {
                let Some((name, done)) = self.replace(broker, hold, &file, say) else {
                    continue;
                };
                (name, done, "given another body")
            } else if how == "vouch" {
                let Some((name, done)) = self.vouch(broker, hold, &file, say) else {
                    continue;
                };
                (name, done, "let go with marks taken off")
            } else {
                let Some(Some(name)) = self.name_of(&file, say) else {
                    continue;
                };
                if how == "approve" {
                    let done = broker.approve(hold, &name);
                    (name, done, "approved")
                } else {
                    let done = broker.reject(hold, &name);
                    (name, done, "rejected")
                }
            };
            match done {
                Ok(()) => say(format!("held: {stem} {did} by {name:?}")),
                Err(error) => say(format!("held: {file} was not taken: {error}")),
            }
            // Taken or refused, it is answered: the answer is not come to again.
            self.remove(&file, say);
        }
    }

    /// At the run's end: what was not answered is shown no longer, and that is said.
    pub fn close(mut self, say: &dyn Fn(String)) {
        let stems: Vec<String> = self.shown.values().cloned().collect();
        for stem in &stems {
            self.remove(&format!("{stem}.{SHOWN}"), say);
        }
        if !stems.is_empty() {
            say(format!(
                "held: {} of what was held was not answered when the run ended",
                stems.len()
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_vouches_says_who_and_for_which_marks_and_nothing_else() {
        let read = |text: &str| vouched_in(text.as_bytes());
        let both = Some((
            "andrii".to_string(),
            vec!["secret".to_string(), "a:b".to_string()],
        ));
        assert_eq!(read(r#"{"as": "andrii", "off": ["secret", "a:b"]}"#), both);
        assert_eq!(
            read("\u{feff}{\"off\": [\"secret\", \"a:b\"], \"as\": \"andrii\"}\n"),
            both
        );
        for wrong in [
            r#"{"as": "andrii", "off": []}"#,
            r#"{"as": "andrii", "off": "secret"}"#,
            r#"{"as": "andrii", "off": ["secret", 5]}"#,
            r#"{"as": "andrii", "off": [["secret"]]}"#,
            r#"{"as": "an drii", "off": ["secret"]}"#,
            r#"{"as": "", "off": ["secret"]}"#,
            r#"{"as": 5, "off": ["secret"]}"#,
            r#"{"as": "andrii"}"#,
            r#"{"off": ["secret"]}"#,
            r#"{"as": "andrii", "off": ["secret"], "body": {}}"#,
            r#"{"as": "andrii", "off": ["secret"], "off": ["other"]}"#,
            r#"{"as": "andrii", "as": "other", "off": ["secret"]}"#,
            r#"["andrii", ["secret"]]"#,
            "andrii\n",
            "",
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
        assert!(is_ours("7-3fa9c2d1.vouch") && ANSWERS.contains(&"vouch"));
        assert!(!is_ours("7-3fa9c2d1.vouched"));
    }

    #[test]
    fn an_answer_is_taken_once_it_has_been_seen_unchanged_for_a_moment() {
        let dir = std::env::temp_dir().join(format!("pscript-held-unit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let quiet = |_: String| {};
        let mut held = Held::open(&dir, true, &quiet).unwrap();
        let (file, wait) = ("0-00000000.approve", || {
            std::thread::sleep(Duration::from_millis(300))
        });
        fs::write(dir.join(file), "andr").unwrap();
        assert_eq!(held.name_of(file, &quiet), None);
        wait();
        // Written on, it is seen anew: the moment is counted from its last change, not its first.
        fs::write(dir.join(file), "andrii").unwrap();
        assert_eq!(held.name_of(file, &quiet), None);
        wait();
        assert_eq!(held.name_of(file, &quiet), None);
        wait();
        assert_eq!(held.name_of(file, &quiet), Some(Some("andrii".to_string())));
        // What is no file answers nothing; nor does a link, wherever it leads.
        fs::create_dir(dir.join("1-00000000.reject")).unwrap();
        assert_eq!(held.name_of("1-00000000.reject", &quiet), None);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(file, dir.join("2-00000000.approve")).unwrap();
            wait();
            wait();
            assert_eq!(held.name_of("2-00000000.approve", &quiet), None);
            assert_eq!(held.name_of("2-00000000.approve", &quiet), None);
        }
        // A directory named as a message's file is not removed when a run begins; a file so named is.
        fs::create_dir(dir.join("3-00000000.json")).unwrap();
        drop(held);
        Held::open(&dir, true, &quiet).unwrap();
        assert!(dir.join("3-00000000.json").is_dir() && !dir.join(file).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_names_this_gives_are_its_own() {
        for name in [
            "0-0123abcd.json",
            "17-ffffffff.tmp",
            "3-00000000.approve",
            "3-00000000.reject",
        ] {
            assert!(is_ours(name), "{name}");
        }
        for name in [
            "run.json",
            "package.json",
            "notes.tmp",
            "x.approve",
            "3-0000000.json",
            "3-000000000.json",
            "3-0000000G.json",
            "3-ABCDEF01.json",
            "-00000000.json",
            "a-00000000.json",
            "3-00000000.txt",
            "3-00000000",
            ".3-00000000.approve.writing",
            "99999999999999999999-00000000.json",
        ] {
            assert!(!is_ours(name), "{name}");
        }
    }

    #[test]
    fn what_is_shown_is_plain_and_says_who_before_what() {
        let message = crate::model::Message {
            sender: "worker".into(),
            to: "planner".into(),
            schema: "report/1".into(),
            body: serde_json::from_str(
                r#"{"a": "x\u009b2J\u202e\u2028\u007f\ud83d\ude00", "from": "operator", "hold": 99}"#,
            )
            .unwrap(),
            labels: ["secret".to_string()].into(),
        };
        let text = shown_as(7, &message, &message.digest(), &[]);
        assert!(!text.contains("may_vouch"), "{text}");
        let may = shown_as(7, &message, &message.digest(), &["secret".to_string()]);
        let read: serde_json::Value = serde_json::from_str(&may).unwrap();
        assert_eq!(read["may_vouch"], serde_json::json!(["secret"]), "{may}");
        assert_eq!(vouchable(&[]), "");
        assert!(vouchable(&["secret".to_string()]).ends_with("may take off [\"secret\"]"));
        assert!(
            text.bytes()
                .all(|b| b == b'\n' || (b' '..=b'~').contains(&b)),
            "{text}"
        );
        for escaped in ["\\u009b", "\\u202e", "\\u2028", "\\u007f", "\\ud83d\\ude00"] {
            assert!(text.contains(escaped), "{escaped} in {text}");
        }
        let read: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(read["hold"], 7);
        assert_eq!(read["from"], "worker");
        assert_eq!(read["labels"], serde_json::json!(["secret"]));
        assert_eq!(
            read["body"],
            serde_json::Value::Object(message.body.clone())
        );
        assert_eq!(read["digest"], message.digest());
        // Who and what it is stand before anything the sender wrote.
        let at = |key: &str| text.find(key).unwrap();
        assert!(at("\n  \"hold\": 7") < at("\n  \"from\": \"worker\""));
        assert!(at("\n  \"digest\"") < at("\n  \"body\""));
        assert!(at("\n  \"body\"") < at("\"operator\""));
    }

    #[test]
    fn a_name_to_answer_under_is_a_short_plain_one() {
        for name in ["andrii", "op-1", "a.b@c_d", "x".repeat(64).as_str()] {
            assert!(is_operator_name(name), "{name}");
        }
        for name in [
            "",
            " ",
            "a b",
            "a/b",
            "a\nb",
            "a\"b",
            "x".repeat(65).as_str(),
            "a\u{202e}b",
            "a:b",
            // Letters that are not plain ones: some show as nothing, some as another's.
            "Оператор",
            "\u{3164}",
            "ope\u{0301}",
        ] {
            assert!(!is_operator_name(name), "{name:?}");
        }
    }

    #[test]
    fn what_puts_another_body_in_a_messages_place_says_who_and_what_and_nothing_else() {
        let said = |text: &str| replacement_in(text.as_bytes());
        let (name, body) =
            said(r#"{"as": "andrii", "body": {"text": "x", "n": [1, {"a": null}]}}"#).unwrap();
        assert_eq!(name, "andrii");
        assert_eq!(
            serde_json::Value::Object(body),
            serde_json::json!({"text": "x", "n": [1, {"a": null}]})
        );
        // As deep as the kernel takes a body to go, and with the numbers it holds at their ends.
        let deep = format!(
            r#"{{"as": "andrii", "body": {{"n": {}{}, "low": {}, "high": {}}}}}"#,
            "[".repeat(64),
            "]".repeat(64),
            i64::MIN,
            i64::MAX
        );
        let (_, body) = said(&deep).unwrap();
        assert!(crate::canon::is_plain_table(&body));
        // With a mark at its beginning, and around it what an editor leaves.
        assert!(said("\u{feff} {\"body\": {}, \"as\": \"op-2@desk\"}\r\n").is_some());
        for wrong in [
            "",
            "andrii",
            "[]",
            "{}",
            r#"{"as": "andrii"}"#,
            r#"{"body": {}}"#,
            r#"{"as": "andrii", "body": []}"#,
            r#"{"as": "andrii", "body": "x"}"#,
            r#"{"as": "andrii", "body": null}"#,
            r#"{"as": 7, "body": {}}"#,
            r#"{"as": "", "body": {}}"#,
            r#"{"as": "a b", "body": {}}"#,
            r#"{"as": "andrii", "body": {}, "more": 1}"#,
            r#"{"as": "andrii", "body": {}, "hold": 3}"#,
            r#"{"as": "andrii", "other": {}}"#,
            r#"{"as": "andrii", "body": {}} {}"#,
            r#"{"as": "andrii", "body": {}"#,
            // Said twice, whichever a reader would keep: at the top, and anywhere in the body.
            r#"{"as": "andrii", "as": "op-9", "body": {}}"#,
            r#"{"as": "andrii", "body": {"text": "a"}, "body": {"text": "b"}}"#,
            r#"{"as": "andrii", "body": {"text": "a", "text": "b"}}"#,
            r#"{"as": "andrii", "body": {"list": [{"a": 1, "a": 1}]}}"#,
        ] {
            assert!(said(wrong).is_none(), "{wrong}");
        }
        // Not text at all, or cut in the middle of a letter of two units.
        assert!(replacement_in(&[0xff, 0xfe, b'{', 0, b'}']).is_none());
        assert!(replacement_in(&[b'{', 0xff, b'}']).is_none());
        // Text that is none in the middle of what is otherwise well said: not made into text that is.
        let mut broken = br#"{"as": "andrii", "body": {"text": "a"#.to_vec();
        broken.extend([0xff, b'"', b'}', b'}']);
        assert!(replacement_in(&broken).is_none());
        let half: Vec<u16> = r#"{"as": "andrii", "body": {"text": "a"#
            .encode_utf16()
            .chain([0xd800])
            .chain(r#""}}"#.encode_utf16())
            .collect();
        let mut wide = vec![0xff, 0xfe];
        wide.extend(half.iter().flat_map(|unit| unit.to_le_bytes()));
        assert!(replacement_in(&wide).is_none());
        // The ending is one this takes, and one this removes of a run before.
        assert!(is_ours("7-3fa9c2d1.replace") && ANSWERS.contains(&"replace"));
    }

    #[test]
    fn no_more_of_an_answer_is_read_than_it_may_be_and_a_link_is_not_followed() {
        let dir = std::env::temp_dir().join(format!("pscript-held-size-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let quiet = |_: String| {};
        let mut held = Held::open(&dir, true, &quiet).unwrap();
        let wait = || std::thread::sleep(SETTLED + Duration::from_millis(100));
        let most = REPLACEMENT_AT_MOST as usize;
        // As long as it may be, written as Windows writes text: twice what a message is, and a name.
        assert!(most >= 2 * (crate::wire::MAX_REQUEST + 100));
        fs::write(dir.join("1-00000000.replace"), vec![b' '; most]).unwrap();
        fs::write(dir.join("2-00000000.replace"), vec![b' '; most + 1]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("1-00000000.replace", dir.join("3-00000000.replace")).unwrap();
        for file in [
            "1-00000000.replace",
            "2-00000000.replace",
            "3-00000000.replace",
        ] {
            assert_eq!(held.settled(file, REPLACEMENT_AT_MOST, &quiet), None);
        }
        wait();
        let whole = held.settled("1-00000000.replace", REPLACEMENT_AT_MOST, &quiet);
        assert_eq!(
            whole.map(|bytes| bytes.map(|bytes| bytes.len())),
            Some(Some(most))
        );
        assert_eq!(
            held.settled("2-00000000.replace", REPLACEMENT_AT_MOST, &quiet),
            Some(None)
        );
        assert_eq!(
            held.settled("3-00000000.replace", REPLACEMENT_AT_MOST, &quiet),
            None
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_name_is_the_first_line_of_the_file_however_the_system_writes_text() {
        assert_eq!(name_in(b"andrii\n").as_deref(), Some("andrii"));
        assert_eq!(name_in(b"  andrii \r\nmore\n").as_deref(), Some("andrii"));
        assert_eq!(name_in(b"andrii").as_deref(), Some("andrii"));
        assert_eq!(
            name_in(b"\xef\xbb\xbfandrii\r\n").as_deref(),
            Some("andrii")
        );
        let wide: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain("op-1\r\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(name_in(&wide).as_deref(), Some("op-1"));
        // Half a letter at the end is not a text.
        let odd: Vec<u8> = wide.iter().copied().chain(*b"x").collect();
        assert_eq!(name_in(&odd), None);
        for bad in [
            &b""[..],
            b"\n",
            b"\nandrii\n",
            b"a b\n",
            b"\xff\xfe\x00",
            b"\xff\xff",
            b"\xff\xfea",
        ] {
            assert_eq!(name_in(bad), None, "{bad:?}");
        }
    }
}
