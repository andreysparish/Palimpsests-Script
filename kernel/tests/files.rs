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
        "watchdog": {"dir": "watch", "silence_ms": 20000},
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
    use pscript_kernel::journal::Journal;
    let dir = dir("ended");
    let things = dir.join("things");
    fs::write(things.join("in").join("notes.md"), "notes").unwrap();
    // And one that is made into something else first: what was made of it is not kept either.
    let old = things.join("in").join("old.pala");
    let mut journal = pscript_kernel::pala::PalaJournal::create(&old, [3; 16]).unwrap();
    let ended = json!({"ended_with_it": [], "how": "done", "run": 1});
    journal
        .append(5, "run_ended", ended.as_object().unwrap().clone())
        .unwrap();
    drop(journal);
    let actors = vec![
        ("worker", json!([])),
        ("other", json!([{"stub": "sleep", "ms": 2500}])),
    ];
    let mut policy = policy();
    policy["allow"]["file_in"].as_array_mut().unwrap().push(json!({
        "to": "worker", "schema": "file/1", "types": "application/vnd.pala", "max_bytes": 100000,
        "by": "journal", "makes": "text/markdown", "max_made_bytes": 100000,
    }));
    let file = described_as(&dir, policy, actors, "none");
    let mut run: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    run["converters"] = json!({"journal": {"program": env!("CARGO_BIN_EXE_pscript-journal-text")}});
    fs::write(&file, run.to_string()).unwrap();
    let (_, said) = pscript_run(&[path(&file).as_str()]);
    for name in ["notes.md", "old.pala"] {
        let why = if name == "old.pala" {
            "the actor it is for is not there to take it"
        } else {
            "receiver is"
        };
        let refused = format!("not taken in: {name}: {why}");
        assert_eq!(said.matches(&refused).count(), 1, "{said}");
    }
    assert!(said_of(&said, "thing_entered").is_empty(), "{said}");
    assert!(names(&things.join("store")).is_empty());
    assert_eq!(names(&things.join("in")), ["notes.md", "old.pala", "taken"]);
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
        // What a converter is given is what its digest says, in a place made for that once; and
        // what it made is read in only as far as it may be, and only if it is a file of its own.
        let convert = root.join("convert");
        let place = things.to_convert(&of("whole"), &mut || ()).unwrap();
        assert_eq!(names(&convert).len(), 1);
        assert_eq!(
            (place.reads.clone(), place.writes.clone()),
            (place.dir.join("in"), place.dir.join("out"))
        );
        assert_eq!(
            (place.from.clone(), place.to.clone()),
            (place.reads.join(of("whole")), place.writes.join("made"))
        );
        assert_eq!(fs::read_to_string(&place.from).unwrap(), "whole");
        let other = things.to_convert(&of("whole"), &mut || ()).unwrap();
        assert_ne!(other.dir, place.dir, "a place is not used twice");
        assert!(things.converted(&other, &mut || ()));
        assert!(things.to_convert(&of("spoilt"), &mut || ()).is_err());
        assert!(things.to_convert(&of("absent"), &mut || ()).is_err());
        assert!(things.to_convert("../store/x", &mut || ()).is_err());
        assert_eq!(
            names(&convert).len(),
            1,
            "nothing is left for a converter that is not to run"
        );
        use pscript_kernel::store::Taken;
        assert!(matches!(
            things.take_made(&place, 9, &mut || ()),
            Ok(Taken::NotAFile)
        ));
        fs::write(&place.to, "made of it").unwrap();
        assert!(matches!(
            things.take_made(&place, 9, &mut || ()),
            Ok(Taken::TooLarge)
        ));
        assert!(!root.join("store").join(of("made of it")).exists());
        match things.take_made(&place, 10, &mut || ()) {
            Ok(Taken::Kept {
                digest,
                size: 10,
                new: true,
            }) => assert_eq!(digest, of("made of it")),
            other => panic!("{other:?}"),
        }
        things.forget(&of("made of it"));
        // A second name for a file that is somewhere else is not what a converter made.
        #[cfg(unix)]
        {
            fs::remove_file(&place.to).unwrap();
            fs::hard_link(root.join("store").join(of("whole")), &place.to).unwrap();
            assert!(matches!(
                things.take_made(&place, 10, &mut || ()),
                Ok(Taken::NotAFile)
            ));
            fs::remove_file(&place.to).unwrap();
            std::os::unix::fs::symlink(root.join("store").join(of("whole")), &place.to).unwrap();
            assert!(matches!(
                things.take_made(&place, 10, &mut || ()),
                Ok(Taken::NotAFile)
            ));
        }
        // Whatever was left there goes with the place, a link as the link it is; the kernel says
        // it is alive as it clears, and clears no more at once than a set number.
        fs::create_dir_all(place.writes.join("a/b")).unwrap();
        for n in 0..600 {
            fs::write(place.writes.join("a/b").join(format!("f{n}")), "x").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("store"), place.writes.join("a/out")).unwrap();
        let mut beats = 0;
        assert!(things.converted(&place, &mut || beats += 1));
        assert!(beats >= 2, "{beats}");
        assert!(names(&convert).is_empty());
        assert!(root.join("store").join(of("whole")).exists());
        let large = things.to_convert(&of("whole"), &mut || ()).unwrap();
        for n in 0..20_100 {
            fs::write(large.writes.join(format!("f{n}")), "").unwrap();
        }
        assert!(
            !things.converted(&large, &mut || ()),
            "more than is cleared in one go"
        );
        assert_eq!(names(&convert).len(), 1);
        drop(things);
        // What was left is cleared as the next run begins.
        let things = Things::open(&root, &["worker"]).unwrap();
        assert!(names(&convert).is_empty());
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
        let answer = wire::serve_with(
            kernel,
            Some((&things, beat)),
            None,
            "worker",
            frame.as_bytes(),
        );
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

/// A file whose rule names a converter comes in as what the converter made
/// of it: here a journal, told as text. A converter that fails, takes too
/// long or makes too much is a file not taken, on the record; and one that
/// is confined writes nowhere but where what it makes goes.
#[test]
fn a_file_is_made_into_something_else_by_its_converter_before_it_comes_in() {
    use pscript_kernel::journal::Journal;
    use pscript_kernel::pala::PalaJournal;
    const TEXT: &str = env!("CARGO_BIN_EXE_pscript-journal-text");
    for confine in ["none", "as the system can"] {
        let dir = dir(if confine == "none" {
            "made"
        } else {
            "made-confined"
        });
        let things = dir.join("things");
        // A journal of an earlier run, put in to be looked into.
        let old = dir.join("old.pala");
        let mut journal = PalaJournal::create(&old, [3; 16]).unwrap().under_profile();
        let ended = json!({"ended_with_it": [], "how": "done", "run": 1});
        journal
            .append(5, "run_ended", ended.as_object().unwrap().clone())
            .unwrap();
        drop(journal);
        fs::copy(&old, things.join("in").join("old.pala")).unwrap();
        // What a run before this one, cut off as it converted, left in the store: the journal as it came.
        let came_before = things
            .join("store")
            .join(canon::digest_of(&fs::read(&old).unwrap()));
        fs::create_dir_all(things.join("store")).unwrap();
        fs::copy(&old, &came_before).unwrap();
        for (name, text) in [
            ("data.json", "{}"),
            ("paper.pdf", "not a journal"),
            ("big.txt", "to be made large"),
            ("table.csv", "a,b"),
        ] {
            fs::write(things.join("in").join(name), text).unwrap();
        }
        // What the converters that are told what to do are told lies apart, and they are let read it.
        // One is slow. One writes more than its rule allows. One writes what it should, and
        // also tries to leave a file where it has no business.
        let told = dir.join("told");
        fs::create_dir_all(&told).unwrap();
        // A converter is started in the place it writes to, which no one knows beforehand.
        let made_at = "made";
        fs::write(told.join("elsewhere.txt"), "not what a converter made").unwrap();
        fs::write(things.join("in").join("picture.png"), "to be linked").unwrap();
        let noted = "noted";
        let pried = dir.join("pried.txt");
        let tell = |name: &str, steps: Value| {
            fs::write(told.join(name), steps.to_string()).unwrap();
            path(&told.join(name))
        };
        let slow = tell("slow.json", json!([{"stub": "sleep", "ms": 20000}]));
        let much = tell(
            "much.json",
            json!([{"stub": "make", "path": made_at, "text": "x", "times": 2001}]),
        );
        let prying = tell(
            "prying.json",
            json!([
                {"stub": "try", "write": path(&pried)},
                {"stub": "make", "path": "left-1", "text": "left behind"},
                {"stub": "make", "path": made_at, "text": "what was made of it"},
            ]),
        );
        // One gives a second name to a file that lies elsewhere, in place of making one.
        let elsewhere = path(&told.join("elsewhere.txt"));
        // (Where a file's other names are not counted it makes nothing at all, and that is refused alike.)
        let link = json!([{"stub": "try", "link": [elsewhere, made_at]}]);
        let linking = tell("linking.json", if cfg!(unix) { link } else { json!([]) });

        let mut policy = policy();
        let made = |kind: &str, by: &str| {
            json!({
                "to": "worker", "schema": "file/1", "types": kind, "max_bytes": 100000,
                "by": by, "makes": "text/markdown",
                "max_made_bytes": if by == "journal" { 4000 } else { 2000 },
            })
        };
        policy["allow"]["file_in"] = json!([
            made("application/vnd.pala", "journal"),
            made("application/json", "slow"),
            made("application/pdf", "broken"),
            made("text/plain", "much"),
            made("text/csv", "prying"),
            made("image/png", "linking"),
        ]);
        let inbox = things.join("box/worker/in");
        let steps = json!([
            {"stub": "until", "request": {"op": "recv"}},
            {"stub": "until", "request": {"op": "recv"}},
            {"stub": "sleep", "ms": 2500},
        ]);
        let file = described_as(&dir, policy, vec![("worker", steps)], "none");
        let mut run: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        if confine != "none" {
            run.as_object_mut().unwrap().remove("confine");
        }
        let reads = json!([path(&told)]);
        run["converters"] = json!({
            // As the notes on installing have it: what it is told first, the two files last.
            "journal": {"program": TEXT, "args": ["--at-most", "4000"]},
            "slow": {"program": STUB, "args": [slow, noted], "wait_ms": 300, "reads": reads},
            // Given one word too many, it takes the word for the journal and fails.
            "broken": {"program": TEXT, "args": ["none"]},
            "much": {"program": STUB, "args": [much, noted], "reads": reads},
            "prying": {"program": STUB, "args": [prying, noted], "reads": reads},
            "linking": {"program": STUB, "args": [linking, noted], "reads": reads},
        });
        fs::write(&file, run.to_string()).unwrap();
        let (code, said) = pscript_run(&[path(&file).as_str()]);
        if confine != "none" && said.contains("refused: the actors' processes are to be confined") {
            continue; // a system with no way to confine: said, and nothing run
        }
        assert_eq!(code, 0, "{said}");
        assert!(
            said.contains("converters: broken, journal, linking, much, prying, slow"),
            "{said}"
        );
        assert_eq!(pried.exists(), confine == "none", "{said}");

        // What came in is what was made, named as the file was; the record says what it was made from, and by what.
        let got = answers(&dir);
        let bodies = [got[0]["v"]["body"].clone(), got[1]["v"]["body"].clone()];
        let named = |name: &str| {
            bodies
                .iter()
                .find(|body| body["name"] == name)
                .expect(name)
                .clone()
        };
        let table = named("table.csv")["file"].as_str().unwrap().to_string();
        assert_eq!(
            fs::read_to_string(inbox.join(&table)).unwrap(),
            "what was made of it"
        );
        let text = named("old.pala")["file"].as_str().unwrap().to_string();
        let told = fs::read_to_string(inbox.join(&text)).unwrap();
        assert!(told.starts_with("# Journal "), "{told}");
        assert!(
            told.contains("Verdict: the chain is sound: 2 record(s)"),
            "{told}"
        );
        assert_eq!(said_of(&said, "thing_entered").len(), 2, "{said}");
        let entered: Vec<&str> = said_of(&said, "thing_entered")
            .into_iter()
            .filter(|line| line.contains("old.pala"))
            .collect();
        assert_eq!(entered.len(), 1, "{said}");
        let came = canon::digest_of(&fs::read(&old).unwrap());
        for part in [
            "\"by\":\"journal\"".to_string(),
            format!("\"from_digest\":\"{came}\""),
            "\"from_type\":\"application/vnd.pala\"".to_string(),
            "\"type\":\"text/markdown\"".to_string(),
        ] {
            assert!(entered[0].contains(&part), "{part}: {}", entered[0]);
        }

        // Those that were not made: each refused once, on the record, and left where it was.
        // More than the rule allows is not read in to be refused: it is refused unread.
        for why in [
            "data.json: its converter took too long",
            "paper.pdf: its converter failed",
            "picture.png: its converter made nothing",
            "big.txt: its converter made more than its rule allows",
        ] {
            assert_eq!(
                said.matches(&format!("not taken in: {why}")).count(),
                1,
                "{why}: {said}"
            );
        }
        let denied = said_of(&said, "denied");
        assert!(
            denied
                .iter()
                .any(|line| line.contains("data.json") && line.contains("took too long")),
            "{said}"
        );
        // Told, not judged: the kernel's own refusals of a file say `file`.
        assert_eq!(denied.len(), 4, "{said}");
        assert!(
            denied
                .iter()
                .all(|line| line.contains("\"what\":\"file_told\"")),
            "{said}"
        );
        assert_eq!(
            names(&things.join("in")),
            ["big.txt", "data.json", "paper.pdf", "picture.png", "taken"]
        );
        assert_eq!(
            names(&things.join("in").join("taken")),
            ["old.pala", "table.csv"]
        );
        // Nothing is left where a converter reads and writes, and of the files
        // only what was made of two is kept.
        assert!(names(&things.join("convert")).is_empty());
        let mut kept = vec![text, table];
        kept.sort();
        assert_eq!(names(&things.join("store")), kept);
        let (code, said) = pscript_run(&["--verify", path(&dir.join("journal.pala")).as_str()]);
        assert_eq!(code, 0, "{said}");
    }
}

/// The converters of a run and those its policy names are the same ones.
#[test]
fn a_run_and_its_policy_name_the_same_converters() {
    const TEXT: &str = env!("CARGO_BIN_EXE_pscript-journal-text");
    let dir = dir("named");
    let mut policy = policy();
    policy["allow"]["file_in"][0]["by"] = json!("journal");
    policy["allow"]["file_in"][0]["makes"] = json!("text/markdown");
    policy["allow"]["file_in"][0]["max_made_bytes"] = json!(100);
    let file = described_as(&dir, policy, vec![("worker", json!([]))], "none");
    let run: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let with = |converters: Value| {
        let mut run = run.clone();
        run["converters"] = converters;
        fs::write(&file, run.to_string()).unwrap();
        pscript_run(&[path(&file).as_str()])
    };
    for (converters, why) in [
        (Value::Null, "names no such converter"),
        (
            json!({"other": {"program": TEXT}}),
            "names no such converter",
        ),
        (
            json!({"journal": {"program": TEXT}, "more": {"program": TEXT}}),
            "no rule of the policy",
        ),
        (
            json!({"journal": {"program": "no-such-program-here"}}),
            "is not found",
        ),
        (
            json!({"journal": {"program": TEXT, "wait_ms": 5}}),
            "wait_ms",
        ),
        (
            json!({"journal": {"program": TEXT, "args": "x"}}),
            "list of texts",
        ),
        (
            json!({"journal": {"program": TEXT, "args": ["a\u{0}b"]}}),
            "holds no NUL",
        ),
        (
            json!({"journal": {"program": TEXT, "reads": [""]}}),
            "names none",
        ),
        // What a converter is let read is held to what an actor is: not where the run's own files lie.
        (
            json!({"journal": {"program": TEXT, "reads": ["."]}}),
            "lies there",
        ),
        (
            json!({"journal": {"program": TEXT, "reads": ["things"]}}),
            "lies there",
        ),
        (
            json!({"journal": {"program": TEXT, "reads": ["no-such-place"]}}),
            "is not there",
        ),
        (
            json!({"journal": {"program": TEXT, "other": 1}}),
            "must be a table",
        ),
        (json!({"Journal": {"program": TEXT}}), "must be a table"),
        (json!(["journal"]), "must be a table"),
    ] {
        let (code, said) = with(converters.clone());
        assert_ne!(code, 0, "{converters}: {said}");
        assert!(said.contains(why), "{converters}: {said}");
        assert!(!dir.join("journal.pala").exists(), "{converters}");
    }
    let (code, said) = with(json!({"journal": {"program": TEXT, "wait_ms": 1000, "args": []}}));
    assert_eq!(code, 0, "{said}");
}

/// A conversion that takes long is not a kernel gone silent, and a
/// converter that is still at work when everything is stopped is ended
/// with everything else.
#[test]
fn a_long_conversion_is_not_taken_for_silence_and_is_ended_by_a_full_stop() {
    for stopped in [false, true] {
        let dir = dir(if stopped { "long-stopped" } else { "long" });
        let things = dir.join("things");
        fs::write(things.join("in").join("table.csv"), "a,b").unwrap();
        fs::create_dir_all(dir.join("told")).unwrap();
        let pid_file = dir.join("told").join("pid");
        let slow = dir.join("told").join("slow.json");
        // It says that it is at work: by a process of its own where one can then be seen to be
        // gone, and elsewhere by a file.
        let at_work = if cfg!(target_os = "linux") {
            json!({"stub": "child", "pid_file": path(&pid_file)})
        } else {
            json!({"stub": "make", "path": path(&pid_file), "text": "at work"})
        };
        let steps = json!([
            at_work,
            {"stub": "sleep", "ms": if stopped { 60000 } else { 3000 }},
            {"stub": "make", "path": "made", "text": "made at length"},
        ]);
        fs::write(&slow, steps.to_string()).unwrap();
        let mut policy = policy();
        policy["allow"]["file_in"] = json!([{
            "to": "worker", "schema": "file/1", "types": "text/csv", "max_bytes": 100,
            "by": "slow", "makes": "text/markdown", "max_made_bytes": 100,
        }]);
        let steps =
            json!([{"stub": "until", "request": {"op": "recv"}}, {"stub": "sleep", "ms": 300}]);
        let file = described_as(&dir, policy, vec![("worker", steps)], "none");
        let mut run: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        run["watchdog"]["silence_ms"] = json!(1000);
        run["converters"] =
            json!({"slow": {"program": STUB, "args": [path(&slow), "noted"], "wait_ms": 30000}});
        fs::write(&file, run.to_string()).unwrap();
        let stop = dir.join("watch").join("stop");
        let stopper = stopped.then(|| {
            let pid_file = pid_file.clone();
            std::thread::spawn(move || {
                // Once the converter is at work: the file a person stops everything with.
                for _ in 0..600 {
                    if fs::read_to_string(&pid_file).is_ok_and(|pid| !pid.is_empty()) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                fs::write(&stop, "").unwrap();
            })
        });
        let began = std::time::Instant::now();
        let (code, said) = pscript_run(&[path(&file).as_str()]);
        if let Some(stopper) = stopper {
            stopper.join().unwrap();
        }
        if stopped {
            assert_ne!(code, 0, "{said}");
            assert!(
                began.elapsed() < std::time::Duration::from_secs(40),
                "{said}"
            );
            assert!(said_of(&said, "thing_entered").is_empty(), "{said}");
            // Not a converter that failed: nothing of the kind is on the record.
            assert!(!said.contains("its converter"), "{said}");
        } else {
            assert_eq!(code, 0, "{said}");
            assert!(said.contains("taken in: table.csv"), "{said}");
            assert_eq!(said_of(&said, "thing_entered").len(), 1, "{said}");
            assert!(names(&things.join("convert")).is_empty());
        }
        // What the converter started is gone with it, either way.
        #[cfg(target_os = "linux")]
        {
            let child = fs::read_to_string(&pid_file).unwrap();
            let gone = (0..100).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(50));
                !Path::new(&format!("/proc/{child}")).exists()
                    || fs::read_to_string(format!("/proc/{child}/stat"))
                        .is_ok_and(|stat| stat.contains(") Z "))
            });
            assert!(!child.is_empty() && gone, "left behind: {child}");
        }
    }
}

#[test]
fn a_file_is_taken_for_what_the_end_of_its_name_says() {
    use pscript_kernel::intake::kind_of;
    for (name, kind) in [
        ("a.wav", "audio/wav"),
        ("a.MP3", "audio/mpeg"),
        ("a.flac", "audio/flac"),
        ("a.ogg", "audio/ogg"),
        ("a.oga", "audio/ogg"),
        ("a.b.png", "image/png"),
        ("a.md", "text/markdown"),
        ("flac", "application/octet-stream"),
        ("a.opus", "application/octet-stream"),
    ] {
        assert_eq!(kind_of(name), kind, "{name}");
    }
}
