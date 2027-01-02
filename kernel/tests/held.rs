//! What a rule holds for an operator is shown in a directory while the run
//! goes on, and answered there with a file.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-held-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    if cfg!(windows) {
        path
    } else {
        path.canonicalize().unwrap()
    }
}

/// A writer whose reports are held, and a reader that waits for one.
fn described(dir: &Path, held: Option<&str>) -> Value {
    let actor = |id: &str, steps: Value, ports: Value| {
        let own = dir.join(format!("{id}-own"));
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("steps.json"), steps.to_string()).unwrap();
        json!({
            "manifest": {"actor": {"id": id, "class": "deliberative"}, "ports": ports},
            "program": STUB,
            "args": [format!("{id}-own/steps.json"), format!("{id}-own/answers.json")],
            "writes": [format!("{id}-own")],
        })
    };
    let report = |text: &str| json!({"op": "send", "to": "reader", "schema": "report/1", "body": {"text": text}});
    let mut run = json!({
        "policy": {
            "version": 1,
            "schema": {"report/1": {"text": "str"}},
            "allow": {"message": [{"from": "writer", "to": "reader", "schema": "report/1", "hold": true}]},
        },
        "actors": [
            actor("writer", json!([
                    report("one"),
                    report("two\u{1b}[2J\nthree\u{9b}\u{202e}"),
                    report("four"),
                    report("five"),
                    report("six")
                ]), json!({"out": {"r": "report/1"}})),
            actor("reader", json!([{"stub": "until", "request": {"op": "recv"}}]), json!({"in": {"r": "report/1"}})),
        ],
        "journal": "journal.pala",
        "confine": "none",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
    });
    if let Some(held) = held {
        run["held"] = json!(held);
    }
    run
}

fn begin(dir: &Path, run: &Value) -> std::process::Child {
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    Command::new(RUN)
        .arg(&file)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap()
}

/// The files of held messages that are shown, in the order of their holds.
fn shown(held: &Path) -> Vec<String> {
    let mut stems: Vec<String> = fs::read_dir(held)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|end| end == "json"))
                .filter(|path| {
                    let name = path.file_name().and_then(|name| name.to_str());
                    name.is_some_and(|name| name.starts_with(|c: char| c.is_ascii_digit()))
                })
                .filter_map(|path| {
                    path.file_stem()
                        .and_then(|stem| stem.to_str())
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    stems.sort_by_key(|stem| stem.split('-').next().and_then(|n| n.parse::<i64>().ok()));
    stems
}

fn wait_for(what: impl Fn() -> bool, said: &str) {
    let began = Instant::now();
    while !what() {
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "waited in vain for {said}"
        );
        sleep(Duration::from_millis(50));
    }
}

#[test]
fn an_operator_answers_what_is_held_with_a_file_while_the_run_goes_on() {
    let dir = dir("answers");
    let held = dir.join("held");
    // Left from a run before: an answer that would answer nothing rightly now, and a message's file.
    fs::create_dir_all(&held).unwrap();
    fs::write(held.join("0-00000000.approve"), "someone\n").unwrap();
    fs::write(held.join("7-12345678.json"), "{}").unwrap();
    // What is not of this program's naming is the operator's own, whatever its ending.
    let own = [
        "notes.txt",
        "package.json",
        "keep.tmp",
        "x.approve",
        "n-1234567.json",
    ];
    for name in own {
        fs::write(held.join(name), "the operator's own").unwrap();
    }
    let run = begin(&dir, &described(&dir, Some("held")));
    wait_for(|| shown(&held).len() == 5, "five held messages");
    let stems = shown(&held);
    assert!(!held.join("0-00000000.approve").exists() && !held.join("7-12345678.json").exists());
    assert!(own.iter().all(|name| held.join(name).exists()));
    // What is shown is the message: who, to whom, and what it holds, with nothing in it that is a line of its own.
    let text = fs::read_to_string(held.join(format!("{}.json", stems[1]))).unwrap();
    let first: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (
            &first["from"],
            &first["to"],
            &first["schema"],
            &first["body"]["text"]
        ),
        (
            &json!("writer"),
            &json!("reader"),
            &json!("report/1"),
            &json!("two\u{1b}[2J\nthree\u{9b}\u{202e}")
        )
    );
    assert!(
        stems[1].ends_with(&first["digest"].as_str().unwrap()[..8]),
        "{stems:?}"
    );
    assert!(text.ends_with("}\n"), "{text}");
    // Plain letters only, and who sent it before what the sender wrote.
    assert!(
        text.bytes()
            .all(|b| b == b'\n' || (b' '..=b'~').contains(&b)),
        "{text}"
    );
    assert!(
        text.find("\"from\"").unwrap() < text.find("\"body\"").unwrap(),
        "{text}"
    );
    // The second is rejected, by a file as Windows writes text; the third is answered wrongly, and stays.
    let wide: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain("op-2\r\n".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    fs::write(held.join(format!("{}.reject", stems[1])), wide).unwrap();
    // A name with more after it than an answer can be long is not read as one.
    let long = format!("andrii\n{}", " ".repeat(2000));
    fs::write(held.join(format!("{}.approve", stems[2])), long).unwrap();
    // Answered both ways at once, a message is answered neither way; and what is no file answers nothing.
    fs::write(held.join(format!("{}.approve", stems[3])), "andrii\n").unwrap();
    fs::write(held.join(format!("{}.reject", stems[3])), "op-2\n").unwrap();
    fs::create_dir(held.join(format!("{}.reject", stems[4]))).unwrap();
    // An answer to a message of another digest, or to none, answers nothing.
    let other = format!("{}-ffffffff.approve", stems[0].split('-').next().unwrap());
    fs::write(held.join(&other), "andrii\n").unwrap();
    wait_for(
        || !held.join(format!("{}.json", stems[1])).exists(),
        "the rejection",
    );
    assert!(held.join(format!("{}.json", stems[0])).exists());
    assert!(held.join(&other).exists() && held.join(format!("{}.approve", stems[2])).exists());
    // The first is approved: the reader has it, and with that the run ends.
    // An answer is not read while it is being written: empty for a while, it is no answer yet, and
    // nothing is said of it.
    let answer = held.join(format!("{}.approve", stems[0]));
    fs::write(&answer, "").unwrap();
    sleep(Duration::from_millis(100));
    fs::write(&answer, "andrii").unwrap();
    // Its time is not asked of the clock, which may have gone back since it was written.
    let ahead = std::time::SystemTime::now() + Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&answer)
        .and_then(|file| file.set_modified(ahead))
        .unwrap();
    let done = run.wait_with_output().unwrap();
    let said = String::from_utf8(done.stdout).unwrap();
    assert_eq!(done.status.code(), Some(0), "{said}");
    let hold = |stem: &str| stem.split('-').next().unwrap().to_string();
    for line in [
        "held: 2 file(s) of a run before removed from ".to_string(),
        "held: what a rule holds for an operator is shown in ".to_string(),
        format!(
            "held: {}.json, a message from \"writer\" to \"reader\" (report/1), carrying []",
            stems[0]
        ),
        format!("held: {} rejected by \"op-2\"", stems[1]),
        format!("held: {} approved by \"andrii\"", stems[0]),
        format!("held: {other} answers no message that is held: left as it is"),
        format!(
            "held: {}.approve does not hold a name to answer under",
            stems[2]
        ),
        format!(
            "held: {} is answered both ways at once: neither is taken",
            stems[3]
        ),
        format!("held: {}.reject is not a file", stems[4]),
        "held: the actors' processes are not confined: one that writes there answers as an operator would".to_string(),
        "held: 3 of what was held was not answered when the run ended".to_string(),
        format!(
            "message_released {{\"hold\":{},\"operator\":\"andrii\"",
            hold(&stems[0])
        ),
        format!(
            "message_rejected {{\"hold\":{},\"operator\":\"op-2\"",
            hold(&stems[1])
        ),
    ] {
        assert!(said.contains(&line), "{line}: {said}");
    }
    assert!(
        !said.contains(&format!("{}.approve does not hold a name", stems[0])),
        "{said}"
    );
    // Each said once, however often the directory was looked at.
    assert_eq!(said.matches("answers no message").count(), 2, "{said}");
    assert_eq!(said.matches("does not hold a name").count(), 1, "{said}");
    assert_eq!(said.matches("both ways at once").count(), 1, "{said}");
    // A message is shown once, not anew each time the directory is looked at.
    for stem in &stems {
        let shown = format!("held: {stem}.json, a message from");
        assert_eq!(said.matches(&shown).count(), 1, "{said}");
    }
    assert_eq!(said.matches("is not a file").count(), 1, "{said}");
    assert!(!said.contains(&format!("{} approved", stems[3])), "{said}");
    // The reader was handed the one that was approved, and no other.
    let answers: Value =
        serde_json::from_slice(&fs::read(dir.join("reader-own").join("answers.json")).unwrap())
            .unwrap();
    assert_eq!(answers[0]["v"]["body"]["text"], json!("one"), "{answers}");
    // Nothing of the held messages is left; what the operator wrote and was not taken is.
    assert!(shown(&held).is_empty());
    assert!(held.join(&other).exists() && own.iter().all(|name| held.join(name).exists()));
    assert!(held.join(format!("{}.reject", stems[3])).exists());
}

#[test]
fn a_run_that_names_no_place_for_it_shows_nothing_and_one_that_names_a_wrong_place_does_not_begin()
{
    let dir = dir("places");
    // The reader is there while the writer writes, and then goes: what was held stays held to the end.
    let mut plain = described(&dir, None);
    plain["actors"][1]["args"][0] = json!("reader-own/none.json");
    let stay = json!([{"stub": "sleep", "ms": 1500}]);
    fs::write(dir.join("reader-own").join("none.json"), stay.to_string()).unwrap();
    let done = begin(&dir, &plain).wait_with_output().unwrap();
    let said = String::from_utf8(done.stdout).unwrap();
    assert!(
        !said.contains("held: ") && said.contains("message_held "),
        "{said}"
    );
    assert!(!dir.join("held").exists());
    // The operator's directory is no place an actor is given, nor one named with a way up in it.
    for (place, why) in [
        ("writer-own/held", "is given to an actor"),
        (
            "watch",
            "\"held\" is a directory of its own: the watchdog's directory",
        ),
        (
            "journal.pala.bodies/held",
            "\"held\" is a directory of its own",
        ),
        ("a/../held", "\"..\""),
    ] {
        let _ = fs::remove_file(dir.join("journal.pala"));
        let _ = fs::remove_file(dir.join("journal.pala.head"));
        let done = begin(&dir, &described(&dir, Some(place)))
            .wait_with_output()
            .unwrap();
        let said = String::from_utf8(done.stdout).unwrap();
        assert_ne!(done.status.code(), Some(0), "{place}: {said}");
        assert!(
            said.contains("refused: ") && said.contains(why),
            "{place}: {said}"
        );
        assert!(!said.contains("actor_started"), "{place}: {said}");
    }
    // Where its actors are confined, a run does not keep it where every confined process reads.
    if let Some(root) = pscript_confine::read_by_all()
        .into_iter()
        .next()
        .filter(|_| pscript_confine::probe().files)
    {
        let place = root.join("pscript-held-of-a-test").join("held");
        let mut run = described(&dir, Some(place.to_str().unwrap()));
        run.as_object_mut().unwrap().remove("confine");
        let done = begin(&dir, &run).wait_with_output().unwrap();
        let said = String::from_utf8(done.stdout).unwrap();
        assert!(
            said.contains("refused: \"held\" is in ")
                && said.contains("which every actor's process can read"),
            "{said}"
        );
        // Nothing is made there; and what a run that did begin would have made is not left behind.
        let made = place.exists();
        let _ = fs::remove_dir_all(root.join("pscript-held-of-a-test"));
        assert!(!said.contains("actor_started") && !made, "{said}");
    }
    let done = begin(&dir, &{
        let mut run = described(&dir, Some("held"));
        run["held"] = json!(5);
        run
    })
    .wait_with_output()
    .unwrap();
    assert!(String::from_utf8(done.stdout)
        .unwrap()
        .contains("refused: "));
}

/// An operator puts another body in a held message's place with a file
/// that says who and what; the kernel looks at the body as at any other.
#[test]
fn another_body_is_put_in_a_held_messages_place_with_a_file() {
    let dir = dir("replaced");
    let held = dir.join("held");
    let mut run = begin(&dir, &described(&dir, Some("held")));
    wait_for(|| shown(&held).len() == 5, "five held messages");
    let stems = shown(&held);
    let file = |stem: &str, end: &str| held.join(format!("{stem}.{end}"));
    // A body the message's schema does not take: refused, and the message stays held.
    fs::write(
        file(&stems[1], "replace"),
        r#"{"as": "andrii", "body": {"note": 1}}"#,
    )
    .unwrap();
    wait_for(|| !file(&stems[1], "replace").exists(), "the refusal");
    assert!(file(&stems[1], "json").exists());
    // What does not say who and what, in so many words and each once, is left as it is; so is more
    // than one answer.
    let odd = [
        "andrii\n",
        r#"{"as": "andrii", "body": {"text": "a"}, "body": {"text": "b"}}"#,
        r#"{"as": "andrii"}"#,
        r#"{"as": "andrii", "body": [1]}"#,
        r#"{"as": "a b", "body": {"text": "x"}}"#,
        r#"{"as": "andrii", "body": {"text": "x"}, "more": 1}"#,
    ];
    fs::write(file(&stems[2], "replace"), odd[0]).unwrap();
    fs::write(
        file(&stems[3], "replace"),
        r#"{"as": "andrii", "body": {"text": "x"}}"#,
    )
    .unwrap();
    fs::write(file(&stems[3], "approve"), "andrii").unwrap();
    sleep(Duration::from_millis(1500));
    for text in &odd[1..] {
        fs::write(file(&stems[2], "replace"), text).unwrap();
        sleep(Duration::from_millis(1200));
        assert!(file(&stems[2], "replace").exists() && file(&stems[2], "json").exists());
    }
    assert!(file(&stems[3], "replace").exists() && file(&stems[3], "approve").exists());
    assert_eq!(shown(&held).len(), 5);
    // As Windows writes text, and with letters of more than one byte: taken, and the reader gets it.
    // Longer than a name's file may be: it is a message's body, and may be as long as one.
    let text = format!("лише це{}", "x".repeat(3000));
    let good = format!("{{\"as\": \"andrii\", \"body\": {{\"text\": \"{text}\"}}}}\r\n");
    let mut wide = vec![0xff, 0xfe];
    wide.extend(good.encode_utf16().flat_map(u16::to_le_bytes));
    // Into the file that was found wanting: it is another file now, and is read again.
    fs::write(file(&stems[2], "replace"), wide).unwrap();
    let began = Instant::now();
    while file(&stems[2], "replace").exists() {
        if began.elapsed() > Duration::from_secs(20) {
            let _ = run.kill();
            panic!("a file that was found wanting and then written well was not read again");
        }
        sleep(Duration::from_millis(50));
    }
    let done = run.wait_with_output().unwrap();
    let said = String::from_utf8(done.stdout).unwrap();
    assert_eq!(done.status.code(), Some(0), "{said}");
    let hold = |stem: &str| stem.split('-').next().unwrap().to_string();
    for line in [
        format!("held: {} given another body by \"andrii\"", stems[2]),
        format!("held: {}.replace was not taken: ", stems[1]),
        format!(
            "held: {}.replace does not say who puts what in the message's place",
            stems[2]
        ),
        format!("held: {} is answered both ways at once", stems[3]),
        format!("message_replaced {{\"hold\":{},", hold(&stems[2])),
        "held: 4 of what was held was not answered when the run ended".to_string(),
    ] {
        assert!(said.contains(&line), "{line}: {said}");
    }
    // Refused by the kernel as an operator's, on the record; and nothing else was replaced.
    assert!(
        said.contains("\"reason\":\"body rejected: schema mismatch\""),
        "{said}"
    );
    assert_eq!(said.matches("\nmessage_replaced ").count(), 1, "{said}");
    assert_eq!(
        said.matches("does not say who puts what").count(),
        1,
        "{said}"
    );
    assert!(!said.contains("message_released"), "{said}");
    let answers: Value =
        serde_json::from_slice(&fs::read(dir.join("reader-own").join("answers.json")).unwrap())
            .unwrap();
    assert_eq!(answers[0]["v"]["body"], json!({"text": text}), "{answers}");
    // What was shown is removed; the answers that were not taken are the operator's to remove.
    assert!(shown(&held).is_empty());
    assert!(file(&stems[3], "replace").exists() && file(&stems[3], "approve").exists());
    let _ = fs::remove_dir_all(&dir);
}

/// A thing its rule holds on its way out waits in the same directory: shown
/// with where it can be read, written out when an operator approves, and
/// never when one rejects or none answers.
#[test]
fn a_file_that_is_to_leave_waits_for_an_operator_and_leaves_as_it_was_asked_for() {
    let dir = dir("leaves");
    let (held, things) = (dir.join("held"), dir.join("things"));
    let outbox = things.join("box").join("writer").join("out");
    let own = dir.join("writer-own");
    fs::create_dir_all(&own).unwrap();
    let text = |n: &str| format!("the report {n}\u{1b}[2J");
    let of = |text: &str| pscript_kernel::canon::digest_of(text.as_bytes());
    let mut steps = Vec::new();
    for n in ["one", "two", "three"] {
        let made = outbox.join(format!("{n}.txt"));
        steps.push(json!({"stub": "make", "path": made.to_str().unwrap(), "text": text(n)}));
        steps.push(json!({"op": "put", "name": format!("{n}.txt"), "type": "text/plain"}));
        steps.push(json!({"op": "file_out", "name": "report.txt", "digest": of(&text(n))}));
    }
    // It lets go of the first, and goes on long enough for an answer to be taken.
    steps.push(json!({"op": "drop", "digest": of(&text("one"))}));
    steps.push(json!({"stub": "sleep", "ms": 5000}));
    fs::write(own.join("steps.json"), Value::Array(steps).to_string()).unwrap();
    let run = json!({
        "policy": {
            "version": 1,
            "allow": {
                "thing": [{"actor": "writer", "types": "text/*", "max_bytes": 1000}],
                "file_out": [{"actor": "writer", "types": "text/*", "max_bytes": 1000, "hold": true}],
            },
        },
        "actors": [{
            "manifest": {"actor": {"id": "writer", "class": "deliberative"}},
            "program": STUB,
            "args": ["writer-own/steps.json", "writer-own/answers.json"],
            "writes": ["writer-own"],
        }],
        "journal": "journal.pala",
        "things": "things",
        "held": "held",
        "confine": "none",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
    });
    let run = begin(&dir, &run);
    wait_for(|| shown(&held).len() == 3, "three held files");
    let stems = shown(&held);
    // Nothing has left: what is held is not written, and not made ready to be.
    let out = things.join("out");
    let written = |dir: &Path| fs::read_dir(dir).map_or(0, Iterator::count);
    assert_eq!((written(&out), written(&things.join("leaving"))), (0, 0));
    // What is shown says what would leave and where it can be read; the bytes themselves are not put there.
    let raw = fs::read_to_string(held.join(format!("{}.json", stems[0]))).unwrap();
    assert!(raw.is_ascii() && !raw.contains('\u{1b}'), "{raw:?}");
    let first: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(first["file_out"], json!("report.txt"), "{first}");
    assert_eq!(first["from"], json!("writer"));
    assert_eq!(first["type"], json!("text/plain"));
    assert_eq!(first["size"], json!(text("one").len()));
    assert_eq!(first["labels"], json!([]));
    assert_eq!(first["digest"], json!(of(&text("one"))));
    assert!(stems[0].ends_with(&of(&text("one"))[..8]), "{stems:?}");
    let at = first["thing"].as_str().unwrap();
    assert_eq!(fs::read_to_string(at).unwrap(), text("one"));
    fs::write(held.join(format!("{}.approve", stems[0])), "andrii\n").unwrap();
    fs::write(held.join(format!("{}.reject", stems[1])), "op-2").unwrap();
    // A thing has no body to put another in the place of: such an answer is removed, to stand in no other's way.
    let other = held.join(format!("{}.replace", stems[2]));
    fs::write(&other, r#"{"as": "andrii", "body": {}}"#).unwrap();
    wait_for(|| shown(&held).len() == 1, "two answers taken");
    // Written out when it was let go, under the name asked for, though its actor holds it no longer.
    assert_eq!(
        fs::read_to_string(out.join("report.txt")).unwrap(),
        text("one")
    );
    let done = run.wait_with_output().unwrap();
    let said = String::from_utf8(done.stdout).unwrap();
    assert_eq!(done.status.code(), Some(0), "{said}");
    let hold = |stem: &str| stem.split('-').next().unwrap().to_string();
    for line in [
        format!(
            "held: {}.json, a file \"report.txt\" (text/plain, {} bytes) that \"writer\" would have written out, carrying []: approve or reject it",
            stems[0],
            text("one").len()
        ),
        format!("held: {} approved by \"andrii\"", stems[0]),
        format!("held: {} rejected by \"op-2\"", stems[1]),
        "held: 1 of what was held was not answered when the run ended".to_string(),
        format!(
            "held: {}.replace: what is held there is no message, and nothing is put in its place: removed",
            stems[2]
        ),
        format!("file_out_released {{\"hold\":{},\"operator\":\"andrii\"", hold(&stems[0])),
        format!("file_out_rejected {{\"hold\":{},\"operator\":\"op-2\"", hold(&stems[1])),
    ] {
        assert!(said.contains(&line), "{line}: {said}");
    }
    assert_eq!(said.matches("\nfile_out_held ").count(), 3, "{said}");
    assert_eq!(said.matches("\nthing_left ").count(), 1, "{said}");
    // The actor was told each time that the file waits, and under which number.
    let answers: Value =
        serde_json::from_slice(&fs::read(own.join("answers.json")).unwrap()).unwrap();
    let told: Vec<&Value> = [2, 5, 8].iter().map(|&at| &answers[at]["v"]).collect();
    assert_eq!(
        told,
        [
            &json!({"held": 0}),
            &json!({"held": 1}),
            &json!({"held": 2})
        ],
        "{answers}"
    );
    // One file left, and no other; nothing is left of what was shown or made ready.
    assert_eq!(written(&out), 1);
    assert_eq!(written(&things.join("leaving")), 0);
    assert!(shown(&held).is_empty());
    assert!(
        !other.exists() && !said.contains("message_replaced"),
        "{said}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// An operator vouches for what is held with a file that names the marks taken off: a message
/// goes on without them, a file leaves recorded without them, and what its rule does not let be
/// taken off stays on, with the message still held.
#[test]
fn an_operator_vouches_for_what_is_held_with_a_file_that_names_the_marks() {
    let dir = dir("vouched");
    let (held, things) = (dir.join("held"), dir.join("things"));
    let own = dir.join("writer-own");
    fs::create_dir_all(&own).unwrap();
    fs::create_dir_all(dir.join("reader-own")).unwrap();
    fs::create_dir_all(things.join("in")).unwrap();
    // A file that comes in marks the one that takes it: with what its rule says, and as from outside.
    let text = "the client's notes";
    fs::write(things.join("in").join("notes.txt"), text).unwrap();
    let digest = pscript_kernel::canon::digest_of(text.as_bytes());
    let report = |text: &str| json!({"op": "send", "to": "reader", "schema": "report/1", "body": {"text": text}});
    let recv = json!({"stub": "until", "request": {"op": "recv"}});
    let steps = json!([
        recv,
        report("one"),
        report("two"),
        report("three"),
        {"op": "file_out", "name": "report.txt", "digest": digest},
        {"stub": "sleep", "ms": 6000},
    ]);
    fs::write(own.join("steps.json"), steps.to_string()).unwrap();
    fs::write(
        dir.join("reader-own").join("steps.json"),
        json!([recv, recv]).to_string(),
    )
    .unwrap();
    let actor = |id: &str, manifest: Value| {
        json!({
            "manifest": manifest,
            "program": STUB,
            "args": [format!("{id}-own/steps.json"), format!("{id}-own/answers.json")],
            "writes": [format!("{id}-own")],
        })
    };
    let run = json!({
        "policy": {
            "version": 1,
            "schema": {"report/1": {"text": "str"}, "file/1": {"name": "str", "file": "thing:text/*"}},
            "allow": {
                "message": [{"from": "writer", "to": "reader", "schema": "report/1", "hold": true, "vouch": "sec*"}],
                "file_in": [{"to": "writer", "schema": "file/1", "types": "text/*", "max_bytes": 1000, "labels": "secret"}],
                "file_out": [{"actor": "writer", "types": "text/*", "max_bytes": 1000, "hold": true, "vouch": ["secret"]}],
            },
        },
        "actors": [
            actor("writer", json!({
                "actor": {"id": "writer", "class": "deliberative"},
                "ports": {"in": {"f": "file/1"}, "out": {"r": "report/1"}},
            })),
            actor("reader", json!({
                "actor": {"id": "reader", "class": "deliberative"},
                "ports": {"in": {"r": "report/1"}},
            })),
        ],
        "journal": "journal.pala",
        "things": "things",
        "held": "held",
        "confine": "none",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
    });
    let run = begin(&dir, &run);
    wait_for(|| shown(&held).len() == 4, "four held");
    let stems = shown(&held);
    let file = |stem: &str, end: &str| held.join(format!("{stem}.{end}"));
    // What is shown says which of the marks may be taken off.
    for stem in &stems {
        let first: Value = serde_json::from_slice(&fs::read(file(stem, "json")).unwrap()).unwrap();
        assert_eq!(
            first["labels"],
            json!(["secret", "untrusted:@in"]),
            "{first}"
        );
        assert_eq!(first["may_vouch"], json!(["secret"]), "{first}");
    }
    let vouch = r#"{"as": "andrii", "off": ["secret"]}"#;
    fs::write(file(&stems[0], "vouch"), vouch).unwrap();
    wait_for(|| !file(&stems[0], "json").exists(), "the first let go");
    // A mark it does not carry: refused on the record, and held still; then let go as it is.
    fs::write(
        file(&stems[1], "vouch"),
        r#"{"as": "andrii", "off": ["secret", "untrusted:@in"]}"#,
    )
    .unwrap();
    wait_for(|| !file(&stems[1], "vouch").exists(), "the refusal");
    assert!(file(&stems[1], "json").exists());
    fs::write(file(&stems[1], "approve"), "andrii").unwrap();
    // Not said as it is to be said: left as it is.
    fs::write(file(&stems[2], "vouch"), r#"{"as": "andrii", "off": []}"#).unwrap();
    fs::write(file(&stems[3], "vouch"), vouch).unwrap();
    wait_for(|| shown(&held).len() == 1, "the answers taken");
    assert_eq!(
        fs::read_to_string(things.join("out").join("report.txt")).unwrap(),
        text
    );
    let done = run.wait_with_output().unwrap();
    let said = String::from_utf8(done.stdout).unwrap();
    assert_eq!(done.status.code(), Some(0), "{said}");
    let hold = |stem: &str| stem.split('-').next().unwrap().to_string();
    for line in [
        format!(
            "held: {}.json, a message from \"writer\" to \"reader\" (report/1), carrying [\"secret\", \"untrusted:@in\"]; one who vouches for it may take off [\"secret\"]: approve or reject it",
            stems[0]
        ),
        format!("held: {} let go with marks taken off by \"andrii\"", stems[0]),
        format!("held: {} let go with marks taken off by \"andrii\"", stems[3]),
        format!("held: {}.vouch was not taken: ", stems[1]),
        format!("held: {} approved by \"andrii\"", stems[1]),
        format!(
            "held: {}.vouch does not say who takes which marks off",
            stems[2]
        ),
        format!(
            "message_vouched {{\"hold\":{},\"labels\":[\"secret\"],\"operator\":\"andrii\"",
            hold(&stems[0])
        ),
        format!(
            "file_out_vouched {{\"hold\":{},\"labels\":[\"secret\"],\"operator\":\"andrii\"",
            hold(&stems[3])
        ),
        format!(
            "\"hold\":{},\"labels\":[\"untrusted:@in\"],\"reason\":\"marks it does not carry, or its rule does not let be taken off\",\"what\":\"vouch\"",
            hold(&stems[1])
        ),
        "held: 1 of what was held was not answered when the run ended".to_string(),
    ] {
        assert!(said.contains(&line), "{line}: {said}");
    }
    assert_eq!(said.matches("\nmessage_vouched ").count(), 1, "{said}");
    assert_eq!(said.matches("\nfile_out_vouched ").count(), 1, "{said}");
    assert!(!said.contains("file_out_released"), "{said}");
    // The file is recorded as leaving without the mark; the reader was handed the first message
    // without it, and the second with it.
    let left = said
        .lines()
        .find(|line| line.starts_with("thing_left "))
        .unwrap();
    assert!(left.contains("\"labels\":[\"untrusted:@in\"]"), "{left}");
    let answers: Value =
        serde_json::from_slice(&fs::read(dir.join("reader-own").join("answers.json")).unwrap())
            .unwrap();
    assert_eq!(
        answers[0]["v"]["labels"],
        json!(["untrusted:@in"]),
        "{answers}"
    );
    assert_eq!(answers[0]["v"]["body"], json!({"text": "one"}), "{answers}");
    assert_eq!(
        answers[1]["v"]["labels"],
        json!(["secret", "untrusted:@in"]),
        "{answers}"
    );
    assert!(file(&stems[2], "vouch").exists());
    let _ = fs::remove_dir_all(&dir);
}
