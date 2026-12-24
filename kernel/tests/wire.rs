//! Requests as frames: what the kernel answers, and as whom.

use pscript_kernel::wire::{read_frame, serve, write_frame};
use pscript_kernel::{parse_manifest, parse_policy, Kernel, MemoryJournal};
use serde_json::{json, Value};

fn kernel() -> Kernel<MemoryJournal> {
    let policy = parse_policy(&json!({
        "version": 1,
        "schema": {"task/1": {"text": "str"}},
        "allow": {
            "message": [{"from": "a", "to": "b", "schema": "task/1"}],
            "board": [{"area": "notes", "write": "a", "read": "b"}],
            "tool": [{"actor": "b", "tool": "add", "returns_untrusted": false}],
            "signal": [{"from": "b", "signal": "note"}],
            "stop_request": [{"from": "a", "target": "b", "level": "pause"}],
        },
        "stop": [{"when": {"budget": "messages", "over": 50, "window_ms": 1000}, "target": "a", "level": "pause"}],
    }))
    .unwrap();
    let actors = [
        json!({"actor": {"id": "a", "class": "deliberative"}, "ports": {"out": {"t": "task/1"}}}),
        json!({"actor": {"id": "b", "class": "deliberative"}, "ports": {"in": {"t": "task/1"}}}),
    ];
    let manifests = actors
        .iter()
        .map(|actor| parse_manifest(actor).unwrap())
        .collect();
    let mut kernel =
        Kernel::new(policy, manifests, MemoryJournal::default(), Box::new(|| 7)).unwrap();
    kernel.start().unwrap();
    kernel
}

fn ask(kernel: &mut Kernel<MemoryJournal>, actor: &str, request: Value) -> Value {
    serde_json::from_slice(&serve(kernel, actor, request.to_string().as_bytes())).unwrap()
}

#[test]
fn every_call_an_actor_has_is_made_as_that_actor() {
    let mut k = kernel();
    let k = &mut k;
    let send =
        json!({"id": 1, "op": "send", "to": "b", "schema": "task/1", "body": {"text": "go"}});
    assert_eq!(
        ask(k, "a", send.clone()),
        json!({"id": 1, "r": "ok", "v": null})
    );
    assert_eq!(ask(k, "b", send), json!({"id": 1, "r": "denied"}));
    assert_eq!(
        ask(
            k,
            "a",
            json!({"id": 2, "op": "board_patch", "area": "notes", "patch": {"k": [1]}})
        ),
        json!({"id": 2, "r": "ok", "v": null})
    );
    assert_eq!(
        ask(k, "b", json!({"id": 3, "op": "recv"})),
        json!({"id": 3, "r": "ok", "v": {"from": "a", "schema": "task/1", "body": {"text": "go"}, "labels": []}})
    );
    assert_eq!(
        ask(k, "b", json!({"id": 4, "op": "recv"})),
        json!({"id": 4, "r": "ok", "v": null})
    );
    assert_eq!(
        ask(
            k,
            "b",
            json!({"id": 5, "op": "board_read", "area": "notes", "key": "k"})
        ),
        json!({"id": 5, "r": "ok", "v": [[1], 0]})
    );
    assert_eq!(
        ask(
            k,
            "b",
            json!({"id": 6, "op": "board_read", "area": "notes"})
        ),
        json!({"id": 6, "r": "ok", "v": null})
    );
    assert_eq!(
        ask(
            k,
            "b",
            json!({"id": 7, "op": "tool_call", "tool": "add", "args": {"a": 1}})
        ),
        json!({"id": 7, "r": "ok", "v": 0})
    );
    assert_eq!(
        ask(
            k,
            "b",
            json!({"id": 8, "op": "tool_result", "call": 0, "result": [2]})
        ),
        json!({"id": 8, "r": "ok", "v": null})
    );
    assert_eq!(
        ask(
            k,
            "b",
            json!({"id": 9, "op": "signal", "signal": "note", "detail": "d"})
        ),
        json!({"id": 9, "r": "ok", "v": null})
    );
    assert_eq!(
        ask(
            k,
            "b",
            json!({"id": 10, "op": "request_stop", "target": "a", "level": "pause"})
        ),
        json!({"id": 10, "r": "ok", "v": false})
    );
    assert_eq!(
        ask(
            k,
            "a",
            json!({"id": 11, "op": "request_stop", "target": "b", "level": "pause", "why": "w"})
        ),
        json!({"id": 11, "r": "ok", "v": true})
    );
    assert_eq!(
        ask(k, "b", json!({"id": 12, "op": "recv"})),
        json!({"id": 12, "r": "not_running"})
    );
    assert_eq!(
        ask(k, "nobody", json!({"id": 13, "op": "recv"})),
        json!({"id": 13, "r": "denied"})
    );

    let events = &k.journal().events;
    let of = |kind: &str| {
        events
            .iter()
            .filter(|event| event.kind == kind)
            .map(|event| event.to_value())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        (&of("message")[0]["from"], &of("message")[0]["labels"]),
        (&json!("a"), &json!([]))
    );
    assert_eq!(of("board_patch")[0]["actor"], "a");
    assert_eq!(
        (&of("tool_call")[0]["actor"], &of("tool_result")[0]["call"]),
        (&json!("b"), &json!(0))
    );
    assert_eq!(
        (&of("signal")[0]["actor"], &of("signal")[0]["detail"]),
        (&json!("b"), &json!("d"))
    );
    assert_eq!(
        (&of("stop_request")[0]["by"], &of("stop_request")[1]["why"]),
        (&json!("b"), &json!("w"))
    );
    assert_eq!(of("stop_effect")[0]["cause"], "request:a");
}

/// An actor that asks before each step of its work is stopped between two
/// of them: by a budget on its steps, or by anyone who may stop it.
#[test]
fn a_step_is_asked_for_and_the_answer_is_where_a_stop_reaches_the_actor() {
    let policy = parse_policy(&json!({
        "version": 1,
        "stop": [{"when": {"budget": "steps", "over": 3, "window_ms": 1000}, "target": "a", "level": "pause"}],
    }))
    .unwrap();
    let manifests = ["a", "b"]
        .iter()
        .map(|id| parse_manifest(&json!({"actor": {"id": id, "class": "deliberative"}})).unwrap())
        .collect();
    let mut k = Kernel::new(policy, manifests, MemoryJournal::default(), Box::new(|| 7)).unwrap();
    let k = &mut k;
    k.start().unwrap();
    let recorded = |k: &Kernel<MemoryJournal>| k.journal().events.len();
    let before = recorded(k);
    // Three may be taken, and leave nothing on the record.
    for id in 1..=3 {
        let step = json!({"id": id, "op": "step"});
        assert_eq!(ask(k, "a", step), json!({"id": id, "r": "ok", "v": null}));
    }
    assert_eq!(recorded(k), before);
    // The fourth is over the budget: the actor is paused, and that is recorded once.
    let step = json!({"id": 4, "op": "step"});
    assert_eq!(
        ask(k, "a", step.clone()),
        json!({"id": 4, "r": "not_running"})
    );
    let paused = recorded(k);
    assert_eq!(paused, before + 1);
    for _ in 0..5 {
        assert_eq!(
            ask(k, "a", step.clone()),
            json!({"id": 4, "r": "not_running"})
        );
    }
    // Asking again and again while paused fills nothing: one refusal is recorded.
    assert_eq!(recorded(k), paused + 1);
    // An actor with no budget on its steps takes as many as it likes, unrecorded,
    // until it is stopped; then it is told at its next step.
    for _ in 0..100 {
        assert_eq!(
            ask(k, "b", step.clone()),
            json!({"id": 4, "r": "ok", "v": null})
        );
    }
    assert_eq!(recorded(k), paused + 1);
    k.operator_stop("op", "b", pscript_kernel::policy::StopLevel::Stop, "")
        .unwrap();
    assert_eq!(
        ask(k, "b", step.clone()),
        json!({"id": 4, "r": "not_running"})
    );
    // Resumed, the first actor goes on, with its budget afresh.
    k.operator_resume("op", "a").unwrap();
    assert_eq!(
        ask(k, "a", step.clone()),
        json!({"id": 4, "r": "ok", "v": null})
    );
    // A step takes nothing else with it.
    let more = json!({"id": 5, "op": "step", "tokens": 3});
    let before = recorded(k);
    assert_eq!(ask(k, "a", more), json!({"id": 5, "r": "error"}));
    assert_eq!(recorded(k), before + 1);
    // After a full stop no step is taken by anyone.
    k.full_stop("op", "test");
    assert_eq!(ask(k, "a", step), json!({"id": 4, "r": "latched"}));
}

#[test]
fn a_request_written_wrongly_is_answered_with_error_and_recorded_against_its_actor() {
    let wrong = [
        json!({"op": "recv"}),
        json!({"id": -1, "op": "recv"}),
        json!({"id": 1.0, "op": "recv"}),
        json!({"id": "1", "op": "recv"}),
        json!({"id": 1}),
        json!({"id": 1, "op": 5}),
        json!({"id": 1, "op": "dance"}),
        json!({"id": 1, "op": "start"}),
        json!({"id": 1, "op": "approve", "hold": 0, "operator": "op"}),
        json!({"id": 1, "op": "recv", "actor": "b"}),
        json!({"id": 1, "op": "send", "from": "a", "to": "b", "schema": "task/1", "body": {"text": "x"}}),
        json!({"id": 1, "op": "send", "to": "b", "schema": "task/1"}),
        json!({"id": 1, "op": "send", "to": 5, "schema": "task/1", "body": {}}),
        json!({"id": 1, "op": "send", "to": "b", "schema": "task/1", "body": []}),
        json!({"id": 1, "op": "send", "to": "b", "schema": "task/1", "body": {"text": "x"}, "labels": []}),
        json!({"id": 1, "op": "send", "to": "b", "schema": "task/1", "body": {"text": "x"}, "labels": ["untrusted:x"]}),
        json!({"id": 1, "op": "board_patch", "area": "notes", "patch": [["k", 1]]}),
        json!({"id": 1, "op": "board_read", "area": "notes", "key": null}),
        json!({"id": 1, "op": "tool_call", "tool": "add", "args": {"a": 0.5}}),
        json!({"id": 1, "op": "tool_result", "call": true, "result": 1}),
        json!({"id": 1, "op": "tool_result", "call": -1, "result": 1}),
        json!({"id": 1, "op": "tool_result", "call": 0}),
        json!({"id": 1, "op": "request_stop", "target": "b", "level": "nudge"}),
        json!({"id": 1, "op": "request_stop", "target": "b", "level": "pause", "why": 5}),
        json!({"id": 1, "op": "signal", "signal": "note", "detail": []}),
        json!([1]),
        json!("recv"),
    ];
    for request in wrong {
        let mut k = kernel();
        let answer = ask(&mut k, "a", request.clone());
        assert_eq!(answer["r"], "error", "{request}");
        let last = k.journal().events.last().unwrap().to_value();
        let seen = (
            last["kind"].as_str(),
            last["actor"].as_str(),
            last["reason"].as_str(),
        );
        assert_eq!(
            seen,
            (
                Some("denied"),
                Some("a"),
                Some("request is not well written")
            ),
            "{request}"
        );
    }
    let mut k = kernel();
    for bytes in [
        &b"not json"[..],
        b"",
        b"{\"id\":1,\"op\":\"recv\"} x",
        b"\xff",
        b"{\"id\":1,\"op\":\"recv\",\"id\":2",
    ] {
        let answer: Value = serde_json::from_slice(&serve(&mut k, "a", bytes)).unwrap();
        assert_eq!(answer, json!({"id": null, "r": "error"}));
    }
    assert_eq!(
        k.journal()
            .kinds()
            .iter()
            .filter(|kind| **kind == "denied")
            .count(),
        5
    );
    // The id is given back when it could be read, even if the rest could not be acted on.
    assert_eq!(
        ask(&mut k, "a", json!({"id": 9, "op": "dance"})),
        json!({"id": 9, "r": "error"})
    );
    // When the kernel is not serving, the answer says so and nothing is recorded.
    k.full_stop("op", "test");
    let before = k.journal().events.len();
    assert_eq!(
        ask(&mut k, "a", json!({"id": 1, "op": "recv"})),
        json!({"id": 1, "r": "latched"})
    );
    assert_eq!(
        ask(&mut k, "a", json!({"id": 1})),
        json!({"id": 1, "r": "latched"})
    );
    assert_eq!(k.journal().events.len(), before);
}

#[test]
fn what_a_call_leaves_out_has_one_meaning() {
    let mut k = kernel();
    let k = &mut k;
    ask(
        k,
        "a",
        json!({"id": 1, "op": "board_patch", "area": "notes", "patch": {"value": 5, "other": 6}}),
    );
    // With no key named, a read is of the key called "value".
    assert_eq!(
        ask(
            k,
            "b",
            json!({"id": 2, "op": "board_read", "area": "notes"})
        )["v"][0],
        5
    );
    // With no reason given, the reason on the record is empty; with no detail, the detail is.
    ask(k, "b", json!({"id": 3, "op": "signal", "signal": "note"}));
    ask(
        k,
        "a",
        json!({"id": 4, "op": "request_stop", "target": "b", "level": "pause"}),
    );
    let events = &k.journal().events;
    let of = |kind: &str| {
        events
            .iter()
            .find(|event| event.kind == kind)
            .unwrap()
            .to_value()
    };
    assert_eq!(
        (&of("signal")["detail"], &of("stop_request")["why"]),
        (&json!(""), &json!(""))
    );
}

#[test]
fn frames_are_a_length_and_that_many_bytes() {
    let mut stream = Vec::new();
    write_frame(&mut stream, b"abc", 8).unwrap();
    write_frame(&mut stream, b"", 8).unwrap();
    assert_eq!(stream, [3, 0, 0, 0, b'a', b'b', b'c', 0, 0, 0, 0]);
    let mut input = &stream[..];
    assert_eq!(read_frame(&mut input, 8).unwrap().unwrap(), b"abc");
    assert_eq!(read_frame(&mut input, 8).unwrap().unwrap(), b"");
    assert!(read_frame(&mut input, 8).unwrap().is_none());
    // The stream ending inside a frame, in its length or its bytes, is an error and not an end.
    assert!(read_frame(&mut &stream[..2], 8).is_err());
    assert!(read_frame(&mut &stream[..5], 8).is_err());
    // A frame is never larger than the limit, in either direction, even when all of it is there.
    let mut nine = Vec::new();
    write_frame(&mut nine, b"123456789", 9).unwrap();
    assert_eq!(
        read_frame(&mut &nine[..], 9).unwrap().unwrap(),
        b"123456789"
    );
    assert!(read_frame(&mut &nine[..], 8).is_err());
    assert!(write_frame(&mut Vec::new(), b"123456789", 8).is_err());
}
