//! A run that takes files in and writes things out: a file put in the
//! directory for it reaches the actor its rule names, and a thing an actor
//! holds leaves as a file where a person finds it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use pscript_kernel::canon;
use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-files-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(path.join("things").join("in")).unwrap();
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
        "schema": {"file/1": {"name": "str", "file": "thing:text/*"}},
        "allow": {
            "thing": [{"actor": "worker", "types": "text/*", "max_bytes": 1000}],
            "file_in": [{"to": "worker", "schema": "file/1", "types": "text/*", "max_bytes": 100}],
            "file_out": [{"actor": "worker", "types": "text/*", "max_bytes": 50}],
        },
        "stop": [{"when": {"budget": "files_out", "over": 50, "window_ms": 1000}, "target": "@all", "level": "pause"}],
    })
}

/// The run, with the worker as a stub process doing these steps.
fn described(dir: &Path, steps: Value, confine: &str) -> PathBuf {
    described_as(dir, policy(), vec![("worker", steps)], confine)
}

/// A run under this policy, with each actor a stub process doing its steps.
fn described_as(dir: &Path, policy: Value, actors: Vec<(&str, Value)>, confine: &str) -> PathBuf {
    let actors: Vec<Value> = actors
        .into_iter()
        .map(|(id, steps)| {
            let own = dir.join(format!("{id}-own"));
            fs::create_dir_all(&own).unwrap();
            fs::write(own.join("steps.json"), steps.to_string()).unwrap();
            let ports = if id == "worker" {
                json!({"in": {"f": "file/1"}})
            } else {
                json!({})
            };
            json!({
                "manifest": {"actor": {"id": id, "class": "deliberative"}, "ports": ports},
                "program": STUB,
                "args": [format!("{id}-own/steps.json"), format!("{id}-own/answers.json")],
                "writes": [format!("{id}-own")],
            })
        })
        .collect();
    let run = json!({
        "policy": policy,
        "actors": actors,
        "journal": "journal.pala",
        "things": "things",
        "confine": confine,
        "watchdog": {"dir": "watch", "silence_ms": 5000},
    });
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    file
}

fn pscript_run(args: &[&str]) -> (i32, String) {
    let Output { status, stdout, .. } = Command::new(RUN).args(args).output().unwrap();
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
}

fn answers(dir: &Path) -> Vec<Value> {
    let file = dir.join("worker-own").join("answers.json");
    serde_json::from_slice(&fs::read(&file).unwrap_or_else(|_| panic!("{}", file.display())))
        .unwrap()
}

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

/// The whole way: put in, taken in, read by the actor, written out twice
/// under one name, and all of it on the record.
#[test]
fn a_file_put_in_reaches_its_actor_and_a_thing_leaves_as_a_file() {
    let dir = dir("whole");
    let (notes, answer) = (
        "# Notes\n\nwhat a person wrote",
        "what the actor made of it",
    );
    let things = dir.join("things");
    let (inbox, outbox) = (things.join("box/worker/in"), things.join("box/worker/out"));
    fs::write(things.join("in").join("notes.md"), notes).unwrap();
    // Not ones to take in: too long for the rule, of a kind no rule names, hidden.
    fs::write(things.join("in").join("long.txt"), "x".repeat(101)).unwrap();
    fs::write(things.join("in").join("data.bin"), "010").unwrap();
    fs::write(things.join("in").join(".hidden.txt"), "no").unwrap();
    // One of that name was taken in by a run before.
    fs::create_dir_all(things.join("in").join("taken")).unwrap();
    fs::write(things.join("in").join("taken").join("notes.md"), "earlier").unwrap();
    // A file that is already there under the name the actor will ask for.
    fs::create_dir_all(things.join("out")).unwrap();
    fs::write(things.join("out").join("answer.txt"), "a person's own").unwrap();

    let steps = json!([
        {"stub": "until", "request": {"op": "recv"}},
        {"stub": "text", "path": path(&inbox.join(of(notes)))},
        {"stub": "make", "path": path(&outbox.join("made.txt")), "text": answer},
        {"op": "put", "name": "made.txt", "type": "text/plain"},
        {"op": "file_out", "name": "answer.txt", "digest": of(answer)},
        {"op": "file_out", "name": "answer.txt", "digest": of(answer)},
        {"op": "file_out", "name": "notes.md", "digest": of(notes)},
        {"op": "file_out", "name": "../up.txt", "digest": of(answer)},
        {"op": "file_out", "name": ".answer.txt.leaving", "digest": of(answer)},
        // One it holds, under a name that will do, and too large to leave: made ready, and given up.
        {"stub": "make", "path": path(&outbox.join("long.txt")), "text": "y".repeat(60)},
        {"op": "put", "name": "long.txt", "type": "text/plain"},
        {"op": "file_out", "name": "long.txt", "digest": of(&"y".repeat(60))},
        {"op": "file_out", "name": "none.txt", "digest": of("never kept")},
        {"stub": "sleep", "ms": 1200},
    ]);
    let file = described(&dir, steps, "none");
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{said}");

    let got = answers(&dir);
    assert_eq!(got[0]["v"]["from"], "@in", "{got:?}");
    assert_eq!(
        got[0]["v"]["body"],
        json!({"name": "notes.md", "file": of(notes)})
    );
    assert_eq!(got[1], json!(notes));
    assert_eq!(got[3]["r"], "ok");
    assert_eq!(got[4]["v"], json!({"as": "answer.2.txt"}), "{got:?}");
    assert_eq!(got[5]["v"], json!({"as": "answer.3.txt"}));
    // What came from outside may leave again: it is said to be so on the record.
    assert_eq!(got[6]["v"], json!({"as": "notes.md"}));
    assert_eq!(got[7]["r"], "denied");
    assert_eq!(got[8]["r"], "denied");
    assert_eq!(got[10]["r"], "ok", "{got:?}");
    assert_eq!(got[11]["r"], "denied");
    assert_eq!(got[12]["r"], "denied");
    assert!(names(&things.join("leaving")).is_empty());

    let out = things.join("out");
    assert_eq!(
        names(&out),
        ["answer.2.txt", "answer.3.txt", "answer.txt", "notes.md"]
    );
    assert_eq!(
        fs::read_to_string(out.join("answer.txt")).unwrap(),
        "a person's own"
    );
    assert_eq!(
        fs::read_to_string(out.join("answer.2.txt")).unwrap(),
        answer
    );
    assert_eq!(fs::read_to_string(out.join("notes.md")).unwrap(), notes);
    // What was taken in is out of the way; what was refused is where it was.
    assert_eq!(
        names(&things.join("in")),
        [".hidden.txt", "data.bin", "long.txt", "taken"]
    );
    let taken = things.join("in").join("taken");
    assert_eq!(names(&taken), ["notes.2.md", "notes.md"]);
    assert_eq!(
        fs::read_to_string(taken.join("notes.md")).unwrap(),
        "earlier"
    );

    assert_eq!(said_of(&said, "thing_entered").len(), 1, "{said}");
    assert_eq!(said_of(&said, "thing_left").len(), 3, "{said}");
    assert!(said.contains("taken in: notes.md"), "{said}");
    // Refused once, on the record, and not asked about again while it stands as it is.
    assert_eq!(said.matches("not taken in: long.txt").count(), 1, "{said}");
    let denied = said_of(&said, "denied");
    assert!(
        denied.iter().any(|line| line.contains("long.txt")),
        "{said}"
    );
    assert!(said.contains("not taken in: data.bin"), "{said}");
    assert!(!said.contains(".hidden"), "{said}");
    let left = said_of(&said, "thing_left")[2];
    assert!(left.contains("untrusted:@in"), "{left}");
    let (code, said) = pscript_run(&["--verify", path(&dir.join("journal.pala")).as_str()]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("follow the profile"), "{said}");
}

/// A link put where files are taken in is not followed, and a file changed
/// between two looks is taken in as it came to stand.
#[test]
fn only_a_file_that_stands_still_is_taken_in() {
    let dir = dir("still");
    let things = dir.join("things");
    let apart = dir.join("apart.txt");
    fs::write(&apart, "not for the run").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&apart, things.join("in").join("link.txt")).unwrap();
    fs::create_dir(things.join("in").join("dir.txt")).unwrap();
    // Not a file's name everywhere, and one with nothing in it yet.
    #[cfg(unix)]
    fs::write(things.join("in").join("a:b.txt"), "x").unwrap();
    fs::write(things.join("in").join("empty.txt"), "").unwrap();
    // A person's file may have a second name: it is taken.
    #[cfg(unix)]
    fs::hard_link(&apart, things.join("in").join("named-twice.txt")).unwrap();
    // Too long for its rule now, and shorter later.
    fs::write(things.join("in").join("big.txt"), "x".repeat(101)).unwrap();
    let steps = json!([
        {"stub": "make", "path": path(&things.join("in").join("late.txt")), "text": "1"},
        {"stub": "sleep", "ms": 350},
        {"stub": "make", "path": path(&things.join("in").join("late.txt")), "text": "22"},
        {"stub": "sleep", "ms": 350},
        {"stub": "make", "path": path(&things.join("in").join("late.txt")), "text": "333"},
        {"stub": "sleep", "ms": 350},
        {"stub": "make", "path": path(&things.join("in").join("late.txt")), "text": "second, and longer"},
        {"stub": "until", "request": {"op": "recv"}},
        {"stub": "make", "path": path(&things.join("in").join("big.txt")), "text": "small now"},
        {"stub": "make", "path": path(&things.join("in").join("empty.txt")), "text": "filled"},
        {"stub": "sleep", "ms": 1700},
    ]);
    let file = described(&dir, steps, "none");
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{said}");
    let entered = said_of(&said, "thing_entered");
    let has = |text: &str| {
        entered
            .iter()
            .filter(|line| line.contains(&of(text)))
            .count()
    };
    assert_eq!(has("second, and longer"), 1, "{said}");
    assert_eq!(
        has("1") + has("22") + has("333") + has("") + has(&"x".repeat(101)),
        0,
        "{said}"
    );
    // Refused as it was, taken once it changed; empty, taken once it was not.
    assert_eq!(said.matches("not taken in: big.txt").count(), 1, "{said}");
    assert_eq!((has("small now"), has("filled")), (1, 1), "{said}");
    assert_eq!(entered.len(), if cfg!(unix) { 4 } else { 3 }, "{said}");
    // What is not a file to take in is said once, and left.
    assert_eq!(
        said.matches("not taken in: dir.txt: it is not a file")
            .count(),
        1,
        "{said}"
    );
    #[cfg(unix)]
    {
        assert_eq!(has("not for the run"), 1, "{said}");
        assert_eq!(
            said.matches("not taken in: link.txt: it is not a file")
                .count(),
            1,
            "{said}"
        );
        assert_eq!(
            said.matches("not taken in: a:b.txt: its name").count(),
            1,
            "{said}"
        );
    }
    assert_eq!(fs::read_to_string(&apart).unwrap(), "not for the run");
}

/// A policy with rules for files wants a place to keep things.
#[test]
fn rules_for_files_want_a_things_directory() {
    let dir = dir("want");
    let mut policy = policy();
    policy["allow"].as_object_mut().unwrap().remove("thing");
    let file = described_as(&dir, policy, vec![("worker", json!([]))], "none");
    let mut run: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    run.as_object_mut().unwrap().remove("things");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_ne!(code, 0, "{said}");
    assert!(said.contains("things"), "{said}");
    assert!(!dir.join("journal.pala").exists());
}

/// A run with no rule for files that come in leaves what is put there alone.
#[test]
fn without_a_rule_nothing_is_taken_in_or_asked_about() {
    let dir = dir("none");
    let things = dir.join("things");
    fs::write(things.join("in").join("notes.md"), "notes").unwrap();
    let mut policy = policy();
    policy["allow"].as_object_mut().unwrap().remove("file_in");
    let steps = json!([{"stub": "sleep", "ms": 1300}]);
    let file = described_as(&dir, policy, vec![("worker", steps)], "none");
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{said}");
    assert!(
        !said.contains("taken in") && said_of(&said, "denied").is_empty(),
        "{said}"
    );
    assert_eq!(names(&things.join("in")), ["notes.md", "taken"]);
}

/// A file read into the store for an actor that is no longer there is
/// refused, and nothing of it stays in the store.
#[test]
fn a_file_for_an_actor_that_has_ended_is_refused_and_not_kept() {
    let dir = dir("ended");
    let things = dir.join("things");
    fs::write(things.join("in").join("notes.md"), "notes").unwrap();
    let actors = vec![
        ("worker", json!([])),
        ("other", json!([{"stub": "sleep", "ms": 1500}])),
    ];
    let file = described_as(&dir, policy(), actors, "none");
    let (_, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(
        said.matches("not taken in: notes.md: receiver is").count(),
        1,
        "{said}"
    );
    assert!(said_of(&said, "thing_entered").is_empty(), "{said}");
    assert!(names(&things.join("store")).is_empty());
    assert_eq!(names(&things.join("in")), ["notes.md", "taken"]);
}

/// A thing that is gone from the store is not written out, and that ends
/// the run as a journal that cannot be written does. (Where a file that is
/// read-only can be removed by the one whose directory it is in.)
#[cfg(unix)]
#[test]
fn a_thing_gone_from_the_store_is_not_written_out() {
    let dir = dir("gone");
    let things = dir.join("things");
    fs::write(things.join("in").join("notes.md"), "notes").unwrap();
    let steps = json!([
        {"stub": "until", "request": {"op": "recv"}},
        {"stub": "try", "remove": path(&things.join("store").join(of("notes")))},
        {"op": "file_out", "name": "notes.md", "digest": of("notes")},
        {"stub": "sleep", "ms": 1500},
    ]);
    let file = described(&dir, steps, "none");
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_ne!(code, 0, "{said}");
    assert!(said.contains("a thing could not be written out"), "{said}");
    assert!(said_of(&said, "thing_left").is_empty(), "{said}");
    assert!(names(&things.join("out")).is_empty());
}

/// The store itself: what is made ready is what its digest says, a file
/// that has come to stand under the name is not written over, and what a
/// run that was cut off left half made is cleared.
#[test]
fn the_store_writes_out_only_what_it_holds_and_over_nothing() {
    use pscript_kernel::store::Things;
    let dir = dir("store");
    let root = dir.join("things");
    let out = root.join("out");
    let ready = root.join("leaving");
    {
        let things = Things::open(&root, &["worker"]).unwrap();
        fs::write(root.join("store").join(of("whole")), "whole").unwrap();
        fs::write(root.join("store").join(of("spoilt")), "not what it says").unwrap();
        let mut beats = 0;
        things.ready(&of("whole"), &mut || beats += 1).unwrap();
        assert!(beats > 0);
        assert_eq!(things.leave(&of("whole"), "a.txt").unwrap(), "a.txt");
        // Made ready, in a place of its own, and not to be seen yet.
        assert!(names(&out).is_empty());
        assert_eq!(names(&ready), [of("whole")]);
        fs::write(out.join("a.txt"), "came first").unwrap();
        assert!(things.left("a.txt").is_err());
        assert_eq!(fs::read_to_string(out.join("a.txt")).unwrap(), "came first");
        assert!(names(&ready).is_empty());
        // Made ready by `leave` itself where it was not.
        assert_eq!(things.leave(&of("whole"), "a.txt").unwrap(), "a.2.txt");
        assert!(things.left("z.txt").is_err(), "not the name that was given");
        assert!(!out.join("z.txt").exists());
        assert_eq!(things.leave(&of("whole"), "a.txt").unwrap(), "a.2.txt");
        things.left("a.2.txt").unwrap();
        assert!(things.left("a.2.txt").is_err(), "let be seen once");
        assert_eq!(fs::read_to_string(out.join("a.2.txt")).unwrap(), "whole");
        assert!(fs::metadata(out.join("a.2.txt"))
            .unwrap()
            .permissions()
            .readonly());
        assert!(things.leave(&of("spoilt"), "b.txt").is_err());
        assert!(things.ready(&of("spoilt"), &mut || {}).is_err());
        assert!(things.leave(&of("never"), "b.txt").is_err());
        for name in ["a/b", ".b.txt", "-b", "~b", " b", "nul.txt"] {
            assert!(things.leave(&of("whole"), name).is_err(), "{name}");
        }
        assert_eq!(names(&out), ["a.2.txt", "a.txt"]);
        things.ready(&of("whole"), &mut || {}).unwrap();
        things.unready(&of("whole"));
        assert!(names(&ready).is_empty());
        // Cut off with one made ready, and one half read into the store.
        assert_eq!(things.leave(&of("whole"), "c.txt").unwrap(), "c.txt");
        fs::write(root.join("store").join(".7.0.making"), "half").unwrap();
        fs::write(out.join(".mine.leaving"), "a person's").unwrap();
    }
    Things::open(&root, &["worker"]).unwrap();
    assert!(names(&ready).is_empty());
    assert_eq!(names(&root.join("store")), {
        let mut kept = vec![of("whole"), of("spoilt")];
        kept.sort();
        kept
    });
    assert_eq!(names(&out), [".mine.leaving", "a.2.txt", "a.txt"]);
}

/// Asked of the kernel itself, where a script cannot ask it: a length below nothing.
#[test]
fn a_file_of_a_length_below_nothing_is_refused() {
    use pscript_kernel::journal::MemoryJournal;
    use pscript_kernel::kernel::Kernel;
    use pscript_kernel::model::parse_manifest;
    use pscript_kernel::policy::parse_policy;
    let worker = json!({"actor": {"id": "worker", "class": "deliberative"}, "ports": {"in": {"f": "file/1"}}});
    let mut kernel = Kernel::new(
        parse_policy(&policy()).unwrap(),
        vec![parse_manifest(&worker).unwrap()],
        MemoryJournal::default(),
        Box::new(|| 0),
    )
    .unwrap();
    kernel.start().unwrap();
    let refused = kernel
        .arrive("a.txt", &of("a"), "text/plain", -1)
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("size is not one a thing can have"),
        "{refused}"
    );
    assert_eq!(
        kernel.arrive("a.txt", &of("a"), "text/plain", 0).unwrap(),
        "worker"
    );
}

/// Reading a large file in and writing a large thing out take longer than
/// the watchdog waits for a kernel that says nothing: the kernel says that
/// it is alive as it goes, and the run is not stopped.
#[test]
fn a_large_file_in_and_out_is_not_taken_for_silence() {
    let dir = dir("large");
    let things = dir.join("things");
    let large = "0123456789abcdef".repeat(3 << 20);
    fs::write(things.join("in").join("large.txt"), &large).unwrap();
    let mut policy = policy();
    for rule in ["file_in", "file_out"] {
        policy["allow"][rule][0]["max_bytes"] = json!(1 << 30);
    }
    let steps = json!([
        {"stub": "until", "request": {"op": "recv"}},
        {"op": "file_out", "name": "large.txt", "digest": of(&large)},
        // One that may not leave is not made ready: asked ten times, it takes no time.
        {"stub": "deaf", "count": 10, "then": "go on", "request": {"op": "file_out", "name": "-large.txt", "digest": of(&large)}},
    ]);
    let file = described_as(&dir, policy, vec![("worker", steps)], "none");
    let mut run: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    run["watchdog"]["silence_ms"] = json!(1000);
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[path(&file).as_str()]);
    assert_eq!(code, 0, "{}", &said[said.len().saturating_sub(2000)..]);
    assert!(!said.contains("full_stop"));
    assert_eq!(said_of(&said, "thing_left").len(), 1);
    assert_eq!(
        fs::metadata(things.join("out").join("large.txt"))
            .unwrap()
            .len(),
        48 << 20
    );
    assert!(names(&things.join("leaving")).is_empty());
}

/// On the wire: a thing is made ready, which is the long part, only when
/// as things stand it may leave; asked for what may not, the kernel does
/// no long work.
#[test]
fn a_thing_is_made_ready_only_if_it_may_leave() {
    use pscript_kernel::store::Things;
    use pscript_kernel::{parse_manifest, parse_policy, wire, Kernel, MemoryJournal, StopLevel};
    let dir = dir("ask");
    let root = dir.join("things");
    let things = Things::open(&root, &["worker"]).unwrap();
    let worker = json!({"actor": {"id": "worker", "class": "deliberative"}, "ports": {"in": {"f": "file/1"}}});
    let mut kernel = Kernel::new(
        parse_policy(&policy()).unwrap(),
        vec![parse_manifest(&worker).unwrap()],
        MemoryJournal::default(),
        Box::new(|| 0),
    )
    .unwrap();
    kernel.start().unwrap();
    let (small, large) = ("small", "l".repeat(60));
    for (text, kind) in [(small, "text/plain"), (large.as_str(), "text/plain")] {
        fs::write(root.join("store").join(of(text)), text).unwrap();
        kernel
            .put("worker", &of(text), kind, text.len() as i64)
            .unwrap();
    }
    let ask = |kernel: &mut Kernel<MemoryJournal>, name: &str, digest: &str| {
        let mut beats = 0;
        let frame = json!({"id": 1, "op": "file_out", "name": name, "digest": digest}).to_string();
        let beat: &mut dyn FnMut() = &mut || beats += 1;
        let answer = wire::serve_with(kernel, Some((&things, beat)), "worker", frame.as_bytes());
        let answer: Value = serde_json::from_slice(&answer).unwrap();
        (answer["r"].as_str().unwrap().to_string(), beats)
    };
    // A name that will not do, a thing not held, one too large for every rule.
    assert_eq!(ask(&mut kernel, "-a.txt", &of(small)), ("denied".into(), 0));
    assert_eq!(
        ask(&mut kernel, "a.txt", &of("never")),
        ("denied".into(), 0)
    );
    assert_eq!(ask(&mut kernel, "a.txt", &of(&large)), ("denied".into(), 0));
    // An actor that is not running.
    kernel
        .operator_stop("op", "worker", StopLevel::Pause, "wait")
        .unwrap();
    assert_eq!(ask(&mut kernel, "a.txt", &of(small)).1, 0);
    kernel.operator_resume("op", "worker").unwrap();
    let (answer, beats) = ask(&mut kernel, "a.txt", &of(small));
    assert!(answer == "ok" && beats > 0, "{answer} {beats}");
    // Everything stopped.
    kernel.full_stop("op", "test");
    assert_eq!(ask(&mut kernel, "b.txt", &of(small)).1, 0);
}
