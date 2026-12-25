//! What a run's journal names by its digest, kept beside it; and the run's last record.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use pscript_kernel::canon;
use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-kept-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn actor(dir: &Path, id: &str, ports: Value, steps: Value) -> Value {
    let steps_file = dir.join(format!("{id}.steps.json"));
    fs::write(&steps_file, steps.to_string()).unwrap();
    json!({
        "manifest": {"actor": {"id": id, "class": "deliberative"}, "ports": ports},
        "program": STUB,
        "args": [steps_file, dir.join(format!("{id}.answers.json"))],
    })
}

/// A run in which the planner does these steps and the worker is there for a while.
fn described(dir: &Path, planner: Value, change: impl Fn(&mut Value)) -> PathBuf {
    described_for(dir, planner, 700, change)
}

/// The same, with the worker there for so long.
fn described_for(
    dir: &Path,
    planner: Value,
    worker_ms: u64,
    change: impl Fn(&mut Value),
) -> PathBuf {
    let take = json!([{"stub": "sleep", "ms": worker_ms}]);
    let mut run = json!({
        "policy": {
            "version": 1,
            "schema": {"task/1": {"text": "str"}},
            "allow": {
                "message": [{"from": "planner", "to": "worker", "schema": "task/1"}],
                "board": [{"area": "notes", "write": "planner", "read": "worker"}],
                "tool": [{"actor": "planner", "tool": "search"}],
            },
        },
        "actors": [
            actor(dir, "planner", json!({"out": {"tasks": "task/1"}}), planner),
            actor(dir, "worker", json!({"in": {"tasks": "task/1"}}), take),
        ],
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
        "confine": "none",
    });
    change(&mut run);
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    file
}

fn pscript_run(args: &[&str]) -> (i32, String) {
    let Output { status, stdout, .. } = Command::new(RUN).args(args).output().unwrap();
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
}

fn send(text: &str) -> Value {
    json!({"op": "send", "to": "worker", "schema": "task/1", "body": {"text": text}})
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn what_a_run_records_by_its_digest_is_kept_and_can_be_looked_at_again() {
    let dir = dir("kept");
    let patch = json!({"op": "board_patch", "area": "notes", "patch": {"k": [1, "два"]}});
    let call = json!({"op": "tool_call", "tool": "search", "args": {"q": "що"}});
    let result = json!({"op": "tool_result", "call": 0, "result": ["знайдено", 2]});
    let steps = json!([send("go"), send("go"), send("ще раз"), patch, call, result]);
    // The worker is there for long enough to be sent to, however slow the disk is.
    let file = described_for(&dir, steps, 4000, |_| ());
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    let kept = dir.join("journal.pala.bodies");
    assert!(
        said.contains(&format!(
            "what the journal names by its digest is kept in {}",
            kept.display()
        )),
        "{said}"
    );
    // One file for each thing, named by its digest, holding it as the digest was taken of it.
    let things = [
        json!({"text": "go"}),
        json!({"text": "ще раз"}),
        json!({"k": [1, "два"]}),
        json!({"q": "що"}),
        json!(["знайдено", 2]),
    ];
    let mut expected: Vec<String> = things
        .iter()
        .map(|thing| format!("{}.json", canon::digest(thing)))
        .collect();
    expected.sort();
    assert_eq!(names(&kept), expected);
    for thing in &things {
        let file = kept.join(format!("{}.json", canon::digest(thing)));
        assert_eq!(fs::read_to_string(file).unwrap(), canon::canonical(thing));
        assert!(said.contains(&canon::digest(thing)), "{said}");
    }
    let journal = dir.join("journal.pala");
    let (code, said) = pscript_run(&["--kept", journal.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(
            "5 thing(s) named by the journal; 5 kept and what they were, 0 not kept, 0 changed; 0 file(s) there that it does not name"
        ),
        "{said}"
    );
    // One removed: the journal still holds, and says it named something that is no longer kept.
    let gone = canon::digest(&things[1]);
    fs::remove_file(kept.join(format!("{gone}.json"))).unwrap();
    let (code, said) = pscript_run(&["--kept", journal.to_str().unwrap(), kept.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains(&format!("not kept: {gone}")), "{said}");
    assert!(
        said.contains("4 kept and what they were, 1 not kept, 0 changed"),
        "{said}"
    );
    let (code, said) = pscript_run(&["--verify", journal.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    // One changed: that is not passed. And one that no record names is counted.
    fs::write(kept.join("left.making"), "").unwrap();
    let spoilt = canon::digest(&things[0]);
    fs::write(kept.join(format!("{spoilt}.json")), "{\"text\":\"no\"}").unwrap();
    let (code, said) = pscript_run(&["--kept", journal.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(&format!("CHANGED: {spoilt}")), "{said}");
    assert!(
        said.contains("3 kept and what they were, 1 not kept, 1 changed; 1 file(s) there that it does not name"),
        "{said}"
    );
    // Looked for where nothing is kept, or in a journal that is not there: refused.
    let nowhere = dir.join("nowhere");
    let (code, said) = pscript_run(&[
        "--kept",
        journal.to_str().unwrap(),
        nowhere.to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("nothing is kept there") && !nowhere.exists(),
        "{said}"
    );
    let (code, _) = pscript_run(&["--kept", nowhere.to_str().unwrap()]);
    assert_eq!(code, 1);
    // A journal that does not hold is not gone by for what it names.
    let whole = fs::read(&journal).unwrap();
    fs::write(&journal, &whole[..whole.len() - 20]).unwrap();
    let (code, said) = pscript_run(&["--kept", journal.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("the journal does not hold") && !said.contains("thing(s)"),
        "{said}"
    );
    fs::write(&journal, "hello").unwrap();
    let (code, said) = pscript_run(&["--kept", journal.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("the journal does not hold"), "{said}");
}

/// What is there under a digest and is not what the digest is of is not
/// left for the record to name: the thing is written in its place.
#[test]
fn what_stands_under_a_digest_and_is_not_it_is_written_over() {
    let dir = dir("over");
    let kept = dir.join("journal.pala.bodies");
    fs::create_dir(&kept).unwrap();
    let body = json!({"text": "go"});
    let file = kept.join(format!("{}.json", canon::digest(&body)));
    fs::write(&file, "written by someone else").unwrap();
    let run = described(&dir, json!([send("go")]), |_| ());
    let (code, said) = pscript_run(&[run.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(fs::read_to_string(&file).unwrap(), canon::canonical(&body));
    let (code, said) = pscript_run(&["--kept", dir.join("journal.pala").to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
}

/// No actor is given the directory, anything in it, or anything it is in;
/// and it is a directory of its own, apart from the journal and the watchdog.
#[test]
fn what_is_kept_is_given_to_no_actor_and_is_kept_apart() {
    let dir = dir("apart");
    fs::create_dir_all(dir.join("held").join("kept")).unwrap();
    fs::create_dir_all(dir.join("journal.pala.bodies")).unwrap();
    fs::write(dir.join("journal.pala.bodies").join("some.json"), "").unwrap();
    fs::write(dir.join("held").join("kept").join("x"), "").unwrap();
    let given = |bodies: Value, key: &'static str, path: &'static str| {
        let file = described(&dir, json!([send("go")]), |run| {
            if !bodies.is_null() {
                run["bodies"] = bodies.clone();
            }
            run["actors"][1][key] = json!([path]);
        });
        pscript_run(&[file.to_str().unwrap()])
    };
    for (bodies, key, path) in [
        (json!(null), "writes", "journal.pala.bodies"),
        (json!(null), "reads", "journal.pala.bodies"),
        (json!(null), "reads", "journal.pala.bodies/some.json"),
        (json!("held/kept"), "writes", "held"),
        (json!("held/kept"), "reads", "held/kept/x"),
    ] {
        let (code, said) = given(bodies.clone(), key, path);
        assert_eq!(code, 1, "{bodies} {key} {path}: {said}");
        assert!(
            said.contains("is given to an actor, and what the journal names is kept lies there"),
            "{bodies} {key} {path}: {said}"
        );
        assert!(!said.contains("actor_started"), "{said}");
    }
    // With nothing kept, the same path is an actor's to have.
    let (code, said) = given(json!(false), "writes", "held");
    assert_eq!(code, 0, "{said}");
    for (bodies, why) in [
        (
            json!("watch"),
            "it is not the watchdog's, in it or around it",
        ),
        (
            json!("watch/kept"),
            "it is not the watchdog's, in it or around it",
        ),
        (json!("."), "the journal or its head file lies in it"),
    ] {
        let file = described(&dir, json!([send("go")]), |run| {
            run["bodies"] = bodies.clone()
        });
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{bodies}: {said}");
        assert!(said.contains(why), "{bodies}: {said}");
    }
    // A place named through something that is not there, and up again, is
    // not held against the others as another place: it is not taken at all.
    fs::create_dir_all(dir.join("b")).unwrap();
    for change in [
        json!({"bodies": "nowhere/../b"}),
        json!({"watchdog": {"dir": "nowhere/../watch", "silence_ms": 5000}}),
        json!({"journal": "nowhere/../journal.pala"}),
        json!({"journal_head": "nowhere/../head"}),
    ] {
        let file = described(&dir, json!([send("go")]), |run| {
            for (key, value) in change.as_object().unwrap() {
                run[key] = value.clone();
            }
            run["actors"][1]["writes"] = json!(["b", "watch"]);
        });
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{change}: {said}");
        assert!(
            said.contains("is named with \"..\" in it"),
            "{change}: {said}"
        );
        assert!(
            !dir.join("nowhere").exists() && !said.contains("actor_started"),
            "{change}: {said}"
        );
    }
    // A journal with nothing in it names nothing, and is not passed as one that holds.
    fs::write(dir.join("empty.pala"), b"").unwrap();
    let (code, said) = pscript_run(&[
        "--kept",
        dir.join("empty.pala").to_str().unwrap(),
        dir.join("b").to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("the journal does not hold"), "{said}");
    // A name for the watchdog's directory that leads there is that directory.
    #[cfg(unix)]
    {
        fs::create_dir_all(dir.join("watch")).unwrap();
        std::os::unix::fs::symlink(dir.join("watch"), dir.join("elsewhere")).unwrap();
        let file = described(&dir, json!([send("go")]), |run| {
            run["bodies"] = json!("elsewhere")
        });
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("it is not the watchdog's"), "{said}");
    }
}

#[test]
fn a_run_says_where_things_are_kept_or_that_they_are_not() {
    // Somewhere else.
    let dir1 = dir("elsewhere");
    let file = described(&dir1, json!([send("go")]), |run| {
        run["bodies"] = json!("kept/here")
    });
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(names(&dir1.join("kept").join("here")).len(), 1);
    assert!(!dir1.join("journal.pala.bodies").exists());
    // Beside the journal, in so many words.
    let file = described(&dir1, json!([send("go")]), |run| {
        run["bodies"] = json!(true)
    });
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(names(&dir1.join("journal.pala.bodies")).len(), 1);
    // Not at all: the run says so, and the journal names what nothing keeps.
    let dir2 = dir("none");
    let file = described(&dir2, json!([send("go")]), |run| {
        run["bodies"] = json!(false)
    });
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("what the journal names by its digest is not kept"),
        "{said}"
    );
    assert!(
        said.contains(&canon::digest(&json!({"text": "go"}))),
        "{said}"
    );
    assert_eq!(
        names(&dir2),
        [
            "journal.pala",
            "journal.pala.head",
            "planner.answers.json",
            "planner.steps.json",
            "run.json",
            "watch",
            "worker.answers.json",
            "worker.steps.json"
        ]
    );
    // What cannot be a place to keep things in is refused before anything is started.
    let dir3 = dir("refused");
    fs::write(dir3.join("a file"), "").unwrap();
    for (bodies, why) in [
        (
            json!("journal.pala"),
            "\"bodies\" is the journal or its head file",
        ),
        (
            json!("journal.pala.head"),
            "\"bodies\" is the journal or its head file",
        ),
        (
            json!(7),
            "\"bodies\" is a directory, or false for nothing kept",
        ),
        (
            json!(null),
            "\"bodies\" is a directory, or false for nothing kept",
        ),
        (json!("a file"), "what the journal names cannot be kept"),
        (
            json!("a file/under"),
            "what the journal names cannot be kept",
        ),
    ] {
        let file = described(&dir3, json!([send("go")]), |run| {
            run["bodies"] = bodies.clone()
        });
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{bodies}: {said}");
        assert!(said.contains(why), "{bodies}: {said}");
        assert!(
            !dir3.join("watch").join("running").exists(),
            "{bodies}: {said}"
        );
        assert!(!said.contains("actor_started"), "{bodies}: {said}");
    }
}

/// What cannot be kept is not recorded: the run ends as one whose journal failed.
#[test]
fn a_run_that_cannot_keep_what_it_records_is_ended_as_one_whose_journal_failed() {
    let dir = dir("fails");
    let steps = json!([{"stub": "sleep", "ms": 1500}, send("go"), {"stub": "sleep", "ms": 60_000}]);
    let file = described_for(&dir, steps, 60_000, |_| ());
    let run = Command::new(RUN)
        .arg(&file)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mark = dir.join("watch").join("running");
    let started = Instant::now();
    while !mark.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the run never began"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // Where things were to be kept there is now a file.
    let kept = dir.join("journal.pala.bodies");
    fs::remove_dir(&kept).unwrap();
    fs::write(&kept, "").unwrap();
    let done = run.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    assert_eq!(done.status.code(), Some(4), "{said}");
    assert!(said.contains("ended: journal down"), "{said}");
    // Why is said, and where.
    assert!(
        said.contains("what a record names could not be kept:")
            && said.contains("journal.pala.bodies"),
        "{said}"
    );
    // Nothing of the message is on the record, and the run did not say that it ended.
    assert!(
        !said.contains("\nmessage {") && !said.contains("run_ended"),
        "{said}"
    );
    assert!(mark.exists(), "{said}");
    let (code, said) = pscript_run(&["--verify", dir.join("journal.pala").to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
}

/// What is not a file is told before it is opened, and not waited on.
#[cfg(unix)]
#[test]
fn a_pipe_in_the_journals_place_is_not_waited_on() {
    let dir = dir("pipe");
    let pipe = dir.join("journal.pala");
    assert!(Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap()
        .success());
    fs::create_dir_all(dir.join("journal.pala.bodies")).unwrap();
    let mut reading = Command::new(RUN)
        .args(["--kept", pipe.to_str().unwrap()])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let ended = loop {
        match reading.try_wait().unwrap() {
            Some(status) => break Some(status),
            None if started.elapsed() > Duration::from_secs(20) => break None,
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    // One that waits is ended here, so that nothing is left waiting.
    let _ = reading.kill();
    let said = reading.wait_with_output().unwrap().stdout;
    let said = String::from_utf8_lossy(&said);
    assert_eq!(ended.and_then(|status| status.code()), Some(1), "{said}");
    assert!(said.contains("not a file"), "{said}");
}
