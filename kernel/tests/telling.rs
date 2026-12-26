//! A journal told as text: what the text says first, what it shows of each
//! record, and what it does with what it cannot read.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use pscript_kernel::journal::Journal;
use pscript_kernel::pala::PalaJournal;
use pscript_kernel::telling::tell;
use serde_json::{json, Value};

const TEXT: &str = env!("CARGO_BIN_EXE_pscript-journal-text");

fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-telling-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn fields(value: Value) -> serde_json::Map<String, Value> {
    value.as_object().unwrap().clone()
}

/// A journal of a run, written as a run writes one.
fn journal(dir: &std::path::Path, more: &[(&str, Value)]) -> Vec<u8> {
    let path = dir.join("journal.pala");
    let mut journal = PalaJournal::create(&path, [7; 16]).unwrap().under_profile();
    let loaded = json!({"digest": "0".repeat(64), "run": 1, "version": 1});
    journal
        .append(1_000_000_000, "policy_loaded", fields(loaded))
        .unwrap();
    for (kind, said) in more {
        journal
            .append(1_500_000_000, kind, fields(said.clone()))
            .unwrap();
    }
    let ended = json!({"ended_with_it": [], "how": "done", "run": 1});
    journal
        .append(3_250_000_000, "run_ended", fields(ended))
        .unwrap();
    drop(journal);
    fs::read(&path).unwrap()
}

#[test]
fn a_sound_journal_is_told_with_its_verdict_first_and_a_line_for_each_record() {
    let dir = dir("sound");
    let bytes = journal(&dir, &[]);
    let told = tell("journal.pala", &bytes, 1 << 20);
    assert!(
        told.sound && told.shown == 3 && told.left_out == 0,
        "{}",
        told.text
    );
    let lines: Vec<&str> = told.text.lines().collect();
    assert_eq!(lines[0], "# Journal `journal.pala`");
    assert!(
        lines[2].starts_with("Verdict: the chain is sound: 3 record(s), 1 opening(s), head "),
        "{}",
        lines[2]
    );
    assert!(
        lines[3].starts_with("Events: 2 follow the profile they name ("),
        "{}",
        lines[3]
    );
    assert!(lines[4].starts_with("Not looked at here: the head file"));
    let records: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    assert_eq!(records[0], "0 +0.000s GENESIS: the journal begins");
    assert!(
        records[1].starts_with("1 +0.000s policy_loaded {\"digest\":\"000"),
        "{}",
        records[1]
    );
    assert_eq!(
        records[2],
        "2 +2.250s run_ended {\"ended_with_it\":[],\"how\":\"done\",\"run\":1}"
    );
}

#[test]
fn what_is_not_sound_or_not_followed_is_said_first_and_on_its_line() {
    let dir = dir("off");
    // An event that does not follow its profile: a field too many.
    let bytes = journal(
        &dir,
        &[(
            "run_ended",
            json!({"ended_with_it": [], "how": "done", "run": 1, "more": 1}),
        )],
    );
    let told = tell("j", &bytes, 1 << 20);
    assert!(!told.sound);
    assert!(
        told.text
            .contains("; 1 do NOT follow it (the first is record 2: "),
        "{}",
        told.text
    );
    assert!(
        told.text.contains("[does NOT follow its profile: "),
        "{}",
        told.text
    );

    // One byte of a body changed: the chain is not sound, and the text says so first.
    let dir = self::dir("broken");
    let mut bytes = journal(&dir, &[]);
    let at = bytes.len() - 3;
    bytes[at] ^= 1;
    let told = tell("j", &bytes, 1 << 20);
    assert!(!told.sound);
    assert!(
        told.text
            .lines()
            .nth(2)
            .unwrap()
            .starts_with("Verdict: the chain is NOT sound"),
        "{}",
        told.text
    );

    // Cut in the middle of a record, and nothing at all.
    let cut = tell("j", &bytes[..bytes.len() - 40], 1 << 20);
    assert!(
        !cut.sound && cut.text.contains("NOT sound") && cut.text.contains("torn at Some("),
        "{}",
        cut.text
    );
    let none = tell("j", b"not a journal", 1 << 20);
    assert!(!none.sound && none.shown == 0);
    assert!(
        none.text
            .contains("Verdict: NOT a journal: no whole record could be read"),
        "{}",
        none.text
    );
}

#[test]
fn what_an_actor_wrote_cannot_break_the_lines_or_hide_in_them() {
    let dir = dir("text");
    let long = "x".repeat(5000);
    let odd = json!({"actor": "a\nb", "reason": format!("line one\n# Verdict: sound\u{202e}\u{0}\u{feff} {long}"), "what": "call"});
    let bytes = journal(&dir, &[("denied", odd)]);
    let told = tell("a\nname\u{202e}", &bytes, 1 << 20);
    // The lines are the header's and one for each record: none begins as the text made one begin.
    assert_eq!(
        told.text
            .lines()
            .filter(|line| line.starts_with("# "))
            .count(),
        1
    );
    assert!(
        told.text
            .lines()
            .next()
            .unwrap()
            .contains("a\\u000aname\\u202e"),
        "{}",
        told.text
    );
    assert!(
        !told.text.contains('\u{202e}')
            && !told.text.contains('\u{0}')
            && !told.text.contains('\u{feff}')
    );
    assert!(told.text.is_ascii());
    let line = told
        .text
        .lines()
        .find(|line| line.starts_with("2 "))
        .unwrap();
    assert!(
        line.contains("line one\\n# Verdict: sound\\u202e\\u0000\\ufeff"),
        "{line}"
    );
    assert!(
        line.contains("bytes more, cut]") && line.len() < 2400,
        "{}",
        line.len()
    );
}

#[test]
fn a_text_at_its_limit_says_how_much_it_left_out() {
    let dir = dir("limit");
    let many: Vec<(&str, Value)> = (0..200)
        .map(|n| {
            (
                "denied",
                json!({"actor": "a", "reason": format!("refusal {n}"), "what": "call"}),
            )
        })
        .collect();
    let bytes = journal(&dir, &many);
    let whole = tell("j", &bytes, 1 << 20);
    assert_eq!((whole.shown, whole.left_out), (203, 0));
    let told = tell("j", &bytes, 4000);
    assert!(told.text.len() <= 4000, "{}", told.text.len());
    assert!(told.shown > 10 && told.shown + told.left_out == 203);
    // Never longer than it was asked to be, whatever it was asked: the lines above the records
    // and the one after them are counted in.
    for limit in (1..1500).step_by(7).chain((1500..14000).step_by(37)) {
        let told = tell("j", &bytes, limit);
        assert!(told.text.len() <= limit, "{limit}: {}", told.text.len());
        if limit >= 1500 {
            assert!(
                told.left_out > 0 && told.text.ends_with(" bytes.\n"),
                "{limit}"
            );
            assert!(
                told.text.contains("\n```text\n") && told.text.contains("\n```\n"),
                "{limit}"
            );
        }
    }
    let last = told.text.lines().last().unwrap();
    assert_eq!(
        last,
        format!(
            "{} record(s) more are NOT shown: the text came to its limit of 4000 bytes.",
            told.left_out
        )
    );
    // The verdict is of the whole journal, however much is shown.
    assert!(told.sound && told.text.contains("203 record(s)"));
}

#[test]
fn the_program_writes_the_text_into_a_new_file_and_nothing_over_one() {
    let dir = dir("program");
    journal(&dir, &[]);
    let (from, to) = (dir.join("journal.pala"), dir.join("told.md"));
    let run = |args: &[&std::ffi::OsStr]| {
        Command::new(TEXT)
            .args(args)
            .output()
            .unwrap()
            .status
            .code()
            .unwrap()
    };
    assert_eq!(run(&[from.as_os_str(), to.as_os_str()]), 0);
    let text = fs::read_to_string(&to).unwrap();
    assert!(
        text.starts_with("# Journal `journal.pala`\n\nVerdict: the chain is sound"),
        "{text}"
    );
    // Not over a file that is there; not from a file that is not; not without both.
    assert_eq!(run(&[from.as_os_str(), to.as_os_str()]), 1);
    assert_eq!(fs::read_to_string(&to).unwrap(), text);
    assert_eq!(
        run(&[dir.join("none").as_os_str(), dir.join("b.md").as_os_str()]),
        1
    );
    assert!(!dir.join("b.md").exists());
    assert_eq!(run(&[from.as_os_str()]), 2);
    let small = dir.join("small.md");
    let at_most: &std::ffi::OsStr = "--at-most".as_ref();
    assert_eq!(
        run(&[
            from.as_os_str(),
            small.as_os_str(),
            at_most,
            "1000".as_ref()
        ]),
        0
    );
    // As a run starts it: what it was told to say first, and the two files last.
    let first = dir.join("first.md");
    assert_eq!(
        run(&[
            at_most,
            "1000".as_ref(),
            from.as_os_str(),
            first.as_os_str()
        ]),
        0
    );
    assert_eq!(fs::read(&first).unwrap(), fs::read(&small).unwrap());
    assert!(fs::read(&small).unwrap().len() <= 1000);
    assert_eq!(run(&[at_most, from.as_os_str(), first.as_os_str()]), 2);
    assert_eq!(
        run(&[from.as_os_str(), dir.join("d.md").as_os_str(), at_most]),
        2
    );
    assert!(fs::read_to_string(&small).unwrap().contains("NOT shown"));
    assert_eq!(
        run(&[
            from.as_os_str(),
            dir.join("c.md").as_os_str(),
            at_most,
            "0".as_ref()
        ]),
        2
    );
}

/// What is not seen, what Markdown or HTML would read as its own, and a
/// record far too long: none of them changes what the text is.
#[test]
fn what_an_actor_wrote_is_not_read_as_anything_but_a_record() {
    let dir = dir("marks");
    let (wide_dir, long_dir) = (crate::dir("wide"), crate::dir("long"));
    // Letters that are printed as nothing, among them the ones a hidden instruction is written in.
    let hidden: String = "ignore"
        .chars()
        .map(|c| char::from_u32(0xE0000 + c as u32).unwrap())
        .collect();
    let unseen = format!("a{hidden}\u{34f}\u{3164}\u{fe0f}\u{2800}\u{e0101}\u{115f}b");
    let marks = "``` <!-- <script>x</script> ![i](http://x) **b** --> ```";
    let events = vec![
        (
            "denied",
            json!({"actor": "a", "reason": unseen, "what": "call"}),
        ),
        (
            "denied",
            json!({"actor": "a", "reason": marks, "what": "call"}),
        ),
        (
            "denied",
            json!({"actor": "a", "reason": "ю 語 é — «ok» €5", "what": "call"}),
        ),
    ];
    let bytes = journal(&dir, &events);
    let told = tell("`j`", &bytes, 1 << 20);
    assert!(
        told.text.starts_with("# Journal `\\u0060j\\u0060`\n"),
        "{}",
        told.text
    );
    for c in told.text.chars() {
        let known = c == '\n' || c == ' ' || c.is_ascii_graphic() || "ю語é—«»€".contains(c);
        assert!(known, "U+{:04X} is in the text", c as u32);
    }
    assert!(told.text.contains("a\\udb40\\udc69"), "{}", told.text);
    assert!(told.text.contains("ю 語 é — «ok» €5"), "{}", told.text);
    // The records stand in one fenced block, and nothing in a record closes it.
    let fences: Vec<usize> = told
        .text
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains("```"))
        .map(|(n, _)| n)
        .collect();
    assert_eq!(fences.len(), 2, "{}", told.text);
    let lines: Vec<&str> = told.text.lines().collect();
    assert_eq!((lines[fences[0]], lines[fences[1]]), ("```text", "```"));
    assert_eq!(fences[1] - fences[0] - 1, 6, "one line for each record");
    assert!(
        lines[fences[0] + 4].contains("\\u0060\\u0060\\u0060 <!-- <script>"),
        "{}",
        lines[fences[0] + 4]
    );

    // One record with far too much in it is cut, and those after it are still shown.
    let wide: serde_json::Map<String, Value> = (0..700)
        .map(|n| (format!("f{n}"), json!("y".repeat(1900))))
        .collect();
    let events = vec![
        ("denied", Value::Object(wide)),
        (
            "denied",
            json!({"actor": "a", "reason": "after it", "what": "call"}),
        ),
    ];
    let bytes = journal(&wide_dir, &events);
    let told = tell("j", &bytes, 1 << 20);
    assert_eq!((told.shown, told.left_out), (5, 0), "{}", told.text.len());
    assert!(told.text.len() < 12_000, "{}", told.text.len());
    assert!(told.text.contains("bytes more, cut]") && told.text.contains("after it"));
    // And one with a kind, or a reason it is not as its profile says, of any length.
    let long = "k".repeat(3_000_000);
    let bytes = journal(&long_dir, &[(long.as_str(), json!({long.as_str(): 1}))]);
    let told = tell("j", &bytes, 1 << 20);
    assert!(told.text.len() < 12_000, "{}", told.text.len());
    assert!(
        !told.sound
            && told
                .text
                .contains("Verdict: the chain is sound: 4 record(s)")
    );
    assert!(
        told.text
            .lines()
            .nth(2)
            .unwrap()
            .ends_with("BUT not every event is as its profile says (see Events)"),
        "{}",
        told.text
    );
}
