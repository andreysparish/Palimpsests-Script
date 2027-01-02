//! What is paused set going again by the `resume` file, in a run an operator starts.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pscript_kernel::pala::verify_file;
use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");
const LIMIT: Duration = Duration::from_secs(60);

/// An empty directory for one test.
fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-resume-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

/// An actor as a stub process doing these steps.
fn actor(dir: &Path, id: &str, steps: Value) -> Value {
    let steps_file = dir.join(format!("{id}.steps.json"));
    fs::write(&steps_file, steps.to_string()).unwrap();
    let mut manifest = json!({"actor": {"id": id, "class": "deliberative"}});
    match id {
        "planner" => manifest["ports"] = json!({"out": {"tasks": "task/1"}}),
        "worker" => manifest["ports"] = json!({"in": {"tasks": "task/1"}}),
        _ => {}
    }
    json!({
        "manifest": manifest,
        "program": STUB,
        "args": [steps_file, dir.join(format!("{id}.answers.json"))],
    })
}

/// Write a run's description into its directory and give the file: the planner may send the
/// worker a task, and the worker is paused at its third step.
fn described(dir: &Path, actors: Vec<Value>) -> PathBuf {
    let run = json!({
        "policy": {
            "version": 1,
            "schema": {"task/1": {"text": "str"}},
            "allow": {"message": [{"from": "planner", "to": "worker", "schema": "task/1"}]},
            "stop": [
                {"when": {"budget": "steps", "over": 2, "window_ms": 600_000}, "target": "worker", "level": "pause"},
            ],
        },
        "actors": actors,
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
        // These tests are of the run; confinement has tests of its own.
        "confine": "none",
    });
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    file
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < LIMIT, "waited too long for: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A run begun, with what it shows followed as it comes: its journal is locked while it runs.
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

/// An actor that a rule paused is set going again by the `resume` file, under
/// the name the file holds, and the run goes on from where it was.
#[test]
fn the_resume_file_sets_a_paused_actor_going_again_under_the_name_it_holds() {
    let dir = dir("resume");
    let send = json!({"op": "send", "to": "worker", "schema": "task/1", "body": {"text": "go"}});
    let step = json!({"op": "step"});
    let actors = vec![
        actor(&dir, "planner", json!([send])),
        // It lets the task come, takes one step more than it may, and then asks for the
        // task until it is given it: which it is not while it is paused.
        actor(
            &dir,
            "worker",
            json!([
                {"stub": "sleep", "ms": 400},
                step, step, step,
                {"stub": "until", "request": {"op": "recv"}},
            ]),
        ),
    ];
    let file = described(&dir, actors);
    let resume = dir.join("watch").join("resume");
    // One left from before is not a wish of this run's.
    fs::create_dir_all(resume.parent().unwrap()).unwrap();
    fs::write(&resume, "old\n").unwrap();

    let (mut run, shown, reader) = begun(&file, 2);
    assert!(
        !resume.exists(),
        "one left from before is removed as a run begins"
    );
    wait_for("the worker to be paused", || {
        shown.lock().unwrap().contains("\"cause\":\"budget:steps\"")
    });
    // It stays paused, and the run goes on, for as long as nobody says otherwise.
    std::thread::sleep(Duration::from_millis(600));
    assert!(run.try_wait().unwrap().is_none(), "the run waits with it");
    assert!(!shown.lock().unwrap().contains("resumed {"));
    fs::write(&resume, "anna\n").unwrap();
    let status = run.wait().unwrap();
    reader.join().unwrap();
    let said = shown.lock().unwrap().clone();
    assert_eq!(status.code(), Some(0), "{said}");
    let resumed = "resumed {\"actor\":\"worker\",\"operator\":\"anna\",\"was\":\"paused\"}";
    assert_eq!(said.matches(resumed).count(), 1, "{said}");
    assert!(!said.contains("\"operator\":\"old\""), "{said}");
    assert!(!said.contains(", as old: "), "{said}");
    // Heeded once, and said with whom it set going.
    assert_eq!(said.matches("asked to go on by").count(), 1, "{said}");
    assert!(
        said.contains(", as anna: running again: worker (was paused)"),
        "{said}"
    );
    // Paused before it was set going, and given its task only after.
    let at = |what: &str| {
        said.find(what)
            .unwrap_or_else(|| panic!("no {what} in {said}"))
    };
    assert!(at("\"cause\":\"budget:steps\"") < at(resumed));
    assert!(at(resumed) < at("delivered {"), "{said}");
    // Heeded, the file is gone; the run ended as one that did what it was to.
    assert!(!resume.exists());
    assert!(said.contains("\"how\":\"done\""), "{said}");
    let journal = verify_file(dir.join("journal.pala")).unwrap();
    assert!(journal.chain_ok() && journal.whole());
    // The worker was given the task it had been waiting for.
    let answers: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("worker.answers.json")).unwrap())
            .unwrap();
    let last = answers.as_array().unwrap().last().unwrap();
    assert_eq!(last["v"]["body"]["text"], "go", "{answers}");
}

/// A run that is asked to end is not also set going: the `resume` file beside an `end` file
/// sets nothing running, and is not left for the next run.
#[test]
fn a_run_asked_to_end_sets_nothing_going_again() {
    let dir = dir("resume-end");
    let step = json!({"op": "step"});
    let actors = vec![
        actor(&dir, "planner", json!([{"stub": "sleep", "ms": 60_000}])),
        actor(
            &dir,
            "worker",
            json!([step, step, step, {"stub": "sleep", "ms": 60_000}]),
        ),
    ];
    let file = described(&dir, actors);
    let (mut run, shown, reader) = begun(&file, 2);
    wait_for("the worker to be paused", || {
        shown.lock().unwrap().contains("\"cause\":\"budget:steps\"")
    });
    // Both are there before the run looks again at either: `end` is written first, under
    // another name, and is given its own in one move.
    let watch = dir.join("watch");
    fs::write(watch.join("resume"), "anna\n").unwrap();
    fs::write(watch.join("end.new"), "").unwrap();
    fs::rename(watch.join("end.new"), watch.join("end")).unwrap();
    let status = run.wait().unwrap();
    reader.join().unwrap();
    let said = shown.lock().unwrap().clone();
    assert_eq!(status.code(), Some(6), "{said}");
    assert!(
        !said.contains("resumed {") && !said.contains("asked to go on"),
        "{said}"
    );
    assert!(
        !watch.join("resume").exists(),
        "it is not left for the next run"
    );
}
