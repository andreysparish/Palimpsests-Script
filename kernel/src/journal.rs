//! The journal seam.
//!
//! The kernel writes every decision through a `Journal` before it acts on it.
//! `append` must not return `Ok` until the event is durable; if it fails, the
//! kernel stops serving.
//!
//! `MemoryJournal` is a development sink and proves nothing about integrity.

use serde_json::{json, Map, Value};

// Event kinds. Names, not numbers: numbering belongs to the wire profile.
pub const POLICY_LOADED: &str = "policy_loaded";
pub const ACTOR_STARTED: &str = "actor_started";
pub const MESSAGE: &str = "message";
pub const DELIVERED: &str = "delivered";
pub const MESSAGE_HELD: &str = "message_held";
pub const MESSAGE_RELEASED: &str = "message_released";
pub const MESSAGE_REJECTED: &str = "message_rejected";
pub const MESSAGE_REPLACED: &str = "message_replaced";
pub const DENIED: &str = "denied";
pub const BOARD_PATCH: &str = "board_patch";
pub const BOARD_READ: &str = "board_read";
pub const TOOL_CALL: &str = "tool_call";
pub const TOOL_RESULT: &str = "tool_result";
pub const SEARCH_ASKED: &str = "search_asked";
pub const SEARCH_ANSWERED: &str = "search_answered";
pub const SEARCH_FAILED: &str = "search_failed";
pub const QUERY_ASKED: &str = "query_asked";
pub const QUERY_ANSWERED: &str = "query_answered";
pub const QUERY_FAILED: &str = "query_failed";
pub const SIGNAL: &str = "signal";
pub const STOP_REQUEST: &str = "stop_request";
pub const STOP_REFUSED: &str = "stop_refused";
pub const STOP_EFFECT: &str = "stop_effect";
pub const RESUMED: &str = "resumed";
pub const MODEL_NAMED: &str = "model_named";
pub const FULL_STOP: &str = "full_stop";
pub const FULL_STOP_RESET: &str = "full_stop_reset";
pub const JOURNAL_RECOVERED: &str = "journal_recovered";
pub const ACTOR_EXIT: &str = "actor_exit";
pub const RUN_ENDED: &str = "run_ended";
pub const THING_KEPT: &str = "thing_kept";
pub const THING_GIVEN: &str = "thing_given";
pub const THING_DROPPED: &str = "thing_dropped";
pub const THING_ENTERED: &str = "thing_entered";
pub const THING_LEFT: &str = "thing_left";
pub const FILE_OUT_HELD: &str = "file_out_held";
pub const FILE_OUT_RELEASED: &str = "file_out_released";
pub const FILE_OUT_REJECTED: &str = "file_out_rejected";
pub const MESSAGE_VOUCHED: &str = "message_vouched";
pub const FILE_OUT_VOUCHED: &str = "file_out_vouched";

pub type Fields = Map<String, Value>;

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub seq: u64,
    pub ts_ns: i64,
    pub kind: String,
    pub fields: Fields,
}

impl Event {
    /// The event as one flat table: its fields next to `seq`, `ts_ns` and `kind`.
    pub fn to_value(&self) -> Value {
        let mut out = Map::new();
        out.insert("seq".into(), json!(self.seq));
        out.insert("ts_ns".into(), json!(self.ts_ns));
        out.insert("kind".into(), json!(self.kind));
        out.extend(self.fields.clone());
        Value::Object(out)
    }
}

pub trait Journal {
    /// Record one event durably, or say why it could not be.
    fn append(&mut self, ts_ns: i64, kind: &str, fields: Fields) -> Result<(), String>;

    /// Keep what the next record names by its digest, or say why it could
    /// not be kept. The journal holds digests alone; what they are digests
    /// of is kept beside it, where it can be removed without the journal
    /// ceasing to hold. The kernel asks before it records, and takes a
    /// failure here as it takes a failure to record. A journal that keeps
    /// nothing says nothing.
    fn keep(&mut self, _digest: &str, _body: &Value) -> Result<(), String> {
        Ok(())
    }

    /// Put a thing where the actor it is handed to can read it, or say why
    /// it could not be. The kernel asks before it records that the actor
    /// holds the thing, and takes a failure here as it takes a failure to
    /// record. A journal that keeps no things says nothing.
    fn give(&mut self, _actor: &str, _digest: &str) -> Result<(), String> {
        Ok(())
    }

    /// Make a thing ready to leave the run as a file under this name, and
    /// give the name it will have: the one asked for, or one beside it if a
    /// file of that name is there already (see `model::beside`). Nothing is
    /// to be seen under that name yet. The kernel asks before it records
    /// that the thing has left, and takes a failure here as it takes a
    /// failure to record. A journal with nowhere for files to go gives the
    /// name back.
    fn leave(&mut self, _actor: &str, _digest: &str, name: &str) -> Result<String, String> {
        Ok(name.to_string())
    }

    /// Let the file made ready under this name be seen. The kernel asks
    /// once it has recorded that the thing has left: what leaves a run is
    /// on the record first.
    fn left(&mut self, _written: &str) -> Result<(), String> {
        Ok(())
    }
}

/// Keeps events in a list, and can be told to refuse writes. For tests.
#[derive(Debug, Default)]
pub struct MemoryJournal {
    pub events: Vec<Event>,
    /// Refuse every write.
    pub broken: bool,
    /// Break on the first event of this kind, and stay broken.
    pub fail_kind: Option<String>,
    /// What was given to keep, by its digest.
    pub kept: std::collections::BTreeMap<String, Value>,
    /// Break when next given something to keep, and stay broken.
    pub fail_keep: bool,
    /// The things handed over: to whom, and which.
    pub given: Vec<(String, String)>,
    /// Break when next asked to hand a thing over, and stay broken.
    pub fail_give: bool,
    /// The things written out as files: for whom, which, under what name asked for, and what name written.
    pub left: Vec<(String, String, String, String)>,
    /// One made ready to leave and not yet let be seen.
    pub leaving: Option<(String, String, String, String)>,
    /// Break when next asked to write a thing out, and stay broken.
    pub fail_leave: bool,
    /// Refuse to write a thing out, and stay well: the thing is not there, or there is nowhere to write it.
    pub no_leave: bool,
    /// Break when next asked to let a file made ready be seen.
    pub fail_left: bool,
}

impl MemoryJournal {
    pub fn kinds(&self) -> Vec<&str> {
        self.events
            .iter()
            .map(|event| event.kind.as_str())
            .collect()
    }
}

impl Journal for MemoryJournal {
    fn append(&mut self, ts_ns: i64, kind: &str, fields: Fields) -> Result<(), String> {
        if self.fail_kind.as_deref() == Some(kind) {
            self.broken = true;
        }
        if self.broken {
            return Err("journal refused the write".into());
        }
        self.events.push(Event {
            seq: self.events.len() as u64,
            ts_ns,
            kind: kind.to_string(),
            fields,
        });
        Ok(())
    }

    fn keep(&mut self, digest: &str, body: &Value) -> Result<(), String> {
        if self.fail_keep {
            self.broken = true;
        }
        if self.broken {
            return Err("journal refused to keep".into());
        }
        // What is kept under a digest is what the digest is of.
        if crate::canon::digest(body) != digest {
            return Err("not the digest of what was given to keep".into());
        }
        self.kept.insert(digest.to_string(), body.clone());
        Ok(())
    }

    fn give(&mut self, actor: &str, digest: &str) -> Result<(), String> {
        if self.fail_give {
            self.broken = true;
        }
        if self.broken {
            return Err("journal refused to hand over".into());
        }
        self.given.push((actor.to_string(), digest.to_string()));
        Ok(())
    }

    fn leave(&mut self, actor: &str, digest: &str, name: &str) -> Result<String, String> {
        if self.fail_leave {
            self.broken = true;
        }
        if self.broken || self.no_leave {
            return Err("journal refused to write out".into());
        }
        // A file written before is not written over: the next of its name is beside it.
        let written = (1..)
            .map(|n| crate::model::beside(name, n))
            .find(|free| !self.left.iter().any(|left| left.3 == *free))
            .unwrap_or_default();
        self.leaving = Some((
            actor.to_string(),
            digest.to_string(),
            name.to_string(),
            written.clone(),
        ));
        Ok(written)
    }

    fn left(&mut self, _written: &str) -> Result<(), String> {
        if self.fail_left {
            self.broken = true;
        }
        if self.broken {
            return Err("journal refused to write out".into());
        }
        self.left.extend(self.leaving.take());
        Ok(())
    }
}
