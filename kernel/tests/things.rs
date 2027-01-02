//! A run that keeps things: an actor has a file kept, names it in a message,
//! and the actor the message is for finds it where it can read it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use pscript_kernel::canon;
use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-things-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    // By its real path where a system that confines knows it so; on Windows
    // the plain one, as a person would name it.
    if cfg!(windows) {
        path
    } else {
        path.canonicalize().unwrap()
    }
}

fn path(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

fn of(text: &str) -> String {
    canon::digest_of(text.as_bytes())
}

fn policy() -> Value {
    json!({
        "version": 1,
        "schema": {"pic/1": {"note": "str", "image": "thing:image/*"}, "any/1": {"it": "thing"}},
        "allow": {
            "message": [
                {"from": "planner", "to": "worker", "schema": "pic/1"},
                {"from": "worker", "to": "planner", "schema": "any/1"},
            ],
            "thing": [
                {"actor": "planner", "types": ["image/*", "text/plain"], "max_bytes": 100},
                {"actor": "worker", "types": "text/plain", "max_bytes": 3_000_000},
            ],
        },
        "stop": [{"when": {"budget": "messages", "over": 50, "window_ms": 1000}, "target": "@all", "level": "pause"}],
    })
}

fn ports(id: &str) -> Value {
    if id == "planner" {
        json!({"out": {"p": "pic/1"}, "in": {"a": "any/1"}})
    } else {
        json!({"in": {"p": "pic/1"}, "out": {"a": "any/1"}})
    }
}

/// An actor as a stub process doing these steps, with a directory of its own.
fn actor(dir: &Path, id: &str, steps: Value) -> Value {
    let own = dir.join(format!("{id}-own"));
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("steps.json"), steps.to_string()).unwrap();
    json!({
        "manifest": {"actor": {"id": id, "class": "deliberative"}, "ports": ports(id)},
        "program": STUB,
        "args": [format!("{id}-own/steps.json"), format!("{id}-own/answers.json")],
        "writes": [format!("{id}-own")],
    })
}

fn described(dir: &Path, actors: Vec<Value>, confine: Option<&str>) -> (PathBuf, Value) {
    let mut run = json!({
        "policy": policy(),
        "actors": actors,
        "journal": "journal.pala",
        "things": "things",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
    });
    if let Some(confine) = confine {
        run["confine"] = json!(confine);
    }
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    (file, run)
}

fn pscript_run(args: &[&str]) -> (i32, String) {
    let Output { status, stdout, .. } = Command::new(RUN).args(args).output().unwrap();
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
}

fn answers(dir: &Path, id: &str) -> Vec<Value> {
    let file = dir.join(format!("{id}-own")).join("answers.json");
    serde_json::from_slice(&fs::read(&file).unwrap_or_else(|_| panic!("{}", file.display())))
        .unwrap()
}

fn boxes(dir: &Path, id: &str) -> (PathBuf, PathBuf) {
    let own = dir.join("things").join("box").join(id);
    (own.join("in"), own.join("out"))
}

/// The lines of what the run said that tell of this kind of event.
fn said_of<'a>(said: &'a str, kind: &str) -> Vec<&'a str> {
    said.lines()
        .filter(|line| line.starts_with(&format!("{kind} ")))
        .collect()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The whole way: kept, named, handed over, read, given up.
#[test]
fn a_thing_goes_from_one_actor_to_another_and_the_journal_says_how() {
    let dir = dir("whole");
    let (page, note) = ("not really a picture", "words on a page");
    let (planner_in, planner_out) = boxes(&dir, "planner");
    let (worker_in, worker_out) = boxes(&dir, "worker");
    let planner = json!([
        {"stub": "env", "name": "PSCRIPT_OUTBOX"},
        {"stub": "make", "path": path(&planner_out.join("page.png")), "text": page},
        {"op": "put", "name": "page.png", "type": "image/png"},
        {"stub": "text", "path": path(&planner_out.join("page.png"))},
        {"op": "send", "to": "worker", "schema": "pic/1", "body": {"note": "look", "image": of(page)}},
        {"stub": "until", "request": {"op": "recv"}},
        {"stub": "text", "path": path(&planner_in.join(of(note)))},
    ]);
    let worker = json!([
        {"stub": "env", "name": "PSCRIPT_INBOX"},
        {"stub": "until", "request": {"op": "recv"}},
        {"stub": "text", "path": path(&worker_in.join(of(page)))},
        {"op": "drop", "digest": of(page)},
        {"stub": "text", "path": path(&worker_in.join(of(page)))},
        {"op": "drop", "digest": of(page)},
        {"stub": "make", "path": path(&worker_out.join("note.txt")), "text": note},
        {"op": "put", "name": "note.txt", "type": "text/plain"},
        {"op": "send", "to": "planner", "schema": "any/1", "body": {"it": of(note)}},
        {"stub": "sleep", "ms": 1500},
    ]);
    let (file, _) = described(
        &dir,
        vec![
            actor(&dir, "planner", planner),
            actor(&dir, "worker", worker),
        ],
        Some("none"),
    );
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("things are kept in"), "{said}");

    let got = answers(&dir, "planner");
    let told = |answer: &Value| {
        PathBuf::from(answer.as_str().unwrap())
            .canonicalize()
            .unwrap()
    };
    assert_eq!(told(&got[0]), planner_out.canonicalize().unwrap());
    assert_eq!(got[1], "done");
    assert_eq!(got[2]["r"], "ok");
    assert_eq!(got[2]["v"], json!({"digest": of(page), "size": page.len()}));
    // What was kept is no longer the actor's to change: its file is gone.
    assert_eq!(got[3], Value::Null);
    assert_eq!(got[4]["r"], "ok");
    assert_eq!(got[5]["v"]["body"]["it"], json!(of(note)));
    assert_eq!(got[6], json!(note));

    let got = answers(&dir, "worker");
    assert_eq!(told(&got[0]), worker_in.canonicalize().unwrap());
    assert_eq!(got[1]["v"]["body"]["image"], json!(of(page)));
    assert_eq!(got[2], json!(page));
    assert_eq!(got[3]["r"], "ok");
    assert_eq!(got[4], Value::Null);
    assert_eq!(got[5]["r"], "denied");
    assert_eq!(got[7]["v"], json!({"digest": of(note), "size": note.len()}));
    assert_eq!(got[8]["r"], "ok");

    // The store holds both, under their digests, and nothing half made.
    let store = dir.join("things").join("store");
    let mut kept = vec![of(page), of(note)];
    kept.sort();
    assert_eq!(names(&store), kept);
    assert_eq!(fs::read_to_string(store.join(of(page))).unwrap(), page);
    assert!(names(&planner_out).is_empty() && names(&worker_out).is_empty());
    assert_eq!(names(&planner_in), [of(note)]);
    assert!(names(&worker_in).is_empty());

    // The journal says who had what kept, who was handed what, and who gave it up; and it holds.
    assert_eq!(said_of(&said, "thing_kept").len(), 2, "{said}");
    assert_eq!(said_of(&said, "thing_given").len(), 2, "{said}");
    assert_eq!(said_of(&said, "thing_dropped").len(), 1, "{said}");
    let given = said_of(&said, "thing_given")[0];
    assert!(
        given.contains(&of(page)) && given.contains("\"type\":\"image/png\""),
        "{given}"
    );
    let (code, said) = pscript_run(&["--verify", path(&dir.join("journal.pala")).as_str()]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("follow the profile"), "{said}");
}

/// What an actor asks to have kept that is not a file of its own, of a kind
/// and a size its rule allows, is refused, on the record, and nothing of it
/// is left in the store.
#[test]
fn what_is_not_a_thing_an_actor_may_have_kept_is_refused_and_leaves_nothing() {
    let dir = dir("refused");
    let (_, out) = boxes(&dir, "planner");
    let apart = dir.join("apart.txt");
    fs::write(&apart, "not the actor's").unwrap();
    fs::create_dir_all(&out).unwrap();
    fs::create_dir(out.join("a-directory")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&apart, out.join("a-link")).unwrap();
    // A second name for a file that is not the actor's: what an actor that is not confined can make.
    fs::hard_link(&apart, out.join("a-second-name")).unwrap();
    let put = |name: &str, kind: &str| json!({"op": "put", "name": name, "type": kind});
    let planner = json!([
        {"stub": "make", "path": path(&out.join("small.png")), "text": "x", "times": 100},
        {"stub": "make", "path": path(&out.join("large.png")), "text": "x", "times": 101},
        {"stub": "make", "path": path(&out.join("page.pdf")), "text": "pdf"},
        put("large.png", "image/png"),
        put("nothing.png", "image/png"),
        put("a-directory", "image/png"),
        put("a-link", "image/png"),
        put("a-second-name", "image/png"),
        put("../../../../apart.txt", "image/png"),
        put(&path(&apart), "image/png"),
        put("", "image/png"),
        put(".", "image/png"),
        put("small.png", "image"),
        put("page.pdf", "application/pdf"),
        {"op": "put", "name": "small.png"},
        {"op": "put", "name": 7, "type": "image/png"},
        {"op": "put", "name": "small.png", "type": "image/png", "more": 1},
        // And one that is: the largest its rule allows.
        put("small.png", "image/png"),
        // Kept once more under another name, it is the thing it was; said to be of another kind, it is refused.
        {"stub": "make", "path": path(&out.join("again.png")), "text": "x", "times": 100},
        put("again.png", "image/png"),
        {"stub": "make", "path": path(&out.join("again.txt")), "text": "x", "times": 100},
        put("again.txt", "text/plain"),
        {"op": "drop", "digest": "no"},
        {"op": "drop"},
    ]);
    let worker = json!([{"stub": "sleep", "ms": 200}]);
    let (file, _) = described(
        &dir,
        vec![
            actor(&dir, "planner", planner),
            actor(&dir, "worker", worker),
        ],
        Some("none"),
    );
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{said}");
    let got = answers(&dir, "planner");
    let results: Vec<&str> = got[3..]
        .iter()
        .map(|answer| answer["r"].as_str().unwrap_or("-"))
        .collect();
    #[cfg(unix)]
    let mut expected = vec!["denied"; 11];
    // Where a file's names are not counted, the second name is read: the actor is not confined here.
    #[cfg(not(unix))]
    let mut expected = {
        let mut expected = vec!["denied"; 11];
        expected[4] = "ok";
        expected
    };
    expected.extend(["error"; 3]);
    expected.extend(["ok", "-", "ok", "-", "denied", "denied", "error"]);
    assert_eq!(results, expected, "{said}");
    let small = "x".repeat(100);
    assert_eq!(got[17]["v"], json!({"digest": of(&small), "size": 100}));
    // Why each was refused is on the record.
    let denied = said_of(&said, "denied");
    let reasons = [
        "larger than its rule allows",
        "nothing that is a file stands under the name",
        "nothing that is a file stands under the name",
        "nothing that is a file stands under the name",
        #[cfg(unix)]
        "nothing that is a file stands under the name",
        "not named as one file is",
        "not named as one file is",
        "not named as one file is",
        "not named as one file is",
        "type is not a media type",
        "no rule allows it",
        "request is not well written",
        "request is not well written",
        "request is not well written",
        "held as another type",
        "not held by the actor",
        "request is not well written",
    ];
    assert_eq!(denied.len(), reasons.len(), "{said}");
    for (line, reason) in denied.iter().zip(reasons) {
        assert!(
            line.contains(&format!("\"reason\":\"{reason}\"")),
            "{line} / {reason}"
        );
    }
    // One thing in the store, and what was refused is still the actor's.
    #[cfg(unix)]
    assert_eq!(names(&dir.join("things").join("store")), [of(&small)]);
    assert_eq!(fs::read_to_string(&apart).unwrap(), "not the actor's");
    let left = names(&out);
    assert!(
        left.contains(&"large.png".to_string()) && left.contains(&"again.txt".to_string()),
        "{left:?}"
    );
    assert!(
        !left.contains(&"small.png".to_string()) && !left.contains(&"again.png".to_string()),
        "{left:?}"
    );
}

/// Confined, an actor reads what it was handed and cannot change it; it does
/// not reach the store, nor another actor's directories.
#[test]
fn a_confined_actor_reads_what_it_was_handed_and_reaches_no_more() {
    let able = pscript_confine::probe();
    assert!(able.files, "{}", able.told());
    let dir = dir("confined");
    let page = "not really a picture";
    let (planner_in, planner_out) = boxes(&dir, "planner");
    let (worker_in, worker_out) = boxes(&dir, "worker");
    let store = dir.join("things").join("store");
    let planner = json!([
        {"stub": "make", "path": path(&planner_out.join("page.png")), "text": page},
        {"op": "put", "name": "page.png", "type": "image/png"},
        {"op": "send", "to": "worker", "schema": "pic/1", "body": {"note": "look", "image": of(page)}},
        // The store is not the actor's to read, even of what it had kept itself.
        {"stub": "try", "read": path(&store.join(of(page)))},
        {"stub": "try", "read": path(&store)},
        {"stub": "try", "write": path(&planner_in.join("made-here"))},
        {"stub": "sleep", "ms": 1500},
    ]);
    let worker = json!([
        {"stub": "until", "request": {"op": "recv"}},
        {"stub": "text", "path": path(&worker_in.join(of(page)))},
        {"stub": "try", "append": path(&worker_in.join(of(page)))},
        {"stub": "try", "write": path(&worker_in.join(of(page)))},
        {"stub": "try", "remove": path(&worker_in.join(of(page)))},
        {"stub": "try", "read": path(&store.join(of(page)))},
        {"stub": "try", "read": path(&planner_in)},
        {"stub": "try", "read": path(&planner_out)},
        {"stub": "try", "write": path(&planner_out.join("from-the-worker"))},
        {"stub": "try", "write": path(&store.join("from-the-worker"))},
        // A second name, in its own directory, for a file that is not its to read.
        {"stub": "try", "link": [path(&dir.join("journal.pala")), path(&worker_out.join("not-mine"))]},
        {"stub": "try", "link": [path(&store.join(of(page))), path(&worker_out.join("nor-this"))]},
        {"stub": "make", "path": path(&worker_out.join("note.txt")), "text": "mine"},
        {"stub": "text", "path": path(&worker_in.join(of(page)))},
    ]);
    let (file, _) = described(
        &dir,
        vec![
            actor(&dir, "planner", planner),
            actor(&dir, "worker", worker),
        ],
        None,
    );
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("confinement: none"), "{said}");
    let got = answers(&dir, "planner");
    assert_eq!(got[1]["r"], "ok", "{said}");
    assert_eq!(
        got[3..6],
        [json!("refused"), json!("refused"), json!("refused")]
    );
    let got = answers(&dir, "worker");
    assert_eq!(got[1], json!(page));
    assert_eq!(got[2..12], vec![json!("refused"); 10][..], "{got:?}");
    assert_eq!(got[12], "done");
    assert_eq!(got[13], json!(page));
    assert_eq!(names(&worker_out), ["note.txt"]);
    assert_eq!(fs::read_to_string(store.join(of(page))).unwrap(), page);
    assert_eq!(names(&store), [of(page)]);
}

/// A thing that is no longer in the store when it is to be handed over is
/// not handed over, and the run ends as one whose journal failed.
#[cfg(unix)]
#[test]
fn a_thing_gone_from_the_store_is_not_handed_over_and_ends_the_run() {
    let dir = dir("gone");
    let page = "not really a picture";
    let (_, out) = boxes(&dir, "planner");
    let store = dir.join("things").join("store");
    let planner = json!([
        {"stub": "make", "path": path(&out.join("page.png")), "text": page},
        {"op": "put", "name": "page.png", "type": "image/png"},
        // Unconfined, an actor can do what a person with the files could.
        {"stub": "try", "remove": path(&store.join(of(page)))},
        {"op": "send", "to": "worker", "schema": "pic/1", "body": {"note": "look", "image": of(page)}},
        {"stub": "sleep", "ms": 5000},
    ]);
    let worker = json!([
        {"stub": "sleep", "ms": 500},
        {"stub": "until", "request": {"op": "recv"}},
        {"stub": "sleep", "ms": 5000},
    ]);
    let (file, _) = described(
        &dir,
        vec![
            actor(&dir, "planner", planner),
            actor(&dir, "worker", worker),
        ],
        Some("none"),
    );
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 4, "{said}");
    assert!(said.contains("a thing could not be handed over"), "{said}");
    assert!(said_of(&said, "thing_given").is_empty(), "{said}");
    assert!(said_of(&said, "delivered").is_empty(), "{said}");
    let (worker_in, _) = boxes(&dir, "worker");
    assert!(names(&worker_in).is_empty());
}

/// What was read into the store and then not allowed is not left there.
#[test]
fn a_thing_read_into_the_store_and_then_not_allowed_is_not_left_there() {
    let dir = dir("not-left");
    let (_, out) = boxes(&dir, "planner");
    let planner = json!([
        {"stub": "make", "path": path(&out.join("one.png")), "text": "the first"},
        {"stub": "make", "path": path(&out.join("two.png")), "text": "the second"},
        {"op": "put", "name": "one.png", "type": "image/png"},
        // One more than the budget allows: read, counted, and the actor paused for it.
        {"op": "put", "name": "two.png", "type": "image/png"},
        {"op": "put", "name": "two.png", "type": "image/png"},
    ]);
    let (file, mut run) = described(
        &dir,
        vec![
            actor(&dir, "planner", planner),
            actor(&dir, "worker", json!([{"stub": "sleep", "ms": 200}])),
        ],
        Some("none"),
    );
    let budget = json!({"when": {"budget": "things", "over": 1, "window_ms": 60000}, "target": "planner", "level": "pause"});
    run["policy"]["stop"].as_array_mut().unwrap().push(budget);
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{said}");
    let got = answers(&dir, "planner");
    let results: Vec<&str> = got[2..]
        .iter()
        .map(|answer| answer["r"].as_str().unwrap())
        .collect();
    assert_eq!(results, ["ok", "not_running", "not_running"], "{said}");
    assert_eq!(names(&dir.join("things").join("store")), [of("the first")]);
    assert_eq!(names(&out), ["two.png"]);
    assert_eq!(said_of(&said, "thing_kept").len(), 1, "{said}");
}

/// Asking is counted whether or not anything comes of it, and before a file is read.
#[test]
fn asking_to_have_a_thing_kept_is_counted_even_when_it_is_refused() {
    let dir = dir("counted");
    let (_, out) = boxes(&dir, "planner");
    let planner = json!([
        {"stub": "make", "path": path(&out.join("large.png")), "text": "x", "times": 101},
        {"stub": "make", "path": path(&out.join("small.png")), "text": "small"},
        {"op": "put", "name": "large.png", "type": "image/png"},
        {"op": "put", "name": "nothing.png", "type": "image/png"},
        {"op": "put", "name": "small.png", "type": "image/png"},
    ]);
    let (file, mut run) = described(
        &dir,
        vec![
            actor(&dir, "planner", planner),
            actor(&dir, "worker", json!([{"stub": "sleep", "ms": 200}])),
        ],
        Some("none"),
    );
    let budget = json!({"when": {"budget": "things", "over": 2, "window_ms": 60000}, "target": "planner", "level": "pause"});
    run["policy"]["stop"].as_array_mut().unwrap().push(budget);
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{said}");
    let got = answers(&dir, "planner");
    let results: Vec<&str> = got[2..]
        .iter()
        .map(|answer| answer["r"].as_str().unwrap())
        .collect();
    assert_eq!(results, ["denied", "denied", "not_running"], "{said}");
    // The third was not read: it is still the actor's, and the store has nothing.
    assert!(names(&dir.join("things").join("store")).is_empty());
    assert_eq!(names(&out), ["large.png", "small.png"]);
}

/// A run's description is held to what a run with things needs.
#[test]
fn a_run_with_things_that_would_not_do_starts_nothing() {
    let dir = dir("described");
    let actors = || {
        vec![
            actor(&dir, "planner", json!([])),
            actor(&dir, "worker", json!([])),
        ]
    };
    type Spoil = (&'static str, fn(&mut Value));
    let spoil: [Spoil; 9] = [
        ("the run needs \"things\"", |run| {
            run.as_object_mut().unwrap().remove("things");
        }),
        ("\"things\"", |run| run["things"] = json!(7)),
        ("\"things\" is a directory of its own", |run| {
            run["things"] = json!("journal.pala")
        }),
        ("\"things\" is a directory of its own", |run| {
            run["things"] = json!("watch")
        }),
        ("\"things\" is a directory of its own", |run| {
            run["things"] = json!("watch/things")
        }),
        ("\"things\" is a directory of its own", |run| {
            run["things"] = json!(".")
        }),
        ("\"things\" is a directory of its own", |run| {
            run["things"] = json!("journal.pala.bodies/things")
        }),
        ("\"..\"", |run| run["things"] = json!("things/../elsewhere")),
        ("things are kept", |run| {
            run["actors"][0]["reads"] = json!(["things"]);
        }),
    ];
    fs::create_dir_all(dir.join("things")).unwrap();
    for (words, change) in spoil {
        let (file, mut run) = described(&dir, actors(), Some("none"));
        change(&mut run);
        fs::write(&file, run.to_string()).unwrap();
        let (code, said) = pscript_run(&[path(&file).as_str()]);
        assert_eq!(code, 1, "{words}: {said}");
        assert!(
            said.contains("refused") && said.contains(words),
            "{words}: {said}"
        );
        assert!(!dir.join("journal.pala").exists(), "{words}");
    }
    // A run whose policy has nothing for things needs no directory for them, and has no such calls.
    let (file, mut run) = described(
        &dir,
        vec![
            actor(
                &dir,
                "planner",
                json!([{"op": "put", "name": "x", "type": "image/png"}]),
            ),
            actor(&dir, "worker", json!([])),
        ],
        Some("none"),
    );
    run.as_object_mut().unwrap().remove("things");
    run["policy"]["allow"]
        .as_object_mut()
        .unwrap()
        .remove("thing");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(answers(&dir, "planner")[0]["r"], "error");
    assert!(!said.contains("things are kept"), "{said}");
}
