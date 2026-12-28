//! A line of what `pscript-run` prints, as what it is.
//!
//! A run prints what it records, a line a record: the record's kind, a
//! space, and its body as JSON. Before the first and after the last it
//! says other things in words (what it is confined by, which file it took
//! in, how it ended). The window shows both, and tells them apart here.

use serde_json::Value;

/// A line a run printed.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Line {
    /// A record: its kind and its body.
    Event { kind: String, body: Value },
    /// Something said in words on standard output.
    Said { text: String },
    /// Something said on standard error.
    Complaint { text: String },
}

/// The longest line shown whole. A record's body is kept whole whatever its
/// length; words longer than this are cut.
pub const SHOWN_AT_MOST: usize = 2000;

/// Whether these letters are the kind of a record: small letters and `_`,
/// beginning with a letter.
fn is_kind(text: &str) -> bool {
    let mut letters = text.chars();
    letters.next().is_some_and(|c| c.is_ascii_lowercase())
        && letters.all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit())
}

/// A line of standard output, as what it is.
pub fn read(line: &str) -> Line {
    let line = line.trim_end_matches(['\r', '\n']);
    if let Some((kind, body)) = line.split_once(' ') {
        if is_kind(kind) && body.starts_with('{') {
            if let Ok(body @ Value::Object(_)) = serde_json::from_str::<Value>(body) {
                return Line::Event {
                    kind: kind.to_string(),
                    body,
                };
            }
        }
    }
    Line::Said {
        text: crate::shown(line, SHOWN_AT_MOST),
    }
}

/// A line of standard error.
pub fn complaint(line: &str) -> Line {
    Line::Complaint {
        text: crate::shown(line, SHOWN_AT_MOST),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_record_is_its_kind_and_its_body() {
        assert_eq!(
            read("message {\"from\":\"ear\",\"to\":\"writer\"}\n"),
            Line::Event {
                kind: "message".into(),
                body: json!({"from": "ear", "to": "writer"})
            }
        );
        assert_eq!(
            read("run_ended {}\r\n"),
            Line::Event {
                kind: "run_ended".into(),
                body: json!({})
            }
        );
    }

    #[test]
    fn what_is_said_in_words_is_not_taken_for_a_record() {
        for words in [
            "taken in: talk.wav, for \"ear\"",
            "run: policy 8bae, 2 actor(s)",
            "ended: every actor's process has ended",
            "limits, on each process: {none}",
            "message [1, 2]",
            "message {not json}",
            "Message {\"a\":1}",
            "_x {\"a\":1}",
            "message  {\"a\":1}",
            "message",
            "",
        ] {
            assert_eq!(
                read(words),
                Line::Said {
                    text: words.to_string()
                },
                "{words}"
            );
        }
    }

    #[test]
    fn words_are_shown_without_what_moves_a_cursor_and_no_longer_than_they_may_be() {
        assert_eq!(
            read("a\u{1b}[31mb\u{7}"),
            Line::Said {
                text: "a [31mb".into()
            }
        );
        let long = "x".repeat(SHOWN_AT_MOST + 10);
        let Line::Said { text } = read(&long) else {
            panic!()
        };
        assert_eq!(text.chars().count(), SHOWN_AT_MOST + 1);
        assert!(text.ends_with('…'));
        assert_eq!(
            complaint("pscript-run: no\n"),
            Line::Complaint {
                text: "pscript-run: no".into()
            }
        );
        // A record's body is kept whole however long it is.
        let body = format!("thing_kept {{\"name\":\"{}\"}}", "y".repeat(5000));
        assert!(matches!(read(&body), Line::Event { .. }));
    }
}
