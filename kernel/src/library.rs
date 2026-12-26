//! Records as the Palimpsests library writes them, read to be told as text.
//!
//! A journal of the library is the same chain as a journal of a run, and
//! `pala` checks it the same way. What its records say is written
//! otherwise: not as a table in JSON but as items, each a number that
//! says what it is, a length, and that many bytes. Which number is what
//! is laid down by the library's profile for inference; the names and
//! the lengths here are that profile's, as the library had it at 0.16.1.
//!
//! This reads; it does not check. An item this does not know is shown by
//! its number and its length, and one that is not as long as the profile
//! has it is said to be so: nothing is guessed. The items of the header
//! and those of the body are told apart, and an item that is there a
//! second time is marked: the library takes the first. A body that the
//! header says is sealed under a key is not read at all, and neither is a
//! record of a format other than the one this knows.
//!
//! What is read was written by whoever made the file. No more of a record
//! is taken up than is shown of it: a set number of its items, and of
//! each a set length.

use std::fmt::Write as _;

use crate::pala::Record;

/// Where a header's own items begin, and where in it the fixed fields are.
pub const FIXED: usize = 156;
const VERSION: std::ops::Range<usize> = 4..6;
const SPAN: std::ops::Range<usize> = 68..84;
const PARENT: std::ops::Range<usize> = 84..100;
const KEY_ID: std::ops::Range<usize> = 116..120;
/// The least a sealed body can be: what it is sealed with comes first and last in it.
const SEALED_AT_LEAST: usize = 28;
/// How many items of a header or of a body are said, how many numbers of
/// a list, how many bytes of a text, and how long what is said of one
/// record may grow before the rest is only counted.
const ITEMS_AT_MOST: usize = 64;
const NUMBERS_AT_MOST: usize = 32;
const TEXT_AT_MOST: usize = 2_000;
const SAID_AT_MOST: usize = 16_000;

/// What an item's bytes are.
#[derive(Clone, Copy)]
enum Kind {
    /// A whole number of so many bytes, written from its lowest byte. Of
    /// no bytes: of 1, 2, 4 or 8, where the library has not said which.
    Number(usize),
    /// Text, as UTF-8.
    Text,
    /// Bytes shown as they are, in hex: a digest of 32, an id of 16.
    Bytes(usize),
    /// A number of so many bytes that stands for one of these.
    OneOf(usize, &'static [(u64, &'static str)]),
    /// Numbers of 8 bytes each, one after another.
    Numbers,
    /// Bytes that are counted and not shown.
    Counted,
}

type Names = &'static [(u16, &'static str, Kind)];

const DIGEST: Kind = Kind::Bytes(32);
const U16: Kind = Kind::Number(2);
const U32: Kind = Kind::Number(4);
const U64: Kind = Kind::Number(8);

/// The items of a header, after its fixed fields.
const IN_HEADER: Names = &[
    (0x0001, "by", Kind::Text),
    (0x0002, "model", DIGEST),
    (0x0003, "config", DIGEST),
    (0x0011, "tree_hash", DIGEST),
    (0x0012, "leaves", U32),
    (0x0020, "class", U16),
    (0x0021, "count", U32),
    (0x0022, "window_ns", U64),
    (0x0030, "witness_kind", Kind::Number(0)),
    (0x0031, "from_seq", Kind::Number(0)),
    (0x0032, "to_seq", Kind::Number(0)),
    (0x0033, "receipt", Kind::Counted),
    (0x0040, "shredded_key", U32),
    (0x0050, "head", DIGEST),
];

/// The items of the body of an event, and of a record of the safety kind.
const IN_EVENT: Names = &[
    (0x0002, "blob", DIGEST),
    // Tokens, for most events; for a guard on a loop of tool calls, how many times round.
    (0x0003, "count", U32),
    (0x0004, "detail", Kind::Text),
    (
        0x0005,
        "category",
        Kind::OneOf(
            2,
            &[
                (1, "guard_escalation"),
                (2, "self_check_failed"),
                (3, "anchor_anomaly"),
            ],
        ),
    ),
    (
        0x0006,
        "severity",
        Kind::OneOf(2, &[(1, "low"), (2, "medium"), (3, "high")]),
    ),
    (
        0x0007,
        "recoverable",
        Kind::OneOf(1, &[(0, "no"), (1, "yes")]),
    ),
    (0x0008, "of_seq", U64),
    (0x0009, "of_record", DIGEST),
    (0x000a, "operator", Kind::Bytes(16)),
    (
        0x000b,
        "disposition",
        Kind::OneOf(
            2,
            &[(0, "acknowledged"), (1, "dismissed"), (2, "escalated")],
        ),
    ),
    (0x000c, "tool", Kind::Text),
    (0x000d, "payload", DIGEST),
    (
        0x000e,
        "outcome",
        Kind::OneOf(
            2,
            &[
                (0, "ok"),
                (1, "error"),
                (2, "timeout"),
                (3, "cancelled"),
                (4, "unobserved"),
            ],
        ),
    ),
    (0x000f, "tools_offered", U16),
    (0x0010, "tools", DIGEST),
    (
        0x0011,
        "source",
        Kind::OneOf(
            2,
            &[
                (0, "parsed_from_wire"),
                (1, "reported_by_client"),
                (2, "derived_from_telemetry"),
            ],
        ),
    ),
    (0x0012, "segment_before", DIGEST),
    (0x0013, "segment", U32),
    (0x0014, "retention_s", U64),
    (0x0015, "root_before", DIGEST),
    (0x0016, "route", Kind::Text),
    (0x0017, "refused_empty", U32),
    (0x0018, "refused_wrong", U32),
    (0x0019, "accepted", U32),
    (0x001a, "rejected", U32),
    (0x001b, "payload_keyed", DIGEST),
    (0x001c, "payload_key", U32),
];

/// The items of the body of a record of counts over a window, as the
/// profile for inference has them. (The first two are every profile's;
/// under another profile the rest are something else.)
const IN_AGGREGATE: Names = &[
    (0x0001, "window_ns", U64),
    (0x0002, "samples", U32),
    (0x0003, "requests", U32),
    (0x0004, "tokens_prefill", U64),
    (0x0005, "tokens_decode", U64),
    (0x0006, "prefill_saved", U64),
    (0x0007, "sessions_open", U32),
];

/// The items of the body of a record that a key was destroyed.
const IN_SHRED: Names = &[
    (
        0x0001,
        "reason",
        Kind::OneOf(
            2,
            &[
                (0, "unspecified"),
                (1, "legal_erasure"),
                (2, "retention_expiry"),
                (3, "policy"),
            ],
        ),
    ),
    (0x0002, "of_seqs", Kind::Numbers),
    (0x0003, "detail", Kind::Text),
];

/// What an event is, by the number its body begins with.
fn event_name(kind: u64) -> Option<&'static str> {
    Some(match kind {
        1 => "MODEL_LOAD",
        2 => "MODEL_UNLOAD",
        3 => "KV_SAVE",
        4 => "KV_RESTORE",
        5 => "PREFIX_COPY",
        6 => "PREFIX_WARM",
        7 => "RECOVERY_TRUNCATED_TAIL",
        8 => "TOOL_CALL",
        9 => "TOOL_RESULT",
        10 => "TOOLS_OFFERED_NO_CALL",
        11 => "SEGMENT_CONTINUATION",
        12 => "WRITER_CLOSE",
        13 => "WRITER_OPEN",
        14 => "REPORTS_REFUSED",
        100 => "GUARD_PREFIX_RELEASE",
        101 => "GUARD_STATE_REJECT",
        102 => "INCIDENT_CANDIDATE",
        103 => "OVERSIGHT_ACK",
        104 => "GUARD_TOOL_LOOP_LIMIT",
        _ => return None,
    })
}

/// The items in some bytes, one after another, as far as they go: each its
/// number and its bytes. Nothing is kept of them: a great many take no more
/// room than a few.
struct Items<'a>(&'a [u8]);

impl<'a> Iterator for Items<'a> {
    /// An item; or, once, that what is left is not one.
    type Item = Option<(u16, &'a [u8])>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let found = self.0.split_at_checked(4).and_then(|(head, rest)| {
            let length = usize::from(u16::from_le_bytes([head[2], head[3]]));
            let (value, rest) = rest.split_at_checked(length)?;
            Some(((u16::from_le_bytes([head[0], head[1]]), value), rest))
        });
        match found {
            Some((item, rest)) => {
                self.0 = rest;
                Some(Some(item))
            }
            None => {
                self.0 = &[];
                Some(None)
            }
        }
    }
}

/// Whether some bytes are items from their beginning to their end.
fn are_items(bytes: &[u8]) -> bool {
    Items(bytes).all(|item| item.is_some())
}

/// A whole number written from its lowest byte: of so many bytes, or of 1, 2, 4 or 8 if of none.
fn number(bytes: &[u8], width: usize) -> Option<u64> {
    let fits = match width {
        0 => matches!(bytes.len(), 1 | 2 | 4 | 8),
        width => bytes.len() == width,
    };
    fits.then(|| {
        let mut whole = [0u8; 8];
        whole[..bytes.len()].copy_from_slice(bytes);
        u64::from_le_bytes(whole)
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// One item's bytes as text, by what kind they are said to be; or nothing, if they are not that.
fn value(kind: Kind, bytes: &[u8]) -> Option<String> {
    Some(match kind {
        Kind::Number(width) => number(bytes, width)?.to_string(),
        Kind::Text => {
            let text = std::str::from_utf8(bytes).ok()?;
            let mut end = text.len().min(TEXT_AT_MOST);
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            // In quotation marks, as JSON writes text: where it ends is then plain.
            let mut said = serde_json::Value::from(&text[..end]).to_string();
            if end < text.len() {
                let _ = write!(said, "... [{} bytes more, cut]", text.len() - end);
            }
            said
        }
        Kind::Bytes(length) => (bytes.len() == length).then(|| hex(bytes))?,
        Kind::OneOf(width, names) => {
            let which = number(bytes, width)?;
            match names.iter().find(|(known, _)| *known == which) {
                Some((_, name)) => (*name).to_string(),
                None => format!("{which} (not a value this knows)"),
            }
        }
        Kind::Numbers => {
            let each = bytes.chunks_exact(8);
            if !each.remainder().is_empty() {
                return None;
            }
            let all = each.len();
            let numbers: Vec<String> = each
                .take(NUMBERS_AT_MOST)
                .filter_map(|bytes| number(bytes, 8))
                .map(|n| n.to_string())
                .collect();
            let more = match all.saturating_sub(NUMBERS_AT_MOST) {
                0 => String::new(),
                more => format!(", ... {more} more"),
            };
            format!("[{}{more}]", numbers.join(", "))
        }
        Kind::Counted => format!("({} bytes)", bytes.len()),
    })
}

/// Items said one after another under what they are items of: each by its
/// name, or by its number if it has none here. Nothing is said where
/// there are none.
fn said(out: &mut String, of: &str, bytes: &[u8], names: Names, first_is_kind: bool) {
    let mut seen: Vec<u16> = Vec::new();
    let mut left = 0usize;
    for (at, item) in Items(bytes).enumerate() {
        let Some((tag, bytes)) = item else { break };
        // What an event is has been said already, before anything else of it.
        if first_is_kind && at == 0 {
            seen.push(tag);
            continue;
        }
        if seen.len() >= ITEMS_AT_MOST || out.len() > SAID_AT_MOST {
            left += 1;
            continue;
        }
        if seen.len() == usize::from(first_is_kind) {
            let _ = write!(out, " {of}:");
        }
        // There a second time: the library takes the first, and so should whoever reads this.
        let again = if seen.contains(&tag) { "(again)" } else { "" };
        seen.push(tag);
        let _ = match names.iter().find(|(known, _, _)| *known == tag) {
            Some((_, name, kind)) => match value(*kind, bytes) {
                Some(value) => write!(out, " {name}{again}={value}"),
                None => write!(
                    out,
                    " {name}{again}=? ({} bytes, not as it is to be)",
                    bytes.len()
                ),
            },
            // The number that says what an event is, anywhere but first.
            None if first_is_kind && tag == 0x0001 => {
                write!(out, " kind{again}=({} bytes)", bytes.len())
            }
            None => write!(out, " item_0x{tag:04x}{again}=({} bytes)", bytes.len()),
        };
    }
    if left > 0 {
        let _ = write!(out, " ... {left} item(s) more, not shown");
    }
}

/// Whether a record's header says its body is sealed under a key.
pub fn sealed(record: &Record) -> bool {
    record.header.get(KEY_ID).is_some_and(|key| key != [0; 4])
}

/// Whether a record is of the one format this reads.
pub fn known_format(record: &Record) -> bool {
    record.header.get(VERSION) == Some(&[1, 0])
}

/// Whether a record is one a run does not write and the library does: by
/// its type; or, for an event, by a body in clear that is items of which
/// the first says what the event is. An event whose body is neither that
/// nor a table is nobody's, and so is one that is sealed: the library as
/// it is here seals none.
pub fn is_of(record: &Record) -> bool {
    match record.record_type {
        crate::pala::EVENT => {
            let says = Items(&record.body)
                .next()
                .flatten()
                .is_some_and(|(tag, kind)| tag == 0x0001 && kind.len() == 2);
            known_format(record) && !sealed(record) && says && are_items(&record.body)
        }
        0x0010 | 0x0011 | 0x0020 | 0x0021 | 0x0030 | 0x0040 | 0x0050 | 0x0051 | 0x0060 => true,
        _ => false,
    }
}

/// Whether what a record of the library's kinds holds is read: of the
/// format this reads, items from end to end in its header and in its
/// body, and not sealed.
pub fn is_read(record: &Record) -> bool {
    known_format(record)
        && !sealed(record)
        && record.header.get(FIXED..).is_some_and(are_items)
        && are_items(&record.body)
}

/// Whether a record is the first of a later part of a journal that was cut into parts.
pub fn continues(record: &Record) -> bool {
    record.record_type == crate::pala::EVENT
        && is_of(record)
        && Items(&record.body).next().flatten().map(|(_, kind)| kind) == Some(&[11, 0])
}

/// What a record of the library's kinds says, on one line. `None` for a
/// record of a type that is none of them.
pub fn told(record: &Record) -> Option<String> {
    let what = match record.record_type {
        0x0010 => "SPAN_START",
        0x0011 => "SPAN_END",
        crate::pala::EVENT => "EVENT",
        0x0020 => "MERKLE",
        0x0021 => "AGGREGATE",
        0x0030 => "SHED",
        0x0040 => "SAFETY",
        0x0050 => "ANCHOR",
        0x0051 => "WITNESS",
        0x0060 => "KEY_SHRED",
        _ => return None,
    };
    let mut out = what.to_string();
    let header = &record.header;
    if !known_format(record) {
        let _ = write!(out, ": of a format this does not know: not read");
        return Some(out);
    }
    let Some(own) = header.get(FIXED..).filter(|own| are_items(own)) else {
        let _ = write!(
            out,
            ": a header whose items do not end where it does: not read"
        );
        return Some(out);
    };
    let body = &record.body;
    let event = matches!(record.record_type, crate::pala::EVENT | 0x0040);
    // Why the body is not read, if it is not.
    let unread = if sealed(record) {
        let key = header
            .get(KEY_ID)
            .and_then(|key| number(key, 4))
            .unwrap_or(0);
        let short = if body.len() < SEALED_AT_LEAST {
            ", and too short to be"
        } else {
            ""
        };
        Some(format!(
            "its header says the body of {} byte(s) is sealed under key {key}{short}: not read",
            body.len()
        ))
    } else if !are_items(body) {
        Some(format!(
            "a body of {} byte(s) whose items do not end where it does: not read",
            body.len()
        ))
    } else {
        None
    };
    // An event begins with what it is.
    let mut first_is_kind = false;
    if event && unread.is_none() {
        let first = Items(body).next().flatten();
        match first
            .filter(|(tag, kind)| *tag == 0x0001 && kind.len() == 2)
            .and_then(|(_, kind)| number(kind, 2))
        {
            Some(kind) => {
                first_is_kind = true;
                let _ = match event_name(kind) {
                    Some(name) => write!(out, " {name}"),
                    None => write!(out, " of kind {kind} (not one this knows)"),
                };
            }
            None => {
                let _ = write!(out, " that does not begin by saying what it is");
            }
        }
    }
    // A span is what holds a session's records together.
    for (name, at) in [("span", SPAN), ("parent", PARENT)] {
        if let Some(span) = header
            .get(at)
            .filter(|span| span.iter().any(|byte| *byte != 0))
        {
            let _ = write!(out, " {name}={}", hex(span));
        }
    }
    said(&mut out, "header", own, IN_HEADER, false);
    let names = match record.record_type {
        crate::pala::EVENT | 0x0040 => IN_EVENT,
        0x0021 => IN_AGGREGATE,
        0x0060 => IN_SHRED,
        _ => &[],
    };
    match unread {
        None => said(&mut out, "body", body, names, first_is_kind),
        Some(why) => {
            let _ = write!(out, ": {why}");
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(tag: u16, value: &[u8]) -> Vec<u8> {
        let mut out = tag.to_le_bytes().to_vec();
        out.extend((value.len() as u16).to_le_bytes());
        out.extend(value);
        out
    }

    fn record(record_type: u16, own: &[Vec<u8>], body: &[Vec<u8>]) -> Record {
        let mut header = vec![0u8; FIXED];
        header[VERSION].copy_from_slice(&[1, 0]);
        header.extend(own.concat());
        Record {
            offset: 0,
            record_type,
            seq: 1,
            monotonic_ns: 0,
            header,
            body: body.concat(),
        }
    }

    fn kind(kind: u16) -> Vec<u8> {
        item(0x0001, &kind.to_le_bytes())
    }

    fn says(record: &Record) -> String {
        told(record).unwrap()
    }

    /// Every item the profile has, by its number, with a value of the
    /// length the profile gives it, and what is said of it. Written out
    /// here a second time on purpose: the tables above are held to it.
    #[test]
    fn every_item_of_the_profile_is_said_by_its_name() {
        let (d, id) = ([7u8; 32], [1u8; 16]);
        let (d_hex, id_hex) = ("07".repeat(32), "01".repeat(16));
        let (u16_, u32_, u64_) = (3u16.to_le_bytes(), 3u32.to_le_bytes(), 3u64.to_le_bytes());
        let two = 2u16.to_le_bytes();
        let in_header: Vec<(u16, &[u8], String)> = vec![
            (0x0001, b"engine.native", "by=\"engine.native\"".into()),
            (0x0002, &d, format!("model={d_hex}")),
            (0x0003, &d, format!("config={d_hex}")),
            (0x0011, &d, format!("tree_hash={d_hex}")),
            (0x0012, &u32_, "leaves=3".into()),
            (0x0020, &u16_, "class=3".into()),
            (0x0021, &u32_, "count=3".into()),
            (0x0022, &u64_, "window_ns=3".into()),
            (0x0030, &u16_, "witness_kind=3".into()),
            (0x0031, &u64_, "from_seq=3".into()),
            (0x0032, &u64_, "to_seq=3".into()),
            (0x0033, &[9; 70], "receipt=(70 bytes)".into()),
            (0x0040, &u32_, "shredded_key=3".into()),
            (0x0050, &d, format!("head={d_hex}")),
        ];
        for (tag, bytes, said) in &in_header {
            let told = says(&record(0x0010, &[item(*tag, bytes)], &[]));
            assert_eq!(told, format!("SPAN_START header: {said}"), "0x{tag:04x}");
        }
        let in_event: Vec<(u16, &[u8], String)> = vec![
            (0x0002, &d, format!("blob={d_hex}")),
            (0x0003, &u32_, "count=3".into()),
            (0x0004, b"a note", "detail=\"a note\"".into()),
            (0x0005, &u16_, "category=anchor_anomaly".into()),
            (0x0006, &u16_, "severity=high".into()),
            (0x0007, &[1], "recoverable=yes".into()),
            (0x0008, &u64_, "of_seq=3".into()),
            (0x0009, &d, format!("of_record={d_hex}")),
            (0x000a, &id, format!("operator={id_hex}")),
            (0x000b, &two, "disposition=escalated".into()),
            (0x000c, b"search", "tool=\"search\"".into()),
            (0x000d, &d, format!("payload={d_hex}")),
            (0x000e, &u16_, "outcome=cancelled".into()),
            (0x000f, &u16_, "tools_offered=3".into()),
            (0x0010, &d, format!("tools={d_hex}")),
            (0x0011, &two, "source=derived_from_telemetry".into()),
            (0x0012, &d, format!("segment_before={d_hex}")),
            (0x0013, &u32_, "segment=3".into()),
            (0x0014, &u64_, "retention_s=3".into()),
            (0x0015, &d, format!("root_before={d_hex}")),
            (0x0016, b"route/x", "route=\"route/x\"".into()),
            (0x0017, &u32_, "refused_empty=3".into()),
            (0x0018, &u32_, "refused_wrong=3".into()),
            (0x0019, &u32_, "accepted=3".into()),
            (0x001a, &u32_, "rejected=3".into()),
            (0x001b, &d, format!("payload_keyed={d_hex}")),
            (0x001c, &u32_, "payload_key=3".into()),
        ];
        for (tag, bytes, said) in &in_event {
            // The same in an event and in a record of the safety kind.
            for (record_type, name) in [(0x0012, "EVENT"), (0x0040, "SAFETY")] {
                let told = says(&record(record_type, &[], &[kind(8), item(*tag, bytes)]));
                assert_eq!(
                    told,
                    format!("{name} TOOL_CALL body: {said}"),
                    "0x{tag:04x}"
                );
            }
        }
        let in_aggregate: Vec<(u16, &[u8], &str)> = vec![
            (0x0001, &u64_, "window_ns=3"),
            (0x0002, &u32_, "samples=3"),
            (0x0003, &u32_, "requests=3"),
            (0x0004, &u64_, "tokens_prefill=3"),
            (0x0005, &u64_, "tokens_decode=3"),
            (0x0006, &u64_, "prefill_saved=3"),
            (0x0007, &u32_, "sessions_open=3"),
        ];
        for (tag, bytes, said) in &in_aggregate {
            let told = says(&record(0x0021, &[], &[item(*tag, bytes)]));
            assert_eq!(told, format!("AGGREGATE body: {said}"), "0x{tag:04x}");
        }
        let mut seqs = 3u64.to_le_bytes().to_vec();
        seqs.extend(4u64.to_le_bytes());
        let in_shred: Vec<(u16, &[u8], &str)> = vec![
            (0x0001, &u16_, "reason=policy"),
            (0x0002, &seqs, "of_seqs=[3, 4]"),
            (0x0003, b"erase", "detail=\"erase\""),
        ];
        for (tag, bytes, said) in &in_shred {
            let told = says(&record(0x0060, &[], &[item(*tag, bytes)]));
            assert_eq!(told, format!("KEY_SHRED body: {said}"), "0x{tag:04x}");
        }
        // Each number that stands for a word, and each kind of event, and each type of record.
        let words: [(u16, usize, &[&str]); 7] = [
            (
                0x0005,
                2,
                &[
                    "0 (not a value this knows)",
                    "guard_escalation",
                    "self_check_failed",
                    "anchor_anomaly",
                ],
            ),
            (
                0x0006,
                2,
                &["0 (not a value this knows)", "low", "medium", "high"],
            ),
            (0x0007, 1, &["no", "yes", "2 (not a value this knows)"]),
            (
                0x000b,
                2,
                &[
                    "acknowledged",
                    "dismissed",
                    "escalated",
                    "3 (not a value this knows)",
                ],
            ),
            (
                0x000e,
                2,
                &[
                    "ok",
                    "error",
                    "timeout",
                    "cancelled",
                    "unobserved",
                    "5 (not a value this knows)",
                ],
            ),
            (
                0x0011,
                2,
                &[
                    "parsed_from_wire",
                    "reported_by_client",
                    "derived_from_telemetry",
                    "3 (not a value this knows)",
                ],
            ),
            (
                0x0001,
                2,
                &[
                    "unspecified",
                    "legal_erasure",
                    "retention_expiry",
                    "policy",
                    "4 (not a value this knows)",
                ],
            ),
        ];
        for (tag, width, names) in words {
            for (value, name) in names.iter().enumerate() {
                let bytes = &(value as u64).to_le_bytes()[..width];
                let told = match tag {
                    0x0001 => says(&record(0x0060, &[], &[item(tag, bytes)])),
                    _ => says(&record(0x0012, &[], &[kind(8), item(tag, bytes)])),
                };
                assert!(
                    told.ends_with(&format!("={name}")),
                    "0x{tag:04x} {value}: {told}"
                );
            }
        }
        let kinds = [
            (1, "MODEL_LOAD"),
            (2, "MODEL_UNLOAD"),
            (3, "KV_SAVE"),
            (4, "KV_RESTORE"),
            (5, "PREFIX_COPY"),
            (6, "PREFIX_WARM"),
            (7, "RECOVERY_TRUNCATED_TAIL"),
            (8, "TOOL_CALL"),
            (9, "TOOL_RESULT"),
            (10, "TOOLS_OFFERED_NO_CALL"),
            (11, "SEGMENT_CONTINUATION"),
            (12, "WRITER_CLOSE"),
            (13, "WRITER_OPEN"),
            (14, "REPORTS_REFUSED"),
            (100, "GUARD_PREFIX_RELEASE"),
            (101, "GUARD_STATE_REJECT"),
            (102, "INCIDENT_CANDIDATE"),
            (103, "OVERSIGHT_ACK"),
            (104, "GUARD_TOOL_LOOP_LIMIT"),
        ];
        for (number, name) in kinds {
            assert_eq!(
                says(&record(0x0012, &[], &[kind(number)])),
                format!("EVENT {name}")
            );
            assert_eq!(
                continues(&record(0x0012, &[], &[kind(number)])),
                number == 11
            );
        }
        for number in [0, 15, 99, 105, 65535] {
            let told = says(&record(0x0012, &[], &[kind(number)]));
            assert_eq!(told, format!("EVENT of kind {number} (not one this knows)"));
        }
        let types = [
            (0x0010, "SPAN_START"),
            (0x0011, "SPAN_END"),
            (0x0020, "MERKLE"),
            (0x0021, "AGGREGATE"),
            (0x0030, "SHED"),
            (0x0050, "ANCHOR"),
            (0x0051, "WITNESS"),
            (0x0060, "KEY_SHRED"),
        ];
        for (record_type, name) in types {
            let one = record(record_type, &[], &[]);
            assert!(is_of(&one), "{name}");
            assert_eq!(says(&one), name);
        }
        for record_type in [0x0001, 0x0002, 0x0013, 0x0031, 0x0061] {
            let one = record(record_type, &[], &[]);
            assert!(!is_of(&one) && told(&one).is_none(), "0x{record_type:04x}");
        }
    }

    #[test]
    fn a_record_is_told_with_its_spans_and_its_header_apart_from_its_body() {
        let by = item(0x0001, b"engine.native");
        let digest = [7u8; 32];
        let call = record(
            0x0012,
            std::slice::from_ref(&by),
            &[
                kind(8),
                item(0x000c, b"search"),
                item(0x000d, &digest),
                item(0x0004, "a \"note\"\nmore".as_bytes()),
                item(0x0011, &1u16.to_le_bytes()),
            ],
        );
        assert!(is_of(&call));
        assert_eq!(
            says(&call),
            format!(
                "EVENT TOOL_CALL header: by=\"engine.native\" body: tool=\"search\" payload={} detail=\"a \\\"note\\\"\\nmore\" source=reported_by_client",
                "07".repeat(32)
            )
        );
        let mut ack = record(
            0x0040,
            &[item(0x0001, b"scheduler")],
            &[kind(103), item(0x000b, &2u16.to_le_bytes())],
        );
        ack.header[SPAN].copy_from_slice(&[0xab; 16]);
        ack.header[PARENT].copy_from_slice(&[0xcd; 16]);
        assert_eq!(
            says(&ack),
            format!(
                "SAFETY OVERSIGHT_ACK span={} parent={} header: by=\"scheduler\" body: disposition=escalated",
                "ab".repeat(16),
                "cd".repeat(16)
            )
        );
        // The same name in the header and in the body is two things, and each is under its own.
        let counts = record(
            0x0021,
            &[item(0x0022, &1u64.to_le_bytes())],
            &[item(0x0001, &5u64.to_le_bytes())],
        );
        assert_eq!(
            says(&counts),
            "AGGREGATE header: window_ns=1 body: window_ns=5"
        );
        // An item that is there again is marked: the first is the one that counts.
        let twice = record(
            0x0012,
            &[by.clone(), item(0x0001, b"scheduler")],
            &[
                kind(9),
                item(0x000e, &1u16.to_le_bytes()),
                item(0x000e, &0u16.to_le_bytes()),
                item(0x0777, &[1]),
                item(0x0777, &[2]),
                kind(8),
            ],
        );
        assert_eq!(
            says(&twice),
            "EVENT TOOL_RESULT header: by=\"engine.native\" by(again)=\"scheduler\" body: outcome=error outcome(again)=ok item_0x0777=(1 bytes) item_0x0777(again)=(1 bytes) kind(again)=(2 bytes)"
        );
    }

    #[test]
    fn what_is_not_as_the_profile_has_it_is_said_and_nothing_is_guessed() {
        // An item this has no name for, and items not as long as the profile has them: a number that
        // would read as a word at another length is not read as one.
        let odd = record(
            0x0012,
            &[item(0x0999, b"abc"), item(0x0012, &9u64.to_le_bytes())],
            &[
                kind(8),
                item(0x000d, &[1; 31]),
                item(0x0003, &[1]),
                item(0x0005, &1u64.to_le_bytes()),
                item(0x0007, &1u16.to_le_bytes()),
                item(0x0008, &[9]),
                item(0x000e, &[0]),
            ],
        );
        assert_eq!(
            says(&odd),
            "EVENT TOOL_CALL header: item_0x0999=(3 bytes) leaves=? (8 bytes, not as it is to be) body: payload=? (31 bytes, not as it is to be) count=? (1 bytes, not as it is to be) category=? (8 bytes, not as it is to be) recoverable=? (2 bytes, not as it is to be) of_seq=? (1 bytes, not as it is to be) outcome=? (1 bytes, not as it is to be)"
        );
        // Where the library has not said how long, any length a number is written at; and no other.
        for (bytes, said) in [
            (&[2u8][..], "2"),
            (&[2, 0], "2"),
            (&[2, 0, 0, 0], "2"),
            (&[2; 8], "144680345676153346"),
            (&[2; 3], "? (3 bytes, not as it is to be)"),
        ] {
            let told = says(&record(0x0051, &[item(0x0031, bytes)], &[]));
            assert_eq!(told, format!("WITNESS header: from_seq={said}"));
        }
        // Text that is not text; numbers that are not whole.
        let untext = record(0x0012, &[], &[kind(8), item(0x000c, &[0xff, 0xfe])]);
        assert_eq!(
            says(&untext),
            "EVENT TOOL_CALL body: tool=? (2 bytes, not as it is to be)"
        );
        let unseqs = record(0x0060, &[], &[item(0x0002, &[0; 9])]);
        assert_eq!(
            says(&unseqs),
            "KEY_SHRED body: of_seqs=? (9 bytes, not as it is to be)"
        );
        // Items that do not end where the bytes do, in the body and in the header.
        let mut cut = record(0x0012, &[], &[kind(8), item(0x000c, b"search")]);
        cut.body.pop();
        assert!(!is_of(&cut));
        assert_eq!(
            says(&cut),
            "EVENT: a body of 15 byte(s) whose items do not end where it does: not read"
        );
        let mut torn = record(0x0010, &[item(0x0001, b"x")], &[]);
        torn.header.pop();
        assert_eq!(
            says(&torn),
            "SPAN_START: a header whose items do not end where it does: not read"
        );
        let short = Record {
            header: vec![0; 10],
            ..record(0x0010, &[], &[])
        };
        assert_eq!(
            says(&short),
            "SPAN_START: of a format this does not know: not read"
        );
        // A record of another format is not read as if it were of this one.
        let mut later = record(0x0012, &[], &[kind(8)]);
        later.header[VERSION].copy_from_slice(&[2, 0]);
        assert!(!is_of(&later));
        assert_eq!(
            says(&later),
            "EVENT: of a format this does not know: not read"
        );
        // A body the header says is sealed is not read, whatever it would read as; and it is not
        // an event as the library writes them.
        let mut sealed_one = record(0x0012, &[], &[kind(8), item(0x0004, &[b'x'; 30])]);
        sealed_one.header[KEY_ID].copy_from_slice(&3u32.to_le_bytes());
        assert!(sealed(&sealed_one) && !is_of(&sealed_one));
        assert_eq!(
            says(&sealed_one),
            "EVENT: its header says the body of 40 byte(s) is sealed under key 3: not read"
        );
        let mut too_short = record(0x0012, &[], &[kind(8)]);
        too_short.header[KEY_ID].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(
            says(&too_short),
            "EVENT: its header says the body of 6 byte(s) is sealed under key 3, and too short to be: not read"
        );
        // As short as a sealed body can be, and one byte less.
        for (length, short) in [(18, false), (17, true)] {
            let mut least = record(0x0012, &[], &[kind(8), item(0x0004, &vec![b'x'; length])]);
            least.header[KEY_ID].copy_from_slice(&3u32.to_le_bytes());
            assert_eq!(says(&least).contains("too short to be"), short, "{length}");
        }
        // An event that does not begin by saying what it is is nobody's; a run's is a table.
        let headless = record(0x0012, &[], &[item(0x000c, b"search")]);
        assert!(!is_of(&headless));
        assert_eq!(
            says(&headless),
            "EVENT that does not begin by saying what it is body: tool=\"search\""
        );
        let other_first = record(0x0012, &[], &[item(0x0003, &8u32.to_le_bytes())]);
        assert!(!is_of(&other_first));
        assert_eq!(
            says(&other_first),
            "EVENT that does not begin by saying what it is body: count=8"
        );
        let one_byte = record(0x0012, &[], &[item(0x0001, &[8])]);
        assert!(!is_of(&one_byte));
        assert_eq!(
            says(&one_byte),
            "EVENT that does not begin by saying what it is body: item_0x0001=(1 bytes)"
        );
        let table = Record {
            body: b"{\"kind\":\"x\"}".to_vec(),
            ..record(0x0012, &[], &[])
        };
        assert!(!is_of(&table));
        assert!(!is_of(&record(0x0012, &[], &[])));
    }

    #[test]
    fn no_more_of_a_record_is_taken_up_than_is_shown_of_it() {
        // A great many items: so many are said, and the rest counted.
        let many: Vec<Vec<u8>> = std::iter::once(kind(8))
            .chain((0..5000).map(|_| item(0x0777, &[])))
            .collect();
        let told = says(&record(0x0012, &[], &many));
        assert_eq!(
            told.matches("item_0x0777").count(),
            ITEMS_AT_MOST - 1,
            "{}",
            told.len()
        );
        assert!(
            told.ends_with(&format!(
                " ... {} item(s) more, not shown",
                5000 - (ITEMS_AT_MOST - 1)
            )),
            "{}",
            &told[told.len() - 60..]
        );
        // A long text and a long list of numbers: so much of each.
        let long = record(
            0x0012,
            &[],
            &[kind(8), item(0x0004, "ю".repeat(30_000).as_bytes())],
        );
        let told = says(&long);
        assert!(told.len() < 2 * TEXT_AT_MOST + 200, "{}", told.len());
        assert!(
            told.ends_with(&format!(
                "ю\"... [{} bytes more, cut]",
                60_000 - TEXT_AT_MOST
            )),
            "{}",
            &told[told.len() - 60..]
        );
        let numbers: Vec<u8> = (0..8000u64).flat_map(u64::to_le_bytes).collect();
        let told = says(&record(0x0060, &[], &[item(0x0002, &numbers)]));
        assert!(
            told.starts_with("KEY_SHRED body: of_seqs=[0, 1, 2, "),
            "{told}"
        );
        assert!(
            told.ends_with(&format!("31, ... {} more]", 8000 - NUMBERS_AT_MOST)),
            "{told}"
        );
        // And of what is said of one record, so much: items as long as items can be.
        let wide: Vec<Vec<u8>> = std::iter::once(kind(8))
            .chain((0..60).map(|_| item(0x0004, &[b'x'; 60_000])))
            .collect();
        let told = says(&record(0x0012, &[], &wide));
        assert!(
            told.len() < SAID_AT_MOST + 2 * TEXT_AT_MOST + 200,
            "{}",
            told.len()
        );
        assert!(told.contains("item(s) more, not shown"));
        // Nothing at all, and what is not an item.
        assert!(are_items(&[]) && !are_items(&[1, 0, 0]) && !are_items(&[1, 0, 5, 0, 1]));
        assert_eq!(number(&[], 0), None);
        assert_eq!(number(&[1, 2, 3], 0), None);
        assert_eq!(number(&[1, 0], 4), None);
        assert_eq!(number(&[0xff; 8], 8), Some(u64::MAX));
    }
}
