//! The parts of the kernel's interface that a script of calls does not reach.

use std::cell::Cell;
use std::rc::Rc;

use pscript_kernel::{
    parse_manifest, parse_policy, ActorState, Error, Kernel, MemoryJournal, Message, StopLevel,
    SystemState,
};
use serde_json::json;

fn kernel(now: &Rc<Cell<i64>>) -> Kernel<MemoryJournal> {
    let policy = parse_policy(&json!({
        "version": 1,
        "schema": {"task/1": {"text": "str"}},
        "allow": {"message": [{"from": "a", "to": "b", "schema": "task/1"}]},
    }))
    .unwrap();
    let actors = [
        json!({"actor": {"id": "a", "class": "deliberative"}, "ports": {"out": {"t": "task/1"}}}),
        json!({"actor": {"id": "b", "class": "reactive", "on_stop": "hold"}, "ports": {"in": {"t": "task/1"}}}),
        json!({"actor": {"id": "safe", "class": "fallback"}}),
    ];
    let manifests = actors
        .iter()
        .map(|actor| parse_manifest(actor).unwrap())
        .collect();
    let clock = Rc::clone(now);
    Kernel::new(
        policy,
        manifests,
        MemoryJournal::default(),
        Box::new(move || clock.get()),
    )
    .unwrap()
}

fn task(text: &str) -> Message {
    Message {
        sender: "a".into(),
        to: "b".into(),
        schema: "task/1".into(),
        body: json!({"text": text}).as_object().unwrap().clone(),
        labels: Default::default(),
    }
}

#[test]
fn two_actors_with_one_name_are_refused() {
    let policy = parse_policy(&json!({"version": 1})).unwrap();
    let one = parse_manifest(&json!({"actor": {"id": "a", "class": "tool"}})).unwrap();
    let made = Kernel::new(
        policy,
        vec![one.clone(), one],
        MemoryJournal::default(),
        Box::new(|| 0),
    );
    assert!(matches!(made, Err(Error::Manifest(_))));
}

#[test]
fn a_message_is_delivered_by_value_with_its_record_first() {
    let now = Rc::new(Cell::new(1));
    let mut kernel = kernel(&now);
    assert!(kernel.state_of("a").is_none());
    kernel.start().unwrap();
    assert_eq!(kernel.send(task("go")).unwrap(), None);
    let got = kernel.recv("b").unwrap().unwrap();
    assert_eq!(got.body["text"], "go");
    assert_eq!(kernel.journal().kinds()[4..], ["message", "delivered"]);
    assert_eq!(kernel.policy().version, 1);
}

#[test]
fn an_outage_is_recovered_with_a_reopened_journal() {
    let now = Rc::new(Cell::new(1));
    let mut kernel = kernel(&now);
    kernel.start().unwrap();
    kernel.journal_mut().broken = true;
    assert!(matches!(
        kernel.send(task("lost")),
        Err(Error::JournalUnavailable(_))
    ));
    assert_eq!(kernel.system(), SystemState::JournalDown);
    assert_eq!(kernel.state_of("a"), Some(ActorState::Paused));
    assert_eq!(kernel.state_of("b"), Some(ActorState::Holding));
    assert_eq!(kernel.state_of("safe"), Some(ActorState::Running));
    // The old journal stays broken; recovery without a new one fails and changes nothing.
    assert!(matches!(
        kernel.recover_journal("op", None),
        Err(Error::JournalUnavailable(_))
    ));
    assert_eq!(kernel.system(), SystemState::JournalDown);
    kernel
        .recover_journal("op", Some(MemoryJournal::default()))
        .unwrap();
    assert_eq!(kernel.system(), SystemState::Running);
    assert_eq!(
        kernel.journal().kinds(),
        ["stop_effect", "stop_effect", "journal_recovered"]
    );
    // Nobody resumes on their own.
    assert!(matches!(
        kernel.send(task("still paused")),
        Err(Error::ActorNotRunning(_))
    ));
    kernel.operator_resume("op", "@all").unwrap();
    kernel.send(task("back")).unwrap();
}

#[test]
fn a_full_stop_works_with_the_journal_down_and_is_recorded_on_the_next_start() {
    let now = Rc::new(Cell::new(1));
    let mut kernel = kernel(&now);
    kernel.start().unwrap();
    kernel
        .operator_stop("op", "a", StopLevel::Emergency, "")
        .unwrap();
    kernel.journal_mut().broken = true;
    now.set(9);
    kernel.full_stop("op", "button");
    assert!(kernel.latched());
    assert_eq!(kernel.system(), SystemState::FullStop);
    let states: Vec<_> = kernel.states().collect();
    assert_eq!(
        states,
        [
            ("a", ActorState::Killed),
            ("b", ActorState::Holding),
            ("safe", ActorState::Running)
        ]
    );
    assert!(matches!(kernel.start(), Err(Error::StopLatched(_))));
    // The reset is refused while it cannot be recorded: the stop stays in effect.
    assert!(matches!(
        kernel.reset_full_stop("op", None),
        Err(Error::JournalUnavailable(_))
    ));
    assert!(kernel.latched());
    kernel
        .reset_full_stop("op", Some(MemoryJournal::default()))
        .unwrap();
    assert_eq!(kernel.system(), SystemState::Ready);
    assert!(
        kernel.state_of("b") == Some(ActorState::Holding),
        "a reset starts nothing"
    );
    kernel.start().unwrap();
    let events = &kernel.journal().events;
    assert_eq!(events[0].kind, "full_stop_reset");
    assert_eq!(events[1].kind, "full_stop");
    assert_eq!(events[1].fields["stopped_at_ns"], 9);
    assert_eq!(events[1].fields["safe"], json!(["a", "b"]));
    assert_eq!(events[1].fields["left_running"], json!(["safe"]));
    assert_eq!(events[2].fields["run"], 2);
}

#[test]
fn a_number_that_cannot_name_a_call_is_not_recorded_as_one() {
    let now = Rc::new(Cell::new(1));
    let mut kernel = kernel(&now);
    kernel.start().unwrap();
    assert!(matches!(
        kernel.tool_result("a", -1, &json!(1)),
        Err(Error::Denied { .. })
    ));
    assert!(matches!(
        kernel.tool_result("a", 5, &json!(1)),
        Err(Error::Denied { .. })
    ));
    let events = &kernel.journal().events;
    assert_eq!(events[events.len() - 2].fields["call"], json!(null));
    assert_eq!(events[events.len() - 1].fields["call"], 5);
}

#[test]
fn a_broken_clock_does_not_stop_the_stop() {
    let broken = Rc::new(Cell::new(false));
    let flag = Rc::clone(&broken);
    let policy = parse_policy(&json!({"version": 1})).unwrap();
    let actor = parse_manifest(&json!({"actor": {"id": "a", "class": "tool"}})).unwrap();
    let clock = Box::new(move || {
        if flag.get() {
            panic!("the clock is broken")
        } else {
            4
        }
    });
    let mut kernel = Kernel::new(policy, vec![actor], MemoryJournal::default(), clock).unwrap();
    kernel.start().unwrap();
    broken.set(true);
    kernel.full_stop("op", "button");
    assert!(kernel.latched());
    assert_eq!(kernel.system(), SystemState::FullStop);
    assert_eq!(kernel.state_of("a"), Some(ActorState::Paused));
    // Nothing could be stamped, so nothing was written; the record waits.
    assert_eq!(kernel.journal().kinds().last(), Some(&"actor_started"));
    broken.set(false);
    kernel.reset_full_stop("op", None).unwrap();
    kernel.start().unwrap();
    let late = &kernel.journal().events[3];
    assert_eq!(
        (late.kind.as_str(), &late.fields["stopped_at_ns"]),
        ("full_stop", &json!(-1))
    );
}

#[test]
fn a_clock_before_zero_reads_as_zero() {
    let now = Rc::new(Cell::new(i64::MIN));
    let mut kernel = kernel(&now);
    kernel.start().unwrap();
    assert!(kernel.journal().events.iter().all(|event| event.ts_ns == 0));
}

#[test]
fn a_journal_is_repaired_where_it_is_while_the_kernel_is_not_serving() {
    let now = Rc::new(Cell::new(1));
    let mut kernel = kernel(&now);
    kernel.start().unwrap();
    // Not while it is in use.
    assert!(matches!(
        kernel.repair_journal("op", |_| Ok(())),
        Err(Error::Script(_))
    ));
    kernel.journal_mut().broken = true;
    assert!(kernel.send(task("lost")).is_err());
    assert_eq!(kernel.system(), SystemState::JournalDown);
    // A repair that fails says why and changes nothing.
    assert!(matches!(
        kernel.repair_journal("op", |_| Err("still no disk".into())),
        Err(Error::JournalUnavailable(why)) if why == "still no disk"
    ));
    assert!(kernel.recover_journal("op", None).is_err());
    // The journal the kernel holds is mended, not replaced: what it held is still there.
    let held = kernel.journal().events.len();
    kernel
        .repair_journal("op", |journal| {
            journal.broken = false;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        kernel.system(),
        SystemState::JournalDown,
        "repairing does not recover"
    );
    kernel.recover_journal("op", None).unwrap();
    assert_eq!(kernel.system(), SystemState::Running);
    assert!(kernel.journal().events.len() > held);
}

/// What is counted against a budget is kept only for an actor a rule can
/// stop, and only as long as that actor's own rules look back.
#[test]
fn only_what_a_rule_can_act_on_is_kept_and_only_as_long_as_it_looks_back() {
    let year = 366 * 24 * 3600 * 1000_i64;
    let policy = parse_policy(&json!({
        "version": 1,
        "stop": [
            {"when": {"budget": "steps", "over": 5, "window_ms": 10}, "target": "a", "level": "pause"},
            {"when": {"budget": "steps", "over": 1_000_000, "window_ms": year}, "target": "b", "level": "pause"},
            {"when": {"budget": "tool_calls", "over": 3, "window_ms": year}, "target": "@all", "level": "pause"},
        ],
    }))
    .unwrap();
    let actors = [
        json!({"actor": {"id": "a", "class": "deliberative"}}),
        json!({"actor": {"id": "b", "class": "deliberative"}}),
        json!({"actor": {"id": "c", "class": "deliberative"}}),
        json!({"actor": {"id": "safe", "class": "fallback"}}),
    ];
    let manifests = actors
        .iter()
        .map(|actor| parse_manifest(actor).unwrap())
        .collect();
    let now = Rc::new(Cell::new(0));
    let clock = Rc::clone(&now);
    let journal = MemoryJournal::default();
    let mut k = Kernel::new(policy, manifests, journal, Box::new(move || clock.get())).unwrap();
    k.start().unwrap();
    for at in 1..=2000_i64 {
        now.set(at * 5_000_000); // one every five milliseconds: two in a's window
        for actor in ["a", "b", "c", "safe"] {
            k.step(actor).unwrap();
        }
    }
    // Another's longer window does not make a's steps be kept.
    assert_eq!(k.counted("a", "steps"), 3);
    assert_eq!(k.counted("b", "steps"), 2000);
    // No rule on steps is for c; and none can stop a protected actor.
    assert_eq!(k.counted("c", "steps"), 0);
    assert_eq!(k.counted("safe", "steps"), 0);
    // A rule for everyone is for each that can be stopped, counted apart.
    for actor in ["a", "safe", "safe", "safe", "safe", "safe"] {
        let _ = k.tool_call(actor, "none", &serde_json::Map::new());
    }
    assert_eq!(k.counted("a", "tool_calls"), 1);
    assert_eq!(k.counted("safe", "tool_calls"), 0);
    assert_eq!(k.state_of("safe"), Some(ActorState::Running));
}

#[test]
fn a_thing_that_waits_to_be_written_out_is_kept_though_its_actor_lets_go_of_it() {
    use pscript_kernel::kernel::files::Left;
    let policy = parse_policy(&json!({
        "version": 1,
        "allow": {
            "thing": [{"actor": "a", "types": "text/plain", "max_bytes": 100}],
            "file_out": [{"actor": "a", "types": "text/plain", "max_bytes": 100, "hold": true}],
        },
    }))
    .unwrap();
    let actors = [parse_manifest(&json!({"actor": {"id": "a", "class": "deliberative"}})).unwrap()];
    let journal = MemoryJournal::default();
    let mut k = Kernel::new(policy, actors.into(), journal, Box::new(|| 0)).unwrap();
    k.start().unwrap();
    let digest = "ab".repeat(32);
    k.put("a", &digest, "text/plain", 10).unwrap();
    assert!(k.leaving().is_empty());
    assert_eq!(k.emit("a", "report.txt", &digest).unwrap(), Left::Held(0));
    k.drop_thing("a", &digest).unwrap();
    // Whoever keeps the run's things asks this before it forgets one.
    assert!(!k.holds("a", &digest) && k.held(&digest));
    let waits = k.leaving();
    assert_eq!(waits.len(), 1);
    assert_eq!((waits[0].0, waits[0].1.name.as_str()), (0, "report.txt"));
    // An operator is named in text of a text's length, for a thing as for a message.
    let long = "o".repeat(1025);
    assert!(matches!(k.approve(0, &long), Err(Error::Script(_))));
    assert!(matches!(k.reject(0, &long), Err(Error::Script(_))));
    k.approve(0, "op-1").unwrap();
    assert!(!k.held(&digest) && k.leaving().is_empty());
    // Asked for again by one that holds it no longer: refused, and nothing waits.
    assert!(matches!(
        k.emit("a", "report.txt", &digest),
        Err(Error::Denied { .. })
    ));
    assert!(matches!(k.approve(0, "op-1"), Err(Error::Script(_))));
}

#[test]
fn what_is_held_says_which_of_its_marks_an_operator_may_take_off() {
    let policy = parse_policy(&json!({
        "version": 1,
        "schema": {"task/1": {"text": "str"}, "file/1": {"name": "str", "file": "thing:text/*"}},
        "allow": {
            "message": [{"from": "a", "to": "b", "schema": "task/1", "hold": true, "vouch": ["secret"]}],
            "thing": [{"actor": "a", "types": "text/plain", "max_bytes": 100}],
            "file_in": [{"to": "a", "schema": "file/1", "types": "text/*", "max_bytes": 9, "labels": "secret"}],
            "file_out": [
                {"actor": "a", "types": "text/plain", "max_bytes": 100, "hold": true, "vouch": "sec*"},
            ],
        },
    }))
    .unwrap();
    let actors = [
        json!({"actor": {"id": "a", "class": "deliberative"}, "io": {"reads_untrusted": true}, "ports": {"in": {"f": "file/1"}, "out": {"t": "task/1"}}}),
        json!({"actor": {"id": "b", "class": "deliberative"}, "ports": {"in": {"t": "task/1"}}}),
    ];
    let manifests = actors.iter().map(|a| parse_manifest(a).unwrap()).collect();
    let journal = MemoryJournal::default();
    let mut k = Kernel::new(policy, manifests, journal, Box::new(|| 0)).unwrap();
    k.start().unwrap();
    let mut marked = task("one");
    marked.labels = ["secret".to_string()].into();
    k.send(marked).unwrap();
    let digest = "ab".repeat(32);
    k.put("a", &digest, "text/plain", 10).unwrap();
    k.emit("a", "report.txt", &digest).unwrap();
    // Only those it carries that its rule names; and none where nothing is held.
    assert_eq!(k.may_vouch(0), ["secret"]);
    assert!(k.may_vouch(1).is_empty() && k.may_vouch(2).is_empty());
    // An operator is named in text of a text's length, for a thing as for a message.
    let (long, off) = ("o".repeat(1025), ["secret".to_string()]);
    assert!(matches!(k.vouch(1, &long, &off), Err(Error::Script(_))));
    assert!(matches!(k.vouch(0, &long, &off), Err(Error::Script(_))));
    // What marks its actor as reading from outside is on the thing, and is not taken off it.
    for wrong in [&off, &["untrusted:a".to_string()]] {
        let refused = k.vouch(1, "op-1", wrong);
        assert!(matches!(refused, Err(Error::Denied { .. })));
    }
    assert_eq!(k.leaving().len(), 1);
    k.vouch(0, "op-1", &off).unwrap();
    let got = k.recv("b").unwrap().unwrap();
    assert_eq!(got.labels, ["untrusted:a".to_string()].into());
}

#[test]
fn a_model_is_named_with_a_length_from_zero_up_and_text_that_is_text() {
    let now = Rc::new(Cell::new(1));
    let mut kernel = kernel(&now);
    kernel.start().unwrap();
    let records = kernel.journal().events.len();
    let sha = "5f".repeat(32);
    // A script of calls cannot ask with a length below zero: the kernel refuses it all the same.
    for size in [-1, i64::MIN] {
        let refused = kernel.name_model("a", "toy.gguf", &sha, size, "sha256", None);
        assert!(matches!(refused, Err(Error::Script(_))), "{refused:?}");
    }
    assert_eq!(kernel.journal().events.len(), records);
    kernel
        .name_model("a", "toy.gguf", &sha, i64::MAX, "sha256", None)
        .unwrap();
    assert_eq!(kernel.journal().kinds().last(), Some(&"model_named"));
    assert_eq!(kernel.journal().events.len(), records + 1);
}
