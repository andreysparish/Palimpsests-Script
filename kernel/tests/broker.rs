//! Actors as processes of their own, reaching the kernel over their pipes.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use pscript_kernel::broker::{Broker, Spawn, Step};
use pscript_kernel::{
    parse_manifest, parse_policy, ActorState, Kernel, MemoryJournal, StopLevel, SystemState,
};
use serde_json::{json, Value};

const LIMIT: Duration = Duration::from_secs(60);

fn kernel() -> Kernel<MemoryJournal> {
    let policy = parse_policy(&json!({
        "version": 1,
        "schema": {"task/1": {"text": "str"}, "report/1": {"text": "str"}},
        "allow": {
            "message": [
                {"from": "planner", "to": "worker", "schema": "task/1"},
                {"from": "worker", "to": "planner", "schema": "report/1"},
            ],
            "board": [{"area": "notes", "write": "planner", "read": "worker"}],
            "tool": [{"actor": "worker", "tool": "add", "returns_untrusted": false}],
            "signal": [{"from": "worker", "signal": "note"}],
            "stop_request": [{"from": "planner", "target": "worker", "level": ["pause", "stop", "emergency"]}],
        },
        "stop": [
            {"when": {"budget": "messages", "over": 50, "window_ms": 60000}, "target": "worker", "level": "pause"},
            {"when": {"budget": "denials", "over": 3, "window_ms": 60000}, "target": "@all", "level": "pause"},
        ],
    }))
    .unwrap();
    let actors = [
        json!({"actor": {"id": "planner", "class": "deliberative"}, "ports": {"in": {"r": "report/1"}, "out": {"t": "task/1"}}}),
        json!({"actor": {"id": "worker", "class": "deliberative"}, "ports": {"in": {"t": "task/1"}, "out": {"r": "report/1"}}}),
        json!({"actor": {"id": "safe", "class": "fallback"}}),
    ];
    let manifests = actors
        .iter()
        .map(|actor| parse_manifest(actor).unwrap())
        .collect();
    let started = std::time::Instant::now();
    let clock = Box::new(move || started.elapsed().as_nanos() as i64);
    Kernel::new(policy, manifests, MemoryJournal::default(), clock).unwrap()
}

fn file(test: &str, actor: &str, what: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "pscript-{}-{test}-{actor}.{what}",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);
    path
}

/// A stub actor's process, told what to do by a file, and where its answers will be.
fn stub(test: &str, actor: &str, steps: Value) -> (Spawn, PathBuf) {
    let (steps_file, answers) = (
        file(test, actor, "steps.json"),
        file(test, actor, "answers.json"),
    );
    fs::write(&steps_file, steps.to_string()).unwrap();
    let spawn = Spawn {
        actor: actor.to_string(),
        program: env!("CARGO_BIN_EXE_pscript-stub-actor").into(),
        args: vec![steps_file.into(), answers.clone().into()],
        env: Vec::new(),
        dir: None,
        confine: None,
        limits: Default::default(),
    };
    (spawn, answers)
}

fn asleep(test: &str, actor: &str) -> Spawn {
    stub(test, actor, json!([{"stub": "sleep", "ms": 60000}])).0
}

fn answers(path: &PathBuf) -> Vec<Value> {
    serde_json::from_slice(&fs::read(path).expect("the stub finished and wrote its answers"))
        .unwrap()
}

fn results(path: &PathBuf) -> Vec<String> {
    answers(path)
        .iter()
        .map(|answer| answer["r"].as_str().unwrap().to_string())
        .collect()
}

fn events(broker: &Broker<MemoryJournal>, kind: &str) -> Vec<Value> {
    let journal = broker.kernel().journal();
    journal
        .events
        .iter()
        .filter(|event| event.kind == kind)
        .map(|event| event.to_value())
        .collect()
}

/// Deal with arrivals until a condition holds; fail the test if it never does.
fn until(
    broker: &mut Broker<MemoryJournal>,
    what: &str,
    done: impl Fn(&Broker<MemoryJournal>) -> bool,
) {
    let started = std::time::Instant::now();
    while !done(broker) {
        assert!(started.elapsed() < LIMIT, "waited too long for: {what}");
        broker.step(Duration::from_millis(20));
    }
}

#[test]
fn two_processes_exchange_messages_through_the_kernel() {
    let (planner, planner_answers) = stub(
        "exchange",
        "planner",
        json!([
            {"op": "send", "to": "worker", "schema": "task/1", "body": {"text": "go"}},
            {"op": "board_patch", "area": "notes", "patch": {"k": 1}},
            {"stub": "until", "request": {"op": "recv"}},
        ]),
    );
    let (worker, worker_answers) = stub(
        "exchange",
        "worker",
        json!([
            {"stub": "until", "request": {"op": "recv"}},
            {"stub": "until", "request": {"op": "board_read", "area": "notes", "key": "k"}},
            {"op": "tool_call", "tool": "add", "args": {"a": 1}},
            {"op": "tool_result", "call": 0, "result": 2},
            {"op": "signal", "signal": "note", "detail": "ю"},
            {"op": "send", "to": "planner", "schema": "report/1", "body": {"text": "done"}},
        ]),
    );
    let mut broker = Broker::new(kernel(), vec![planner, worker]).unwrap();
    broker.start().unwrap();
    assert!(broker.run_until_ended(&["planner", "worker"], LIMIT));

    let got = answers(&worker_answers);
    assert_eq!(
        got[0]["v"],
        json!({"from": "planner", "schema": "task/1", "body": {"text": "go"}, "labels": []})
    );
    assert_eq!(got[1]["v"][0], 1);
    assert_eq!(results(&worker_answers), ["ok"; 6]);
    assert_eq!(
        answers(&planner_answers)[2]["v"]["body"],
        json!({"text": "done"})
    );
    // On the record, each call is the call of the actor whose pipe it came in on.
    let messages = events(&broker, "message");
    let who: Vec<_> = messages
        .iter()
        .map(|event| {
            (
                event["from"].as_str().unwrap(),
                event["to"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(who, [("planner", "worker"), ("worker", "planner")]);
    assert_eq!(events(&broker, "tool_call")[0]["actor"], "worker");
    assert!(events(&broker, "denied").is_empty());
}

#[test]
fn an_actor_is_who_its_pipe_says_and_cannot_do_what_an_operator_does() {
    let (worker, worker_answers) = stub(
        "identity",
        "worker",
        json!([
            // There is nowhere to say who is calling; saying it anyway is a request written wrongly.
            {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {"text": "x"}},
            // As itself, the worker may not send a task.
            {"op": "send", "to": "worker", "schema": "task/1", "body": {"text": "x"}},
            // Nothing an operator does is on the wire.
            {"op": "operator_stop", "operator": "op", "target": "planner", "level": "stop"},
        ]),
    );
    let (planner, planner_answers) = stub(
        "identity",
        "planner",
        json!([{"op": "full_stop", "operator": "op"}, {"op": "recv"}]),
    );
    let mut broker = Broker::new(kernel(), vec![planner, worker]).unwrap();
    broker.start().unwrap();
    assert!(broker.run_until_ended(&["planner", "worker"], LIMIT));

    assert_eq!(results(&worker_answers), ["error", "denied", "error"]);
    assert_eq!(results(&planner_answers), ["error", "ok"]);
    assert!(events(&broker, "message").is_empty());
    assert!(events(&broker, "stop_request").is_empty() && events(&broker, "full_stop").is_empty());
    let denied = events(&broker, "denied");
    let by_worker: Vec<_> = denied
        .iter()
        .filter(|event| event["actor"] == "worker")
        .map(|event| event["reason"].as_str().unwrap())
        .collect();
    assert_eq!(
        by_worker,
        [
            "request is not well written",
            "no rule allows it",
            "request is not well written"
        ]
    );
    assert_eq!(broker.kernel().system(), SystemState::Running);
    // It did nothing an operator does: it is stopped only because its process has ended.
    assert!(events(&broker, "stop_effect").is_empty());
    assert_eq!(
        broker.kernel().state_of("planner"),
        Some(ActorState::Stopped)
    );
}

#[test]
fn an_actor_cannot_put_a_label_on_another() {
    // A label of outside data stops its holder from having others stopped. If an actor
    // could attach one to a message, it could take that power from whoever reads it.
    let (worker, worker_answers) = stub(
        "labels",
        "worker",
        json!([
            {"op": "send", "to": "planner", "schema": "report/1", "body": {"text": "hi"}, "labels": ["untrusted:made-up"]},
            {"op": "send", "to": "planner", "schema": "report/1", "body": {"text": "hi"}},
            {"stub": "sleep", "ms": 60000},
        ]),
    );
    let (planner, planner_answers) = stub(
        "labels",
        "planner",
        json!([{"stub": "until", "request": {"op": "recv"}}, {"op": "request_stop", "target": "worker", "level": "stop"}]),
    );
    let mut broker = Broker::new(kernel(), vec![planner, worker]).unwrap();
    broker.start().unwrap();
    assert!(broker.run_until_ended(&["planner", "worker"], LIMIT));
    assert_eq!(answers(&planner_answers)[0]["v"]["labels"], json!([]));
    assert_eq!(
        answers(&planner_answers)[1],
        json!({"id": answers(&planner_answers)[1]["id"], "r": "ok", "v": true})
    );
    // The worker was stopped at the planner's request, and its process went with it.
    assert_eq!(
        broker.kernel().state_of("worker"),
        Some(ActorState::Stopped)
    );
    assert!(!worker_answers.exists());
    assert_eq!(
        events(&broker, "denied")[0]["reason"],
        "request is not well written"
    );
}

#[test]
fn requests_that_cannot_be_read_are_denials_and_are_bounded() {
    let (worker, worker_answers) = stub(
        "malformed",
        "worker",
        json!([
            {"stub": "raw", "text": "not json"},
            {"stub": "raw", "text": "[1]"},
            {"stub": "raw", "text": "{\"op\":\"recv\"}"},
            {"stub": "raw", "text": "{\"id\":1,\"op\":\"recv\",\"as\":\"planner\"}"},
            {"op": "recv"},
        ]),
    );
    let mut broker = Broker::new(kernel(), vec![worker, asleep("malformed", "planner")]).unwrap();
    broker.start().unwrap();
    assert!(broker.run_until_ended(&["worker"], LIMIT));

    // The fourth is one denial too many: the worker is paused, and its next call is not served.
    assert_eq!(
        results(&worker_answers),
        ["error", "error", "error", "error", "not_running"]
    );
    assert_eq!(answers(&worker_answers)[0]["id"], Value::Null);
    assert_eq!(answers(&worker_answers)[3]["id"], 1);
    assert_eq!(events(&broker, "stop_effect")[0]["cause"], "budget:denials");
    assert_eq!(events(&broker, "stop_effect")[0]["state"], "paused");
    assert_eq!(
        events(&broker, "denied").len(),
        5,
        "four refusals, and the first call of a paused actor"
    );
    assert!(broker.is_open("planner"));
}

#[test]
fn an_actor_that_breaks_the_framing_is_ended_and_one_that_does_not_listen_stalls_only_itself() {
    let (worker, _) = stub("framing", "worker", json!([{"stub": "huge"}]));
    let (deaf, _) = stub(
        "framing",
        "safe",
        json!([{"stub": "deaf", "count": 60000, "request": {"id": 0, "op": "signal", "signal": "x"}}]),
    );
    let (planner, planner_answers) = stub(
        "framing",
        "planner",
        json!([{"stub": "sleep", "ms": 300}, {"op": "board_patch", "area": "notes", "patch": {"k": 1}}, {"op": "recv"}]),
    );
    let mut broker = Broker::new(kernel(), vec![planner, worker, deaf]).unwrap();
    broker.start().unwrap();
    assert!(broker.run_until_ended(&["worker", "planner"], LIMIT));
    assert_eq!(results(&planner_answers), ["ok", "ok"]);
    assert!(!broker.is_open("worker"));
    // The one that reads no answers is still there, and has been served only as far as there
    // was room to put its answers: each of its requests is a denial, so the record shows how many.
    assert!(broker.is_open("safe"));
    while broker.step(Duration::from_millis(200)) != Step::Quiet {}
    let served = events(&broker, "denied").len();
    assert!(
        (1..20000).contains(&served),
        "an actor that does not read was served {served} times"
    );
}

#[test]
fn an_actor_may_send_many_requests_at_once_if_it_reads_the_answers() {
    let steps: Vec<Value> = (0..3000).map(|_| json!({"op": "recv"})).collect();
    let (worker, worker_answers) = stub(
        "pipeline",
        "worker",
        json!([{"stub": "burst", "requests": steps}]),
    );
    let mut broker = Broker::new(kernel(), vec![worker]).unwrap();
    broker.start().unwrap();
    assert!(broker.run_until_ended(&["worker"], LIMIT));
    assert_eq!(results(&worker_answers).len(), 3000);
    assert!(results(&worker_answers).iter().all(|result| result == "ok"));
}

#[test]
fn a_large_message_reaches_its_receiver_whole() {
    // As large as a request may be: the answer that carries it to the receiver has room for it.
    let text = "x".repeat(pscript_kernel::wire::MAX_REQUEST - 80);
    let (planner, planner_answers) = stub(
        "large",
        "planner",
        json!([{"op": "send", "to": "worker", "schema": "task/1", "body": {"text": text}}]),
    );
    let (worker, worker_answers) = stub(
        "large",
        "worker",
        json!([{"stub": "until", "request": {"op": "recv"}}]),
    );
    let mut broker = Broker::new(kernel(), vec![planner, worker]).unwrap();
    broker.start().unwrap();
    assert!(broker.run_until_ended(&["planner", "worker"], LIMIT));
    assert_eq!(results(&planner_answers), ["ok"]);
    assert_eq!(
        answers(&worker_answers)[0]["v"]["body"]["text"]
            .as_str()
            .unwrap()
            .len(),
        text.len()
    );
}

#[test]
fn a_process_follows_what_the_kernel_decides_about_its_actor() {
    let (planner, planner_answers) = stub(
        "stops",
        "planner",
        json!([{"op": "request_stop", "target": "worker", "level": "pause", "why": "x"}, {"stub": "sleep", "ms": 60000}]),
    );
    let mut broker = Broker::new(
        kernel(),
        vec![planner, asleep("stops", "worker"), asleep("stops", "safe")],
    )
    .unwrap();
    broker.start().unwrap();
    until(&mut broker, "the worker to be paused", |b| {
        b.kernel().state_of("worker") == Some(ActorState::Paused)
    });
    // Paused: the process is still there. Stopped: it is not.
    assert!(broker.is_open("worker") && broker.is_open("planner"));
    broker
        .operator_stop("op", "worker", StopLevel::Stop, "")
        .unwrap();
    assert!(!broker.is_open("worker") && broker.is_open("planner") && broker.is_open("safe"));
    // A full stop ends all but the fallback, which is the safe state.
    broker.full_stop("op", "button");
    assert!(!broker.is_open("planner") && broker.is_open("safe"));
    assert_eq!(broker.kernel().system(), SystemState::FullStop);
    assert!(
        !planner_answers.exists(),
        "the planner was ended before it finished"
    );
    // No process ended by the kernel is recorded as having ended by itself.
    assert!(events(&broker, "actor_exit").is_empty());
    broker.close();
    assert!(!broker.is_open("safe"));
}

#[test]
fn a_process_that_ends_by_itself_is_on_the_record_and_its_actor_is_stopped() {
    let (worker, _) = stub(
        "exits",
        "worker",
        json!([{"op": "signal", "signal": "note"}]),
    );
    let (planner, _) = stub("exits", "planner", json!([{"stub": "huge"}]));
    let mut broker = Broker::new(kernel(), vec![worker, planner, asleep("exits", "safe")]).unwrap();
    broker.start().unwrap();
    assert!(broker.run_until_ended(&["worker", "planner"], LIMIT));
    let mut exits: Vec<(String, String)> = events(&broker, "actor_exit")
        .iter()
        .map(|event| {
            let text = |key: &str| event[key].as_str().unwrap().to_string();
            // The reason, and after it how the process ended.
            let reason = text("reason");
            let (why, how) = reason.split_once(": ").unwrap();
            if text("actor") == "worker" {
                assert_eq!(how, "exit 0", "it ended by itself, and well");
            } else {
                assert_eq!(how, "ended by the kernel");
            }
            (text("actor"), why.to_string())
        })
        .collect();
    exits.sort();
    assert_eq!(
        exits,
        [
            ("planner".to_string(), "unreadable".to_string()),
            ("worker".to_string(), "closed".to_string())
        ]
    );
    for actor in ["worker", "planner"] {
        assert_eq!(broker.kernel().state_of(actor), Some(ActorState::Stopped));
    }
    // An operator cannot bring back an actor that has no process.
    broker.operator_resume("op", "@all").unwrap();
    assert_eq!(
        broker.kernel().state_of("worker"),
        Some(ActorState::Stopped)
    );
    // Each exit is recorded once, however long the broker goes on.
    for _ in 0..5 {
        broker.step(Duration::from_millis(10));
    }
    assert_eq!(events(&broker, "actor_exit").len(), 2);
    assert_eq!(broker.kernel().system(), SystemState::Running);
}

#[test]
fn a_new_run_gets_a_process_for_every_actor_again() {
    let (worker, worker_answers) = stub(
        "again",
        "worker",
        json!([{"op": "signal", "signal": "note"}, {"stub": "sleep", "ms": 60000}]),
    );
    let mut broker = Broker::new(
        kernel(),
        vec![worker, asleep("again", "planner"), asleep("again", "safe")],
    )
    .unwrap();
    broker.start().unwrap();
    until(&mut broker, "the worker's signal", |b| {
        events(b, "signal").len() == 1
    });
    broker.full_stop("op", "button");
    assert!(!broker.is_open("worker") && !broker.is_open("planner") && broker.is_open("safe"));
    // Not while the stop is in effect.
    assert!(broker.start().is_err());
    assert!(!broker.is_open("worker"));
    broker.reset_full_stop("op", None).unwrap();
    assert!(!broker.is_open("worker"), "a reset starts nothing");
    broker.start().unwrap();
    assert!(broker.is_open("worker") && broker.is_open("planner") && broker.is_open("safe"));
    assert_eq!(broker.kernel().system(), SystemState::Running);
    // The new process is the worker, from its beginning.
    until(&mut broker, "the new worker's signal", |b| {
        events(b, "signal").len() == 2
    });
    assert_eq!(
        broker.kernel().state_of("worker"),
        Some(ActorState::Running)
    );
    // What the first process left behind is not taken for the second one's.
    for _ in 0..10 {
        broker.step(Duration::from_millis(10));
    }
    assert!(broker.is_open("worker"));
    assert!(events(&broker, "actor_exit").is_empty());
    assert!(!worker_answers.exists());
}

#[test]
fn an_actor_gone_before_the_start_has_a_process_when_the_run_begins() {
    let (worker, _) = stub("early-exit", "worker", json!([]));
    let mut broker = Broker::new(kernel(), vec![worker]).unwrap();
    // It has nothing to do and ends at once. Nothing has started, so nothing
    // can be recorded yet; the start that follows says it.
    assert!(broker.run_until_ended(&["worker"], LIMIT));
    assert!(broker.kernel().journal().events.is_empty());
    broker.start().unwrap();
    assert_eq!(events(&broker, "actor_exit").len(), 1);
    // And the process the run began with ended in its turn.
    assert!(broker.run_until_ended(&["worker"], LIMIT));
    assert_eq!(events(&broker, "actor_exit").len(), 2);
}

#[test]
fn an_actor_killed_at_anothers_request_loses_its_process_at_once() {
    let (planner, _) = stub(
        "killed",
        "planner",
        json!([{"op": "request_stop", "target": "worker", "level": "emergency"}, {"stub": "sleep", "ms": 60000}]),
    );
    let mut broker = Broker::new(kernel(), vec![planner, asleep("killed", "worker")]).unwrap();
    broker.start().unwrap();
    until(&mut broker, "the worker to be killed", |b| {
        b.kernel().state_of("worker") == Some(ActorState::Killed)
    });
    // In the same step that decided it, with no further step needed.
    assert!(!broker.is_open("worker"));
    assert!(broker.is_open("planner"));
}

#[test]
fn a_full_stop_before_any_start_ends_the_processes_too() {
    let mut broker = Broker::new(
        kernel(),
        vec![asleep("early", "worker"), asleep("early", "safe")],
    )
    .unwrap();
    broker.full_stop("op", "button");
    assert!(!broker.is_open("worker") && broker.is_open("safe"));
}

#[test]
fn only_the_kernels_actors_get_a_process_and_each_only_one() {
    let error = Broker::new(kernel(), vec![asleep("names", "ghost")])
        .err()
        .unwrap();
    assert!(error.contains("not an actor"), "{error}");
    let error = Broker::new(
        kernel(),
        vec![asleep("names", "worker"), asleep("names", "worker")],
    )
    .err()
    .unwrap();
    assert!(error.contains("two processes"), "{error}");
}

/// Whether a process is still there. Only where the system shows processes as files.
#[cfg(target_os = "linux")]
fn alive(pid: &str) -> bool {
    // A process that has ended and not been collected still has an entry; its state says so.
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.contains(") Z "))
}

/// Wait a little for a process to be gone; say whether it is.
#[cfg(target_os = "linux")]
fn gone(pid: &str) -> bool {
    for _ in 0..100 {
        if !alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[cfg(target_os = "linux")]
#[test]
fn no_process_outlives_the_broker_and_none_is_left_by_a_failed_start() {
    let pid_file = file("outlive", "worker", "pid");
    let (worker, _) = stub(
        "outlive",
        "worker",
        json!([{"stub": "child", "pid_file": pid_file}, {"stub": "sleep", "ms": 60000}]),
    );
    let mut broker = Broker::new(kernel(), vec![worker]).unwrap();
    broker.start().unwrap();
    until(
        &mut broker,
        "the worker to start a process of its own",
        |_| fs::read_to_string(&pid_file).is_ok_and(|pid| !pid.is_empty()),
    );
    let child = fs::read_to_string(&pid_file).unwrap();
    assert!(alive(&child));
    drop(broker);
    assert!(gone(&child), "what an actor started was ended with it");

    // A broker that cannot start one of its processes leaves none of the others behind.
    let marker = file("outlive", "planner", "pid");
    let (planner, _) = stub(
        "outlive",
        "planner",
        json!([{"stub": "child", "pid_file": marker}, {"stub": "sleep", "ms": 60000}]),
    );
    let mut missing = asleep("outlive", "worker");
    missing.program = "/nonexistent/pscript-no-such-actor".into();
    let error = Broker::new(kernel(), vec![planner, missing]).err().unwrap();
    assert!(
        error.contains("cannot start the process of \"worker\""),
        "{error}"
    );
    std::thread::sleep(Duration::from_millis(300));
    let left = fs::read_to_string(&marker).unwrap_or_default();
    assert!(
        left.is_empty() || gone(&left),
        "left behind: process {left}"
    );
}

#[test]
fn an_actors_process_gets_no_environment_but_what_it_is_given() {
    // The stub is given its files as arguments and needs nothing else; it runs with an empty environment.
    let (mut worker, worker_answers) = stub(
        "env",
        "worker",
        json!([{"stub": "env", "name": "PATH"}, {"stub": "env", "name": "GIVEN"}]),
    );
    worker.env.push(("GIVEN".into(), "yes".into()));
    let mut broker = Broker::new(kernel(), vec![worker]).unwrap();
    assert!(broker.run_until_ended(&["worker"], LIMIT));
    assert_eq!(answers(&worker_answers), [json!(null), json!("yes")]);
}

#[test]
fn what_an_operator_puts_in_place_of_a_message_must_fit_where_a_message_fits() {
    let mut broker = Broker::new(kernel(), vec![asleep("replace", "worker")]).unwrap();
    broker.start().unwrap();
    let body = |size: usize| {
        json!({"text": "x".repeat(size)})
            .as_object()
            .unwrap()
            .clone()
    };
    // Larger, it could be recorded as delivered and then be too large to deliver.
    let error = broker.replace(0, "op", body(256 << 10)).unwrap_err();
    assert!(
        error.to_string().contains("larger than a message may be"),
        "{error}"
    );
    // One that fits goes on to the kernel, which knows no such held message.
    let error = broker.replace(0, "op", body(1000)).unwrap_err();
    assert!(!error.to_string().contains("larger than"), "{error}");
}

/// An actor can end while something it started still holds its pipes open.
#[cfg(target_os = "linux")]
#[test]
fn a_process_that_ends_while_its_child_holds_its_pipes_is_still_seen_to_end() {
    let pid_file = file("orphan", "worker", "pid");
    let (worker, worker_answers) = stub(
        "orphan",
        "worker",
        json!([
            {"stub": "child", "pid_file": pid_file},
            // Its last words, sent without waiting for any answer.
            {"stub": "deaf", "count": 12, "then": "go on",
             "request": {"id": 1, "op": "signal", "signal": "note"}},
        ]),
    );
    let mut broker = Broker::new(kernel(), vec![worker]).unwrap();
    broker.start().unwrap();
    // It is long gone before anything it sent is read.
    std::thread::sleep(Duration::from_millis(400));
    assert!(broker.run_until_ended(&["worker"], LIMIT));
    assert!(worker_answers.exists(), "it ended by itself");
    let exits = events(&broker, "actor_exit");
    assert_eq!(exits.len(), 1);
    assert_eq!(exits[0]["reason"], "closed: exit 0");
    // Everything it sent before it ended is dealt with before its exit is told.
    assert_eq!(events(&broker, "signal").len(), 12);
    // And what it started went with it.
    assert!(gone(&fs::read_to_string(&pid_file).unwrap()));
}

#[test]
fn a_closed_broker_starts_nothing_more() {
    let mut broker = Broker::new(kernel(), vec![asleep("closed", "worker")]).unwrap();
    broker.close();
    let error = broker.start().unwrap_err().to_string();
    assert!(error.contains("the broker is closed"), "{error}");
    assert!(!broker.is_open("worker"));
}

/// A process ended from elsewhere by the signal the kernel ends processes
/// with is written down as that, also when the kernel stops its actor
/// before the closing of its pipe has been dealt with.
#[cfg(target_os = "linux")]
#[test]
fn a_process_killed_from_elsewhere_is_not_written_down_as_ended_by_the_kernel() {
    use pscript_kernel::broker::How;
    let one = || {
        let policy = parse_policy(&json!({"version": 1})).unwrap();
        let actor = json!({"actor": {"id": "worker", "class": "deliberative"}});
        let started = std::time::Instant::now();
        let clock = Box::new(move || started.elapsed().as_nanos() as i64);
        let manifests = vec![parse_manifest(&actor).unwrap()];
        let kernel = Kernel::new(policy, manifests, MemoryJournal::default(), clock).unwrap();
        let ends_itself = Spawn {
            actor: "worker".into(),
            program: "/bin/sh".into(),
            args: vec!["-c".into(), "kill -9 $$".into()],
            env: Vec::new(),
            dir: None,
            confine: None,
            limits: Default::default(),
        };
        let mut broker = Broker::new(kernel, vec![ends_itself]).unwrap();
        broker.start().unwrap();
        broker
    };
    // Seen to have ended, and then told.
    let mut broker = one();
    assert!(broker.run_until_ended(&["worker"], LIMIT));
    assert_eq!(broker.how("worker"), Some(How::Signal(9)));
    // Stopped by an operator before anyone looked.
    let mut broker = one();
    std::thread::sleep(Duration::from_millis(500));
    broker
        .operator_stop("op", "worker", StopLevel::Stop, "x")
        .unwrap();
    assert_eq!(broker.how("worker"), Some(How::Signal(9)));
}

/// A program that is no actor is run to its end, or ended when it takes
/// too long, with whatever it started; and the kernel serves on after it.
/// (Where the system shows processes as files: that is how one is seen to be gone.)
#[cfg(target_os = "linux")]
#[test]
fn a_program_that_is_no_actor_is_run_once_and_not_left_behind() {
    let mut broker = Broker::new(kernel(), vec![asleep("once", "worker")]).unwrap();
    broker.start().unwrap();
    let (mut quick, answers) = stub("once", "quick", json!([{"stub": "env", "name": "PATH"}]));
    quick.actor = "@convert".into();
    assert_eq!(broker.run_once(&quick, LIMIT), Ok(Some(0)));
    assert_eq!(
        fs::read_to_string(&answers).unwrap(),
        "[null]",
        "it is given no environment"
    );
    // What one that ended well started and left is ended after it.
    let left_file = file("once", "leaving", "pid");
    let (mut leaving, _) = stub(
        "once",
        "leaving",
        json!([{"stub": "child", "pid_file": left_file}]),
    );
    leaving.actor = "@convert".into();
    assert_eq!(broker.run_once(&leaving, LIMIT), Ok(Some(0)));
    let left = fs::read_to_string(&left_file).unwrap();
    assert!(
        !left.is_empty() && gone(&left),
        "left behind: process {left}"
    );
    // One that ends badly says so by its code.
    let mut failing = quick.clone();
    failing.args.truncate(1);
    assert_eq!(broker.run_once(&failing, LIMIT), Ok(Some(2)));
    // One that does not end in time is ended, and what it started with it.
    let pid_file = file("once", "slow", "pid");
    let steps = json!([{"stub": "child", "pid_file": pid_file}, {"stub": "sleep", "ms": 60000}]);
    let (mut slow, _) = stub("once", "slow", steps);
    slow.actor = "@convert".into();
    let began = std::time::Instant::now();
    assert_eq!(
        broker.run_once(&slow, Duration::from_millis(1500)),
        Ok(None)
    );
    assert!(began.elapsed() < Duration::from_secs(20));
    let child = fs::read_to_string(&pid_file).unwrap();
    assert!(
        !child.is_empty() && gone(&child),
        "left behind: process {child}"
    );
    // One that cannot be started, and one that is to be confined where nothing can confine it.
    let mut missing = quick.clone();
    missing.program = "/nonexistent/pscript-no-such-program".into();
    assert!(broker
        .run_once(&missing, LIMIT)
        .unwrap_err()
        .contains("cannot start"));
    let mut confined = quick.clone();
    confined.confine = Some(pscript_confine::Spec {
        reads: Vec::new(),
        writes: Vec::new(),
        apart: "@convert".into(),
    });
    let refused = broker.run_once(&confined, LIMIT).unwrap_err();
    assert!(refused.contains("takes a watchdog"), "{refused}");
    // Nor is one held to limits without a watchdog: it is the launcher that holds it.
    let mut limited = quick.clone();
    limited.limits.cpu = Some(5);
    let refused = broker.run_once(&limited, LIMIT).unwrap_err();
    assert!(
        refused.contains("or limited, and that takes a watchdog"),
        "{refused}"
    );
    // The same of an actor: a broker with none does not start one that is to be limited.
    let mut actor = asleep("once-limited", "planner");
    actor.limits.file = Some(5);
    let Err(refused) = Broker::new(kernel(), vec![actor, asleep("once-limited", "worker")]) else {
        panic!("an actor that is to be limited was started without a watchdog");
    };
    assert!(
        refused.contains("or limited, and that takes a watchdog"),
        "{refused}"
    );
    // The actors are served as before.
    assert!(matches!(
        broker.step(Duration::from_millis(50)),
        Step::Quiet
    ));
}
