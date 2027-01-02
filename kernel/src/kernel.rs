//! The kernel: the single point every actor interaction passes through.
//!
//! Rules the kernel keeps:
//!
//! - Actors have no direct channels. A message, a board change, a tool call,
//!   a signal and a stop request are all calls into the kernel.
//! - The record comes before the effect. Every decision is written to the
//!   journal before anyone can act on it; if the journal cannot be written,
//!   the kernel puts every actor in its safe state and refuses further calls.
//! - The model proposes, the kernel decides. Only the kernel stops actors;
//!   actors can only ask.
//! - Whatever the policy does not allow is denied, and the denial is recorded.
//! - Stops only escalate. A weaker stop never loosens a stronger one.
//! - Data crosses the kernel by value.
//! - There are no models in here, and nothing here parses untrusted formats.
//!
//! The kernel is deterministic: given the same calls and the same clock it
//! writes the same journal. That is what makes replay of its decisions
//! possible, and what lets two kernels be checked against each other.
//!
//! Limit: callers name themselves. Actor and operator ids are plain
//! arguments, so the separation between actors holds only when each actor
//! reaches the kernel over its own channel, which is the job of the process
//! boundary and is not built here.
//!
//! When a call returns `Error::JournalUnavailable`, the kernel went down
//! during that call. Whatever the journal holds up to that point took
//! effect; nothing after it did.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::{json, Map, Value};

use crate::canon;
use crate::error::Error;
use crate::journal::{self as j, Fields, Journal};
use crate::model::{ActorClass, ActorManifest, Message, OnStop, UNTRUSTED_PREFIX};
use crate::policy::{check, Policy, StopLevel, ALL};
use crate::watchdog::{StopTarget, Watchdog};

pub mod files;
mod labels;
mod named;
pub use named::{MODEL_CHECKS, MODEL_FROM_AT_MOST, MODEL_NAME_AT_MOST};
pub mod query;
pub mod search;
mod things;

pub type Result<T> = std::result::Result<T, Error>;

const NOT_TEXT: &str = "(not text)";
/// Who makes the full stop that follows a fallback actor's process ending, and how it is named.
pub const FALLBACK_ENDED: (&str, &str) = ("(kernel)", "fallback-ended");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorState {
    Running,
    Paused,
    /// Emitting the last safe value.
    Holding,
    /// Control handed to the fallback actor.
    Switched,
    Stopped,
    Killed,
}

impl ActorState {
    pub fn name(self) -> &'static str {
        match self {
            ActorState::Running => "running",
            ActorState::Paused => "paused",
            ActorState::Holding => "holding",
            ActorState::Switched => "switched",
            ActorState::Stopped => "stopped",
            ActorState::Killed => "killed",
        }
    }

    /// How firmly an actor is stopped. A stop is applied only if it raises this.
    fn rank(self) -> u8 {
        match self {
            ActorState::Running => 0,
            ActorState::Paused => 1,
            ActorState::Holding | ActorState::Switched => 2,
            ActorState::Stopped => 3,
            ActorState::Killed => 4,
        }
    }

    fn resumable(self) -> bool {
        matches!(
            self,
            ActorState::Paused | ActorState::Holding | ActorState::Switched
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemState {
    Ready,
    Running,
    JournalDown,
    FullStop,
}

impl SystemState {
    pub fn name(self) -> &'static str {
        match self {
            SystemState::Ready => "ready",
            SystemState::Running => "running",
            SystemState::JournalDown => "journal_down",
            SystemState::FullStop => "full_stop",
        }
    }
}

struct Held {
    message: Message,
    /// The rule that holds it.
    rule: usize,
}

struct OpenCall {
    actor: usize,
    tool: String,
    rule: usize,
}

/// A stop the kernel has decided on.
#[derive(Debug, Clone)]
struct Stop {
    actor: usize,
    level: StopLevel,
    cause: String,
    rule: Option<usize>,
}

/// Everything that belongs to one run and is dropped when the next starts.
#[derive(Default)]
struct Run {
    queues: Vec<VecDeque<Message>>,
    taint: Vec<BTreeSet<String>>,
    held: BTreeMap<i64, Held>,
    /// The things that wait for an operator before they are written out, each by its hold's number.
    leaving: BTreeMap<i64, files::Leaving>,
    calls: BTreeMap<i64, OpenCall>,
    /// Questions to the run's knowledge that were let through and not answered yet.
    asks: BTreeMap<i64, search::OpenAsk>,
    /// Questions to a source outside the run that were let through and not answered yet.
    queries: BTreeMap<i64, query::OpenQuery>,
    next_id: i64,
    board: BTreeMap<String, BTreeMap<String, (Value, i64)>>,
    area_labels: BTreeMap<String, BTreeSet<String>>,
    counters: BTreeMap<(usize, String), VecDeque<i64>>,
    down_moves: Vec<(usize, ActorState, ActorState)>,
    owed: Vec<Stop>,
    /// Actors whose process ended while the journal could not say so, and why.
    exits: Vec<(usize, String)>,
    /// Actors whose process ended in this run: they are not there to be
    /// stopped again, nor to be switched to.
    gone: BTreeSet<usize>,
    /// Actors whose call was refused, and recorded, since they were last stopped.
    refused: BTreeSet<usize>,
    /// The things each actor holds or held: as what kind, how large, and whether it still does.
    holds: BTreeMap<usize, BTreeMap<String, (String, i64, bool)>>,
}

impl Run {
    fn new(actors: &[ActorManifest]) -> Self {
        Run {
            queues: actors.iter().map(|_| VecDeque::new()).collect(),
            taint: actors
                .iter()
                .map(|m| {
                    if m.reads_untrusted {
                        BTreeSet::from([format!("{UNTRUSTED_PREFIX}{}", m.id)])
                    } else {
                        BTreeSet::new()
                    }
                })
                .collect(),
            ..Run::default()
        }
    }
}

/// Whether an actor has a fallback, and that fallback's process has not ended.
fn fallback_there(
    manifest: &ActorManifest,
    index: &BTreeMap<String, usize>,
    gone: &BTreeSet<usize>,
) -> bool {
    manifest
        .fallback
        .as_ref()
        .is_some_and(|fallback| index.get(fallback).is_none_or(|i| !gone.contains(i)))
}

fn safe_state(manifest: &ActorManifest, fallback_there: bool) -> ActorState {
    if manifest.on_stop == OnStop::Switch && fallback_there {
        ActorState::Switched
    } else if manifest.on_stop == OnStop::Hold {
        ActorState::Holding
    } else {
        ActorState::Paused
    }
}

fn fields(value: Value) -> Fields {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// The actors as the watchdog sees them: something to stop.
struct Stoppable<'a> {
    index: &'a BTreeMap<String, usize>,
    actors: &'a [ActorManifest],
    states: &'a mut [Option<ActorState>],
    gone: &'a BTreeSet<usize>,
}

impl StopTarget for Stoppable<'_> {
    fn to_safe_state(&mut self, actor: &str) -> bool {
        let Some(&i) = self.index.get(actor) else {
            return false;
        };
        match self.states[i] {
            // An actor the kernel holds no state for cannot confirm anything.
            None => false,
            // Only a running actor moves. One that is already stopped more
            // firmly, or killed, stays exactly as it is.
            Some(ActorState::Running) => {
                let there = fallback_there(&self.actors[i], self.index, self.gone);
                self.states[i] = Some(safe_state(&self.actors[i], there));
                true
            }
            Some(_) => true,
        }
    }

    fn kill(&mut self, actor: &str) {
        if let Some(&i) = self.index.get(actor) {
            self.states[i] = Some(ActorState::Killed);
        }
    }
}

pub struct Kernel<J: Journal> {
    policy: Policy,
    actors: Vec<ActorManifest>,
    index: BTreeMap<String, usize>,
    journal: J,
    clock: Box<dyn Fn() -> i64>,
    watchdog: Watchdog,
    system: SystemState,
    states: Vec<Option<ActorState>>,
    runs: u64,
    /// A run has been started and its end not yet recorded.
    open: bool,
    generation: u64,
    tracked: BTreeSet<String>,
    run: Run,
    /// What a full stop cut short: moves and stops of the run before that
    /// were never recorded. They are written when the next run starts.
    late_moves: Vec<(usize, ActorState, ActorState)>,
    late_stops: Vec<Stop>,
    late_exits: Vec<(usize, String)>,
}

impl<J: Journal> Kernel<J> {
    pub fn new(
        policy: Policy,
        manifests: Vec<ActorManifest>,
        journal: J,
        clock: Box<dyn Fn() -> i64>,
    ) -> Result<Self> {
        let mut index = BTreeMap::new();
        for (i, manifest) in manifests.iter().enumerate() {
            if index.insert(manifest.id.clone(), i).is_some() {
                return Err(Error::Manifest(format!(
                    "two actors are named {:?}",
                    manifest.id
                )));
            }
        }
        let tracked = policy
            .stops
            .iter()
            .filter_map(|rule| rule.budget.clone())
            .collect();
        let run = Run::new(&manifests);
        Ok(Kernel {
            policy,
            states: vec![None; manifests.len()],
            actors: manifests,
            index,
            journal,
            clock,
            watchdog: Watchdog::default(),
            system: SystemState::Ready,
            runs: 0,
            open: false,
            generation: 0,
            tracked,
            run,
            late_moves: Vec::new(),
            late_stops: Vec::new(),
            late_exits: Vec::new(),
        })
    }

    // ---- what a caller may look at ------------------------------------------

    pub fn policy(&self) -> &Policy {
        &self.policy
    }

    pub fn system(&self) -> SystemState {
        self.system
    }

    /// The state of every actor the kernel holds one for, in manifest order.
    pub fn states(&self) -> impl Iterator<Item = (&str, ActorState)> {
        self.actors
            .iter()
            .zip(&self.states)
            .filter_map(|(m, state)| state.map(|s| (m.id.as_str(), s)))
    }

    /// How many attempts of an actor on a counter the kernel is holding on
    /// to, to count them against a budget.
    pub fn counted(&self, actor: &str, counter: &str) -> usize {
        let held = self
            .index
            .get(actor)
            .and_then(|&i| self.run.counters.get(&(i, counter.to_string())));
        held.map_or(0, std::collections::VecDeque::len)
    }

    pub fn state_of(&self, actor: &str) -> Option<ActorState> {
        self.index.get(actor).and_then(|&i| self.states[i])
    }

    /// Whether the kernel has an actor of this name.
    pub fn is_actor(&self, actor: &str) -> bool {
        self.index.contains_key(actor)
    }

    /// Whether an actor is one a stop never ends: a fallback or an operator.
    pub fn is_protected(&self, actor: &str) -> bool {
        self.index
            .get(actor)
            .is_some_and(|&i| self.actors[i].cls.protected())
    }

    pub fn journal(&self) -> &J {
        &self.journal
    }

    /// The journal, to change how it behaves. For the test harness only: a
    /// caller that can rewrite the journal can undo the record of anything.
    #[cfg(feature = "harness")]
    pub fn journal_mut(&mut self) -> &mut J {
        &mut self.journal
    }

    pub fn latched(&self) -> bool {
        self.watchdog.latched()
    }

    // ---- lifecycle ------------------------------------------------------------

    /// Check the policy and begin a run. Refuses to start on any finding.
    pub fn start(&mut self) -> Result<()> {
        if self.watchdog.latched() {
            return Err(Error::StopLatched(
                "a full stop is in effect; reset it before starting".into(),
            ));
        }
        if !matches!(self.system, SystemState::Ready | SystemState::FullStop) {
            return Err(Error::Script(format!(
                "cannot start while {}",
                self.system.name()
            )));
        }
        let findings = check(&self.policy, &self.actors);
        if !findings.is_empty() {
            let texts: Vec<&str> = findings.iter().map(|f| f.text.as_str()).collect();
            return Err(Error::Policy(format!(
                "policy check failed: {}",
                texts.join("; ")
            )));
        }
        self.states = vec![None; self.actors.len()];
        // The old run's actors are no longer the watchdog's to stop or to report on.
        self.watchdog.clear();
        self.late_moves.append(&mut self.run.down_moves);
        self.late_stops.append(&mut self.run.owed);
        self.late_exits.append(&mut self.run.exits);
        self.run = Run::new(&self.actors);
        if let Err(error) = self.record_start() {
            self.system = SystemState::Ready; // nothing started; the start can be tried again
            return Err(error);
        }
        self.runs += 1;
        self.open = true;
        self.watchdog.clear();
        for (i, manifest) in self.actors.iter().enumerate() {
            self.states[i] = Some(ActorState::Running);
            self.watchdog
                .register(&manifest.id, manifest.cls.protected());
        }
        self.generation = self.watchdog.generation;
        self.system = SystemState::Running;
        Ok(())
    }

    fn record_start(&mut self) -> Result<()> {
        // Safe-state moves of an outage that ended in a full stop, and stops
        // decided then but never applied, are recorded before anything else.
        while let Some(&(i, was, now)) = self.late_moves.first() {
            let moved = json!({
                "actor": self.actors[i].id,
                "state": now.name(),
                "was": was.name(),
                "cause": "journal_down",
                "rule": null,
            });
            self.record(j::STOP_EFFECT, moved)?;
            self.late_moves.remove(0);
        }
        while let Some((i, reason)) = self.late_exits.first() {
            let gone = json!({"actor": self.actors[*i].id, "reason": reason});
            self.record(j::ACTOR_EXIT, gone)?;
            self.late_exits.remove(0);
        }
        while let Some(stop) = self.late_stops.first() {
            let refused = json!({
                "by": stop.cause,
                "target": self.actors[stop.actor].id,
                "level": stop.level.name(),
                "reason": "a full stop ended the run first",
            });
            self.record(j::STOP_REFUSED, refused)?;
            self.late_stops.remove(0);
        }
        // A full stop that could not be recorded when it happened is recorded now.
        while let Some(report) = self.watchdog.pending.first() {
            let report = Value::Object(report.to_fields());
            self.record(j::FULL_STOP, report)?;
            self.watchdog.pending.remove(0);
        }
        let loaded = json!({"digest": self.policy.digest(), "version": self.policy.version, "run": self.runs + 1});
        self.record(j::POLICY_LOADED, loaded)?;
        for i in 0..self.actors.len() {
            let manifest = &self.actors[i];
            let started = json!({
                "actor": manifest.id,
                "class": manifest.cls.name(),
                "reads_untrusted": manifest.reads_untrusted,
                "on_stop": manifest.on_stop.name(),
                "fallback": manifest.fallback,
                "manifest": manifest.digest(),
            });
            self.record(j::ACTOR_STARTED, started)?;
        }
        Ok(())
    }

    // ---- journal --------------------------------------------------------------

    /// The clock, kept within what every kernel can count with: zero to 2^63 - 1.
    fn now(&self) -> i64 {
        (self.clock)().max(0)
    }

    fn record(&mut self, kind: &str, event: Value) -> Result<()> {
        let now = self.now();
        match self.journal.append(now, kind, fields(event)) {
            Ok(()) => Ok(()),
            Err(why) => {
                self.journal_down();
                Err(Error::JournalUnavailable(format!(
                    "could not record {kind}: {why}"
                )))
            }
        }
    }

    /// Have the journal keep what the next record names by its digest. If
    /// it cannot, that is the journal failing: nothing is recorded of what
    /// could not be kept, and nothing done.
    fn keep(&mut self, digest: &str, body: Value) -> Result<()> {
        match self.journal.keep(digest, &body) {
            Ok(()) => Ok(()),
            Err(why) => {
                self.journal_down();
                Err(Error::JournalUnavailable(format!(
                    "could not keep what a record names: {why}"
                )))
            }
        }
    }

    fn journal_down(&mut self) {
        self.system = SystemState::JournalDown;
        for (i, manifest) in self.actors.iter().enumerate() {
            if self.states[i] == Some(ActorState::Running) && !manifest.cls.protected() {
                let there = fallback_there(manifest, &self.index, &self.run.gone);
                let safe = safe_state(manifest, there);
                self.states[i] = Some(safe);
                self.run.down_moves.push((i, ActorState::Running, safe));
            }
        }
    }

    /// Resume serving once the journal is writable again, or with a reopened one.
    ///
    /// The safe-state moves made while it was down are recorded first, then
    /// any stop that had been decided but could not be recorded is applied.
    /// Actors stay where they are until an operator resumes them.
    pub fn recover_journal(&mut self, operator: &str, journal: Option<J>) -> Result<()> {
        Self::operator(&[operator])?;
        if self.system != SystemState::JournalDown {
            return Ok(());
        }
        if self.watchdog.latched() || self.watchdog.generation != self.generation {
            // A full stop came during the outage. The run is over; what the
            // outage left unrecorded is written when the next run starts.
            self.system = SystemState::FullStop;
            return Err(Error::StopLatched(
                "a full stop ended this run; reset and start again".into(),
            ));
        }
        if let Some(journal) = journal {
            self.journal = journal;
        }
        let still_down =
            |why: String| Error::JournalUnavailable(format!("journal is still unavailable: {why}"));
        while let Some(&(i, was, now)) = self.run.down_moves.first() {
            let moved = json!({
                "actor": self.actors[i].id,
                "state": now.name(),
                "was": was.name(),
                "cause": "journal_down",
                "rule": null,
            });
            let ts = self.now();
            self.journal
                .append(ts, j::STOP_EFFECT, fields(moved))
                .map_err(still_down)?;
            self.run.down_moves.remove(0);
        }
        while let Some((i, reason)) = self.run.exits.first() {
            let gone = json!({"actor": self.actors[*i].id, "reason": reason});
            let ts = self.now();
            self.journal
                .append(ts, j::ACTOR_EXIT, fields(gone))
                .map_err(still_down)?;
            self.run.exits.remove(0);
        }
        let ts = self.now();
        self.journal
            .append(
                ts,
                j::JOURNAL_RECOVERED,
                fields(json!({"operator": operator})),
            )
            .map_err(still_down)?;
        self.system = SystemState::Running;
        let owed = std::mem::take(&mut self.run.owed);
        for (position, stop) in owed.iter().enumerate() {
            let applied = match self.apply_stop(stop) {
                Ok(applied) => applied,
                Err(error) => {
                    self.run.owed.extend_from_slice(&owed[position + 1..]);
                    return Err(error);
                }
            };
            if applied {
                continue;
            }
            // The outage already stopped the actor at least as firmly. The
            // stop that was decided is still put on the record.
            let refused = json!({
                "by": stop.cause,
                "target": self.actors[stop.actor].id,
                "level": stop.level.name(),
                "reason": format!("target is already {}", self.state(stop.actor).name()),
            });
            if let Err(error) = self.record(j::STOP_REFUSED, refused) {
                self.run.owed.extend_from_slice(&owed[position..]);
                return Err(error);
            }
        }
        Ok(())
    }

    /// Let the operator's side mend the journal where it is, while the kernel
    /// is not writing to it: a journal that holds its file cannot be replaced
    /// by one opened on the same file. Nothing else changes; the outage ends
    /// with `recover_journal`, a full stop with `reset_full_stop`.
    pub fn repair_journal(
        &mut self,
        operator: &str,
        repair: impl FnOnce(&mut J) -> std::result::Result<(), String>,
    ) -> Result<()> {
        Self::operator(&[operator])?;
        if self.system == SystemState::Running {
            return Err(Error::Script(
                "the journal is in use; it can be repaired only while the kernel is not serving"
                    .into(),
            ));
        }
        repair(&mut self.journal).map_err(Error::JournalUnavailable)
    }

    // ---- guards ---------------------------------------------------------------

    fn serving(&mut self) -> Result<()> {
        if self.watchdog.latched() || self.watchdog.generation != self.generation {
            // A full stop happened, perhaps through the watchdog alone. Even if
            // its latch has been released since, this run is over. A kernel
            // that has been reset stays ready for its next start.
            if self.system != SystemState::Ready {
                self.system = SystemState::FullStop;
            }
            return Err(Error::StopLatched(
                "a full stop ended this run; reset and start again".into(),
            ));
        }
        match self.system {
            SystemState::Running => Ok(()),
            SystemState::JournalDown => Err(Error::JournalUnavailable(
                "the journal is down; the kernel is not serving".into(),
            )),
            _ => Err(Error::Script("the kernel has not been started".into())),
        }
    }

    /// The state of an actor while the kernel is serving. Every actor has one
    /// then; if one ever did not, it is read as the firmest stop.
    fn state(&self, i: usize) -> ActorState {
        self.states[i].unwrap_or(ActorState::Killed)
    }

    fn running(&mut self, actor: &str) -> Result<usize> {
        self.serving()?;
        if !canon::is_text(actor) {
            let reason = "caller id is not text";
            self.record(
                j::DENIED,
                json!({"actor": null, "what": "call", "reason": reason}),
            )?;
            return Err(Error::Denied {
                what: "call".into(),
                reason: reason.into(),
            });
        }
        let Some(&i) = self.index.get(actor) else {
            let reason = "unknown actor";
            self.record(
                j::DENIED,
                json!({"actor": actor, "what": "call", "reason": reason}),
            )?;
            return Err(Error::Denied {
                what: "call".into(),
                reason: reason.into(),
            });
        };
        if self.state(i) != ActorState::Running {
            if !self.run.refused.contains(&i) {
                // The first call of an actor that is not running is recorded.
                // Its repeats are not: a stopped actor must not be able to
                // fill the journal.
                let reason = format!("actor is {}", self.state(i).name());
                self.record(
                    j::DENIED,
                    json!({"actor": actor, "what": "call", "reason": reason}),
                )?;
                self.run.refused.insert(i);
            }
            return Err(Error::ActorNotRunning(format!(
                "{actor:?} is {}",
                self.state(i).name()
            )));
        }
        Ok(i)
    }

    /// Record a denial and give back the error for it. If the record cannot
    /// be written, or the denial trips a budget that cannot be recorded, the
    /// error given back is that failure instead.
    fn deny(&mut self, actor: &str, what: &str, reason: &str, extra: Value) -> Error {
        let mut event = fields(json!({"actor": actor, "what": what, "reason": reason}));
        event.extend(fields(extra));
        if let Err(error) = self.record(j::DENIED, Value::Object(event)) {
            return error;
        }
        if let Some(&i) = self.index.get(actor) {
            if self.state(i) == ActorState::Running {
                if let Err(error) = self.tick(i, "denials") {
                    return error;
                }
            }
        }
        Error::Denied {
            what: what.into(),
            reason: reason.into(),
        }
    }

    /// Refuse, on the record, a call whose names could not go into a record.
    fn texts(&mut self, actor: &str, what: &str, values: &[(&str, &str)]) -> Result<()> {
        for (name, value) in values {
            if !canon::is_text(value) {
                return Err(self.deny(actor, what, &format!("{name} is not text"), json!({})));
            }
        }
        Ok(())
    }

    fn operator(values: &[&str]) -> Result<()> {
        if values.iter().all(|value| canon::is_text(value)) {
            Ok(())
        } else {
            Err(Error::Script("operator calls take text arguments".into()))
        }
    }

    fn untrusted(&self, i: usize) -> Vec<String> {
        self.run.taint[i]
            .iter()
            .filter(|label| label.starts_with(UNTRUSTED_PREFIX))
            .cloned()
            .collect()
    }

    /// Put on record a request from an actor that was not written the way
    /// requests are written.
    ///
    /// The channel an actor reaches the kernel over calls this when what
    /// arrived could not be read as a call. It counts as a denial, so an
    /// actor that keeps sending such requests is bounded like any other.
    /// Always gives an error: the refusal, or why it could not be recorded.
    pub fn refuse_call(&mut self, actor: &str) -> Error {
        match self.running(actor) {
            Ok(_) => self.deny(actor, "call", "request is not well written", json!({})),
            Err(error) => error,
        }
    }

    // ---- budgets --------------------------------------------------------------

    /// Count one attempt. Stops the actor when a budget on that counter is exceeded.
    fn tick(&mut self, i: usize, counter: &str) -> Result<()> {
        if !self.tracked.contains(counter) {
            return Ok(());
        }
        let now = self.now();
        // A rule never stops a protected actor, so none counts against one.
        let countable = !self.actors[i].cls.protected();
        let rules: Vec<(usize, bool, i64, i64, StopLevel)> = self
            .policy
            .stops
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.budget.as_deref() == Some(counter))
            .map(|(index, rule)| {
                let mine = countable && (rule.target == self.actors[i].id || rule.target == ALL);
                (index, mine, rule.window_ns(), rule.over, rule.level)
            })
            .collect();
        // What no rule counts against this actor is not kept: an actor that
        // no budget is on must not be able to make the kernel hold on to
        // every step it ever took. And what is kept is kept only as long as
        // the longest of the rules that count against it, not of another's.
        if !rules.iter().any(|rule| rule.1) {
            return Ok(());
        }
        let window = rules.iter().filter(|rule| rule.1).map(|rule| rule.2).max();
        let longest = now - window.unwrap_or(0);
        let events = self
            .run
            .counters
            .entry((i, counter.to_string()))
            .or_default();
        events.push_back(now);
        while events.front().is_some_and(|&ts| ts < longest) {
            events.pop_front();
        }
        let mut due = Vec::new();
        for (index, mine, window, over, level) in rules {
            let horizon = now - window;
            if mine && events.iter().filter(|&&ts| ts >= horizon).count() as i64 > over {
                due.push(Stop {
                    actor: i,
                    level,
                    cause: format!("budget:{counter}"),
                    rule: Some(index),
                });
            }
        }
        self.stop_many(&due)?;
        Ok(())
    }

    /// Count an attempt before it is carried out; refuse it if that trips a budget.
    fn spend(&mut self, i: usize, counter: &str) -> Result<()> {
        self.tick(i, counter)?;
        if self.state(i) != ActorState::Running {
            return Err(Error::ActorNotRunning(format!(
                "{:?} went over its {counter} budget and is {}",
                self.actors[i].id,
                self.state(i).name()
            )));
        }
        Ok(())
    }

    // ---- messages -------------------------------------------------------------

    fn deliverable(&self, i: usize) -> bool {
        matches!(self.state(i), ActorState::Running | ActorState::Paused)
    }

    /// Why a body cannot be sent under a schema, in fixed words; `None` if it can.
    fn body_fault(&self, schema: &str, body: &Map<String, Value>) -> Option<&'static str> {
        if !canon::is_plain_table(body) {
            return Some("not plain data");
        }
        match self.policy.schemas.get(schema) {
            None => Some("unknown schema"),
            Some(schema) if !schema.matches(body) => Some("schema mismatch"),
            Some(_) => None,
        }
    }

    /// Send a message. Returns a hold id when the policy holds it for an operator.
    pub fn send(&mut self, message: Message) -> Result<Option<i64>> {
        let sender = message.sender.as_str();
        let from = self.running(sender)?;
        self.spend(from, "messages")?;
        self.texts(
            sender,
            "message",
            &[("to", &message.to), ("schema", &message.schema)],
        )?;
        let to_field = json!({"to": message.to});
        if !message.labels.iter().all(|label| canon::is_text(label)) {
            return Err(self.deny(sender, "message", "labels are not a set of text", to_field));
        }
        let Some(&to) = self.index.get(&message.to) else {
            return Err(self.deny(sender, "message", "unknown receiver", to_field));
        };
        if !self.deliverable(to) {
            let reason = format!("receiver is {}", self.state(to).name());
            return Err(self.deny(sender, "message", &reason, to_field));
        }
        let rule = self.message_rule(from, &message)?;
        let fault = self
            .body_fault(&message.schema, &message.body)
            .or_else(|| self.things_fault(sender, &message.schema, &message.body));
        if let Some(fault) = fault {
            return Err(self.deny(
                sender,
                "message",
                &format!("body rejected: {fault}"),
                to_field,
            ));
        }

        let mut stamped = message;
        stamped.labels.extend(self.run.taint[from].iter().cloned());
        let digest = stamped.digest();
        self.keep(&digest, Value::Object(stamped.body.clone()))?;
        let mut event = fields(json!({
            "from": stamped.sender,
            "to": stamped.to,
            "schema": stamped.schema,
            "digest": digest,
            "labels": stamped.labels,
            "rule": rule,
        }));
        if self.policy.messages[rule].hold {
            let hold = self.run.next_id;
            event.insert("hold".into(), json!(hold));
            self.record(j::MESSAGE_HELD, Value::Object(event))?;
            self.run.next_id += 1;
            let held = Held {
                message: stamped,
                rule,
            };
            self.run.held.insert(hold, held);
            return Ok(Some(hold));
        }
        self.record(j::MESSAGE, Value::Object(event))?;
        self.run.queues[to].push_back(stamped);
        Ok(None)
    }

    /// Take the next message for an actor. Its labels become part of the actor's taint.
    pub fn recv(&mut self, actor: &str) -> Result<Option<Message>> {
        let i = self.running(actor)?;
        let Some(message) = self.run.queues[i].front() else {
            return Ok(None);
        };
        let delivered = json!({"to": actor, "from": message.sender, "digest": message.digest(), "labels": message.labels});
        let (things, labels) = (self.things_of(message), message.labels.clone());
        // The things first, the message last: it is delivered once, with all it names.
        self.give_all(i, &labels, &things)?;
        self.record(j::DELIVERED, delivered)?;
        self.hold_given(i, things);
        let Some(message) = self.run.queues[i].pop_front() else {
            return Ok(None);
        };
        self.run.taint[i].extend(message.labels.iter().cloned());
        Ok(Some(message))
    }

    // ---- operator actions over a held message -----------------------------------

    /// Check that a held message can still be delivered; it stays held.
    fn held_for(&mut self, hold: i64, operator: &str) -> Result<usize> {
        self.serving()?;
        Self::operator(&[operator])?;
        let Some(held) = self.run.held.get(&hold) else {
            return Err(Error::Script(format!("no held message {hold}")));
        };
        // The receiver was known when the message was held, and actors do not change within a run.
        let to = self.index[&held.message.to];
        if !self.deliverable(to) {
            let reason = format!("receiver is {}", self.state(to).name());
            self.record(
                j::MESSAGE_REJECTED,
                json!({"hold": hold, "operator": operator, "reason": reason}),
            )?;
            self.run.held.remove(&hold);
            return Err(Error::Script(format!(
                "held message {hold} dropped: {reason}"
            )));
        }
        Ok(to)
    }

    pub fn approve(&mut self, hold: i64, operator: &str) -> Result<()> {
        if self.run.leaving.contains_key(&hold) {
            return self.let_leave(hold, operator);
        }
        let to = self.held_for(hold, operator)?;
        self.record(
            j::MESSAGE_RELEASED,
            json!({"hold": hold, "operator": operator}),
        )?;
        if let Some(held) = self.run.held.remove(&hold) {
            self.run.queues[to].push_back(held.message);
        }
        Ok(())
    }

    pub fn reject(&mut self, hold: i64, operator: &str) -> Result<()> {
        self.serving()?;
        Self::operator(&[operator])?;
        if self.run.leaving.contains_key(&hold) {
            return self.keep_back(hold, operator);
        }
        if !self.run.held.contains_key(&hold) {
            return Err(Error::Script(format!("no held message {hold}")));
        }
        self.record(
            j::MESSAGE_REJECTED,
            json!({"hold": hold, "operator": operator, "reason": "operator"}),
        )?;
        self.run.held.remove(&hold);
        Ok(())
    }

    /// Deliver the operator's version instead. Both digests are recorded; labels are kept.
    pub fn replace(&mut self, hold: i64, operator: &str, body: Map<String, Value>) -> Result<()> {
        let to = self.held_for(hold, operator)?;
        let (schema, was, from) = match self.run.held.get(&hold) {
            Some(held) => (
                held.message.schema.clone(),
                held.message.digest(),
                held.message.sender.clone(),
            ),
            None => return Err(Error::Script(format!("no held message {hold}"))),
        };
        // An operator's version names no thing the sender could not have named.
        let fault = self
            .body_fault(&schema, &body)
            .or_else(|| self.things_fault(&from, &schema, &body));
        if let Some(fault) = fault {
            let by = format!("operator:{operator}");
            return Err(self.deny(
                &by,
                "replace",
                &format!("body rejected: {fault}"),
                json!({"hold": hold}),
            ));
        }
        let now = canon::digest(&body);
        self.keep(&now, Value::Object(body.clone()))?;
        self.record(
            j::MESSAGE_REPLACED,
            json!({"hold": hold, "operator": operator, "was": was, "now": now}),
        )?;
        if let Some(mut held) = self.run.held.remove(&hold) {
            held.message.body = body;
            self.run.queues[to].push_back(held.message);
        }
        Ok(())
    }

    // ---- the board --------------------------------------------------------------

    /// Change keys in a board area. A value of null removes the key.
    pub fn board_patch(
        &mut self,
        actor: &str,
        area: &str,
        patch: Map<String, Value>,
    ) -> Result<()> {
        let i = self.running(actor)?;
        self.spend(i, "board_patches")?;
        self.texts(actor, "board_patch", &[("area", area)])?;
        let area_field = json!({"area": area});
        let latest = match self.policy.board_rule(area) {
            Some(rule) if rule.writers.contains(actor) => rule.latest,
            _ => return Err(self.deny(actor, "board_patch", "no rule allows it", area_field)),
        };
        if !canon::is_plain_table(&patch) {
            return Err(self.deny(
                actor,
                "board_patch",
                "patch rejected: not plain data",
                area_field,
            ));
        }
        if latest && !(patch.len() == 1 && patch.contains_key("value")) {
            let reason = "a \"latest\" area holds one key named \"value\"";
            return Err(self.deny(actor, "board_patch", reason, area_field));
        }
        let digest = canon::digest(&patch);
        self.keep(&digest, Value::Object(patch.clone()))?;
        let patched =
            json!({"actor": actor, "area": area, "digest": digest, "labels": self.run.taint[i]});
        self.record(j::BOARD_PATCH, patched)?;
        // Labels belong to the area, not the key: removing a key says something
        // too, so everything a writer brought stays with the area for the run.
        let labels = self.run.taint[i].clone();
        self.run
            .area_labels
            .entry(area.to_string())
            .or_default()
            .extend(labels);
        let now = self.now();
        let store = self.run.board.entry(area.to_string()).or_default();
        for (key, value) in patch {
            if value.is_null() {
                store.remove(&key);
            } else {
                store.insert(key, (value, now));
            }
        }
        Ok(())
    }

    /// Read a key. Gives a copy of the value and its age in nanoseconds, or `None` if absent.
    pub fn board_read(
        &mut self,
        actor: &str,
        area: &str,
        key: &str,
    ) -> Result<Option<(Value, i64)>> {
        let i = self.running(actor)?;
        self.spend(i, "board_reads")?;
        self.texts(actor, "board_read", &[("area", area), ("key", key)])?;
        if !self
            .policy
            .board_rule(area)
            .is_some_and(|rule| rule.readers.contains(actor))
        {
            return Err(self.deny(
                actor,
                "board_read",
                "no rule allows it",
                json!({"area": area}),
            ));
        }
        let now = self.now();
        let entry = self
            .run
            .board
            .get(area)
            .and_then(|store| store.get(key))
            .map(|(value, at)| (value.clone(), now - at));
        let labels = self.run.area_labels.get(area).cloned().unwrap_or_default();
        let read = json!({
            "actor": actor,
            "area": area,
            "key": key,
            "present": entry.is_some(),
            "age_ns": entry.as_ref().map(|(_, age)| *age),
            "labels": labels,
        });
        self.record(j::BOARD_READ, read)?;
        self.run.taint[i].extend(labels);
        Ok(entry)
    }

    // ---- tools ------------------------------------------------------------------

    fn tool_labels(&self, rule: usize, tool: &str) -> Vec<String> {
        if self.policy.tools[rule].returns_untrusted {
            vec![format!("{UNTRUSTED_PREFIX}tool:{tool}")]
        } else {
            Vec::new()
        }
    }

    /// Authorise a tool call. Returns a call id; running the tool is not the kernel's job.
    pub fn tool_call(&mut self, actor: &str, tool: &str, args: &Map<String, Value>) -> Result<i64> {
        let i = self.running(actor)?;
        self.spend(i, "tool_calls")?;
        self.texts(actor, "tool_call", &[("tool", tool)])?;
        let Some(rule) = self.policy.tool_rule(actor, tool) else {
            return Err(self.deny(
                actor,
                "tool_call",
                "no rule allows it",
                json!({"tool": tool}),
            ));
        };
        let tainted = self.untrusted(i);
        if !tainted.is_empty() {
            let extra = json!({"tool": tool, "labels": tainted});
            return Err(self.deny(
                actor,
                "tool_call",
                "arguments may derive from untrusted data",
                extra,
            ));
        }
        if !canon::is_plain_table(args) {
            return Err(self.deny(
                actor,
                "tool_call",
                "arguments rejected: not plain data",
                json!({"tool": tool}),
            ));
        }
        // The label is given when the call is authorised, not when a result is
        // reported: the actor may read the result without ever telling the kernel.
        let labels = self.tool_labels(rule, tool);
        let call = self.run.next_id;
        let digest = canon::digest(args);
        self.keep(&digest, Value::Object(args.clone()))?;
        let called = json!({
            "actor": actor,
            "tool": tool,
            "call": call,
            "digest": digest,
            "rule": rule,
            "labels": labels,
        });
        self.record(j::TOOL_CALL, called)?;
        self.run.next_id += 1;
        self.run.calls.insert(
            call,
            OpenCall {
                actor: i,
                tool: tool.to_string(),
                rule,
            },
        );
        self.run.taint[i].extend(labels);
        Ok(call)
    }

    /// Record a tool's result against the open call of the actor that made it.
    ///
    /// Unless the tool's rule says otherwise, the result is outside data. The
    /// actor has carried that label since the call was authorised.
    pub fn tool_result(&mut self, actor: &str, call: i64, result: &Value) -> Result<()> {
        let i = self.running(actor)?;
        let labels = match self.run.calls.get(&call) {
            Some(open) if open.actor == i => self.tool_labels(open.rule, &open.tool),
            _ => {
                return Err(self.deny(
                    actor,
                    "tool_result",
                    "no such open call of this actor",
                    // A value that cannot name a call is not put on the record as if it could.
                    json!({"call": (call >= 0).then_some(call)}),
                ));
            }
        };
        if !canon::is_plain(result) {
            return Err(self.deny(
                actor,
                "tool_result",
                "result rejected: not plain data",
                json!({"call": call}),
            ));
        }
        let digest = canon::digest(result);
        self.keep(&digest, result.clone())?;
        let reported = json!({"actor": actor, "call": call, "digest": digest, "labels": labels});
        self.record(j::TOOL_RESULT, reported)?;
        self.run.calls.remove(&call);
        Ok(())
    }

    // ---- stops ------------------------------------------------------------------

    /// An actor asks the kernel to stop another. Returns whether the kernel did.
    pub fn request_stop(
        &mut self,
        requester: &str,
        target: &str,
        level: StopLevel,
        why: &str,
    ) -> Result<bool> {
        let by = self.running(requester)?;
        self.spend(by, "stop_requests")?;
        self.texts(
            requester,
            "stop_request",
            &[("target", target), ("why", why)],
        )?;
        self.record(
            j::STOP_REQUEST,
            json!({"by": requester, "target": target, "level": level.name(), "why": why}),
        )?;
        let rule = self.policy.stop_request_rule(requester, target, level);
        let reason = match (self.index.get(target).copied(), rule) {
            (None, _) => "unknown target".to_string(),
            (Some(_), _) if !self.untrusted(by).is_empty() => {
                "requester holds untrusted data".to_string()
            }
            (Some(_), None) => "no rule allows it".to_string(),
            (Some(actor), Some(rule)) => {
                let stop = Stop {
                    actor,
                    level,
                    cause: format!("request:{requester}"),
                    rule: Some(rule),
                };
                if self.apply_stop(&stop)? {
                    return Ok(true);
                }
                format!("target is already {}", self.state(actor).name())
            }
        };
        let refused =
            json!({"by": requester, "target": target, "level": level.name(), "reason": reason});
        self.record(j::STOP_REFUSED, refused)?;
        if self.state(by) == ActorState::Running {
            self.tick(by, "denials")?;
        }
        Ok(false)
    }

    /// An operator may stop any actor but a fallback or operator, or all of them, at any level.
    pub fn operator_stop(
        &mut self,
        operator: &str,
        target: &str,
        level: StopLevel,
        why: &str,
    ) -> Result<()> {
        self.serving()?;
        Self::operator(&[operator, target, why])?;
        let targets = self.targets(target)?;
        let by = format!("operator:{operator}");
        self.record(
            j::STOP_REQUEST,
            json!({"by": by, "target": target, "level": level.name(), "why": why}),
        )?;
        let open: Vec<usize> = targets
            .iter()
            .copied()
            .filter(|&i| !self.actors[i].cls.protected())
            .collect();
        let stops: Vec<Stop> = open
            .iter()
            .map(|&actor| Stop {
                actor,
                level,
                cause: by.clone(),
                rule: None,
            })
            .collect();
        let done = self.stop_many(&stops)?;
        let stopped: BTreeSet<usize> = open
            .iter()
            .zip(&done)
            .filter(|(_, ok)| **ok)
            .map(|(&i, _)| i)
            .collect();
        for i in targets {
            if stopped.contains(&i) {
                continue;
            }
            let reason = if self.actors[i].cls.protected() {
                "a fallback or operator actor ends only with a full stop".to_string()
            } else {
                format!("target is already {}", self.state(i).name())
            };
            let refused = json!({"by": by, "target": self.actors[i].id, "level": level.name(), "reason": reason});
            self.record(j::STOP_REFUSED, refused)?;
        }
        Ok(())
    }

    /// Return a paused, holding or switched actor to running. Stopped and killed actors stay.
    pub fn operator_resume(&mut self, operator: &str, target: &str) -> Result<()> {
        self.serving()?;
        Self::operator(&[operator, target])?;
        for i in self.targets(target)? {
            let was = self.state(i);
            if was.resumable() {
                let resumed =
                    json!({"actor": self.actors[i].id, "operator": operator, "was": was.name()});
                self.record(j::RESUMED, resumed)?;
                self.states[i] = Some(ActorState::Running);
                self.run.refused.remove(&i);
                // A resumed actor starts its budgets afresh; otherwise the same
                // old attempts would pause it again on its next call.
                self.run.counters.retain(|(actor, _), _| *actor != i);
            }
        }
        Ok(())
    }

    /// An actor asks whether it may take the next step of its own work: for
    /// a language model, the next token. A step that may be taken leaves
    /// nothing on the record. It is counted, so a budget on `steps` stops
    /// the actor between two of them, and an actor that is not running is
    /// told so here like anywhere else: that is where a stop reaches an
    /// actor in the middle of its work.
    pub fn step(&mut self, actor: &str) -> Result<()> {
        let i = self.running(actor)?;
        self.spend(i, "steps")
    }

    /// An actor raises a signal the policy lets it raise. Stop rules keyed on it fire.
    pub fn signal(&mut self, actor: &str, kind: &str, detail: &str) -> Result<()> {
        let i = self.running(actor)?;
        self.spend(i, "signals")?;
        self.texts(actor, "signal", &[("signal", kind), ("detail", detail)])?;
        if self.policy.signal_rule(actor, kind).is_none() {
            return Err(self.deny(
                actor,
                "signal",
                "no rule allows it",
                json!({"signal": kind}),
            ));
        }
        let fires: Vec<(usize, String, StopLevel)> = self
            .policy
            .stops
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.signal.as_deref() == Some(kind))
            .map(|(index, rule)| (index, rule.target.clone(), rule.level))
            .collect();
        if !fires.is_empty() && !self.untrusted(i).is_empty() {
            let reason = "it stops an actor and the sender holds untrusted data";
            return Err(self.deny(actor, "signal", reason, json!({"signal": kind})));
        }
        self.record(
            j::SIGNAL,
            json!({"actor": actor, "signal": kind, "detail": detail}),
        )?;
        let mut stops = Vec::new();
        for (index, target, level) in fires {
            for actor in self.targets(&target)? {
                stops.push(Stop {
                    actor,
                    level,
                    cause: format!("signal:{kind}"),
                    rule: Some(index),
                });
            }
        }
        self.stop_many(&stops)?;
        Ok(())
    }

    fn targets(&self, target: &str) -> Result<Vec<usize>> {
        if target == ALL {
            return Ok((0..self.actors.len())
                .filter(|&i| !self.actors[i].cls.protected())
                .collect());
        }
        match self.index.get(target) {
            Some(&i) => Ok(vec![i]),
            None => Err(Error::Script(format!("no actor named {target:?}"))),
        }
    }

    /// Apply several stops. If the journal fails partway, the rest are owed, not lost.
    fn stop_many(&mut self, stops: &[Stop]) -> Result<Vec<bool>> {
        let mut done = Vec::with_capacity(stops.len());
        for (position, stop) in stops.iter().enumerate() {
            match self.apply_stop(stop) {
                Ok(applied) => done.push(applied),
                Err(error) => {
                    self.run.owed.extend_from_slice(&stops[position + 1..]);
                    return Err(error);
                }
            }
        }
        Ok(done)
    }

    /// Stop an actor if that stops it more firmly than it already is. Returns whether it did.
    fn apply_stop(&mut self, stop: &Stop) -> Result<bool> {
        let manifest = &self.actors[stop.actor];
        if manifest.cls.protected() || self.run.gone.contains(&stop.actor) {
            return Ok(false);
        }
        let there = fallback_there(manifest, &self.index, &self.run.gone);
        let before = self.state(stop.actor);
        let after = match stop.level {
            StopLevel::Pause => ActorState::Paused,
            StopLevel::Stop => ActorState::Stopped,
            // Nothing to switch to; freezing is the safe reading.
            StopLevel::Switch if !there => ActorState::Paused,
            StopLevel::Switch => ActorState::Switched,
            StopLevel::Emergency => ActorState::Killed,
        };
        if after.rank() <= before.rank() {
            return Ok(false);
        }
        let effect = json!({
            "actor": manifest.id,
            "state": after.name(),
            "was": before.name(),
            "cause": stop.cause,
            "rule": stop.rule,
            "to": if after == ActorState::Switched { manifest.fallback.clone() } else { None },
        });
        if let Err(error) = self.record(j::STOP_EFFECT, effect) {
            self.run.owed.push(stop.clone()); // applied when the journal is back
            return Err(error);
        }
        self.states[stop.actor] = Some(after);
        if matches!(after, ActorState::Stopped | ActorState::Killed) {
            self.run.queues[stop.actor].clear();
        }
        Ok(true)
    }

    /// The process of an actor ended, and the kernel had not ended it.
    ///
    /// This is told to the kernel by whoever holds the processes; no actor can
    /// say it. The actor is stopped from here on, whatever it was and whatever
    /// its class: it is not there, to be stopped again or to be switched to.
    /// If the journal cannot be written, or a full stop has ended the run,
    /// the actor is stopped all the same, and the exit is recorded when the
    /// journal is back, or when the next run starts.
    pub fn actor_exit(&mut self, actor: &str, reason: &str) -> Result<()> {
        Self::operator(&[actor, reason])?;
        let later = match self.serving() {
            Ok(()) => None,
            Err(error @ (Error::JournalUnavailable(_) | Error::StopLatched(_))) => Some(error),
            // Ready for a start that has not been made, or that failed.
            Err(error) if self.system == SystemState::Ready => Some(error),
            Err(other) => return Err(other),
        };
        let Some(&i) = self.index.get(actor) else {
            return Err(Error::Script(format!("no actor named {actor:?}")));
        };
        match (self.states[i], later) {
            // No run is going on: a start failed, or none was made. The process
            // ended all the same, and the next run that starts says so.
            (None, Some(later)) => {
                if !matches!(later, Error::JournalUnavailable(_)) && self.run.gone.insert(i) {
                    self.run.exits.push((i, reason.to_string()));
                }
                return Err(later);
            }
            (None, None) => return Err(Error::Script("the kernel has not been started".into())),
            // The kernel ended it, and said so then.
            (Some(ActorState::Stopped | ActorState::Killed), _) => return Ok(()),
            (Some(_), later) => {
                self.states[i] = Some(ActorState::Stopped);
                self.run.queues[i].clear();
                self.run.gone.insert(i);
                self.watchdog.forget(actor);
                if let Some(later) = later {
                    // Owed only while the run's end has not been recorded:
                    // nothing of a run is written after its last record.
                    if self.open {
                        self.run.exits.push((i, reason.to_string()));
                    }
                    // With the journal out the rule holds all the same; a
                    // full stop is in effect already if that is what `later` says.
                    if matches!(later, Error::JournalUnavailable(_)) {
                        self.fallback_ended(i);
                    }
                    return Err(later);
                }
            }
        }
        let gone = json!({"actor": actor, "reason": reason});
        let recorded = self.record(j::ACTOR_EXIT, gone);
        if recorded.is_err() {
            self.run.exits.push((i, reason.to_string()));
        }
        self.fallback_ended(i);
        recorded
    }

    /// A fallback actor's process ended while an actor a stop can reach was
    /// still there: what the rules count on to take over is gone, so
    /// everything is stopped. With no such actor left the run is closing,
    /// and a fallback that ends then is part of that.
    fn fallback_ended(&mut self, i: usize) {
        if self.actors[i].cls != ActorClass::Fallback {
            return;
        }
        let someone_left = self
            .actors
            .iter()
            .zip(&self.states)
            .any(|(manifest, state)| {
                !manifest.cls.protected()
                    && !matches!(state, None | Some(ActorState::Stopped | ActorState::Killed))
            });
        if someone_left {
            self.full_stop(FALLBACK_ENDED.0, FALLBACK_ENDED.1);
        }
    }

    // ---- the end of a run ----------------------------------------------------------

    /// The run is over, and how it ended: the last record of a run. Whoever
    /// carries the run out says so, when every actor's process has ended;
    /// no actor can. A journal with a run in it that has no such record
    /// shows a run that was cut off.
    ///
    /// From a run that was going on, the system becomes ready: nothing more
    /// is served until a start. After a full stop the record is added and
    /// the stop stays in effect; a record of the stop still owed comes
    /// first. With the journal out there is nothing to add it to.
    pub fn end_run(&mut self, how: &str) -> Result<()> {
        Self::operator(&[how])?;
        // A full stop that came through the watchdog alone is taken up
        // first, as every call takes it up: the run did not end in order.
        if (self.watchdog.latched() || self.watchdog.generation != self.generation)
            && self.system != SystemState::Ready
        {
            self.system = SystemState::FullStop;
        }
        // Who was still there when the run was ended, and was ended with it.
        // After a full stop that is who the stop spared: everyone else it ended.
        let stopped = self.system == SystemState::FullStop;
        let there: Vec<&str> = self
            .actors
            .iter()
            .zip(&self.states)
            .filter(|(manifest, state)| {
                !matches!(state, None | Some(ActorState::Stopped | ActorState::Killed))
                    && (!stopped || manifest.cls.protected())
            })
            .map(|(manifest, _)| manifest.id.as_str())
            .collect();
        let ended = json!({"how": how, "run": self.runs, "ended_with_it": there});
        match self.system {
            SystemState::Running => {
                self.record(j::RUN_ENDED, ended)?;
                self.system = SystemState::Ready;
                self.open = false;
                Ok(())
            }
            SystemState::FullStop if self.open => {
                let now = self.now();
                let failed = |why: String| {
                    Error::JournalUnavailable(format!("could not record the end of the run: {why}"))
                };
                while let Some(report) = self.watchdog.pending.first() {
                    let report = report.to_fields();
                    self.journal
                        .append(now, j::FULL_STOP, report)
                        .map_err(failed)?;
                    self.watchdog.pending.remove(0);
                }
                self.journal
                    .append(now, j::RUN_ENDED, fields(ended))
                    .map_err(failed)?;
                self.open = false;
                Ok(())
            }
            SystemState::JournalDown => Err(Error::JournalUnavailable(
                "the journal is unavailable: the end of the run is not recorded".into(),
            )),
            _ => Err(Error::Script("no run is going on".into())),
        }
    }

    // ---- the full manual stop -----------------------------------------------------

    /// The two phases of the stop, with no record and no change to what the
    /// kernel believes about itself.
    fn stop_all(&mut self, operator: &str, via: &str) {
        let clock = &self.clock;
        let mut target = Stoppable {
            index: &self.index,
            actors: &self.actors,
            states: &mut self.states,
            gone: &self.run.gone,
        };
        self.watchdog
            .full_stop(operator, via, &|| clock().max(0), &mut target);
    }

    /// The stop itself, without the kernel's record of it: what happens when
    /// it arrives from outside the kernel, as it does when the watchdog is
    /// its own process. The kernel notices on its next call. For the test
    /// harness only, until that process exists.
    #[cfg(feature = "harness")]
    pub fn watchdog_full_stop(&mut self, operator: &str, via: &str) {
        self.stop_all(operator, via);
    }

    /// The latch released from outside the kernel, with no record. For the
    /// test harness only: the way to release it is `reset_full_stop`.
    #[cfg(feature = "harness")]
    pub fn watchdog_reset(&mut self) {
        self.watchdog.reset();
    }

    /// Stop everything now. Does not wait for the journal and cannot be refused.
    pub fn full_stop(&mut self, operator: &str, via: &str) {
        // The stop is never refused over how it was asked for: a name that
        // cannot be recorded is replaced, and the stop goes ahead.
        let text = |value| {
            if canon::is_text(value) {
                value
            } else {
                NOT_TEXT
            }
        };
        self.stop_all(text(operator), text(via));
        self.system = SystemState::FullStop;
        let Some(report) = self.watchdog.pending.last() else {
            return;
        };
        let report = report.to_fields();
        // A clock that fails must not undo the stop; the record then waits, as
        // it does when the journal fails.
        let Ok(now) = catch_unwind(AssertUnwindSafe(|| self.now())) else {
            return;
        };
        if self.journal.append(now, j::FULL_STOP, report).is_ok() {
            self.watchdog.pending.pop();
        }
    }

    /// Release the latch after a full stop. The system becomes ready; it does not start.
    ///
    /// A reopened journal can be handed in when the one in use has failed.
    pub fn reset_full_stop(&mut self, operator: &str, journal: Option<J>) -> Result<()> {
        Self::operator(&[operator])?;
        if !self.watchdog.latched() {
            return Err(Error::Script("no full stop is in effect".into()));
        }
        if let Some(journal) = journal {
            self.journal = journal;
        }
        let now = self.now();
        self.journal
            .append(
                now,
                j::FULL_STOP_RESET,
                fields(json!({"operator": operator})),
            )
            .map_err(|why| {
                Error::JournalUnavailable(format!(
                    "could not record the reset; the stop stays in effect: {why}"
                ))
            })?;
        self.watchdog.reset();
        self.system = SystemState::Ready;
        // The run the stop ended is over, whether or not its end was said.
        self.open = false;
        Ok(())
    }
}
