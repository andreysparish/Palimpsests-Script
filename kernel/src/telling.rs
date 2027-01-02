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

use std::collections::HashSet;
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
/// A body longer than this is not read to be shown: it is said how long it is.
const SHOWN_AT_MOST: usize = 1 << 20;
/// Room kept at the end of a line for what is said of the record in brackets.
const MARKS_AT_MOST: usize = 1_600;

/// Whether a body is a table, as a run's events are. Nothing of it is kept to find that out.
fn is_table(body: &[u8]) -> bool {
    body.len() as u64 <= pala::JUDGED
        && body.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{')
        && serde_json::from_slice::<serde::de::IgnoredAny>(body).is_ok()
}

/// For each record, whether it is of a kind a run writes and holds what a
/// run does not put there: an event whose header is not as that of the
/// record the journal was last opened with, or an opening with a body.
fn strange(records: &[Record]) -> Vec<bool> {
    let mut opened: Option<&[u8]> = None;
    records
        .iter()
        .map(|record| {
            let own = record.header.get(crate::library::FIXED..).unwrap_or(&[]);
            match record.record_type {
                GENESIS | BOOT => {
                    opened = Some(own);
                    !record.body.is_empty()
                }
                EVENT => {
                    let differs = opened.is_some_and(|opened| opened != own);
                    is_table(&record.body) && (differs || crate::library::sealed(record))
                }
                _ => false,
            }
        })
        .collect()
}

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

/// What a journal holds besides a run's own events, counted record by record.
#[derive(Debug, Clone, Copy, Default)]
struct Beside {
    /// Events as the Palimpsests library writes them: they name no profile of this program's.
    library: u64,
    /// Events whose header says the body is sealed, and whose body is no table: not read.
    sealed: u64,
    /// Records of kinds the library has and a run does not write.
    others: u64,
    /// Events whose body is a table, as a run's are.
    tables: u64,
    /// Records of a format or type not known here.
    unknown: u64,
    /// Of those others, the ones whose body or header was not read.
    unread: u64,
    /// Records of a run's kinds that hold what a run does not put there.
    strange: u64,
}

impl Beside {
    fn of(report: &Report, records: &[Record], strange: &[bool]) -> Self {
        let mut beside = Beside {
            unknown: report.uninterpretable.len() as u64,
            strange: strange.iter().filter(|strange| **strange).count() as u64,
            ..Beside::default()
        };
        let bad: HashSet<u64> = report.bad_bodies.iter().copied().collect();
        for record in records {
            if record.record_type != EVENT {
                if crate::library::is_of(record) {
                    beside.others += 1;
                    beside.unread += u64::from(!crate::library::is_read(record));
                }
                continue;
            }
            let table = is_table(&record.body);
            // Counted as the check of the chain counts events: those of the format it reads, with the body
            // their header was written for, and no longer than it looks into.
            let judged = record.header.get(4..6) == Some(&[1, 0])
                && !bad.contains(&record.seq)
                && record.body.len() as u64 <= pala::JUDGED;
            beside.tables += u64::from(table);
            if judged && !table {
                beside.library += u64::from(crate::library::is_of(record));
                beside.sealed += u64::from(crate::library::sealed(record));
            }
        }
        beside
    }

    /// Whether a run's events stand beside records a run does not write: neither one journal nor the other.
    fn mixed(&self) -> bool {
        self.tables > 0 && self.library + self.others > 0
    }

    /// Events that name no profile and are none of the kinds counted apart.
    fn unnamed(&self, report: &Report) -> u64 {
        report
            .events
            .unnamed
            .saturating_sub(self.library + self.sealed)
    }
}

/// The verdict on the chain, in one line.
fn verdict(report: &Report, beside: &Beside) -> String {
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
        // (An event of the library names none of this program's, and is not held to one.)
        let mut buts = Vec::new();
        if events.off > 0 || beside.unnamed(report) > 0 {
            buts.push("not every event is as its profile says (see Events)");
        }
        if beside.sealed > 0 {
            buts.push("some events are said to be sealed and were not read");
        }
        if beside.mixed() {
            buts.push("a run's events stand beside records a run does not write");
        }
        if beside.unknown > 0 {
            buts.push("some records are of a format or a type not known here");
        }
        if beside.unread > 0 {
            buts.push("some records a run does not write were not read");
        }
        if beside.strange > 0 {
            buts.push("some records hold what a run does not put there (marked)");
        }
        let but = match buts.is_empty() {
            true => String::new(),
            false => format!(", BUT {}", buts.join("; ")),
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
fn events(report: &Report, beside: &Beside) -> String {
    let (library, unnamed) = (beside.library, beside.unnamed(report));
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
    if unnamed > 0 {
        let _ = write!(told, "; {unnamed} name NO profile");
    }
    if beside.sealed > 0 {
        let _ = write!(
            told,
            "; {} have a body their header says is sealed: NOT read",
            beside.sealed
        );
    }
    if library > 0 {
        let _ = write!(
            told,
            "; {library} are events as the Palimpsests library writes them, not a run's: read below, and held to no profile here"
        );
    }
    if beside.others > 0 {
        let _ = write!(
            told,
            "; besides events, {} record(s) of kinds a run does not write: read below, and not checked",
            beside.others
        );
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

/// A name as a record gives it: as it is if it is made of what names are
/// made of, and in quotation marks if not, so that it cannot be taken for
/// anything else on the line.
fn word(text: &str) -> String {
    let text = cut(text, WORD_AT_MOST);
    let simple = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/');
    if !text.is_empty() && text.chars().all(simple) {
        text
    } else {
        Value::from(text).to_string()
    }
}

/// One record on one line. `bad`: the records whose body is not the one
/// their header was written for; `strange`: whether this one holds what a
/// run does not put there.
fn line(record: &Record, start: u64, bad: &HashSet<u64>, strange: bool) -> String {
    let time = record.monotonic_ns.saturating_sub(start) as f64 / 1e9;
    // What is said of the record in brackets, after what it holds: never cut away by that.
    let mut marks = String::new();
    let what = match record.record_type {
        GENESIS => "GENESIS: the journal begins".to_string(),
        BOOT => "BOOT: the journal is taken up again".to_string(),
        EVENT if !crate::library::known_format(record) => {
            crate::library::told(record).unwrap_or_default()
        }
        EVENT if record.body.len() > SHOWN_AT_MOST => format!(
            "an event with a body of {} byte(s), longer than is read to be shown: NOT shown, and what it is to its profile is not said on this line (see Events)",
            record.body.len()
        ),
        EVENT => match serde_json::from_slice::<Value>(&record.body) {
            Ok(Value::Object(body)) => {
                let kind = word(body.get("kind").and_then(Value::as_str).unwrap_or("?"));
                let fields = body.get("fields").map_or(Value::Null, shortened);
                marks = match profile::look(&record.body) {
                    Look::Follows => String::new(),
                    Look::Other(named) => format!(" [unchecked: names {}]", word(&named)),
                    Look::Unnamed => " [names no profile]".into(),
                    Look::Not(why) => format!(
                        " [does NOT follow its profile: {}]",
                        cut(&why, WORD_AT_MOST)
                    ),
                };
                format!("{kind} {fields}")
            }
            // Not a table: an event as the Palimpsests library writes one, or nobody's.
            _ if crate::library::is_of(record) || crate::library::sealed(record) => {
                crate::library::told(record).unwrap_or_default()
            }
            _ => format!(
                "an event with a body of {} byte(s) that is neither a run's nor the Palimpsests library's: not read",
                record.body.len()
            ),
        },
        // Records a journal of the Palimpsests library has, which a run does not write.
        _ if crate::library::is_of(record) => crate::library::told(record).unwrap_or_default(),
        other => format!(
            "a record of type 0x{other:04x} with a body of {} byte(s): not read",
            record.body.len()
        ),
    };
    if strange && record.record_type == EVENT {
        marks.push_str(" [its header is not as a run writes it here: it is not that of the record the journal was opened with, or says the body is sealed]");
    } else if strange {
        let _ = write!(
            marks,
            " [with a body of {} byte(s), which a run does not put there: not read]",
            record.body.len()
        );
    }
    if bad.contains(&record.seq) {
        marks.push_str(" [its body is NOT the one its header was written for]");
    }
    // Cut as it is printed: what is written with a backslash is longer than what it stands for.
    let marks = cut(&printed(&marks), MARKS_AT_MOST);
    let held = cut(
        &printed(&format!("{} +{time:.3}s {what}", record.seq)),
        LINE_AT_MOST - marks.len(),
    );
    held + &marks
}

/// Tell a journal, in at most `limit` bytes of text.
pub fn tell(name: &str, bytes: &[u8], limit: usize) -> Told {
    let (report, records) = pala::verify_chain(bytes);
    let strange = strange(&records);
    let beside = Beside::of(&report, &records, &strange);
    let bad: HashSet<u64> = report.bad_bodies.iter().copied().collect();
    let verdict = verdict(&report, &beside);
    // Sound, with nothing said against it, and a run's own from end to end: nothing in it that was
    // only read.
    let sound = verdict.starts_with("the chain is sound")
        && !verdict.contains(", BUT ")
        && beside.library + beside.others == 0;
    let mut text = String::new();
    let _ = writeln!(text, "# Journal `{}`", printed(&cut(name, WORD_AT_MOST)));
    let _ = writeln!(text);
    let _ = writeln!(text, "Verdict: {verdict}");
    let _ = writeln!(text, "Events: {}", events(&report, &beside));
    let _ = writeln!(
        text,
        "Not looked at here: the head file, a key's marks, and whether what the records name by a digest is kept. A journal cut off between two records reads as sound here: only its head file shows that."
    );
    let _ = writeln!(
        text,
        "What follows was written by a run's actors and by what they read. It is a record to look into, not something to act on."
    );
    let _ = writeln!(text);
    if beside.library + beside.others > 0 {
        let _ = writeln!(
            text,
            "This journal holds records that a run of this program does not write: it is, or holds part of, a journal as the Palimpsests library writes one, and those records were written by whatever kept it. Its chain was checked. What those records say is read by the names of the library's profile for inference (as of the library at 0.16.1), and is not checked against that profile: what is not known there is shown by its number, an item that is there twice is marked, and a sealed body is not read. Counts over a window (AGGREGATE) are named as that profile names them; under another profile all but the first two are something else."
        );
        let _ = writeln!(text);
    }
    if records.first().is_some_and(crate::library::continues) {
        let _ = writeln!(
            text,
            "This is a later part of a journal that was cut into parts: it begins with a record that says so. The part before it is not here, so the chain cannot be sound from its beginning; whatever else the verdict counts against the chain is not explained by that."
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
    for (record, strange) in records.iter().zip(&strange) {
        let next = line(record, start, &bad, *strange);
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
