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
pub const SIGNAL: &str = "signal";
pub const STOP_REQUEST: &str = "stop_request";
pub const STOP_REFUSED: &str = "stop_refused";
pub const STOP_EFFECT: &str = "stop_effect";
pub const RESUMED: &str = "resumed";
pub const FULL_STOP: &str = "full_stop";
pub const FULL_STOP_RESET: &str = "full_stop_reset";
pub const JOURNAL_RECOVERED: &str = "journal_recovered";
pub const ACTOR_EXIT: &str = "actor_exit";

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
}

/// Keeps events in a list, and can be told to refuse writes. For tests.
#[derive(Debug, Default)]
pub struct MemoryJournal {
    pub events: Vec<Event>,
    /// Refuse every write.
    pub broken: bool,
    /// Break on the first event of this kind, and stay broken.
    pub fail_kind: Option<String>,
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
}
