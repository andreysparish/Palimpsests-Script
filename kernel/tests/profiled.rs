//! A run's events name the profile they were written under, and a journal
//! read back is held against it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use pscript_kernel::journal::{Fields, Journal};
use pscript_kernel::pala::{event_of, verify_chain, verify_file, Events, PalaJournal, EVENT};
use pscript_kernel::profile;
use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

fn dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pscript-profiled-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn pscript_run(args: &[&str]) -> (i32, String) {
    let Output { status, stdout, .. } = Command::new(RUN).args(args).output().unwrap();
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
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

#[test]
fn a_runs_events_name_the_profile_and_follow_it() {
    let dir = dir("run");
    let steps = json!([
        {"op": "send", "to": "worker", "schema": "task/1", "body": {"text": "go"}},
        {"op": "send", "to": "worker", "schema": "nope/1", "body": {}},
        {"op": "board_patch", "area": "notes", "patch": {"k": 1}},
        {"op": "tool_call", "tool": "search", "args": {"q": "x"}},
        {"op": "signal", "signal": "note", "detail": "seen"},
    ]);
    let run = json!({
        "policy": {
            "version": 1,
            "schema": {"task/1": {"text": "str"}},
            "allow": {
                "message": [{"from": "planner", "to": "worker", "schema": "task/1"}],
                "board": [{"area": "notes", "write": "planner", "read": "worker"}],
                "tool": [{"actor": "planner", "tool": "search"}],
                "signal": [{"from": "planner", "signal": "note"}],
            },
        },
        "actors": [
            actor(&dir, "planner", json!({"out": {"tasks": "task/1"}}), steps),
            actor(&dir, "worker", json!({"in": {"tasks": "task/1"}}), json!([{"stub": "sleep", "ms": 4000}])),
        ],
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
        "confine": "none",
    });
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");

    let journal = dir.join("journal.pala");
    let (report, records) = verify_chain(&fs::read(&journal).unwrap());
    let events: Vec<_> = records
        .iter()
        .filter(|record| record.record_type == EVENT)
        .collect();
    assert!(events.len() >= 9, "{said}");
    let mut kinds = Vec::new();
    for record in &events {
        let body: Value = serde_json::from_slice(&record.body).unwrap();
        assert_eq!(body["profile"], profile::name(), "{body}");
        let (kind, fields) = event_of(record).unwrap();
        assert_eq!(profile::follows(&kind, &fields), Ok(()), "{body}");
        kinds.push(kind);
    }
    for kind in [
        "policy_loaded",
        "actor_started",
        "message",
        "denied",
        "board_patch",
        "tool_call",
        "signal",
        "actor_exit",
        "run_ended",
    ] {
        assert!(kinds.iter().any(|seen| seen == kind), "{kind}: {said}");
    }
    let all = Events {
        follow: events.len() as u64,
        ..Events::default()
    };
    assert_eq!(report.events, all);
    assert_eq!(verify_file(&journal).unwrap().events, all);
    let (code, said) = pscript_run(&["--verify", journal.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    let told = format!(
        "events: {} follow the profile pscript-events/1 or pscript-events/2-dev\n",
        events.len()
    );
    assert!(said.contains(&told), "{said}");
}

fn fields(value: Value) -> Fields {
    value.as_object().unwrap().clone()
}

#[test]
fn an_event_that_does_not_follow_the_profile_it_names_is_told() {
    let dir = dir("off");
    let path = dir.join("journal.pala");
    let verify = || pscript_run(&["--verify", path.to_str().unwrap(), "--no-head"]);
    let mut journal = PalaJournal::create(&path, [1; 16]).unwrap().under_profile();
    let ended = json!({"ended_with_it": [], "how": "done", "run": 1});
    journal
        .append(1, "run_ended", fields(ended.clone()))
        .unwrap();
    journal
        .append(0, "full_stop_reset", fields(json!({"operator": "op"})))
        .unwrap();
    // Read back once it is let go of: where a lock keeps others out, a journal in use is not read.
    drop(journal);
    let (code, said) = verify();
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("events: 2 follow the profile pscript-events/1 or pscript-events/2-dev\n"),
        "{said}"
    );
    let mut journal = PalaJournal::open(&path, [2; 16]).unwrap().under_profile();
    // An event of no kind the profile has, one with a field too many, one with a field that is something else.
    journal
        .append(2, "note", fields(json!({"text": "x"})))
        .unwrap();
    let mut more = fields(ended.clone());
    more.insert("more".into(), json!(1));
    journal.append(3, "run_ended", more).unwrap();
    let mut other = fields(ended);
    other.insert("run".into(), json!("1"));
    journal.append(4, "run_ended", other).unwrap();
    drop(journal);
    let report = verify_file(&path).unwrap();
    assert!(report.chain_ok() && report.whole() && report.bad_bodies.is_empty());
    assert_eq!((report.events.follow, report.events.off), (2, 3));
    let (seq, why) = report.events.first_off.clone().unwrap();
    assert_eq!(seq, 4);
    assert!(why.contains("no event \"note\""), "{why}");
    let (code, said) = verify();
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("events: 3 do NOT follow the profile they name; the first is record 4: the profile has no event \"note\""),
        "{said}"
    );
    // Events that name no profile are not a run's, and are told.
    let plain = dir.join("plain.pala");
    let mut journal = PalaJournal::create(&plain, [1; 16]).unwrap();
    journal
        .append(1, "note", fields(json!({"text": "x"})))
        .unwrap();
    drop(journal);
    let (code, said) = pscript_run(&["--verify", plain.to_str().unwrap(), "--no-head"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("events: 0 follow the profile pscript-events/1 or pscript-events/2-dev; 1 name NO profile: a run did not write them\n"),
        "{said}"
    );
}
