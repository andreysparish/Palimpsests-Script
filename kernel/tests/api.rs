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
