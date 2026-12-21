//! One run from beginning to end, through the program an operator starts.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pscript_kernel::pala::verify_file;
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
fn described(dir: &Path, actors: Vec<Value>) -> PathBuf {
    let run = json!({
        "policy": policy(),
        "actors": actors,
        "journal": "journal.pala",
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
    assert_eq!(said.lines().count(), 2, "{said}");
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
}

#[test]
fn a_run_that_would_not_do_starts_nothing() {
    let dir = dir("refused");
    let nothing_made =
        |dir: &Path| !dir.join("journal.pala").exists() && !dir.join("watch").exists();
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

    let spoil: [Spoil; 14] = [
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
        // The fallback is left running by the stop; the run holds it until it ends by itself.
        asleep(&dir, "safe", "fallback", 2_500),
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
        said.contains("left running until they end, or this program is ended: [\"safe\"]"),
        "{said}"
    );
    assert!(
        dir.join("safe.answers.json").exists(),
        "the run held the fallback until it ended by itself"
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
    wait_for("the watchdog's stop", || stop.exists());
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
}

/// What a full stop left running runs only as long as the run's program does.
#[cfg(unix)]
#[test]
fn what_a_full_stop_left_running_is_ended_when_the_runs_program_is() {
    let dir = dir("held");
    let actors = vec![
        asleep(&dir, "planner", "deliberative", 60_000),
        asleep(&dir, "worker", "deliberative", 60_000),
        asleep(&dir, "safe", "fallback", 60_000),
    ];
    let file = described(&dir, actors);
    let mut run = Command::new(RUN)
        .args(["--quiet", file.to_str().unwrap()])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_for("the run to begin", || {
        verify_file(dir.join("journal.pala")).is_ok_and(|report| report.count >= 5)
    });
    fs::write(dir.join("watch").join("stop"), "anna\n").unwrap();
    let first = report_of(&dir, 1);
    assert_eq!(first["killed"], json!(["planner", "worker"]));
    assert_eq!(first["left_running"], json!(["safe"]));
    // The run goes on, holding the fallback.
    std::thread::sleep(Duration::from_millis(300));
    assert!(run.try_wait().unwrap().is_none());
    run.kill().unwrap();
    run.wait().unwrap();
    let second = report_of(&dir, 2);
    assert_eq!(second["after_full_stop"], json!(true));
    assert_eq!(second["via"], "kernel-gone");
    assert_eq!(second["killed"], json!(["safe"]));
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
    let report = verify_file(dir.join("journal.pala")).unwrap();
    assert!(report.chain_ok() && report.whole());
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
        "watchdog": {"dir": "watch", "silence_ms": 5000},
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
    assert_eq!(verify_file(dir.join("journal.pala")).unwrap().count, 4);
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
