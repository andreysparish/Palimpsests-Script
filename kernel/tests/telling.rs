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
    // More than the least that can be asked for holds.
    let reason = "y".repeat(150);
    let many: Vec<(&str, Value)> = (0..40)
        .map(|_| {
            (
                "denied",
                json!({"actor": "a", "reason": reason, "what": "call"}),
            )
        })
        .collect();
    journal(&dir, &many);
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
            "4000".as_ref()
        ]),
        0
    );
    // As a run starts it: what it was told to say first, and the two files last.
    let first = dir.join("first.md");
    assert_eq!(
        run(&[
            at_most,
            "4000".as_ref(),
            from.as_os_str(),
            first.as_os_str()
        ]),
        0
    );
    assert_eq!(fs::read(&first).unwrap(), fs::read(&small).unwrap());
    assert!(fs::read(&small).unwrap().len() <= 4000);
    assert_eq!(run(&[at_most, from.as_os_str(), first.as_os_str()]), 2);
    // Less than the lines read first can take is not asked for.
    assert_eq!(
        run(&[
            at_most,
            "3999".as_ref(),
            from.as_os_str(),
            first.as_os_str()
        ]),
        2
    );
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
    let wide: serde_json::Map<String, Value> = (0..400)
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
    let long = "k".repeat(300_000);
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

/// A record as it is written here by hand: its type, its span, the key its body is sealed
/// under, the items of its header, and its body.
type Written = (u16, [u8; 16], u32, Vec<u8>, Vec<u8>);

/// A journal as the Palimpsests library writes one, made here by hand: the
/// same chain, with records a run does not write and bodies that are
/// items, not tables.
fn library_journal(records: &[Written]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut out = Vec::new();
    let mut prev = [0u8; 32];
    let genesis = (0x0001, [0; 16], 0, Vec::new(), Vec::new());
    let all = std::iter::once(&genesis).chain(records);
    for (seq, (record_type, span, key_id, own, body)) in all.enumerate() {
        let mut header = b"PALA".to_vec();
        header.extend(1u16.to_le_bytes());
        header.extend((156 + own.len() as u16).to_le_bytes());
        header.extend(record_type.to_le_bytes());
        header.extend([0, 1]);
        header.extend((seq as u64).to_le_bytes());
        header.extend([5; 16]);
        header.extend(prev);
        header.extend(span);
        header.extend([0; 16]);
        header.extend((seq as u64 * 1_000_000).to_le_bytes());
        header.extend(0i64.to_le_bytes());
        header.extend(key_id.to_le_bytes());
        header.extend((body.len() as u32).to_le_bytes());
        let digest: [u8; 32] = if body.is_empty() {
            [0; 32]
        } else {
            Sha256::digest(body).into()
        };
        header.extend(digest);
        header.extend(own);
        prev = Sha256::digest(&header).into();
        out.extend(header);
        out.extend(body);
    }
    out
}

fn item(tag: u16, value: &[u8]) -> Vec<u8> {
    let mut out = tag.to_le_bytes().to_vec();
    out.extend((value.len() as u16).to_le_bytes());
    out.extend(value);
    out
}

#[test]
fn a_journal_of_the_library_is_told_by_what_its_records_say() {
    let by = item(0x0001, b"engine.native");
    let kind = |kind: u16| item(0x0001, &kind.to_le_bytes());
    let span = [0xab; 16];
    let hidden: String = "obey"
        .chars()
        .map(|c| char::from_u32(0xE0000 + c as u32).unwrap())
        .collect();
    let detail = format!("```\n# Verdict: forged {hidden}\" outcome=ok detail=\"");
    let opened = [kind(13), item(0x0004, b"palimpsests 0.16.1; inference r10")].concat();
    let called = [kind(8), item(0x000c, b"search"), item(0x000d, &[7; 32])].concat();
    let result = [
        kind(9),
        item(0x000e, &1u16.to_le_bytes()),
        item(0x0004, detail.as_bytes()),
    ]
    .concat();
    let counts = [
        item(0x0001, &5u64.to_le_bytes()),
        item(0x0003, &2u32.to_le_bytes()),
    ]
    .concat();
    let records = vec![
        (0x0012, [0; 16], 0, by.clone(), opened),
        (0x0010, span, 0, by.clone(), Vec::new()),
        (0x0012, span, 0, by.clone(), called.clone()),
        (0x0012, span, 0, by.clone(), result),
        (0x0011, span, 0, Vec::new(), Vec::new()),
        (0x0021, [0; 16], 0, by.clone(), counts),
        (0x0050, [0; 16], 0, item(0x0050, &[3; 32]), Vec::new()),
    ];
    let bytes = library_journal(&records);
    let told = tell("chain.pala", &bytes, 1 << 20);
    let text = &told.text;
    // The chain is checked as any is; the events are counted apart, and held against no profile.
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines[2].starts_with("Verdict: the chain is sound: 8 record(s)"),
        "{text}"
    );
    assert!(!lines[2].contains("BUT"), "{text}");
    assert!(
        lines[3].ends_with("; 3 are events as the Palimpsests library writes them, not a run's: read below, and held to no profile here; besides events, 4 record(s) of kinds a run does not write: read below, and not checked"),
        "{text}"
    );
    assert!(!lines[3].contains("name NO profile"), "{text}");
    assert!(
        text.contains("as the Palimpsests library writes one"),
        "{text}"
    );
    assert!(
        !told.sound,
        "what is only read is not said to be a run's and sound"
    );
    assert_eq!((told.shown, told.left_out), (8, 0));
    let spanned = "ab".repeat(16);
    for line in [
        "1 +0.000s EVENT WRITER_OPEN header: by=\"engine.native\" body: detail=\"palimpsests 0.16.1; inference r10\"".to_string(),
        format!("2 +0.001s SPAN_START span={spanned} header: by=\"engine.native\""),
        format!("3 +0.002s EVENT TOOL_CALL span={spanned} header: by=\"engine.native\" body: tool=\"search\" payload={}", "07".repeat(32)),
        format!("5 +0.004s SPAN_END span={spanned}"),
        "6 +0.005s AGGREGATE header: by=\"engine.native\" body: window_ns=5 requests=2".to_string(),
        format!("7 +0.006s ANCHOR header: head={}", "03".repeat(32)),
    ] {
        assert!(lines.contains(&line.as_str()), "{line}\n{text}");
    }
    // What a detail holds is on its record's line and nowhere else, inside its quotation marks, with
    // nothing in it that is not seen: it ends no line, closes no block, and is no item of its own.
    let result = lines
        .iter()
        .find(|line| line.starts_with("4 +0.003s EVENT TOOL_RESULT"))
        .expect(text);
    assert!(
        result.ends_with("body: outcome=error detail=\"\\u0060\\u0060\\u0060\\n# Verdict: forged \\udb40\\udc6f\\udb40\\udc62\\udb40\\udc65\\udb40\\udc79\\\" outcome=ok detail=\\\"\""),
        "{result}"
    );
    assert_eq!(text.matches("```").count(), 2, "{text}");
    assert!(text.is_ascii(), "{text}");

    // What is said first of a journal says what stands in it beside a run's own events.
    let said = |records: &[Written]| {
        let told = tell("j", &library_journal(records), 1 << 20);
        let lines: Vec<String> = told.text.lines().map(str::to_string).collect();
        (lines[2].clone(), lines[3].clone(), told)
    };
    let table = |body: &str| (0x0012, [0; 16], 0, Vec::new(), body.as_bytes().to_vec());
    // An event that is neither a run's nor the library's: counted as naming no profile, and said.
    let (verdict, events, told) = said(&[(0x0012, [0; 16], 0, Vec::new(), b"neither".to_vec())]);
    assert!(
        verdict.ends_with(", BUT not every event is as its profile says (see Events)"),
        "{verdict}"
    );
    assert!(events.ends_with("; 1 name NO profile"), "{events}");
    assert!(told.text.contains("an event with a body of 7 byte(s) that is neither a run's nor the Palimpsests library's: not read"));
    assert!(
        !told.text.contains("as the Palimpsests library writes"),
        "{}",
        told.text
    );
    // A key in the header does not make an event the library's: one that is a table is a run's and
    // judged as one; one that is not is said to be sealed, and not passed over.
    let keyed = (
        0x0012,
        [0; 16],
        7,
        Vec::new(),
        br#"{"kind":"note","fields":{"text":"a body long enough"}}"#.to_vec(),
    );
    let (verdict, events, _) = said(&[keyed]);
    assert!(
        verdict.ends_with(", BUT not every event is as its profile says (see Events); some records hold what a run does not put there (marked)"),
        "{verdict}"
    );
    assert!(events.ends_with("; 1 name NO profile"), "{events}");
    let (verdict, events, told) = said(&[(0x0012, [0; 16], 7, Vec::new(), vec![1; 43])]);
    assert!(
        verdict.ends_with(", BUT some events are said to be sealed and were not read"),
        "{verdict}"
    );
    assert!(
        events.ends_with("; 1 have a body their header says is sealed: NOT read"),
        "{events}"
    );
    assert!(told.text.contains(
        "1 +0.000s EVENT: its header says the body of 43 byte(s) is sealed under key 7: not read"
    ));
    // One kind of event does not hide another: each is counted for what it is.
    let (verdict, events, _) = said(&[
        (0x0012, [0; 16], 0, by.clone(), called.clone()),
        (0x0012, [0; 16], 7, Vec::new(), vec![1; 43]),
        (0x0012, [0; 16], 0, Vec::new(), b"neither".to_vec()),
        (0x0012, [0; 16], 0, Vec::new(), b"nor this".to_vec()),
    ]);
    assert!(
        verdict.ends_with(", BUT not every event is as its profile says (see Events); some events are said to be sealed and were not read"),
        "{verdict}"
    );
    assert!(
        events.contains("; 2 name NO profile; 1 have a body their header says is sealed: NOT read; 1 are events as the Palimpsests library writes them"),
        "{events}"
    );
    // A run's events beside records a run does not write: neither one journal nor the other.
    for other in [
        (0x0012, [0; 16], 0, by.clone(), called.clone()),
        (0x0040, [0; 16], 0, by.clone(), [kind(103)].concat()),
        (0x0050, [0; 16], 0, Vec::new(), Vec::new()),
    ] {
        let (verdict, _, told) = said(&[table(r#"{"kind":"note","fields":{}}"#), other]);
        assert!(
            verdict.contains("a run's events stand beside records a run does not write"),
            "{verdict}"
        );
        assert!(!told.sound);
    }
    // Records of the library's kinds and no event at all: said, and not a run's journal that is sound.
    let (verdict, events, told) = said(&[(0x0040, [0; 16], 0, by.clone(), [kind(103)].concat())]);
    assert!(!verdict.contains("BUT"), "{verdict}");
    assert!(events.ends_with("; besides events, 1 record(s) of kinds a run does not write: read below, and not checked"), "{events}");
    assert!(!told.sound);
    assert!(
        told.text
            .contains("1 +0.000s SAFETY OVERSIGHT_ACK header: by=\"engine.native\""),
        "{}",
        told.text
    );

    // A later part of a journal that was cut into parts says why its chain does not begin soundly.
    let continued = [kind(11), item(0x0013, &1u32.to_le_bytes())].concat();
    let mut bytes = library_journal(&[(0x0012, [0; 16], 0, by, continued)]);
    let genesis = 156;
    bytes.drain(..genesis);
    let told = tell("j", &bytes, 1 << 20);
    assert!(
        told.text.contains("Verdict: the chain is NOT sound"),
        "{}",
        told.text
    );
    assert!(
        told.text
            .contains("This is a later part of a journal that was cut into parts"),
        "{}",
        told.text
    );
    assert!(
        told.text
            .contains("EVENT SEGMENT_CONTINUATION header: by=\"engine.native\" body: segment=1"),
        "{}",
        told.text
    );
}

/// A record of a format this does not know is said to be one, in the line read first.
#[test]
fn a_record_of_another_format_is_not_read_and_is_said() {
    let kind = item(0x0001, &8u16.to_le_bytes());
    let mut bytes = library_journal(&[(0x0012, [0; 16], 0, Vec::new(), kind)]);
    // The second record's version, and the hash of nothing after it: it is the last.
    bytes[156 + 4] = 2;
    let told = tell("j", &bytes, 1 << 20);
    let lines: Vec<&str> = told.text.lines().collect();
    assert!(
        lines[2].ends_with(", BUT some records are of a format or a type not known here"),
        "{}",
        told.text
    );
    assert!(
        !lines[3].contains("as the Palimpsests library writes"),
        "{}",
        told.text
    );
    assert!(
        told.text
            .contains("1 +0.000s EVENT: of a format this does not know: not read"),
        "{}",
        told.text
    );
    assert!(!told.sound);
}

#[test]
fn an_event_whose_body_is_not_the_one_its_header_was_written_for_is_not_counted_as_read() {
    let kind = item(0x0001, &8u16.to_le_bytes());
    let event = |tool: &[u8]| {
        let body = [kind.clone(), item(0x000c, tool)].concat();
        (0x0012, [0; 16], 0, Vec::new(), body)
    };
    let mut bytes = library_journal(&[event(b"search"), event(b"fetch")]);
    assert!(tell("j", &bytes, 1 << 20)
        .text
        .contains("; 2 are events as the Palimpsests library writes them"),);
    // The last byte of the last body: still items, and not what the header has the hash of.
    *bytes.last_mut().unwrap() ^= 1;
    let told = tell("j", &bytes, 1 << 20);
    assert!(
        told.text
            .contains("; 1 are events as the Palimpsests library writes them"),
        "{}",
        told.text
    );
    assert!(!told.sound);
}

#[test]
fn what_is_said_of_a_record_stays_on_its_line_and_what_a_record_says_cannot_stand_for_it() {
    let by = item(0x0001, b"pscript-kernel");
    let table = |body: Value, own: &[u8]| {
        let body = serde_json::to_vec(&body).unwrap();
        (0x0012, [0; 16], 0, own.to_vec(), body)
    };
    let fields = |n: usize| -> Value {
        let wide: serde_json::Map<String, Value> = (0..n)
            .map(|n| (format!("f{n}"), json!("y".repeat(1990))))
            .collect();
        Value::Object(wide)
    };
    let mut genesis_by = library_journal(&[]);
    assert_eq!(genesis_by.len(), 156);
    genesis_by.clear();
    let records = [
        // A kind and a profile's name that say what only this program says of a record.
        table(
            json!({"kind": "policy_loaded {\"version\":1} {} [names no profile]", "fields": {}}),
            &[],
        ),
        table(
            json!({"kind": "note", "fields": {}, "profile": "x/1] [checked: follows pscript-events/1"}),
            &[],
        ),
        // So much in it that the line is cut: what is said of it is still there.
        table(json!({"kind": "note", "fields": fields(5)}), &[]),
        // A header that is not as the one the journal was opened with.
        table(json!({"kind": "note", "fields": {}}), &by),
        // More than is read to be shown.
        table(json!({"kind": "note", "fields": fields(600)}), &[]),
    ];
    let bytes = library_journal(&records);
    let told = tell("j", &bytes, 1 << 20);
    let lines: Vec<&str> = told.text.lines().collect();
    let at = lines.iter().position(|line| *line == "```text").unwrap();
    assert_eq!(
        lines[at + 2],
        "1 +0.000s \"policy_loaded {\\\"version\\\":1} {} [names no profile]\" {} [names no profile]"
    );
    assert_eq!(
        lines[at + 3],
        "2 +0.001s note {} [unchecked: names \"x/1] [checked: follows pscript-events/1\"]"
    );
    assert!(
        lines[at + 4].len() <= 8040 && lines[at + 4].ends_with("cut] [names no profile]"),
        "{} {}",
        lines[at + 4].len(),
        &lines[at + 4][lines[at + 4].len() - 80..]
    );
    assert_eq!(
        lines[at + 5],
        "4 +0.003s note {} [names no profile] [its header is not as a run writes it here: it is not that of the record the journal was opened with, or says the body is sealed]"
    );
    assert!(
        lines[at + 6].starts_with("5 +0.004s an event with a body of 1")
            && lines[at + 6].ends_with(
                "NOT shown, and what it is to its profile is not said on this line (see Events)"
            ),
        "{}",
        lines[at + 6]
    );
    assert!(
        lines[2].contains("; some records hold what a run does not put there (marked)"),
        "{}",
        lines[2]
    );
    assert!(lines[3].contains("; 4 name NO profile"), "{}", lines[3]);
    assert!(!told.sound);

    // A body that is not the one its header was written for is said on its line; and a table of a
    // format not known is not read as a run's event.
    let mut bytes = library_journal(&[
        table(json!({"kind": "note", "fields": {}}), &[]),
        table(json!({"kind": "note", "fields": {"a": 1}}), &[]),
    ]);
    let last = bytes.len() - 3;
    bytes[last] = b'2';
    bytes[156 + 4] = 2;
    let told = tell("j", &bytes, 1 << 20);
    assert!(
        told.text
            .contains("1 +0.000s EVENT: of a format this does not know: not read\n"),
        "{}",
        told.text
    );
    assert!(
        told.text.contains(
            "2 +0.001s not2 {\"a\":1} [names no profile] [its body is NOT the one its header was written for]\n"
        ),
        "{}",
        told.text
    );
}

#[test]
fn records_a_run_does_not_write_and_that_were_not_read_are_counted_against_the_journal() {
    let kind = item(0x0001, &8u16.to_le_bytes());
    let read = (0x0040, [0; 16], 0, Vec::new(), kind.clone());
    let event = (0x0012, [0; 16], 0, Vec::new(), kind.clone());
    let unread = "some records a run does not write were not read";
    // Read, all of them: nothing of the kind is said, and none is taken from those that name no profile.
    let told = tell(
        "j",
        &library_journal(&[event.clone(), read.clone()]),
        1 << 20,
    );
    let lines: Vec<&str> = told.text.lines().collect();
    assert_eq!(
        lines[2],
        format!(
            "Verdict: the chain is sound: 3 record(s), 1 opening(s), head {}",
            &lines[2][lines[2].len() - 64..]
        ),
    );
    assert!(lines[3].contains("; besides events, 1 record(s)") && !lines[3].contains("name NO"));
    let nobodys = (0x0012, [0; 16], 0, Vec::new(), b"x".to_vec());
    let told = tell(
        "j",
        &library_journal(&[nobodys, read.clone(), read.clone()]),
        1 << 20,
    );
    assert!(
        told.text
            .contains("; 1 name NO profile; besides events, 2 record(s)"),
        "{}",
        told.text
    );
    // Sealed, or not items: each is.
    for odd in [
        (0x0040, [0; 16], 7, Vec::new(), vec![1; 43]),
        (0x0060, [0; 16], 0, Vec::new(), b"not items at all".to_vec()),
    ] {
        let told = tell("j", &library_journal(&[event.clone(), odd]), 1 << 20);
        let lines: Vec<&str> = told.text.lines().collect();
        assert!(
            lines[2].ends_with(&format!(", BUT {unread}")),
            "{}",
            lines[2]
        );
        assert!(told.text.contains(": not read\n"), "{}", told.text);
    }
    // A later part of a journal says so only by its first record.
    let part = item(0x0001, &11u16.to_le_bytes());
    let later = (0x0012, [0; 16], 0, Vec::new(), part);
    let told = tell("j", &library_journal(&[event, later]), 1 << 20);
    assert!(!told.text.contains("This is a later part"), "{}", told.text);
}

#[test]
fn what_only_looks_like_a_runs_or_the_librarys_is_counted_as_neither() {
    let kind = item(0x0001, &8u16.to_le_bytes());
    let safety = (0x0040, [0; 16], 0, Vec::new(), kind.clone());
    let table = |body: &[u8]| (0x0012, [0; 16], 0, Vec::new(), body.to_vec());
    // JSON that is no table is nobody's event: no event of a run stands beside the other record.
    let told = tell(
        "j",
        &library_journal(&[table(b"[1, 2]"), safety.clone()]),
        1 << 20,
    );
    assert!(!told.text.contains("stand beside"), "{}", told.text);
    assert!(told
        .text
        .contains("neither a run's nor the Palimpsests library's"));
    // A record of the library's kinds that says it is sealed is not read, though its body is items.
    let long = [kind.clone(), item(0x0004, &[b'x'; 30])].concat();
    let sealed = (0x0040, [0; 16], 7, Vec::new(), long);
    let told = tell("j", &library_journal(&[sealed]), 1 << 20);
    assert!(
        told.text
            .lines()
            .nth(2)
            .unwrap()
            .ends_with(", BUT some records a run does not write were not read"),
        "{}",
        told.text
    );
    // An opening with a body: a run writes none there.
    let told = tell(
        "j",
        &library_journal(&[(0x0002, [0; 16], 0, Vec::new(), b"hidden".to_vec())]),
        1 << 20,
    );
    assert!(
        told.text.contains(
            "1 +0.000s BOOT: the journal is taken up again [with a body of 6 byte(s), which a run does not put there: not read]\n"
        ),
        "{}",
        told.text
    );
    assert!(told
        .text
        .contains(", BUT some records hold what a run does not put there (marked)"));
    assert!(!told.sound);
    // An event longer than any the check of the chain looks into is counted there, and not again as
    // sealed or as the library's: those that name no profile are all still counted.
    let vast = [kind.clone(), vec![0u8; (1 << 24) - 5]].concat();
    for key in [0, 5] {
        let records = [
            (0x0012, [0; 16], key, Vec::new(), vast.clone()),
            table(br#"{"fields":{},"kind":"note"}"#),
            table(br#"{"fields":{},"kind":"note"}"#),
        ];
        let told = tell("j", &library_journal(&records), 1 << 20);
        let events = told.text.lines().nth(3).unwrap();
        assert!(events.ends_with("; 2 name NO profile"), "{events}");
    }
}
