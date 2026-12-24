//! A run whose fallback actor's process ends: with actors still there, and after them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-fallback-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

/// An actor as a stub process doing these steps.
fn actor(dir: &Path, id: &str, ports: Value, steps: Value) -> Value {
    let steps_file = dir.join(format!("{id}.steps.json"));
    fs::write(&steps_file, steps.to_string()).unwrap();
    let class = if id == "safe" {
        "fallback"
    } else {
        "deliberative"
    };
    json!({
        "manifest": {"actor": {"id": id, "class": class}, "ports": ports},
        "program": STUB,
        "args": [steps_file, dir.join(format!("{id}.answers.json"))],
    })
}

/// Write a run's description into its directory and give the file.
fn described(dir: &Path, actors: Vec<Value>) -> PathBuf {
    let run = json!({
        "policy": {
            "version": 1,
            "schema": {"task/1": {"text": "str"}},
            "allow": {"message": [{"from": "planner", "to": "worker", "schema": "task/1"}]},
        },
        "actors": actors,
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
        // These tests are of the run, not of confinement, which has its own.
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

/// A fallback actor's process that ends while an actor is still there ends
/// the run with a full stop, which holds the next one off.
#[test]
fn a_run_whose_fallback_ends_while_an_actor_is_there_is_stopped() {
    let dir = dir("fallback");
    let asleep = json!([{"stub": "sleep", "ms": 60_000}]);
    let actors = vec![
        actor(
            &dir,
            "planner",
            json!({"out": {"tasks": "task/1"}}),
            asleep.clone(),
        ),
        actor(&dir, "worker", json!({"in": {"tasks": "task/1"}}), asleep),
        actor(
            &dir,
            "safe",
            json!({}),
            json!([{"stub": "sleep", "ms": 300}]),
        ),
    ];
    let file = described(&dir, actors);
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 3, "{said}");
    assert!(said.contains("\"via\":\"fallback-ended\""), "{said}");
    let stop = dir.join("watch").join("stop");
    assert_eq!(
        fs::read_to_string(&stop).unwrap(),
        "(kernel)\nfallback-ended\n"
    );
    assert!(!dir.join("watch").join("running").exists(), "{said}");
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("a full stop is in effect"), "{said}");
}

/// A fallback that ends when the actors' processes have ended stops
/// nothing, even where one of them left something holding its pipes open,
/// so that its exit had not been told yet.
#[cfg(target_os = "linux")]
#[test]
fn a_fallback_that_ends_after_the_actors_processes_stops_nothing() {
    let dir = dir("fallback-last");
    let pid_file = dir.join("child.pid");
    let actors = vec![
        actor(
            &dir,
            "planner",
            json!({"out": {"tasks": "task/1"}}),
            json!([{"stub": "child", "pid_file": pid_file}]),
        ),
        actor(
            &dir,
            "worker",
            json!({"in": {"tasks": "task/1"}}),
            json!([]),
        ),
        actor(
            &dir,
            "safe",
            json!({}),
            json!([{"stub": "sleep", "ms": 100}]),
        ),
    ];
    let file = described(&dir, actors);
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("full_stop"), "{said}");
    assert!(!dir.join("watch").join("stop").exists(), "{said}");
}
