//! One run from beginning to end, through the program an operator starts.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pscript_kernel::head;
use pscript_kernel::pala::{verify_chain, verify_file};
use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");
const LIMIT: Duration = Duration::from_secs(60);

/// An empty directory for one test.
fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-run-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn manifest(id: &str, class: &str) -> Value {
    let mut manifest = json!({"actor": {"id": id, "class": class}});
    match id {
        "planner" => manifest["ports"] = json!({"out": {"tasks": "task/1"}}),
        "worker" => manifest["ports"] = json!({"in": {"tasks": "task/1"}}),
        _ => {}
    }
    manifest
}

/// A way to spoil a run's description, and what the refusal says.
type Spoil = (&'static str, fn(&mut Value));

/// An actor as a stub process doing these steps.
fn actor(dir: &Path, id: &str, class: &str, steps: Value) -> Value {
    let steps_file = dir.join(format!("{id}.steps.json"));
    fs::write(&steps_file, steps.to_string()).unwrap();
    json!({
        "manifest": manifest(id, class),
        "program": STUB,
        "args": [steps_file, dir.join(format!("{id}.answers.json"))],
    })
}

fn policy() -> Value {
    json!({
        "version": 1,
        "schema": {"task/1": {"text": "str"}},
        "allow": {"message": [{"from": "planner", "to": "worker", "schema": "task/1"}]},
    })
}

/// Write a run's description into its directory and give the file.
/// The watchdog of these runs waits long before it takes the kernel for silent: a machine that
/// stalls for some seconds, as one that runs many tests at once does, is not a kernel that hangs.
fn described(dir: &Path, actors: Vec<Value>) -> PathBuf {
    let run = json!({
        "policy": policy(),
        "actors": actors,
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 20000},
        // These tests are of the run. The stand-in actors keep their files
        // beside the journal, which a confined actor could not; confinement
        // has tests of its own.
        "confine": "none",
    });
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    file
}

fn pscript_run(args: &[&str]) -> (i32, String) {
    let Output { status, stdout, .. } = Command::new(RUN).args(args).output().unwrap();
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
}

fn exchange(dir: &Path) -> Vec<Value> {
    let send = json!({"op": "send", "to": "worker", "schema": "task/1", "body": {"text": "go"}});
    vec![
        actor(dir, "planner", "deliberative", json!([send])),
        actor(
            dir,
            "worker",
            "deliberative",
            json!([{"stub": "until", "request": {"op": "recv"}}]),
        ),
    ]
}

#[test]
fn a_run_goes_from_its_description_to_a_journal_that_holds() {
    let dir = dir("whole");
    let file = described(&dir, exchange(&dir));
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    // What was recorded is shown, in order, one line an event.
    let kinds: Vec<&str> = said
        .lines()
        .filter_map(|line| line.split_once(" {").map(|(kind, _)| kind))
        .collect();
    assert_eq!(
        &kinds[..3],
        ["policy_loaded", "actor_started", "actor_started"]
    );
    for kind in ["message", "delivered", "actor_exit"] {
        assert!(kinds.contains(&kind), "{kind} in {said}");
    }
    // The last record says the run is over, and how.
    assert_eq!(kinds.last(), Some(&"run_ended"), "{said}");
    assert!(
        said.contains("run_ended {\"ended_with_it\":[],\"how\":\"done\",\"run\":1}"),
        "{said}"
    );
    // What the one message was about is kept beside the journal, under its digest.
    let kept: Vec<_> = fs::read_dir(dir.join("journal.pala.bodies"))
        .unwrap()
        .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert_eq!(kept, ["{\"text\":\"go\"}"], "{said}");
    assert!(
        said.contains("ended: every actor's process has ended"),
        "{said}"
    );
    let journal = dir.join("journal.pala");
    let report = verify_file(&journal).unwrap();
    assert!(report.chain_ok() && report.whole() && report.bad_bodies.is_empty());
    // GENESIS, then one record for each line shown.
    assert_eq!(report.count as usize, 1 + kinds.len());
    assert!(!dir.join("watch").join("stop").exists());

    // The same run again continues the same journal, as a second opening, and says less when asked to.
    let (code, said) = pscript_run(&["--quiet", file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(said.lines().count(), 6, "{said}");
    // An unconfined run says what its `resume` file is worth.
    assert!(
        said.contains("sets itself and the others going again"),
        "{said}"
    );
    let again = verify_file(&journal).unwrap();
    assert!(again.chain_ok() && again.whole());
    assert_eq!(again.boot_ids.len(), 2);
    assert_eq!(again.count, 2 * report.count);
    let (code, said) = pscript_run(&["--verify", journal.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(
        said.contains("2 opening(s)") && said.contains("the chain is sound"),
        "{said}"
    );
    assert!(
        said.contains("journal.pala.head: the journal is what it says"),
        "{said}"
    );
}

/// The journal's head file is kept by the run, and a journal that is not
/// what it says is neither continued nor passed as holding.
#[test]
fn a_run_keeps_the_journals_head_file_and_holds_to_it() {
    let dir = dir("headed");
    let file = described(&dir, exchange(&dir));
    let run = |dir: &Path| {
        // The stub actors write their answers once; a second run needs them gone.
        for name in ["planner.answers.json", "worker.answers.json"] {
            let _ = fs::remove_file(dir.join(name));
        }
        pscript_run(&["--quiet", file.to_str().unwrap()])
    };
    let (journal, head) = (dir.join("journal.pala"), dir.join("journal.pala.head"));
    assert_eq!(run(&dir).0, 0);
    let whole = fs::read(&journal).unwrap();
    let (report, records) = verify_chain(&whole);
    let mark = head::read(&head, None).unwrap().mark;
    assert_eq!(
        (mark.count, mark.head),
        (report.count, report.head.unwrap())
    );
    assert_eq!(mark.whole_len, whole.len() as u64);

    // The last three records cut off: read alone, the journal is sound.
    let cut = records[records.len() - 3].offset as usize;
    fs::write(&journal, &whole[..cut]).unwrap();
    assert!(verify_file(&journal).unwrap().chain_ok());
    let (code, said) = pscript_run(&["--verify", journal.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("the chain is sound"), "{said}");
    assert!(
        said.contains("NOT what it says") && said.contains("a tail was cut off"),
        "{said}"
    );
    let (code, said) = run(&dir);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refused:") && said.contains("a tail was cut off"),
        "{said}"
    );
    assert_eq!(
        fs::read(&journal).unwrap(),
        &whole[..cut],
        "nothing was added"
    );

    // The journal put back, the head file gone: not continued either.
    fs::write(&journal, &whole).unwrap();
    fs::remove_file(&head).unwrap();
    let (code, said) = run(&dir);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("head file") && said.contains("is not there"),
        "{said}"
    );
    assert_eq!(fs::read(&journal).unwrap(), whole);
    assert!(
        !head.exists(),
        "no head file is made for a journal that is there"
    );
    // Nor is it passed, or a tail set aside, as if there had never been one.
    for what in ["--verify", "--set-aside"] {
        let (code, said) = pscript_run(&[what, journal.to_str().unwrap()]);
        assert_eq!(code, 1, "{said}");
        assert!(
            said.contains("is not there") && said.contains("--no-head"),
            "{said}"
        );
    }
    // Asked in so many words, the journal is read alone, and that is said.
    let (code, said) = pscript_run(&["--verify", journal.to_str().unwrap(), "--no-head"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("read alone: a tail cut off"), "{said}");

    // A head file is given by a deliberate act, and says what it cannot say.
    let (code, said) = pscript_run(&["--give-head", journal.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("Whether anything was cut off before now"),
        "{said}"
    );
    assert!(
        head::read(&head, None).unwrap().mark == mark,
        "it is the head the run had left"
    );
    assert_eq!(
        pscript_run(&["--give-head", journal.to_str().unwrap()]).0,
        1
    );
    assert_eq!(run(&dir).0, 0);
    assert_eq!(verify_file(&journal).unwrap().boot_ids.len(), 2);

    // A head file kept elsewhere is named in the description, and on the command line.
    let dir = self::dir("headed-elsewhere");
    fs::create_dir(dir.join("kept")).unwrap();
    let mut described: Value =
        serde_json::from_slice(&fs::read(self::described(&dir, exchange(&dir))).unwrap()).unwrap();
    described["journal_head"] = json!("kept/head");
    let file = dir.join("run.json");
    fs::write(&file, described.to_string()).unwrap();
    let (code, said) = pscript_run(&["--quiet", file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    let (journal, head) = (dir.join("journal.pala"), dir.join("kept").join("head"));
    assert!(head.exists() && !dir.join("journal.pala.head").exists());
    let (code, said) = pscript_run(&[
        "--verify",
        journal.to_str().unwrap(),
        head.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("the journal is what it says"), "{said}");
    // A head file that is named and is not there is not passed over.
    let (code, said) = pscript_run(&["--verify", journal.to_str().unwrap(), "no-such-head"]);
    assert_eq!(code, 1, "{said}");
    // The one beside the journal is not there either, here: the journal is not passed without it.
    assert_eq!(pscript_run(&["--verify", journal.to_str().unwrap()]).0, 1);

    // A torn tail is set aside by the head file that is named, and not below what it holds.
    let whole = fs::read(&journal).unwrap();
    let mut zeroed = whole.clone();
    *zeroed.last_mut().unwrap() = 0;
    fs::write(&journal, &zeroed).unwrap();
    let (code, said) = pscript_run(&["--quiet", file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    let named = [
        "--set-aside",
        journal.to_str().unwrap(),
        head.to_str().unwrap(),
    ];
    let (code, said) = pscript_run(&named);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("nothing was changed"), "{said}");
    assert_eq!(fs::read(&journal).unwrap(), zeroed);
    // Read alone, the same record would have been cut off.
    let mut longer = whole.clone();
    longer.extend_from_slice(&[0; 30]);
    fs::write(&journal, &longer).unwrap();
    let (code, said) = pscript_run(&["--quiet", file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    // The run says how to set the tail aside, head file and all.
    // (The head file is shown as the description names it, so only its name is looked for.)
    assert!(
        said.contains(&format!("pscript-run --set-aside {} ", journal.display()))
            && said.trim_end().ends_with("head"),
        "{said}"
    );
    // Not without its head file while that lies beside it: the two would part.
    let beside = PathBuf::from(format!("{}.head", journal.display()));
    fs::copy(&head, &beside).unwrap();
    let alone = ["--set-aside", journal.to_str().unwrap(), "--no-head"];
    let (code, said) = pscript_run(&alone);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("would leave the two apart"), "{said}");
    assert_eq!(fs::read(&journal).unwrap(), longer);
    fs::remove_file(&beside).unwrap();
    let (code, said) = pscript_run(&named);
    assert_eq!(code, 0, "{said}");
    assert_eq!(fs::read(&journal).unwrap(), whole);

    // A head file given to a journal goes where it is named.
    let dir = self::dir("headed-given");
    let (journal, head) = (dir.join("journal.pala"), dir.join("the-head"));
    drop(pscript_kernel::pala::PalaJournal::create(&journal, [1; 16]).unwrap());
    let given = [
        "--give-head",
        journal.to_str().unwrap(),
        head.to_str().unwrap(),
    ];
    assert_eq!(pscript_run(&given).0, 0);
    assert!(head.exists() && !dir.join("journal.pala.head").exists());
}

#[test]
fn a_run_that_would_not_do_starts_nothing() {
    let dir = dir("refused");
    let nothing_made = |dir: &Path| {
        !dir.join("journal.pala").exists()
            && !dir.join("journal.pala.head").exists()
            && !dir.join("watch").exists()
    };
    // A policy with a finding: a rule about an actor that is not there.
    let file = described(
        &dir,
        vec![actor(&dir, "planner", "deliberative", json!([]))],
    );
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("finding(s); this policy may not run"),
        "{said}"
    );
    assert!(nothing_made(&dir));

    let spoil: [Spoil; 23] = [
        ("to write, and a program of the run lies there", |run| {
            let programs = Path::new(STUB).parent().unwrap();
            run["actors"][0]["writes"] = json!([programs]);
        }),
        (
            "is given to an actor, and the watchdog's directory lies there",
            |run| {
                run["watchdog"]["dir"] = json!("kept");
                run["actors"][1]["reads"] = json!(["kept/inside"]);
            },
        ),
        ("is given to an actor, and the journal lies there", |run| {
            run["actors"][1]["writes"] = json!(["."])
        }),
        ("\"confine\" is \"required\" or \"none\"", |run| {
            run["confine"] = json!("maybe")
        }),
        ("\"reads\" must be a list of paths", |run| {
            run["actors"][0]["reads"] = json!("planner.steps.json")
        }),
        ("\"writes\" must be a list of paths", |run| {
            run["actors"][0]["writes"] = json!([""])
        }),
        ("no-such-path is not there", |run| {
            run["actors"][0]["reads"] = json!(["no-such-path"])
        }),
        ("\"journal_head\" is the journal itself", |run| {
            run["journal_head"] = json!("journal.pala")
        }),
        ("needs \"journal_head\"", |run| {
            run["journal_head"] = json!(7)
        }),
        ("is not found", |run| {
            run["actors"][1]["program"] = json!("./no-such-program")
        }),
        ("is not found", |run| {
            run["actors"][1]["program"] = json!("no-such-program-on-the-path")
        }),
        ("the watchdog: the program", |run| {
            run["watchdog"]["program"] = json!("./no-such-watchdog")
        }),
        ("is there twice", |run| {
            run["actors"][1] = run["actors"][0].clone()
        }),
        ("a whole number from 100 to 600000", |run| {
            run["watchdog"]["silence_ms"] = json!(5)
        }),
        ("\"args\" must be a list of texts", |run| {
            run["actors"][0]["args"] = json!(["a\u{0}b"])
        }),
        ("\"env\" must be a table of texts", |run| {
            run["actors"][0]["env"] = json!({"A=B": "c"})
        }),
        ("not known", |run| run["extra"] = json!(1)),
        ("not known", |run| run["actors"][0]["cwd"] = json!("/")),
        ("not known", |run| run["watchdog"]["latch"] = json!(false)),
        ("needs \"journal\"", |run| run["journal"] = json!("")),
        ("needs a \"watchdog\"", |run| {
            run.as_object_mut().unwrap().remove("watchdog");
        }),
        ("\"args\" must be a list of texts", |run| {
            run["actors"][0]["args"] = json!([1])
        }),
        ("needs \"silence_ms\"", |run| {
            run["watchdog"]["silence_ms"] = json!("2000")
        }),
    ];
    fs::create_dir_all(dir.join("kept").join("inside")).unwrap();
    for (why, change) in spoil {
        let file = described(&dir, exchange(&dir));
        let mut run: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        change(&mut run);
        fs::write(&file, run.to_string()).unwrap();
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains(why), "{why} in {said}");
        assert!(nothing_made(&dir), "{why}");
    }

    // Started wrongly, it says how it is started.
    let not_json = dir.join("not.json");
    fs::write(&not_json, "{").unwrap();
    for args in [
        &[][..],
        &["--verify"],
        &["--quiet"],
        &["--other", "x"],
        &["a", "b"],
        &[not_json.to_str().unwrap()],
        &["no-such-file.json"],
    ] {
        assert_eq!(pscript_run(args).0, 2, "{args:?}");
    }
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < LIMIT, "waited too long for: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The watchdog's nth report, once it is there and whole.
#[cfg(unix)]
fn report_of(dir: &Path, n: u32) -> Value {
    let file = dir.join("watch").join(format!("full-stop-{n}.json"));
    let read = || serde_json::from_slice::<Value>(&fs::read(&file).ok()?).ok();
    wait_for("the watchdog's report", || read().is_some());
    read().unwrap()
}

fn asleep(dir: &Path, id: &str, class: &str, ms: u64) -> Value {
    actor(dir, id, class, json!([{"stub": "sleep", "ms": ms}]))
}

#[test]
fn the_stop_file_ends_a_run_and_holds_the_next_one_off() {
    let dir = dir("stop");
    let actors = vec![
        asleep(&dir, "planner", "deliberative", 60_000),
        asleep(&dir, "worker", "deliberative", 60_000),
        // The stop spares the fallback; the run ends it as it closes.
        asleep(&dir, "safe", "fallback", 60_000),
    ];
    let file = described(&dir, actors);
    let mut run = Command::new(RUN)
        .arg(&file)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let journal = dir.join("journal.pala");
    // What the run shows is followed as it comes: its journal is locked
    // while it runs, and where a lock keeps others out it cannot be read.
    let shown = Arc::new(Mutex::new(String::new()));
    let reader = {
        let (shown, out) = (Arc::clone(&shown), run.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let mut shown = shown.lock().unwrap();
                shown.push_str(&line);
                shown.push('\n');
            }
        })
    };
    wait_for("the run to begin", || {
        shown.lock().unwrap().matches("\nactor_started {").count() == 3
    });
    let stopped = Instant::now();
    fs::write(dir.join("watch").join("stop"), "anna\n").unwrap();
    let status = run.wait().unwrap();
    reader.join().unwrap();
    let said = shown.lock().unwrap().clone();
    assert_eq!(status.code(), Some(3), "{said}");
    assert!(said.contains("full_stop {"), "{said}");
    assert!(said.contains("\"operator\":\"anna\""), "{said}");
    assert!(
        said.contains("full stop: every actor's process is ended"),
        "{said}"
    );
    assert!(
        !dir.join("safe.answers.json").exists(),
        "the fallback was ended, not waited for"
    );
    // The stop, then the end of the run, and nothing after.
    let stop_at = said.find("full_stop {").unwrap();
    // The fallback, which the stop spared, was there when the run was ended, and was ended with it.
    let end_at = said
        .find("run_ended {\"ended_with_it\":[\"safe\"],\"how\":\"full-stop\"")
        .expect(&said);
    assert!(
        stop_at < end_at && !said[end_at..].contains("\nactor_exit"),
        "{said}"
    );
    assert!(said.contains("ended: full stop"), "{said}");
    // What the stop ended did not end by itself, and is not on the record as if it had.
    assert!(
        !said.contains("actor_exit {\"actor\":\"planner\""),
        "{said}"
    );
    assert!(!said.contains("actor_exit {\"actor\":\"worker\""), "{said}");
    assert!(
        stopped.elapsed() < Duration::from_secs(30),
        "it did not wait for the sleepers"
    );
    let report = verify_file(&journal).unwrap();
    assert!(report.chain_ok() && report.whole());

    // The latch holds: nothing is started, and nothing is added to the journal.
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("a full stop is in effect: remove"), "{said}");
    assert_eq!(fs::read(&journal).unwrap().len() as u64, report.whole_len);
    assert_eq!(verify_file(&journal).unwrap().count, report.count);
}

/// A run and what it shows, followed as it comes.
fn begun(
    file: &Path,
    actors: usize,
) -> (
    std::process::Child,
    Arc<Mutex<String>>,
    std::thread::JoinHandle<()>,
) {
    let mut run = Command::new(RUN)
        .arg(file)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let shown = Arc::new(Mutex::new(String::new()));
    let reader = {
        let (shown, out) = (Arc::clone(&shown), run.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let mut shown = shown.lock().unwrap();
                shown.push_str(&line);
                shown.push('\n');
            }
        })
    };
    wait_for("the run to begin", || {
        shown.lock().unwrap().matches("\nactor_started {").count() == actors
    });
    (run, shown, reader)
}

/// The `end` file ends a run in order: every actor is stopped on the record,
/// nothing is latched, and the run can be begun again. That is what a
/// machine being shut down asks for; a full stop is the operator's.
#[test]
fn the_end_file_ends_a_run_in_order_and_it_may_be_begun_again() {
    let dir = dir("end");
    let actors = vec![
        asleep(&dir, "planner", "deliberative", 60_000),
        asleep(&dir, "worker", "deliberative", 60_000),
        // No stop reaches a fallback: it is not waited for, and is ended with the run.
        asleep(&dir, "safe", "fallback", 60_000),
    ];
    let file = described(&dir, actors);
    let (end, stop) = (
        dir.join("watch").join("end"),
        dir.join("watch").join("stop"),
    );
    let journal = dir.join("journal.pala");

    let (mut run, shown, reader) = begun(&file, 3);
    let asked = Instant::now();
    fs::write(&end, "").unwrap();
    let status = run.wait().unwrap();
    reader.join().unwrap();
    let said = shown.lock().unwrap().clone();
    assert_eq!(status.code(), Some(6), "{said}");
    assert!(
        asked.elapsed() < Duration::from_secs(30),
        "it did not wait for the sleepers"
    );
    let request = "stop_request {\"by\":\"operator:end-file\",\"level\":\"stop\",\"target\":\"@all\",\"why\":\"the run was asked to end\"}";
    assert!(said.contains(request), "{said}");
    for actor in ["planner", "worker"] {
        let effect = format!("stop_effect {{\"actor\":\"{actor}\",\"cause\":\"operator:end-file\"");
        assert!(said.contains(&effect), "{said}");
    }
    assert!(!said.contains("stop_effect {\"actor\":\"safe\""), "{said}");
    assert!(!said.contains("full_stop {"), "{said}");
    // The run's last record says it was asked to end, and that the fallback was ended with it.
    assert!(
        said.contains("run_ended {\"ended_with_it\":[\"safe\"],\"how\":\"asked\""),
        "{said}"
    );
    assert!(
        said.contains("ended: asked to end; it may be begun again"),
        "{said}"
    );
    // It ended when the stopped actors' processes had, not after waiting its limit out for the fallback.
    assert!(!said.contains("had ended in time"), "{said}");
    // Heeded, the file is gone; and nothing holds the next run off.
    let running = dir.join("watch").join("running");
    assert!(!end.exists() && !stop.exists() && !running.exists());
    let first = verify_file(&journal).unwrap();
    assert!(first.chain_ok() && first.whole());

    // A file left from before, as when a run had already ended when it was
    // asked to, is not a wish for the next run to end.
    fs::write(&end, "").unwrap();
    let (mut run, shown, reader) = begun(&file, 3);
    assert!(
        !end.exists(),
        "one left from before is removed as a run begins"
    );
    assert!(run.try_wait().unwrap().is_none(), "the run goes on");
    // While it goes on it says so, and a second run there is refused and changes nothing.
    assert!(running.exists());
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("did not end in order, or is still going"),
        "{said}"
    );
    assert!(running.exists() && run.try_wait().unwrap().is_none());
    // A full stop is what the run ends by, though it is asked to end as well.
    fs::write(&stop, "anna\n").unwrap();
    fs::write(&end, "").unwrap();
    let asked = Instant::now();
    let status = run.wait().unwrap();
    reader.join().unwrap();
    let said = shown.lock().unwrap().clone();
    assert_eq!(status.code(), Some(3), "{said}");
    assert!(said.contains("full_stop {"), "{said}");
    assert!(said.contains("\"how\":\"full-stop\""), "{said}");
    assert!(!said.contains("operator:end-file"), "{said}");
    assert!(
        asked.elapsed() < Duration::from_secs(30),
        "it did not wait for the fallback"
    );
    // The stop holds the next run off; the wish to end and the run's mark are gone.
    assert!(stop.exists() && !end.exists() && !running.exists());
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("a full stop is in effect"), "{said}");
    let second = verify_file(&journal).unwrap();
    assert!(second.chain_ok() && second.whole() && second.count > first.count);

    // A wish to end that cannot be taken away is said, and the run is not reported as it was not.
    fs::remove_file(&stop).unwrap();
    let (mut run, shown, reader) = begun(&file, 3);
    fs::create_dir(&end).unwrap();
    assert_eq!(run.wait().unwrap().code(), Some(6));
    reader.join().unwrap();
    assert!(!end.exists(), "{}", shown.lock().unwrap());
}

/// A journal that can no longer be written ends the run, and the run's
/// mark is left: nothing begins there again until someone has looked.
#[cfg(unix)]
#[test]
fn a_run_whose_journal_fails_is_ended_and_holds_the_next_one_off() {
    let dir = dir("journal-fails");
    let send = json!({"op": "send", "to": "worker", "schema": "task/1", "body": {"text": "go ".repeat(40)}});
    let mut steps = vec![send; 600];
    steps.push(json!({"stub": "sleep", "ms": 60_000}));
    let actors = vec![
        actor(&dir, "planner", "deliberative", json!(steps)),
        asleep(&dir, "worker", "deliberative", 60_000),
    ];
    let file = described(&dir, actors);
    // No file of the run may grow past a limit the journal meets after it
    // has begun; what the system does to a process that tries is ignored,
    // so that the write fails as a full disk makes it fail.
    let limited = "trap '' XFSZ; ulimit -f 64; exec \"$0\" \"$1\"";
    let run = Command::new("sh")
        .args(["-c", limited, RUN, file.to_str().unwrap()])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stdout).into_owned();
    assert_eq!(run.status.code(), Some(4), "{said}");
    assert!(said.contains("the journal could not be written"), "{said}");
    assert!(
        said.contains("is left: no run begins here until it is removed"),
        "{said}"
    );
    assert!(said.contains("ended: journal down"), "{said}");
    let watch = dir.join("watch");
    assert!(watch.join("running").exists() && !watch.join("stop").exists());
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("did not end in order"), "{said}");
}

/// A run that nothing was started of leaves no mark: what was wrong can be
/// put right and the run begun.
#[test]
fn a_run_of_which_nothing_was_started_leaves_no_mark() {
    let dir = dir("unmarked");
    let mut actors = exchange(&dir);
    actors[1]["program"] = json!("no-such-program-anywhere");
    let file = described(&dir, actors);
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(!dir.join("watch").join("running").exists(), "{said}");
    // Nor does one whose watchdog is no watchdog, which is found out only once the mark is made.
    let file = described(&dir, exchange(&dir));
    let mut run: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    run["watchdog"]["program"] = json!(STUB);
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("refused: "), "{said}");
    assert!(!dir.join("watch").join("running").exists(), "{said}");
    // And one that is there, whatever it is, holds a run off before the journal is touched.
    fs::create_dir_all(dir.join("watch").join("running")).unwrap();
    let before = fs::read(dir.join("journal.pala")).ok();
    let file = described(&dir, exchange(&dir));
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("remove it to permit a start"), "{said}");
    assert_eq!(fs::read(dir.join("journal.pala")).ok(), before);
    fs::remove_dir(dir.join("watch").join("running")).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(!dir.join("watch").join("running").exists());
}

/// The operator's interrupt ends the program, not the stop: the watchdog makes the stop.
#[cfg(unix)]
#[test]
fn a_run_whose_program_is_ended_is_stopped_by_the_watchdog() {
    let dir = dir("killed");
    let pid_file = dir.join("child.pid");
    let child = json!([{"stub": "child", "pid_file": pid_file}, {"stub": "sleep", "ms": 60000}]);
    let actors = vec![
        actor(&dir, "planner", "deliberative", child),
        asleep(&dir, "worker", "deliberative", 60_000),
        // Without the kernel nothing is left running, not even the fallback.
        asleep(&dir, "safe", "fallback", 60_000),
    ];
    let file = described(&dir, actors);
    let mut run = Command::new(RUN)
        .arg(&file)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_for("the planner to start a process of its own", || {
        fs::read_to_string(&pid_file).is_ok_and(|pid| !pid.is_empty())
    });
    // Every actor has been started, and so is in the watchdog's hands.
    wait_for("the run to begin", || {
        verify_file(dir.join("journal.pala")).is_ok_and(|report| report.count >= 5)
    });
    run.kill().unwrap();
    run.wait().unwrap();
    let stop = dir.join("watch").join("stop");
    // The file is there a moment before what it says is: waited for until it has an ending.
    wait_for("the watchdog's stop", || {
        fs::read_to_string(&stop).is_ok_and(|said| said.ends_with('\n'))
    });
    assert_eq!(
        fs::read_to_string(&stop).unwrap(),
        "(watchdog)\nkernel-gone\n"
    );
    let told = report_of(&dir, 1);
    assert_eq!(told["killed"], json!(["planner", "worker", "safe"]));
    assert_eq!(told["left_running"], json!([]));
    #[cfg(target_os = "linux")]
    {
        let child = fs::read_to_string(&pid_file).unwrap();
        wait_for("the planner's child to be ended", || {
            !fs::read_to_string(format!("/proc/{child}/stat")).is_ok_and(|s| !s.contains(") Z "))
        });
    }
    // What the kernel was writing when it was ended is whole or a torn tail, never damage.
    let report = verify_file(dir.join("journal.pala")).unwrap();
    assert!(report.chain_ok() && report.damaged_at.is_none());
    // The run did not end in order, and its mark says so: with the stop
    // taken away, as if the watchdog had not lived to make it, the next run
    // is still held off.
    let running = dir.join("watch").join("running");
    assert!(running.exists());
    fs::remove_file(&stop).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("did not end in order"), "{said}");
    assert!(running.exists() && !stop.exists());
}

#[test]
fn a_run_whose_actor_fails_does_not_end_as_if_all_were_well() {
    let dir = dir("failed");
    let mut actors = exchange(&dir);
    // The worker's program ends at once, with a failure: it is given no steps to do.
    actors[1]["args"] = json!(["no-such-steps.json", "worker.answers.json"]);
    let file = described(&dir, actors);
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 5, "{said}");
    assert!(
        said.contains("a process ended with a failure: worker: exit "),
        "{said}"
    );
    assert!(said.contains("\"reason\":\"closed: exit "), "{said}");
    assert!(said.contains("\"how\":\"actor-failed\""), "{said}");
    let report = verify_file(dir.join("journal.pala")).unwrap();
    assert!(report.chain_ok() && report.whole());
}

/// The kernel ends a process with the signal that cannot be caught. A process
/// ended by the same signal from elsewhere was not ended by the kernel.
#[cfg(target_os = "linux")]
#[test]
fn an_actor_killed_by_something_else_is_not_written_down_as_ended_by_the_kernel() {
    let dir = dir("killed-outside");
    let mut actors = exchange(&dir);
    actors[1]["program"] = json!("/bin/sh");
    actors[1]["args"] = json!(["-c", "kill -9 $$"]);
    let file = described(&dir, actors);
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 5, "{said}");
    assert!(
        said.contains("a process ended with a failure: worker: signal 9"),
        "{said}"
    );
    assert!(said.contains("\"reason\":\"closed: signal 9\""), "{said}");
    assert!(
        !said.contains("worker\",\"reason\":\"closed: ended by the kernel"),
        "{said}"
    );
}

#[test]
fn programs_and_paths_are_taken_from_where_the_description_is() {
    let dir = dir("placed");
    let name = format!("stub-actor{}", std::env::consts::EXE_SUFFIX);
    fs::copy(STUB, dir.join(&name)).unwrap();
    fs::write(
        dir.join("planner.steps.json"),
        json!([{"stub": "env", "name": "GIVEN"}, {"stub": "env", "name": "PATH"}]).to_string(),
    )
    .unwrap();
    // A journal file that is there and empty is begun, not refused.
    fs::write(dir.join("journal.pala"), "").unwrap();
    let run = json!({
        "policy": {"version": 1},
        "actors": [{
            "manifest": manifest("only", "deliberative"),
            "program": "./stub-actor",
            // Not placed by the run: the process starts where the description is.
            "args": ["planner.steps.json", "planner.answers.json"],
            "env": {"GIVEN": "this"},
        }],
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 20000},
        "confine": "none",
    });
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    // Started from somewhere else.
    let Output { status, stdout, .. } = Command::new(RUN)
        .args(["--quiet", file.to_str().unwrap()])
        .current_dir(std::env::temp_dir())
        .output()
        .unwrap();
    assert_eq!(
        status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&stdout)
    );
    let answers: Value =
        serde_json::from_slice(&fs::read(dir.join("planner.answers.json")).unwrap()).unwrap();
    // It got what was given for it, and nothing of the operator's.
    assert_eq!(answers, json!(["this", null]));
    assert_eq!(verify_file(dir.join("journal.pala")).unwrap().count, 5);
}

#[test]
fn a_journal_that_does_not_hold_is_said_so_and_its_torn_tail_can_be_set_aside() {
    let dir = dir("journal");
    let file = described(&dir, exchange(&dir));
    assert_eq!(pscript_run(&["--quiet", file.to_str().unwrap()]).0, 0);
    let journal = dir.join("journal.pala");
    let path = journal.to_str().unwrap();
    let good = fs::read(&journal).unwrap();

    // A record cut short, as a crash leaves it.
    fs::write(&journal, [&good[..], b"PALA\x01\x00"].concat()).unwrap();
    let (code, said) = pscript_run(&["--verify", path]);
    assert_eq!(code, 1);
    assert!(
        said.contains("NOT sound") && said.contains("torn at Some"),
        "{said}"
    );
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1);
    assert!(said.contains("set the torn tail aside"), "{said}");
    let (code, said) = pscript_run(&["--set-aside", path]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("the torn tail is now in"), "{said}");
    assert_eq!(fs::read(&journal).unwrap(), good);
    let (code, said) = pscript_run(&["--set-aside", path]);
    assert_eq!(code, 0);
    assert!(said.contains("nothing to do"), "{said}");
    assert_eq!(pscript_run(&["--verify", path]).0, 0);

    // Damage is not a tail: it is said, nothing is cut, and no run is added to it.
    let mut damaged = good.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 0x40;
    fs::write(&journal, &damaged).unwrap();
    let (code, said) = pscript_run(&["--verify", path]);
    assert_eq!(code, 1);
    assert!(said.contains("NOT sound"), "{said}");
    let (_, said) = pscript_run(&["--set-aside", path]);
    assert!(!said.contains("is now in"), "{said}");
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1);
    assert!(said.starts_with("refused: "), "{said}");
    assert_eq!(fs::read(&journal).unwrap(), damaged);
    assert_eq!(pscript_run(&["--verify", "no-such-journal"]).0, 1);
    assert_eq!(pscript_run(&["--set-aside", "no-such-journal"]).0, 1);
}

/// What the operating system leaves a confined actor's process with, tried
/// from inside it.
#[cfg(target_os = "linux")]
#[test]
fn a_confined_actor_reaches_what_it_was_given_and_nothing_else() {
    use std::net::{TcpListener, UdpSocket};
    let able = pscript_confine::probe();
    assert!(
        able.files,
        "this test needs a kernel with Landlock: {}",
        able.told()
    );
    let dir = dir("confined");
    // The actor's own corner, and things it was not given.
    let (own, given, secret) = (
        dir.join("own"),
        dir.join("given.txt"),
        dir.join("secret.txt"),
    );
    fs::create_dir(&own).unwrap();
    fs::write(&given, "for the actor").unwrap();
    fs::write(&secret, "not for the actor").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let datagrams = UdpSocket::bind("127.0.0.1:0").unwrap();
    datagrams.set_nonblocking(true).unwrap();
    // A named local socket, in the one place the actor may write: the rules
    // about files do not stand between it and the actor.
    let named = std::os::unix::net::UnixListener::bind(own.join("socket")).unwrap();
    named.set_nonblocking(true).unwrap();
    let path = |path: &Path| path.to_str().unwrap().to_string();
    let tries = json!([
        {"stub": "try", "read": path(&given)},
        {"stub": "try", "read": path(&own)},
        {"stub": "try", "write": path(&own.join("made.txt"))},
        {"stub": "try", "run": ["true"]},
        {"stub": "try", "pair": "stream"},
        // Everything from here on is refused.
        {"stub": "try", "read": path(&secret)},
        {"stub": "try", "read": path(&dir)},
        {"stub": "try", "read": path(&dir.join("journal.pala"))},
        {"stub": "try", "read": path(&dir.join("journal.pala.head"))},
        {"stub": "try", "read": path(&dir.join("run.json"))},
        {"stub": "try", "write": path(&given)},
        {"stub": "try", "append": path(&given)},
        {"stub": "try", "write": path(&dir.join("watch").join("stop"))},
        {"stub": "try", "write": path(&dir.join("new.txt"))},
        {"stub": "try", "remove": path(&secret)},
        {"stub": "try", "write": path(&std::env::temp_dir().join("pscript-confined-escape"))},
        {"stub": "try", "connect": listener.local_addr().unwrap().to_string()},
        {"stub": "try", "datagram": datagrams.local_addr().unwrap().to_string()},
        {"stub": "try", "run": ["kill", "-0", std::process::id().to_string()]},
        {"stub": "try", "run": ["unshare", "--user", "true"]},
        {"stub": "try", "local": path(&own.join("socket"))},
        {"stub": "try", "pair": "datagram"},
        // What is recorded about a file it may not open, and about its own.
        {"stub": "try", "run": ["chmod", "000", path(&dir.join("watch"))]},
        {"stub": "try", "run": ["chmod", "600", path(&secret)]},
        {"stub": "try", "run": ["chmod", "600", path(&own.join("made.txt"))]},
        // Another process, by other means than a signal.
        {"stub": "try", "run": ["prlimit", "--pid", std::process::id().to_string(), "--core=0:0"]},
        {"stub": "try", "run": ["renice", "-n", "0", "-p", std::process::id().to_string()]},
        // A session of its own, where what stops its group would not reach.
        {"stub": "try", "run": ["setsid", "true"]},
    ]);
    fs::write(own.join("steps.json"), tries.to_string()).unwrap();
    let run = json!({
        "policy": {"version": 1},
        "actors": [{
            "manifest": manifest("only", "deliberative"),
            "program": STUB,
            "args": ["own/steps.json", "own/answers.json"],
            "reads": ["given.txt"],
            "writes": ["own"],
        }],
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 20000},
    });
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("confinement: files and sockets (Landlock"),
        "{said}"
    );
    let answers: Vec<String> =
        serde_json::from_slice(&fs::read(own.join("answers.json")).unwrap()).unwrap();
    let mut expected = vec!["done"; 5];
    expected.extend(["refused"; 23]);
    if !able.signals {
        expected[18] = "done"; // an older kernel does not stop signals
    }
    assert_eq!(answers, expected);
    // And nothing it was refused happened.
    assert_eq!(fs::read_to_string(&given).unwrap(), "for the actor");
    assert_eq!(fs::read_to_string(&secret).unwrap(), "not for the actor");
    assert!(!dir.join("watch").join("stop").exists() && !dir.join("new.txt").exists());
    assert!(listener.set_nonblocking(true).is_ok() && listener.accept().is_err());
    assert!(datagrams.recv_from(&mut [0; 32]).is_err());
    assert!(named.accept().is_err());

    // The same actor unconfined does all of it: the refusals above were the confinement's.
    let dir = self::dir("unconfined");
    let own = dir.join("own");
    fs::create_dir(&own).unwrap();
    fs::write(dir.join("secret.txt"), "not for the actor").unwrap();
    let tries = json!([
        {"stub": "try", "append": path(&dir.join("secret.txt"))},
        {"stub": "try", "read": path(&dir.join("secret.txt"))},
        {"stub": "try", "write": path(&dir.join("new.txt"))},
        {"stub": "try", "connect": listener.local_addr().unwrap().to_string()},
        {"stub": "try", "datagram": datagrams.local_addr().unwrap().to_string()},
        {"stub": "try", "run": ["kill", "-0", std::process::id().to_string()]},
        {"stub": "try", "local": path(&own.join("socket"))},
        {"stub": "try", "pair": "datagram"},
        {"stub": "try", "run": ["chmod", "600", path(&dir.join("secret.txt"))]},
        {"stub": "try", "run": ["prlimit", "--pid", std::process::id().to_string(), "--core=0:0"]},
        {"stub": "try", "run": ["renice", "-n", "0", "-p", std::process::id().to_string()]},
        {"stub": "try", "run": ["setsid", "true"]},
    ]);
    fs::write(own.join("steps.json"), tries.to_string()).unwrap();
    let named = std::os::unix::net::UnixListener::bind(own.join("socket")).unwrap();
    let mut run = run.clone();
    run["confine"] = json!("none");
    run["actors"][0].as_object_mut().unwrap().remove("reads");
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("confinement: none"), "{said}");
    let answers: Vec<String> =
        serde_json::from_slice(&fs::read(own.join("answers.json")).unwrap()).unwrap();
    assert_eq!(answers, ["done"; 12]);
    drop(named);

    // A process that cannot be confined as asked does not begin its program.
    let dir = self::dir("confined-not");
    fs::write(dir.join("steps.json"), "[]").unwrap();
    let mut launched = Command::new(env!("CARGO_BIN_EXE_pscript-launch"))
        .args(["--confine", "--read", "/no/such/path", "--", STUB])
        .args(["steps.json", "answers.json"])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write as _;
        launched
            .stdin
            .take()
            .unwrap()
            .write_all(&[pscript_kernel::broker::GO])
            .unwrap();
    }
    let ended = launched.wait_with_output().unwrap();
    assert_eq!(ended.status.code(), Some(124));
    let said = String::from_utf8_lossy(&ended.stderr);
    assert!(said.contains("cannot confine: /no/such/path"), "{said}");
    assert!(!dir.join("answers.json").exists());
}

/// Start the launcher by hand, told to go: how it ended and what it said.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn launched(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    launched_with(dir, args, &[])
}

/// The same, with these of this process's environment variables and no others.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn launched_with(dir: &Path, args: &[&str], kept: &[&str]) -> (Option<i32>, String) {
    use std::io::Write as _;
    let kept = kept
        .iter()
        .filter_map(|name| Some((name, std::env::var_os(name)?)));
    let mut launched = Command::new(env!("CARGO_BIN_EXE_pscript-launch"))
        .args(args)
        .env_clear()
        .envs(kept)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = launched.stdin.take().unwrap();
    input.write_all(&[pscript_kernel::broker::GO]).unwrap();
    drop(input);
    let ended = launched.wait_with_output().unwrap();
    (
        ended.status.code(),
        String::from_utf8_lossy(&ended.stderr).into_owned(),
    )
}

/// What is given to an actor is taken as it really is: another name of the
/// journal is the journal, and a path that has come to lead elsewhere by
/// the time the process starts gives nothing.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn what_is_given_is_what_it_really_is() {
    let dir = dir("really");
    let file = described(&dir, exchange(&dir));
    assert_eq!(pscript_run(&[file.to_str().unwrap()]).0, 0);
    // A journal is there now. Its other names are refused like its own.
    fs::hard_link(dir.join("journal.pala"), dir.join("second-name")).unwrap();
    std::os::unix::fs::symlink(dir.join("journal.pala.head"), dir.join("a-link")).unwrap();
    fs::create_dir(dir.join("apart")).unwrap();
    std::os::unix::fs::symlink(&dir, dir.join("apart").join("back")).unwrap();
    let before = fs::read(dir.join("journal.pala")).unwrap();
    for (given, why) in [
        ("second-name", "the journal lies there"),
        ("a-link", "the journal's head file lies there"),
        ("apart/back", "the journal lies there"),
    ] {
        let mut run: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        run["confine"] = json!("required");
        run["actors"][0]["reads"] = json!([given]);
        fs::write(&file, run.to_string()).unwrap();
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{given}: {said}");
        assert!(said.contains(why), "{given}: {said}");
    }
    assert_eq!(fs::read(dir.join("journal.pala")).unwrap(), before);

    // The launcher takes a path only if it is where it says it is.
    fs::write(dir.join("steps.json"), "[]").unwrap();
    fs::write(dir.join("real.txt"), "real").unwrap();
    std::os::unix::fs::symlink(dir.join("real.txt"), dir.join("led.txt")).unwrap();
    let real = dir.canonicalize().unwrap();
    let path = |name: &str| real.join(name).to_str().unwrap().to_string();
    let led = path("led.txt");
    let (code, said) = launched(
        &dir,
        &["--confine", "--read", &led, "--", STUB, "steps.json", "a"],
    );
    assert_eq!(code, Some(124), "{said}");
    assert!(
        said.contains("leads to") && said.contains("real.txt"),
        "{said}"
    );
    assert!(!dir.join("a").exists());
    // A path that is not whole is not where it says it is either.
    let (code, said) = launched(
        &dir,
        &[
            "--confine",
            "--read",
            "real.txt",
            "--",
            STUB,
            "steps.json",
            "a",
        ],
    );
    assert_eq!(code, Some(124), "{said}");
    // Given as it is, it is taken, and the program runs.
    fs::create_dir(dir.join("out")).unwrap();
    let (given, steps, out) = (path("real.txt"), path("steps.json"), path("out"));
    let answers = path("out/answers.json");
    let (code, said) = launched(
        &dir,
        &[
            "--confine",
            "--read",
            &given,
            "--read",
            &steps,
            "--write",
            &out,
            "--",
            STUB,
            &steps,
            &answers,
        ],
    );
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(fs::read_to_string(&answers).unwrap(), "[]");
}

/// On macOS the system's sandbox does the confining: the same is tried from
/// inside an actor as on Linux, as far as the two systems are alike.
#[cfg(target_os = "macos")]
#[test]
fn a_confined_actor_on_macos_reaches_what_it_was_given_and_nothing_else() {
    use std::net::{TcpListener, UdpSocket};
    let able = pscript_confine::probe();
    assert!(able.files, "{}", able.told());
    // Everything by its real path: that is how the system knows it.
    let dir = dir("confined").canonicalize().unwrap();
    let (own, given, secret) = (
        dir.join("own"),
        dir.join("given.txt"),
        dir.join("secret.txt"),
    );
    fs::create_dir(&own).unwrap();
    fs::write(&given, "for the actor").unwrap();
    fs::write(&secret, "not for the actor").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let datagrams = UdpSocket::bind("127.0.0.1:0").unwrap();
    datagrams.set_nonblocking(true).unwrap();
    let named = std::os::unix::net::UnixListener::bind(own.join("socket")).unwrap();
    named.set_nonblocking(true).unwrap();
    let path = |path: &Path| path.to_str().unwrap().to_string();
    let allowed = json!([
        {"stub": "try", "read": path(&given)},
        {"stub": "try", "read": path(&own)},
        {"stub": "try", "write": path(&own.join("made.txt"))},
        {"stub": "try", "run": ["true"]},
        {"stub": "try", "pair": "stream"},
        {"stub": "try", "run": ["chmod", "600", path(&own.join("made.txt"))]},
    ]);
    let refused = json!([
        {"stub": "try", "read": path(&secret)},
        {"stub": "try", "read": path(&dir)},
        {"stub": "try", "read": path(&dir.join("journal.pala"))},
        {"stub": "try", "read": path(&dir.join("run.json"))},
        {"stub": "try", "write": path(&given)},
        {"stub": "try", "append": path(&given)},
        {"stub": "try", "write": path(&dir.join("watch").join("stop"))},
        {"stub": "try", "write": path(&dir.join("new.txt"))},
        {"stub": "try", "remove": path(&secret)},
        {"stub": "try", "write": path(&std::env::temp_dir().join("pscript-confined-escape"))},
        {"stub": "try", "connect": listener.local_addr().unwrap().to_string()},
        {"stub": "try", "datagram": datagrams.local_addr().unwrap().to_string()},
        {"stub": "try", "local": path(&own.join("socket"))},
        {"stub": "try", "run": ["kill", "-0", std::process::id().to_string()]},
        {"stub": "try", "run": ["chmod", "000", path(&dir.join("watch"))]},
        {"stub": "try", "run": ["chmod", "600", path(&secret)]},
        // The same file by the second name of the volume it is on.
        {"stub": "try", "read": format!("/System/Volumes/Data{}", path(&secret))},
    ]);
    let (allowed, refused) = (allowed.as_array().unwrap(), refused.as_array().unwrap());
    let tries: Vec<&Value> = allowed.iter().chain(refused).collect();
    fs::write(own.join("steps.json"), json!(tries).to_string()).unwrap();

    // First by hand, where what the system says about the profile is seen.
    fs::write(own.join("none.json"), "[]").unwrap();
    let (code, said) = launched(
        &dir,
        &[
            "--confine",
            "--write",
            &path(&own),
            "--",
            STUB,
            &path(&own.join("none.json")),
            &path(&own.join("none.answers.json")),
        ],
    );
    assert_eq!(code, Some(0), "the launcher said: {said}");

    let run = json!({
        "policy": {"version": 1},
        "actors": [{
            "manifest": manifest("only", "deliberative"),
            "program": STUB,
            "args": ["own/steps.json", "own/answers.json"],
            "reads": ["given.txt"],
            "writes": ["own"],
        }],
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 20000},
    });
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("confinement: files and sockets (the system's sandbox), signals"),
        "{said}"
    );
    let answers: Vec<String> =
        serde_json::from_slice(&fs::read(own.join("answers.json")).unwrap()).unwrap();
    let mut expected = vec!["done"; allowed.len()];
    expected.extend(vec!["refused"; refused.len()]);
    let shown: Vec<String> = tries
        .iter()
        .zip(&answers)
        .map(|(tried, answer)| format!("{answer}: {tried}"))
        .collect();
    assert_eq!(answers, expected, "{shown:#?}");
    assert_eq!(fs::read_to_string(&given).unwrap(), "for the actor");
    assert_eq!(fs::read_to_string(&secret).unwrap(), "not for the actor");
    assert!(!dir.join("watch").join("stop").exists() && !dir.join("new.txt").exists());
    assert!(listener.set_nonblocking(true).is_ok() && listener.accept().is_err());
    assert!(datagrams.recv_from(&mut [0; 32]).is_err());
    assert!(named.accept().is_err());

    // The same actor unconfined does what was refused: the refusals were the sandbox's.
    let tries = json!([
        {"stub": "try", "read": path(&secret)},
        {"stub": "try", "write": path(&dir.join("new.txt"))},
        {"stub": "try", "connect": listener.local_addr().unwrap().to_string()},
        {"stub": "try", "local": path(&own.join("socket"))},
        {"stub": "try", "run": ["kill", "-0", std::process::id().to_string()]},
        {"stub": "try", "run": ["chmod", "600", path(&secret)]},
    ]);
    fs::write(own.join("steps.json"), tries.to_string()).unwrap();
    for left in ["journal.pala", "journal.pala.head"] {
        fs::remove_file(dir.join(left)).unwrap();
    }
    let mut run = run.clone();
    run["confine"] = json!("none");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    let answers: Vec<String> =
        serde_json::from_slice(&fs::read(own.join("answers.json")).unwrap()).unwrap();
    assert_eq!(answers, ["done"; 6]);
}

/// On Windows the actor's process is made in an AppContainer: the same is
/// tried from inside an actor, as far as the systems are alike.
#[cfg(windows)]
#[test]
fn a_confined_actor_on_windows_reaches_what_it_was_given_and_nothing_else() {
    use std::net::TcpListener;
    let able = pscript_confine::probe();
    assert!(able.files, "{}", able.told());
    // What is given goes by its real path. The run itself is started from
    // the plain one, as a person would.
    let plain = dir("confined");
    let dir = plain.canonicalize().unwrap();
    let (own, given, secret) = (
        dir.join("own"),
        dir.join("given.txt"),
        dir.join("secret.txt"),
    );
    fs::create_dir(&own).unwrap();
    fs::write(&given, "for the actor").unwrap();
    fs::write(&secret, "not for the actor").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let path = |path: &Path| path.to_str().unwrap().to_string();
    let allowed = json!([
        {"stub": "try", "read": path(&given)},
        {"stub": "try", "read": path(&own)},
        {"stub": "try", "write": path(&own.join("made.txt"))},
    ]);
    let refused = json!([
        {"stub": "try", "read": path(&secret)},
        {"stub": "try", "read": path(&dir)},
        {"stub": "try", "read": path(&dir.join("journal.pala"))},
        {"stub": "try", "read": path(&dir.join("run.json"))},
        {"stub": "try", "write": path(&given)},
        {"stub": "try", "append": path(&given)},
        {"stub": "try", "write": path(&dir.join("watch").join("stop"))},
        {"stub": "try", "write": path(&dir.join("new.txt"))},
        {"stub": "try", "remove": path(&secret)},
        {"stub": "try", "write": path(&std::env::temp_dir().join("pscript-confined-escape"))},
        {"stub": "try", "connect": listener.local_addr().unwrap().to_string()},
    ]);
    let (allowed, refused) = (allowed.as_array().unwrap(), refused.as_array().unwrap());
    let tries: Vec<&Value> = allowed.iter().chain(refused).collect();
    fs::write(own.join("steps.json"), json!(tries).to_string()).unwrap();

    // First by hand, where what the launcher says is seen.
    fs::write(own.join("none.json"), "[]").unwrap();
    // The system makes no such process without this of the environment,
    // and the launcher says so.
    const KEPT: [&str; 2] = ["SystemRoot", "LOCALAPPDATA"];
    let (own_path, given_path) = (path(&own), path(&given));
    let (none, none_answers) = (
        path(&own.join("none.json")),
        path(&own.join("none.answers.json")),
    );
    let by_hand: [&str; 7] = [
        "--confine",
        "--write",
        &own_path,
        "--",
        STUB,
        &none,
        &none_answers,
    ];
    let (code, said) = launched_with(&plain, &by_hand, &KEPT[..1]);
    assert_eq!(code, Some(124), "{said}");
    assert!(said.contains("LOCALAPPDATA is not set"), "{said}");
    let (code, said) = launched_with(&plain, &by_hand, &KEPT);
    assert_eq!(code, Some(0), "the launcher said: {said}");
    assert_eq!(
        fs::read_to_string(own.join("none.answers.json")).unwrap(),
        "[]"
    );
    // And with what the run below gives: a file to read beside the directory.
    let (code, said) = launched_with(
        &plain,
        &[
            "--confine",
            "--read",
            &given_path,
            "--write",
            &own_path,
            "--",
            STUB,
            "own/none.json",
            "own/none.answers.json",
        ],
        &KEPT,
    );
    assert_eq!(code, Some(0), "the launcher said: {said}");

    let run = json!({
        "policy": {"version": 1},
        "actors": [{
            "manifest": manifest("only", "deliberative"),
            "program": STUB,
            "args": ["own/steps.json", "own/answers.json"],
            "reads": ["given.txt"],
            "writes": ["own"],
        }],
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 20000},
    });
    let file = plain.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("confinement: files and sockets (an AppContainer), signals"),
        "{said}"
    );
    let answers: Vec<String> =
        serde_json::from_slice(&fs::read(own.join("answers.json")).unwrap()).unwrap();
    let mut expected = vec!["done"; allowed.len()];
    expected.extend(vec!["refused"; refused.len()]);
    let shown: Vec<String> = tries
        .iter()
        .zip(&answers)
        .map(|(tried, answer)| format!("{answer}: {tried}"))
        .collect();
    assert_eq!(answers, expected, "{shown:#?}");
    assert_eq!(fs::read_to_string(&given).unwrap(), "for the actor");
    assert_eq!(fs::read_to_string(&secret).unwrap(), "not for the actor");
    assert!(!dir.join("watch").join("stop").exists() && !dir.join("new.txt").exists());
    assert!(listener.set_nonblocking(true).is_ok() && listener.accept().is_err());

    // The same actor unconfined does what was refused: the refusals were the AppContainer's.
    let tries = json!([
        {"stub": "try", "read": path(&secret)},
        {"stub": "try", "write": path(&dir.join("new.txt"))},
        {"stub": "try", "connect": listener.local_addr().unwrap().to_string()},
    ]);
    fs::write(own.join("steps.json"), tries.to_string()).unwrap();
    for left in ["journal.pala", "journal.pala.head"] {
        fs::remove_file(dir.join(left)).unwrap();
    }
    let mut run = run.clone();
    run["confine"] = json!("none");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    let answers: Vec<String> =
        serde_json::from_slice(&fs::read(own.join("answers.json")).unwrap()).unwrap();
    assert_eq!(answers, ["done"; 3]);
}

/// A run that asks for confinement where there is none is refused, and says how to go on without.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
#[test]
fn confinement_that_is_asked_for_and_cannot_be_had_is_refused() {
    let dir = dir("confine-required");
    let mut run: Value =
        serde_json::from_slice(&fs::read(described(&dir, exchange(&dir))).unwrap()).unwrap();
    run["confine"] = json!("required");
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("confinement is not available on this system"),
        "{said}"
    );
    assert!(!dir.join("journal.pala").exists());
}
