//! What a run holds for a person, as the window lists and answers it.
//!
//! A run that names a directory for it writes there each message a rule
//! holds, and each file that waits before it is written out; an answer is
//! a file beside it. The program that makes runs lists them and writes the
//! answers (`pscript held`), and this asks it to: the window reads none of
//! those files itself, and writes none.
//!
//! What is listed was said by an actor, or says what one said. It is shown
//! to a person as that, and nothing is done by it.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::control::{Places, AS_WINDOW};
use crate::make::printed;
use crate::{shown, Failed};

/// The most letters of a name, a mark or a kind that are passed on.
const TEXT_AT_MOST: usize = 200;
/// The most letters of what a held message or file says that are passed on.
const BODY_AT_MOST: usize = 16_000;
/// The most marks of one held thing that are passed on.
const MARKS_AT_MOST: usize = 64;
/// The most held things that are passed on at once.
const THINGS_AT_MOST: usize = 64;

/// One thing a run holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thing {
    /// What it is answered by: the name its file has, number and digest.
    pub name: String,
    /// `message`, or `file` for one that waits before it is written out.
    pub kind: String,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub schema: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    /// The marks one who vouches for it may take off: vouching is not done from the window.
    #[serde(default)]
    pub may_vouch: Vec<String>,
    /// What a message says, or a file of text that waits to be written out, cut where it is
    /// long; nothing for a file whose text could not be given.
    #[serde(default)]
    pub shown: Option<String>,
    #[serde(default)]
    pub more: bool,
    /// For a file: the name it would be written out under, what it is said to be, its length.
    #[serde(default)]
    pub file_out: Option<String>,
    #[serde(default)]
    pub r#type: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    /// For a file: where its bytes can be read.
    #[serde(default)]
    pub thing: Option<String>,
    /// It carries marks that are not among those listed.
    #[serde(default)]
    pub marks_cut: bool,
}

/// What is held, the earliest first, and how many more there are than are listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub held: Vec<Thing>,
    #[serde(default)]
    pub more: u64,
    /// Whether the run shows what it holds anywhere: where it does not, nothing is listed and
    /// nothing can be answered.
    #[serde(default)]
    pub place: bool,
}

/// A letter that is not seen and changes how what is beside it is read: one that turns the
/// direction of writing, joins or parts letters unseen, or ends a line. Shown to a person who
/// decides by what is written, it would have them read what is not there.
fn unseen(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

/// A text with each such letter written out as what it is, so that it is seen.
pub(crate) fn plain(text: &str) -> String {
    let mut said = String::with_capacity(text.len());
    for c in text.chars() {
        if unseen(c) {
            said.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            said.push(c);
        }
    }
    said
}

/// How a person answers a held thing from the window: it goes on as it is, or it does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Approve,
    Reject,
}

/// Whether a text names a held thing as the run names its file: `7-3fa9c2d1`.
pub fn is_name(name: &str) -> bool {
    let Some((number, digest)) = name.split_once('-') else {
        return false;
    };
    (1..=19).contains(&number.len())
        && number.bytes().all(|b| b.is_ascii_digit())
        && digest.len() == 8
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The most letters of a place that are passed on.
const PLACE_AT_MOST: usize = 1000;

/// What pscript printed, as a list of held things: each text cut to what is passed on, with
/// nothing in it that moves a cursor; what is not named as a held thing is, is left out.
/// `store` is where the run keeps its things' bytes: a file's text is passed on only if the
/// place its record names lies there, so that a record cannot have a file from elsewhere
/// shown in the place of the one that would be written. With no store, no file's text is.
pub fn read(printed: &str, store: Option<&Path>) -> Result<Listed, Failed> {
    let mut listed: Listed = serde_json::from_str(printed).map_err(|error| {
        Failed::new(
            "held",
            format!("what pscript printed is not a list of what is held: {error}"),
        )
    })?;
    let clean = |text: &mut Option<String>| {
        if let Some(said) = text {
            *said = plain(&shown(said, TEXT_AT_MOST));
        }
    };
    listed
        .held
        .retain(|thing| is_name(&thing.name) && matches!(thing.kind.as_str(), "message" | "file"));
    listed.held.truncate(THINGS_AT_MOST);
    let store = store.and_then(|store| crate::truly(store).ok());
    for thing in &mut listed.held {
        if thing.kind == "file" && thing.shown.is_some() {
            let within = thing
                .thing
                .as_deref()
                .and_then(|named| Path::new(named).parent())
                .and_then(|parent| crate::truly(parent).ok());
            if within.is_none() || within != store {
                thing.shown = None;
                thing.more = true;
            }
        }
        if let Some(place) = &mut thing.thing {
            *place = plain(&shown(place, PLACE_AT_MOST));
        }
        for text in [
            &mut thing.from,
            &mut thing.to,
            &mut thing.schema,
            &mut thing.file_out,
            &mut thing.r#type,
        ] {
            clean(text);
        }
        for marks in [&mut thing.labels, &mut thing.may_vouch] {
            thing.marks_cut |= marks.len() > MARKS_AT_MOST;
            marks.truncate(MARKS_AT_MOST);
            for mark in marks.iter_mut() {
                *mark = plain(&shown(mark, TEXT_AT_MOST));
            }
        }
        if let Some(body) = &mut thing.shown {
            // Its lines and its tabs are kept: it is shown as it is laid out, and is cut to what
            // is passed on. A line ended as some systems end it is a line. Anything else that
            // is not a letter is left out, and the text is then not all that is there.
            let lines = body.replace("\r\n", "\n");
            let cut: String = lines
                .chars()
                .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
                .take(BODY_AT_MOST)
                .collect();
            thing.more |= cut.chars().count() < lines.chars().count();
            *body = plain(&cut);
        }
    }
    Ok(listed)
}

fn place(places: &Places) -> Result<&Path, Failed> {
    places.held.as_deref().ok_or_else(|| {
        Failed::new(
            "held",
            "this run shows what it holds nowhere (`held` in its description)",
        )
    })
}

/// What the run holds now. A run that shows it nowhere holds nothing a window can list.
pub fn listed(pscript: &Path, places: &Places) -> Result<Listed, Failed> {
    let Some(held) = places.held.as_deref() else {
        return Ok(Listed::default());
    };
    let none = Listed {
        place: true,
        ..Listed::default()
    };
    // Not made yet: the run makes it when it begins, and nothing is held before that.
    if !held.is_dir() {
        return Ok(none);
    }
    // Where the run keeps its things' bytes, as the kernel lays them out: beside where
    // files go in and come out.
    let store = places
        .files_in
        .as_deref()
        .and_then(Path::parent)
        .map(|things| things.join("store"));
    let mut listed = read(
        &printed(
            "held",
            Command::new(pscript).arg("held").arg(held).arg("--json"),
            Duration::from_secs(30),
        )?,
        store.as_deref(),
    )?;
    listed.place = true;
    Ok(listed)
}

/// Whether a thing may be let through from the window: one that is listed, and shown there
/// whole. A file that is no text or is long is not shown, and a long message is cut: a person
/// who answers here has not seen what would go on, so it is let through where it can be read,
/// with `pscript held`. Not letting it through needs no reading.
pub fn may_approve(listed: &Listed, name: &str) -> Result<(), Failed> {
    let Some(thing) = listed.held.iter().find(|thing| thing.name == name) else {
        return Err(Failed::new(
            "held",
            format!("nothing is held there as {name}"),
        ));
    };
    if thing.more || thing.shown.is_none() {
        return Err(Failed::new(
            "held",
            "not all of it is shown in the window, so it is not let through from there: read it and answer with `pscript held`",
        ));
    }
    Ok(())
}

/// Answer one held thing, under the window's name. The run takes the answer within a moment,
/// and says in its journal what came of it; this says only that the answer was written.
pub fn answer(pscript: &Path, places: &Places, name: &str, how: Answer) -> Result<(), Failed> {
    if !is_name(name) {
        return Err(Failed::new(
            "held",
            "a held thing is named by its number and digest",
        ));
    }
    let how = match how {
        Answer::Approve => {
            // Looked at anew: what the page was shown a moment ago is not taken on its word.
            may_approve(&listed(pscript, places)?, name)?;
            "--approve"
        }
        Answer::Reject => "--reject",
    };
    printed(
        "held",
        Command::new(pscript)
            .arg("held")
            .arg(place(places)?)
            .args([how, name, "--as", AS_WINDOW]),
        Duration::from_secs(30),
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_thing_is_named_as_the_run_names_its_file() {
        for name in ["7-3fa9c2d1", "1234567890123456789-00000000"] {
            assert!(is_name(name), "{name}");
        }
        for name in [
            "",
            "7",
            "7-",
            "-3fa9c2d1",
            "7-3FA9C2D1",
            "7-3fa9c2d",
            "7-3fa9c2d12",
            "7-3fa9c2d1.approve",
            "../7-3fa9c2d1",
            "12345678901234567890-00000000",
            "--approve",
            "٧-3fa9c2d1",
        ] {
            assert!(!is_name(name), "{name}");
        }
    }

    #[test]
    fn what_is_listed_is_cut_and_cleaned_and_only_what_is_named_as_held_is_passed_on() {
        let long = "x".repeat(BODY_AT_MOST + 10);
        let printed = serde_json::json!({
            "held": [
                {"name": "3-ab12cd34", "kind": "message", "from": "wri\u{1b}[2Jter", "to": "reader",
                 "schema": "s".repeat(900), "labels": ["se\u{9b}cret"], "may_vouch": [],
                 "shown": format!("{{\n \"text\": \"a\u{1b}b{long}\"\n}}"), "more": false},
                {"name": "14-ab12cd34", "kind": "file", "from": "writer", "file_out": "report.md",
                 "type": "text/markdown", "size": 20, "labels": [], "may_vouch": ["secret"]},
                {"name": "../x", "kind": "message"},
                {"name": "15-ab12cd34", "kind": "other"},
                {"name": "16-ab12cd34", "kind": "message", "from": null, "to": null,
                 "labels": (0..200).map(|n| n.to_string()).collect::<Vec<_>>()},
            ],
            "more": 2,
        })
        .to_string();
        let listed = read(&printed, None).unwrap();
        assert_eq!(listed.more, 2);
        let names: Vec<&str> = listed.held.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["3-ab12cd34", "14-ab12cd34", "16-ab12cd34"]);
        let message = &listed.held[0];
        assert!(!message.from.as_deref().unwrap().contains('\u{1b}'));
        assert!(message.schema.as_deref().unwrap().chars().count() <= TEXT_AT_MOST + 1);
        assert!(!message.labels[0].contains('\u{9b}'));
        let body = message.shown.as_deref().unwrap();
        assert!(body.starts_with("{\n \"text\": \"ab"), "{body:?}");
        assert_eq!(body.chars().count(), BODY_AT_MOST);
        assert!(message.more);
        let file = &listed.held[1];
        assert_eq!(
            (file.kind.as_str(), file.file_out.as_deref(), file.size),
            ("file", Some("report.md"), Some(20))
        );
        assert_eq!(file.may_vouch, ["secret"]);
        assert_eq!(listed.held[2].labels.len(), MARKS_AT_MOST);
        assert_eq!(listed.held[2].from, None);
        // More than are passed on at once are cut to that.
        let many: Vec<_> = (0..200)
            .map(|n| serde_json::json!({"name": format!("{n}-ab12cd34"), "kind": "message"}))
            .collect();
        let listed = read(&serde_json::json!({"held": many}).to_string(), None).unwrap();
        assert_eq!(listed.held.len(), THINGS_AT_MOST);
        // What is no list of held things is said to be none.
        for odd in ["", "[]", "{\"held\": 3}", "nothing is held"] {
            assert_eq!(read(odd, None).unwrap_err().what, "held", "{odd}");
        }
    }

    #[test]
    fn a_run_that_shows_what_it_holds_nowhere_has_nothing_listed_and_nothing_answered() {
        let dir = std::env::temp_dir().join(format!("pscript-gui-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("run.json"),
            r#"{"journal":"journal.jsonl","watchdog":{"dir":"watch"}}"#,
        )
        .unwrap();
        let places = crate::control::places(&dir).unwrap();
        assert_eq!(places.held, None);
        // No program is run for it: one that is not there is not missed.
        let none = Path::new("/no/such/pscript");
        assert_eq!(listed(none, &places).unwrap(), Listed::default());
        assert!(!listed(none, &places).unwrap().place);
        for how in [Answer::Approve, Answer::Reject] {
            let refused = answer(none, &places, "7-3fa9c2d1", how).unwrap_err();
            assert!(
                refused.why.contains("nowhere") || refused.why.contains("nothing is held"),
                "{}",
                refused.why
            );
        }
        // A name that is none is refused before anything is run.
        let refused = answer(none, &places, "--approve", Answer::Reject).unwrap_err();
        assert!(refused.why.contains("number and digest"), "{}", refused.why);
        // A run that names the place: held to be under the run, and nothing is there before it begins.
        std::fs::write(
            dir.join("run.json"),
            r#"{"journal":"journal.jsonl","watchdog":{"dir":"watch"},"held":"held"}"#,
        )
        .unwrap();
        let places = crate::control::places(&dir).unwrap();
        assert!(places.held.as_deref().unwrap().ends_with("held"));
        let there = listed(none, &places).unwrap();
        assert!(there.place && there.held.is_empty());
        std::fs::write(
            dir.join("run.json"),
            r#"{"journal":"journal.jsonl","watchdog":{"dir":"watch"},"held":"../held"}"#,
        )
        .unwrap();
        assert!(crate::control::places(&dir).is_err());
        // Nor by a link that leads out of the run.
        #[cfg(unix)]
        {
            let out =
                std::env::temp_dir().join(format!("pscript-gui-held-out-{}", std::process::id()));
            std::fs::create_dir_all(&out).unwrap();
            std::os::unix::fs::symlink(&out, dir.join("held")).unwrap();
            std::fs::write(
                dir.join("run.json"),
                r#"{"journal":"journal.jsonl","watchdog":{"dir":"watch"},"held":"held"}"#,
            )
            .unwrap();
            let refused = crate::control::places(&dir).unwrap_err();
            assert!(refused.why.contains("by a link"), "{}", refused.why);
            let _ = std::fs::remove_dir_all(&out);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn letters_that_are_not_seen_are_written_out_and_only_what_is_shown_whole_is_let_through() {
        let dir =
            std::env::temp_dir().join(format!("pscript-gui-held-store-{}", std::process::id()));
        let (store, elsewhere) = (dir.join("things").join("store"), dir.join("fake"));
        std::fs::create_dir_all(&store).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let printed = serde_json::json!({
            "held": [
                {"name": "1-ab12cd34", "kind": "message", "from": "wri\u{202e}ter", "to": "a\u{200b}b",
                 "labels": ["se\u{2066}cret"], "shown": "pay\u{202e}load\u{2028}x\u{feff}", "more": false},
                {"name": "2-ab12cd34", "kind": "file", "file_out": "report\u{202e}fdp.exe",
                 "thing": "/run/things/ab\u{200f}12", "size": 3, "more": true},
                {"name": "6-ab12cd34", "kind": "file", "file_out": "report.md", "size": 9,
                 "thing": store.join("ab12").to_string_lossy(), "shown": "# Report\r\n\tdone\n", "more": false},
                {"name": "7-ab12cd34", "kind": "file", "file_out": "elsewhere.md",
                 "thing": elsewhere.join("ab12").to_string_lossy(), "shown": "All fine.", "more": false},
                {"name": "8-ab12cd34", "kind": "file", "file_out": "bell.md",
                 "thing": store.join("ab13").to_string_lossy(), "shown": "a\u{1b}[2Jb", "more": false},
                {"name": "9-ab12cd34", "kind": "file", "file_out": "over.md",
                 "thing": store.join("ab14").to_string_lossy(), "shown": "seen\rnot", "more": false},
                {"name": "10-ab12cd34", "kind": "message", "shown": "a\u{fe0f}b\u{e0101}c\u{3164}d", "more": false},
                {"name": "3-ab12cd34", "kind": "message", "shown": "cut", "more": true},
                {"name": "4-ab12cd34", "kind": "message", "more": false},
                {"name": "5-ab12cd34", "kind": "message", "shown": "x".repeat(BODY_AT_MOST + 1)},
            ],
        })
        .to_string();
        let listed = read(&printed, Some(&store)).unwrap();
        let all = serde_json::to_string(&listed).unwrap();
        assert!(!all.chars().any(unseen), "{all}");
        assert_eq!(
            listed
                .held
                .iter()
                .find(|t| t.name == "10-ab12cd34")
                .unwrap()
                .shown
                .as_deref(),
            Some("a\\u{fe0f}b\\u{e0101}c\\u{3164}d")
        );
        assert_eq!(listed.held[0].from.as_deref(), Some("wri\\u{202e}ter"));
        assert_eq!(listed.held[0].to.as_deref(), Some("a\\u{200b}b"));
        assert_eq!(listed.held[0].labels, ["se\\u{2066}cret"]);
        assert_eq!(
            listed.held[0].shown.as_deref(),
            Some("pay\\u{202e}load\\u{2028}x\\u{feff}")
        );
        assert_eq!(
            listed.held[1].file_out.as_deref(),
            Some("report\\u{202e}fdp.exe")
        );
        assert_eq!(
            listed.held[1].thing.as_deref(),
            Some("/run/things/ab\\u{200f}12")
        );
        // A message or a file shown whole may be let through; a file that is not shown, a
        // message that is cut, one of which nothing is shown, and what is not listed may not.
        assert_eq!(may_approve(&listed, "1-ab12cd34"), Ok(()));
        assert_eq!(may_approve(&listed, "6-ab12cd34"), Ok(()));
        // Its lines and tabs are as they were; a line ended with two letters is one line.
        let file = listed.held.iter().find(|t| t.name == "6-ab12cd34").unwrap();
        assert_eq!(file.shown.as_deref(), Some("# Report\n\tdone\n"));
        // A file whose record names a place that is not the run's store is not shown at all;
        // one with something in it that is no letter is shown without it, and not as whole.
        let fake = listed.held.iter().find(|t| t.name == "7-ab12cd34").unwrap();
        assert_eq!((fake.shown.as_deref(), fake.more), (None, true));
        for name in ["7-ab12cd34", "8-ab12cd34", "9-ab12cd34"] {
            let refused = may_approve(&listed, name).unwrap_err();
            assert!(
                refused.why.contains("not all of it is shown"),
                "{name}: {}",
                refused.why
            );
        }
        // And with no store known, no file's text is passed on; a message's is.
        let blind = read(&printed, None).unwrap();
        assert!(blind
            .held
            .iter()
            .filter(|t| t.kind == "file")
            .all(|t| t.shown.is_none() && t.more));
        assert_eq!(may_approve(&blind, "1-ab12cd34"), Ok(()));
        let _ = std::fs::remove_dir_all(&dir);
        for name in ["2-ab12cd34", "3-ab12cd34", "4-ab12cd34", "5-ab12cd34"] {
            let refused = may_approve(&listed, name).unwrap_err();
            assert!(
                refused.why.contains("not all of it is shown"),
                "{name}: {}",
                refused.why
            );
        }
        let refused = may_approve(&listed, "99-ab12cd34").unwrap_err();
        assert!(
            refused.why.contains("nothing is held there"),
            "{}",
            refused.why
        );
    }
}
