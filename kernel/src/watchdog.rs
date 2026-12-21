//! The full manual stop.
//!
//! This is not a policy rule. It is the one control a human always has: bring
//! the whole system to a safe state and keep it there.
//!
//! - The policy has no words for it, so no policy can disable or weaken it.
//! - Only an operator calls it; no actor can call it or cancel it.
//! - It does not wait for the journal. If the journal is down the stop still
//!   happens, and the record is kept here until it can be written.
//! - It runs in two phases: ask every actor to reach its safe state, then
//!   kill whatever did not confirm.
//! - It latches. Resetting it only permits a new start; it starts nothing.
//!
//! Here the watchdog is a value next to the kernel: what the kernel itself
//! does on a full stop. The same stop made without the kernel, by a process
//! of its own that a hung kernel cannot stand in the way of, is in `watch`.

use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::{json, Map, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullStopReport {
    pub operator: String,
    pub via: String,
    pub ts_ns: i64,
    /// Reached the safe state on request.
    pub safe: Vec<String>,
    /// Had to be terminated.
    pub killed: Vec<String>,
    /// Fallback and operator actors: they are the safe state and were not touched.
    pub left_running: Vec<String>,
}

impl FullStopReport {
    pub fn to_fields(&self) -> Map<String, Value> {
        let Value::Object(fields) = json!({
            "operator": self.operator,
            "via": self.via,
            "stopped_at_ns": self.ts_ns,
            "safe": self.safe,
            "killed": self.killed,
            "left_running": self.left_running,
        }) else {
            unreachable!("an object literal is an object")
        };
        fields
    }
}

/// What the watchdog stops. In a deployment these are process handles.
pub trait StopTarget {
    /// Ask an actor to reach its safe state. `false` means it did not confirm.
    fn to_safe_state(&mut self, actor: &str) -> bool;
    fn kill(&mut self, actor: &str);
}

#[derive(Debug, Default)]
pub struct Watchdog {
    handles: Vec<(String, bool)>,
    latched: bool,
    /// Counts full stops; a kernel that saw an older number must be restarted.
    pub generation: u64,
    /// Reports of stops not yet written to the journal.
    pub pending: Vec<FullStopReport>,
}

impl Watchdog {
    pub fn latched(&self) -> bool {
        self.latched
    }

    pub fn clear(&mut self) {
        self.handles.clear();
    }

    /// Register an actor. `stays` marks one that a full stop leaves running.
    pub fn register(&mut self, actor: &str, stays: bool) {
        self.handles.push((actor.to_string(), stays));
    }

    /// An actor that is not there any more is not stopped, nor reported as left running.
    pub fn forget(&mut self, actor: &str) {
        self.handles.retain(|(known, _)| known != actor);
    }

    /// Stop everything. Always succeeds.
    ///
    /// The clock is read last, after everything is stopped, and a clock that
    /// fails gives the time -1: a broken clock does not stop the stop.
    pub fn full_stop(
        &mut self,
        operator: &str,
        via: &str,
        clock: &dyn Fn() -> i64,
        target: &mut dyn StopTarget,
    ) {
        self.latched = true; // first, so nothing new starts while the phases run
        self.generation += 1;
        let mut report = FullStopReport {
            operator: operator.to_string(),
            via: via.to_string(),
            ts_ns: -1,
            safe: Vec::new(),
            killed: Vec::new(),
            left_running: Vec::new(),
        };
        for (actor, stays) in &self.handles {
            if *stays {
                report.left_running.push(actor.clone());
            } else if target.to_safe_state(actor) {
                report.safe.push(actor.clone());
            } else {
                // An actor that fails to stop cleanly is killed, not trusted.
                target.kill(actor);
                report.killed.push(actor.clone());
            }
        }
        report.ts_ns = catch_unwind(AssertUnwindSafe(clock)).unwrap_or(-1);
        self.pending.push(report);
    }

    /// Release the latch. Permits a start; starts nothing.
    pub fn reset(&mut self) {
        self.latched = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Stubborn(Vec<String>);

    impl StopTarget for Stubborn {
        fn to_safe_state(&mut self, actor: &str) -> bool {
            actor != "stuck"
        }
        fn kill(&mut self, actor: &str) {
            self.0.push(actor.to_string());
        }
    }

    #[test]
    fn two_phases_then_latched_until_reset() {
        let mut dog = Watchdog::default();
        dog.register("a", false);
        dog.register("stuck", false);
        dog.register("safe", true);
        let mut target = Stubborn(Vec::new());
        // The clock is read after the stopping is done: here it tells how many were killed by then.
        let killed = std::cell::Cell::new(0);
        struct Counting<'a>(&'a std::cell::Cell<i64>);
        impl StopTarget for Counting<'_> {
            fn to_safe_state(&mut self, _: &str) -> bool {
                false
            }
            fn kill(&mut self, _: &str) {
                self.0.set(self.0.get() + 1);
            }
        }
        dog.full_stop("op", "test", &|| killed.get(), &mut Counting(&killed));
        assert_eq!(dog.pending[0].ts_ns, 2);
        dog.pending.clear();
        dog.reset();
        dog.generation = 0;
        dog.full_stop("op", "button", &|| 7, &mut target);
        assert!(dog.latched());
        assert_eq!(dog.generation, 1);
        assert_eq!(target.0, ["stuck"]);
        let report = &dog.pending[0];
        assert_eq!(
            (report.safe.as_slice(), report.killed.as_slice()),
            (&["a".to_string()][..], &["stuck".to_string()][..])
        );
        assert_eq!(report.left_running, ["safe"]);
        assert_eq!(report.to_fields()["stopped_at_ns"], 7);
        dog.reset();
        assert!(!dog.latched());
        assert_eq!(dog.generation, 1);
        dog.clear();
        dog.full_stop(
            "op",
            "button",
            &|| panic!("the clock is broken"),
            &mut target,
        );
        assert_eq!(dog.pending[1].ts_ns, -1);
        assert!(dog.pending[1].safe.is_empty());
    }
}
