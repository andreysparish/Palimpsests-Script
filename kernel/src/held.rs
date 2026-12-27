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
//! Not here: putting another message in a held one's place (the kernel's
//! `replace`), and answering through anything but a file.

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
const ANSWERS: [&str; 2] = ["approve", "reject"];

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
fn name_in(bytes: &[u8]) -> Option<String> {
    let text = match bytes {
        [0xff, 0xfe, rest @ ..] if rest.len() % 2 == 0 => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16(&units).ok()?
        }
        [0xff, 0xfe, ..] => return None,
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok()?,
        _ => String::from_utf8(bytes.to_vec()).ok()?,
    };
    let name = text.lines().next().unwrap_or("").trim();
    is_operator_name(name).then(|| name.to_string())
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
fn shown_as(hold: i64, message: &crate::model::Message, digest: &str) -> String {
    let labels: Vec<&String> = message.labels.iter().collect();
    // On one line: a line for each thing in it would make of a small message a file many times its size.
    let body = said(&message.body);
    plain(&format!(
        "{{\n  \"hold\": {hold},\n  \"from\": {},\n  \"to\": {},\n  \"schema\": {},\n  \"labels\": {},\n  \"digest\": {},\n  \"body\": {body}\n}}\n",
        said(&message.sender),
        said(&message.to),
        said(&message.schema),
        said(&labels),
        said(digest),
    ))
}

/// A thing held before it is written out, as its file shows it: what the kernel says of it, and
/// where its bytes can be read. The bytes are not put here: they are as large as a thing may be.
fn shown_out(hold: i64, thing: &crate::kernel::files::Leaving, at: Option<&Path>) -> String {
    let at = at.map(|at| at.display().to_string());
    plain(&format!(
        "{{\n  \"hold\": {hold},\n  \"file_out\": {},\n  \"from\": {},\n  \"type\": {},\n  \"size\": {},\n  \"labels\": {},\n  \"digest\": {},\n  \"thing\": {}\n}}\n",
        said(&thing.name),
        said(&thing.actor),
        said(&thing.kind),
        thing.size,
        said(&thing.labels),
        said(&thing.digest),
        said(&at),
    ))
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
            "held: what a rule holds for an operator is shown in {}; answer with a file of the name of what is shown, ending in .approve or .reject, holding your name",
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
                new.push((hold, shown_as(hold, message, &digest), digest, told));
            }
        }
        for (hold, thing) in broker.kernel().leaving() {
            if !self.shown.contains_key(&hold) {
                let at = broker.thing_at(&thing.digest);
                let told = format!(
                    "a file {:?} ({}, {} bytes) that {:?} would have written out, carrying {:?}",
                    thing.name, thing.kind, thing.size, thing.actor, thing.labels
                );
                let shown = shown_out(hold, thing, at.as_deref());
                new.push((hold, shown, thing.digest.clone(), told));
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
        // No more of it is read than a name can be, however long it has grown since.
        let mut bytes = Vec::new();
        let read = fs::File::open(&path)
            .and_then(|from| from.take(ANSWER_AT_MOST + 1).read_to_end(&mut bytes));
        let name = match read {
            Ok(_) if bytes.len() as u64 <= ANSWER_AT_MOST => name_in(&bytes),
            _ => None,
        };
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
            let Some(Some(name)) = self.name_of(&file, say) else {
                continue;
            };
            let done = if how == "approve" {
                broker.approve(hold, &name)
            } else {
                broker.reject(hold, &name)
            };
            match done {
                Ok(()) => say(format!(
                    "held: {stem} {} by {name:?}",
                    if how == "approve" {
                        "approved"
                    } else {
                        "rejected"
                    }
                )),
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
        let text = shown_as(7, &message, &message.digest());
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
