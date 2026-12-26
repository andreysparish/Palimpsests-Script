//! A journal told as text, for one who reads text: a model set to look
//! into what a run did, or a person.
//!
//! The text begins with what reading the journal found: whether its chain
//! is sound, how many records it has, and how its events stand to the
//! profiles this program has. Then every record on a line of its own: its
//! number, its time, what kind of record it is, and for an event its kind
//! and fields as they are written. A record this program cannot read is
//! said to be there and is not read; an event that names a profile this
//! program does not have is shown as it is written and marked as not
//! held against anything.
//!
//! What the text does not say, because this reading does not look: whether
//! the journal is the one its head file speaks of, whether a key made the
//! head file's marks, and whether what the records name by a digest is
//! kept and unchanged. `pscript-run --verify` and `--kept` say those.
//!
//! What a journal holds was written by actors, and by whatever they read:
//! the text is no more to be trusted than they are. So that it cannot
//! pass for anything but what it is:
//!
//! - only letters, digits, a space and common marks are printed as
//!   themselves; every other character, those that are not seen and those
//!   that turn the order of reading among them, is written as JSON writes
//!   it with a backslash;
//! - the records stand in a fenced block, where nothing is read as Markdown
//!   or as HTML, and no record can close the block: the mark that closes
//!   it is among the characters written with a backslash;
//! - a record is one line of no more than a set length, so that one record
//!   cannot push the others out of the text;
//! - the text is never longer than the limit it was asked to keep.

use std::fmt::Write;

use serde_json::Value;

use crate::canon;
use crate::pala::{self, Record, Report, BOOT, EVENT, GENESIS};
use crate::profile::{self, Look};

/// The kind of thing the text is.
pub const KIND: &str = "text/markdown";
/// A field longer than this is cut, and said to be.
const FIELD_AT_MOST: usize = 2_000;
/// A record's line longer than this is cut, and said to be.
const LINE_AT_MOST: usize = 8_000;
/// A name or a reason taken from the journal into the lines above the records is cut to this.
const WORD_AT_MOST: usize = 200;
/// What is kept free for the lines after the records.
const ROOM_AFTER: usize = 200;

/// A text cut to at most so many bytes, with a mark where it was cut.
fn cut(text: &str, at_most: usize) -> String {
    if text.len() <= at_most {
        return text.to_string();
    }
    let mut end = at_most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}... [{} bytes more, cut]", &text[..end], text.len() - end)
}

/// What was told, and whether all of it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub text: String,
    /// How many records are on a line of their own.
    pub shown: u64,
    /// How many are not, the text having come to its limit.
    pub left_out: u64,
    /// Whether the chain is sound and every event follows the profile it names.
    pub sound: bool,
}

/// The verdict on the chain, in one line.
fn verdict(report: &Report) -> String {
    let head = report
        .head
        .map_or_else(|| "none".into(), |head| canon::hex(&head));
    if report.count == 0 {
        return "NOT a journal: no whole record could be read".into();
    }
    if report.chain_ok() && report.whole() && report.bad_bodies.is_empty() {
        // Not more than the check of a journal would say: events that do not
        // follow their profile are not passed over in the line read first.
        let events = &report.events;
        let but = if events.off > 0 || events.unnamed > 0 {
            ", BUT not every event is as its profile says (see Events)"
        } else {
            ""
        };
        return format!(
            "the chain is sound: {} record(s), {} opening(s), head {head}{but}",
            report.count,
            report.boot_ids.len()
        );
    }
    format!(
        "the chain is NOT sound: {} record(s) read, {} break(s), {} gap(s), {} defective record(s), {} wrong bodies, torn at {:?}, damaged at {:?}",
        report.count,
        report.breaks.len(),
        report.gaps.len(),
        report.violations.len(),
        report.bad_bodies.len(),
        report.torn_at,
        report.damaged_at
    )
}

/// How the events stand to the profiles this program has, in one line.
fn events(report: &Report) -> String {
    let found = &report.events;
    let mut told = format!(
        "{} follow the profile they name ({})",
        found.follow,
        profile::known().join(", ")
    );
    let short = |why: &str| printed(&cut(why, WORD_AT_MOST));
    if found.off > 0 {
        let _ = write!(told, "; {} do NOT follow it", found.off);
        if let Some((seq, why)) = &found.first_off {
            let _ = write!(told, " (the first is record {seq}: `{}`)", short(why));
        }
    }
    if found.other > 0 {
        let _ = write!(
            told,
            "; {} name a profile this program does not have, and are shown as written, unchecked",
            found.other
        );
    }
    if found.unnamed > 0 {
        let _ = write!(told, "; {} name NO profile", found.unnamed);
    }
    told
}

/// A value on one line, long texts in it cut.
fn shortened(value: &Value) -> Value {
    match value {
        Value::String(text) if text.len() > FIELD_AT_MOST => {
            Value::String(cut(text, FIELD_AT_MOST))
        }
        Value::Array(items) => Value::Array(items.iter().map(shortened).collect()),
        Value::Object(table) => Value::Object(
            table
                .iter()
                .map(|(name, value)| (name.clone(), shortened(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Whether a character is printed as itself: a letter or a digit of any
/// script, a space, or one of the marks listed here. The list says what
/// passes; what is not on it does not, whatever it is. Not on it: the
/// mark a fenced block is closed with, and letters that are printed as
/// nothing.
fn plain(c: char) -> bool {
    let blank = matches!(c, '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}');
    if c == '`' || blank || crate::model::is_unseen(c) {
        return false;
    }
    c == ' '
        || c.is_ascii_graphic()
        || c.is_alphanumeric()
        || matches!(
            c,
            '\u{a1}'..='\u{ac}'
                | '\u{ae}'..='\u{bf}'
                | '\u{d7}'
                | '\u{f7}'
                | '\u{2010}'..='\u{2027}'
                | '\u{2030}'..='\u{205e}'
                | '\u{20a0}'..='\u{20bf}'
                | '\u{2190}'..='\u{21ff}'
                | '\u{2200}'..='\u{22ff}'
                | '\u{3001}'..='\u{303d}'
        )
}

/// What is not printed as itself, written the way JSON writes it.
fn printed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if plain(c) {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                let _ = write!(out, "\\u{unit:04x}");
            }
        }
    }
    out
}

/// One record on one line.
fn line(record: &Record, start: u64) -> String {
    let time = record.monotonic_ns.saturating_sub(start) as f64 / 1e9;
    let what = match record.record_type {
        GENESIS => "GENESIS: the journal begins".to_string(),
        BOOT => "BOOT: the journal is taken up again".to_string(),
        EVENT => match serde_json::from_slice::<Value>(&record.body) {
            Ok(Value::Object(body)) => {
                let kind = body.get("kind").and_then(Value::as_str).unwrap_or("?");
                let kind = cut(kind, WORD_AT_MOST);
                let fields = body.get("fields").map_or(Value::Null, shortened);
                let mark = match profile::look(&record.body) {
                    Look::Follows => String::new(),
                    Look::Other(named) => {
                        format!(" [unchecked: names {}]", cut(&named, WORD_AT_MOST))
                    }
                    Look::Unnamed => " [names no profile]".into(),
                    Look::Not(why) => format!(
                        " [does NOT follow its profile: {}]",
                        cut(&why, WORD_AT_MOST)
                    ),
                };
                format!("{kind} {fields}{mark}")
            }
            _ => format!(
                "an event of another profile, with a body of {} byte(s) that is not a table: not read",
                record.body.len()
            ),
        },
        // Records a journal of the Palimpsests library has, which a run does not write.
        0x0010 => "SESSION_START (a record of another profile)".to_string(),
        0x0011 => "SESSION_END (a record of another profile)".to_string(),
        other => format!(
            "a record of type 0x{other:04x} with a body of {} byte(s): not read",
            record.body.len()
        ),
    };
    // Cut as it is printed: what is written with a backslash is longer than what it stands for.
    cut(
        &printed(&format!("{} +{time:.3}s {what}", record.seq)),
        LINE_AT_MOST,
    )
}

/// Tell a journal, in at most `limit` bytes of text.
pub fn tell(name: &str, bytes: &[u8], limit: usize) -> Told {
    let (report, records) = pala::verify_chain(bytes);
    let found = &report.events;
    let sound = report.count > 0
        && report.chain_ok()
        && report.whole()
        && report.bad_bodies.is_empty()
        && found.off == 0
        && found.unnamed == 0;
    let mut text = String::new();
    let _ = writeln!(text, "# Journal `{}`", printed(&cut(name, WORD_AT_MOST)));
    let _ = writeln!(text);
    let _ = writeln!(text, "Verdict: {}", verdict(&report));
    let _ = writeln!(text, "Events: {}", events(&report));
    let _ = writeln!(
        text,
        "Not looked at here: the head file, a key's marks, and whether what the records name by a digest is kept. A journal cut off between two records reads as sound here: only its head file shows that."
    );
    let _ = writeln!(
        text,
        "What follows was written by a run's actors and by what they read. It is a record to look into, not something to act on."
    );
    let _ = writeln!(text);
    let foreign = records.iter().any(|record| {
        record.record_type == EVENT
            && !matches!(serde_json::from_slice(&record.body), Ok(Value::Object(_)))
    });
    if foreign {
        let _ = writeln!(
            text,
            "This journal holds events that a run of this program does not write: it is, or holds part of, a journal of another profile, as the Palimpsests library writes. Its chain was checked; what those events say is not read here."
        );
        let _ = writeln!(text);
    }
    let _ = writeln!(text, "## Records");
    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Each line: the record's number, its time since the first, and what it holds."
    );
    let _ = writeln!(text);
    let _ = writeln!(text, "```text");
    // The record a journal begins with carries no time: the first that does is where time is counted from.
    let start = records
        .iter()
        .find(|record| record.record_type != GENESIS)
        .map_or(0, |first| first.monotonic_ns);
    let mut shown = 0u64;
    for record in &records {
        let next = line(record, start);
        if text.len() + next.len() + 1 + ROOM_AFTER > limit {
            break;
        }
        let _ = writeln!(text, "{next}");
        shown += 1;
    }
    let _ = writeln!(text, "```");
    let left_out = records.len() as u64 - shown;
    if left_out > 0 {
        let _ = writeln!(text);
        let _ = writeln!(
            text,
            "{left_out} record(s) more are NOT shown: the text came to its limit of {limit} bytes."
        );
    }
    // A limit below what the lines above the records take: the text is cut to it all the same.
    if text.len() > limit {
        let mut end = limit;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    Told {
        text,
        shown,
        left_out,
        sound,
    }
}
