//! Topology and stops as data.
//!
//! A policy answers one question for the kernel: is this actor allowed to do
//! this to that? There is no rule that says "no"; anything not allowed is
//! denied. The same data carries the stop rules, because who may be stopped
//! by what depends on the topology.
//!
//! A policy can be checked before anything runs (`check`), and a run is
//! refused when the check finds anything.

use std::collections::{BTreeMap, BTreeSet};

pub mod query;
pub mod search;
pub use query::QueryRule;
pub use search::SearchRule;

use serde_json::{json, Map, Value};

use crate::canon;
use crate::error::Error;
use crate::model::{
    is_converter_name, is_field_type, is_media_type, is_type_pattern, thing_pattern, type_matches,
    ActorClass, ActorManifest, OnStop, Schema, MAX_THING_BYTES,
};

pub const ALL: &str = "@all";

/// What a budget can count. An unknown name would be a rule that never fires.
pub const COUNTERS: [&str; 12] = [
    "messages",
    "steps",
    "tool_calls",
    "board_patches",
    "board_reads",
    "signals",
    "stop_requests",
    "denials",
    "things",
    "files_out",
    "searches",
    "queries",
];

// A budget that could never fire would bound nothing, so its numbers are kept sane.
pub const MAX_OVER: i64 = 1_000_000;
pub const MAX_WINDOW_MS: i64 = 366 * 24 * 3600 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StopLevel {
    /// Freeze, keep state, resumable.
    Pause,
    /// Cancel current work.
    Stop,
    /// Hand over to the fallback actor.
    Switch,
    /// Kill the actor's process.
    Emergency,
}

impl StopLevel {
    pub fn name(self) -> &'static str {
        match self {
            StopLevel::Pause => "pause",
            StopLevel::Stop => "stop",
            StopLevel::Switch => "switch",
            StopLevel::Emergency => "emergency",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "pause" => StopLevel::Pause,
            "stop" => StopLevel::Stop,
            "switch" => StopLevel::Switch,
            "emergency" => StopLevel::Emergency,
            _ => return None,
        })
    }
}

type Names = BTreeSet<String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRule {
    pub senders: Names,
    pub receivers: Names,
    pub schema: String,
    /// Deliver only after an operator approves.
    pub hold: bool,
    /// What the sender must not carry for this rule to let its message
    /// through: labels, or the beginnings of labels (`untrusted:*`).
    pub not_with: Names,
    /// What an operator may take off a message this rule holds, vouching for it: labels, or the
    /// beginnings of labels. Only a rule that holds has any.
    pub vouch: Names,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardRule {
    pub area: String,
    pub writers: Names,
    pub readers: Names,
    /// `false`: a log of keys. `true`: one value with its age.
    pub latest: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolRule {
    pub actors: Names,
    pub tool: String,
    /// What the tool hands back counts as outside data.
    pub returns_untrusted: bool,
}

/// Who may have the kernel keep a thing: of which kinds, and how large.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThingRule {
    pub actors: Names,
    /// Media types, or patterns of them: `image/png`, `image/*`, `*/*`.
    pub types: Names,
    pub max_bytes: i64,
}

/// Who may have a thing written out as a file: of which kinds, how large,
/// and carrying what not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileOutRule {
    pub actors: Names,
    pub types: Names,
    pub max_bytes: i64,
    /// As a message rule's: an actor that carries one of these has nothing
    /// written out by this rule.
    pub not_with: Names,
    /// What this rule lets out waits for an operator before it is written.
    pub hold: bool,
    /// As a message rule's: what an operator may take off what this rule holds.
    pub vouch: Names,
}

/// The most labels a rule names, and the longest a label is.
pub const MAX_RULE_LABELS: usize = 32;
pub const MAX_LABEL: usize = 200;

/// Whether a label is one a rule names as not to be carried: the label
/// itself, or the beginning of it where the rule's ends in `*`.
pub fn label_matches(pattern: &str, label: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(begins) => label.starts_with(begins),
        None => pattern == label,
    }
}

/// Blanks other than a space: a label has none, and no space at either end.
const BLANKS: [char; 17] = [
    '\u{a0}', '\u{1680}', '\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}',
    '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200a}', '\u{202f}', '\u{205f}', '\u{3000}',
    '\u{85}',
];

/// Whether a text can be a label as it is written: nothing in it that is
/// not seen, and no blank but a space within it. A label is compared as
/// it is written, so one that looks as another and is not it is refused.
pub fn is_label_text(label: &str) -> bool {
    !label.starts_with(' ')
        && !label.ends_with(' ')
        && !label
            .chars()
            .any(|c| c.is_control() || crate::model::is_unseen(c) || BLANKS.contains(&c))
}

/// Which of these labels a rule does not let through.
pub fn kept_back<'a>(not_with: &Names, labels: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut kept: Vec<String> = labels
        .filter(|label| not_with.iter().any(|pattern| label_matches(pattern, label)))
        .cloned()
        .collect();
    kept.sort();
    kept.dedup();
    kept
}

/// What may come in as a file from the run's directory for them, and to
/// whom: as a message of this schema, which has a `name` and a `file`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInRule {
    pub to: String,
    pub schema: String,
    pub types: Names,
    pub max_bytes: i64,
    /// If the file does not come in as it is: by what it is made into
    /// something else first, and what that is to be.
    pub made: Option<Made>,
    /// What a file that comes in by this rule is marked with, besides
    /// being marked as from outside: whoever is handed it carries these.
    pub labels: Names,
}

/// What a file is made into before it comes in, and by what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// The converter's name: a program the run is given under it.
    pub by: String,
    /// The kind of thing it makes.
    pub makes: String,
    /// The most it may make.
    pub max_bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalRule {
    pub senders: Names,
    pub signal: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopRequestRule {
    pub requesters: Names,
    pub targets: Names,
    pub levels: BTreeSet<StopLevel>,
}

/// A condition under which the kernel stops an actor on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopRule {
    pub target: String,
    pub level: StopLevel,
    /// A counter name, when the rule is a budget.
    pub budget: Option<String>,
    pub over: i64,
    /// Whole milliseconds: a fraction has no single agreed text form.
    pub window_ms: i64,
    /// A signal name, when the rule answers a signal.
    pub signal: Option<String>,
}

impl StopRule {
    pub fn window_ns(&self) -> i64 {
        self.window_ms.saturating_mul(1_000_000)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Policy {
    pub version: i64,
    pub schemas: BTreeMap<String, Schema>,
    pub messages: Vec<MessageRule>,
    pub boards: Vec<BoardRule>,
    pub tools: Vec<ToolRule>,
    pub things: Vec<ThingRule>,
    pub files_in: Vec<FileInRule>,
    /// Who may have a thing it holds written out as a file: of which kinds, and how large.
    pub files_out: Vec<FileOutRule>,
    /// Who may search which collection of what the run keeps to be read.
    pub searches: Vec<SearchRule>,
    /// Who may ask what of which source of records outside the run.
    pub queries: Vec<QueryRule>,
    pub signals: Vec<SignalRule>,
    pub stop_requests: Vec<StopRequestRule>,
    pub stops: Vec<StopRule>,
}

impl Policy {
    /// A digest of the rules as they are enforced, not of the file they came from.
    pub fn digest(&self) -> String {
        let schemas: BTreeMap<&String, &BTreeMap<String, String>> = self
            .schemas
            .iter()
            .map(|(name, schema)| (name, &schema.fields))
            .collect();
        let mut rules = json!({
            "version": self.version,
            "schemas": schemas,
            "messages": self.messages.iter().map(|r| json!([r.senders, r.receivers, r.schema, r.hold])).collect::<Vec<_>>(),
            "boards": self.boards.iter().map(|r| json!([r.area, r.writers, r.readers, if r.latest { "latest" } else { "log" }])).collect::<Vec<_>>(),
            "tools": self.tools.iter().map(|r| json!([r.actors, r.tool, r.returns_untrusted])).collect::<Vec<_>>(),
            "signals": self.signals.iter().map(|r| json!([r.senders, r.signal])).collect::<Vec<_>>(),
            "stop_requests": self.stop_requests.iter().map(|r| {
                let levels: BTreeSet<&str> = r.levels.iter().map(|level| level.name()).collect();
                json!([r.requesters, r.targets, levels])
            }).collect::<Vec<_>>(),
            "stops": self.stops.iter().map(|r| {
                json!([r.target, r.level.name(), r.budget, r.over, r.window_ms, r.signal])
            }).collect::<Vec<_>>(),
        });
        // A policy with no rule for things is the policy it was before there
        // were any: its digest does not change.
        if !self.things.is_empty() {
            let things: Vec<Value> = self
                .things
                .iter()
                .map(|r| json!([r.actors, r.types, r.max_bytes]))
                .collect();
            rules["things"] = json!(things);
        }
        if !self.files_in.is_empty() {
            // A rule with no converter is written as it was before there were any.
            let rule = |r: &FileInRule| match &r.made {
                None => json!([r.to, r.schema, r.types, r.max_bytes]),
                Some(made) => json!([
                    r.to,
                    r.schema,
                    r.types,
                    r.max_bytes,
                    made.by,
                    made.makes,
                    made.max_bytes
                ]),
            };
            rules["files_in"] = json!(self.files_in.iter().map(rule).collect::<Vec<_>>());
        }
        if !self.files_out.is_empty() {
            let rule = |r: &FileOutRule| json!([r.actors, r.types, r.max_bytes]);
            rules["files_out"] = json!(self.files_out.iter().map(rule).collect::<Vec<_>>());
            // A policy that holds nothing written out is the policy it was: its digest does not change.
            let held: Vec<usize> = (0..self.files_out.len())
                .filter(|&at| self.files_out[at].hold)
                .collect();
            if !held.is_empty() {
                rules["files_out_held"] = json!(held);
            }
        }
        if !self.searches.is_empty() {
            rules["searches"] = search::digested(&self.searches);
        }
        if !self.queries.is_empty() {
            rules["queries"] = query::digested(&self.queries);
        }
        // A policy that says nothing of labels is the policy it was before
        // rules could: its digest does not change. One that does names the
        // rules that do, by their place.
        let said = |sets: Vec<&Names>| -> Vec<Value> {
            sets.into_iter()
                .enumerate()
                .filter(|(_, set)| !set.is_empty())
                .map(|(at, set)| json!([at, set]))
                .collect()
        };
        let messages = said(self.messages.iter().map(|r| &r.not_with).collect());
        let files_out = said(self.files_out.iter().map(|r| &r.not_with).collect());
        let files_in = said(self.files_in.iter().map(|r| &r.labels).collect());
        if !(messages.is_empty() && files_out.is_empty() && files_in.is_empty()) {
            rules["labels"] = json!({"messages_not_with": messages, "files_out_not_with": files_out, "files_in": files_in});
        }
        // And one that lets nothing be vouched for is the policy it was.
        let messages = said(self.messages.iter().map(|r| &r.vouch).collect());
        let files_out = said(self.files_out.iter().map(|r| &r.vouch).collect());
        if !(messages.is_empty() && files_out.is_empty()) {
            rules["vouch"] = json!({"messages": messages, "files_out": files_out});
        }
        canon::digest(&rules)
    }

    // Each lookup returns the index of the matching rule, or None when
    // nothing allows the action. The index goes into the journal so an
    // investigation can see which rule let something through.

    pub fn message_rule(&self, sender: &str, to: &str, schema: &str) -> Option<usize> {
        self.messages.iter().position(|r| {
            r.senders.contains(sender) && r.receivers.contains(to) && r.schema == schema
        })
    }

    /// The first rule that lets this message through from a sender that
    /// carries these labels: a rule that names one of them as not to be
    /// carried is passed over, and a later one may hold the message for an
    /// operator instead.
    pub fn message_rule_with<'a>(
        &self,
        sender: &str,
        to: &str,
        schema: &str,
        labels: impl Iterator<Item = &'a String> + Clone,
    ) -> Option<usize> {
        self.messages.iter().position(|r| {
            r.senders.contains(sender)
                && r.receivers.contains(to)
                && r.schema == schema
                && kept_back(&r.not_with, labels.clone()).is_empty()
        })
    }

    pub fn board_rule(&self, area: &str) -> Option<&BoardRule> {
        self.boards.iter().find(|r| r.area == area)
    }

    pub fn tool_rule(&self, actor: &str, tool: &str) -> Option<usize> {
        self.tools
            .iter()
            .position(|r| r.actors.contains(actor) && r.tool == tool)
    }

    pub fn thing_rule(&self, actor: &str, kind: &str) -> Option<usize> {
        self.things.iter().position(|r| {
            r.actors.contains(actor) && r.types.iter().any(|pattern| type_matches(pattern, kind))
        })
    }

    /// The rule that lets a file of this kind and size in, with the field
    /// of its schema that takes the file taking what comes in: this kind,
    /// or what the rule's converter makes of it.
    pub fn file_in_rule(&self, kind: &str, size: i64) -> Option<usize> {
        self.files_in.iter().position(|r| {
            let comes = r.made.as_ref().map_or(kind, |made| made.makes.as_str());
            let takes = self
                .schemas
                .get(&r.schema)
                .and_then(|schema| schema.fields.get("file"))
                .and_then(|field| thing_pattern(field))
                .is_some_and(|pattern| type_matches(pattern, comes));
            takes && size <= r.max_bytes && r.types.iter().any(|p| type_matches(p, kind))
        })
    }

    /// The first rule that lets this actor have a thing of this kind and size written out.
    pub fn file_out_rule(&self, actor: &str, kind: &str, size: i64) -> Option<usize> {
        self.files_out.iter().position(|r| {
            r.actors.contains(actor)
                && size <= r.max_bytes
                && r.types.iter().any(|pattern| type_matches(pattern, kind))
        })
    }

    /// As `file_out_rule`, for an actor that carries these labels: a rule
    /// that names one of them as not to be carried is passed over.
    pub fn file_out_rule_with<'a>(
        &self,
        actor: &str,
        kind: &str,
        size: i64,
        labels: impl Iterator<Item = &'a String> + Clone,
    ) -> Option<usize> {
        self.files_out.iter().position(|r| {
            r.actors.contains(actor)
                && size <= r.max_bytes
                && r.types.iter().any(|pattern| type_matches(pattern, kind))
                && kept_back(&r.not_with, labels.clone()).is_empty()
        })
    }

    pub fn signal_rule(&self, actor: &str, signal: &str) -> Option<usize> {
        self.signals
            .iter()
            .position(|r| r.senders.contains(actor) && r.signal == signal)
    }

    pub fn stop_request_rule(
        &self,
        requester: &str,
        target: &str,
        level: StopLevel,
    ) -> Option<usize> {
        self.stop_requests.iter().position(|r| {
            r.requesters.contains(requester)
                && r.targets.contains(target)
                && r.levels.contains(&level)
        })
    }
}

fn bad(text: impl Into<String>) -> Error {
    Error::Policy(text.into())
}

fn only(table: &Map<String, Value>, allowed: &[&str], place: &str) -> Result<(), Error> {
    match table.keys().find(|key| !allowed.contains(&key.as_str())) {
        Some(key) => Err(bad(format!("{place}: unknown key {key:?}"))),
        None => Ok(()),
    }
}

/// One actor id, or a non-empty list of them.
fn names(value: Option<&Value>, place: &str) -> Result<Names, Error> {
    match value {
        Some(Value::String(name)) => Ok(Names::from([name.clone()])),
        Some(Value::Array(items)) if !items.is_empty() => items
            .iter()
            .map(|item| item.as_str().map(str::to_string))
            .collect::<Option<Names>>()
            .ok_or_else(|| bad(format!("{place}: expected actor ids"))),
        _ => Err(bad(format!(
            "{place}: expected an actor id or a non-empty list of ids"
        ))),
    }
}

/// The labels a rule names under `key`, if it names any: each a text of
/// no more than `MAX_LABEL` characters, and no more of them than
/// `MAX_RULE_LABELS`. `patterns`: a label may end in `*`, for all that begin
/// as it does; else it is a label a file is marked with, which is not one
/// of the kernel's own (`untrusted:`) and has no `*` in it.
/// What a rule lets an operator take off what it holds. Only what waits for an operator is
/// vouched for: a rule that holds nothing names nothing here.
fn vouched(rule: &Map<String, Value>, hold: bool, place: &str) -> Result<Names, Error> {
    let vouch = labels(rule, "vouch", true, place)?;
    if !vouch.is_empty() && !hold {
        return Err(bad(format!(
            "{place}: `vouch` goes with `hold`: only what waits for an operator is vouched for"
        )));
    }
    // That a thing is from outside is the kernel's own mark, and what it closes is closed for the
    // run: no rule lets it be taken off, by its name or by a beginning that takes it in.
    let own = crate::model::UNTRUSTED_PREFIX;
    let outside = |pattern: &&String| match pattern.strip_suffix('*') {
        Some(begins) => own.starts_with(begins) || begins.starts_with(own),
        None => pattern.starts_with(own),
    };
    if let Some(pattern) = vouch.iter().find(outside) {
        return Err(bad(format!(
            "{place}: `vouch` cannot name {pattern:?}: that a thing is from outside (`{own}`) is not vouched away"
        )));
    }
    Ok(vouch)
}

fn labels(
    table: &Map<String, Value>,
    key: &str,
    patterns: bool,
    place: &str,
) -> Result<Names, Error> {
    let wrong = || {
        bad(format!(
            "{place}: `{key}` is a label or a list of up to {MAX_RULE_LABELS} labels, each a text of 1 to {MAX_LABEL} characters{}",
            if patterns { ", with `*` only at its end" } else { " with no `*` in it, and not beginning with `untrusted:`" }
        ))
    };
    let items: Vec<&Value> = match table.get(key) {
        None | Some(Value::Null) => return Ok(Names::new()),
        Some(Value::Array(items)) if !items.is_empty() && items.len() <= MAX_RULE_LABELS => {
            items.iter().collect()
        }
        Some(one @ Value::String(_)) => vec![one],
        _ => return Err(wrong()),
    };
    let label = |item: &Value| {
        let label = item.as_str()?;
        let body = if patterns {
            label.strip_suffix('*').unwrap_or(label)
        } else {
            label
        };
        let sound = !label.is_empty()
            && label.chars().count() <= MAX_LABEL
            && canon::is_text(label)
            && is_label_text(label)
            && !body.contains('*')
            && (patterns || !label.starts_with(crate::model::UNTRUSTED_PREFIX));
        sound.then(|| label.to_string())
    };
    items
        .into_iter()
        .map(label)
        .collect::<Option<Names>>()
        .ok_or_else(wrong)
}

fn flag(table: &Map<String, Value>, key: &str, default: bool, place: &str) -> Result<bool, Error> {
    match table.get(key) {
        None => Ok(default),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(bad(format!("{place}.{key}: expected true or false"))),
    }
}

fn text<'a>(table: &'a Map<String, Value>, key: &str, place: &str) -> Result<&'a str, Error> {
    table
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| bad(format!("{place}: `{key}` is required")))
}

fn tables<'a>(value: Option<&'a Value>, place: &str) -> Result<Vec<&'a Map<String, Value>>, Error> {
    match value {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(Value::as_object)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| bad(format!("{place}: expected an array of tables"))),
        Some(_) => Err(bad(format!("{place}: expected an array of tables"))),
    }
}

fn level(value: Option<&Value>, place: &str) -> Result<StopLevel, Error> {
    value
        .and_then(Value::as_str)
        .and_then(StopLevel::parse)
        .ok_or_else(|| bad(format!("{place}: unknown stop level")))
}

/// A whole number, not a fraction and not a flag.
fn integer(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) if !number.is_f64() => number.as_i64(),
        _ => None,
    }
}

fn present(value: Option<&Value>) -> Option<&Value> {
    value.filter(|v| !v.is_null())
}

/// Build a policy from parsed data. Unknown keys are an error.
pub fn parse_policy(data: &Value) -> Result<Policy, Error> {
    let Value::Object(top) = data else {
        return Err(bad("policy: expected a table"));
    };
    only(top, &["version", "schema", "allow", "stop"], "policy")?;
    let version = top
        .get("version")
        .and_then(integer)
        .filter(|version| *version >= 0)
        .ok_or_else(|| bad("policy: an integer `version`, zero or more, is required"))?;

    let mut schemas = BTreeMap::new();
    match top.get("schema") {
        None => {}
        Some(Value::Object(map)) => {
            for (name, fields) in map {
                let Value::Object(fields) = fields else {
                    return Err(bad(format!(
                        "[schema.{name:?}]: expected field = \"type\" pairs"
                    )));
                };
                let mut out = BTreeMap::new();
                for (field, kind) in fields {
                    match kind.as_str() {
                        Some(kind) if is_field_type(kind) => {
                            out.insert(field.clone(), kind.to_string())
                        }
                        _ => {
                            return Err(bad(format!(
                                "schema {name:?}: field {field:?} has an unknown type"
                            )))
                        }
                    };
                }
                schemas.insert(
                    name.clone(),
                    Schema {
                        name: name.clone(),
                        fields: out,
                    },
                );
            }
        }
        Some(_) => return Err(bad("[schema]: expected a table")),
    }

    let empty = Map::new();
    let allow = match top.get("allow") {
        None => &empty,
        Some(Value::Object(map)) => map,
        Some(_) => return Err(bad("[allow]: expected a table")),
    };
    only(
        allow,
        &[
            "message",
            "board",
            "tool",
            "thing",
            "file_in",
            "file_out",
            "search",
            "query",
            "signal",
            "stop_request",
        ],
        "[allow]",
    )?;

    let mut messages = Vec::new();
    for (i, rule) in tables(allow.get("message"), "allow.message")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.message[{i}]");
        only(
            rule,
            &["from", "to", "schema", "hold", "not_with", "vouch"],
            &place,
        )?;
        let schema = text(rule, "schema", &place)?.to_string();
        let hold = flag(rule, "hold", false, &place)?;
        messages.push(MessageRule {
            senders: names(rule.get("from"), &place)?,
            receivers: names(rule.get("to"), &place)?,
            schema,
            hold,
            not_with: labels(rule, "not_with", true, &place)?,
            vouch: vouched(rule, hold, &place)?,
        });
    }

    let mut boards = Vec::new();
    for (i, rule) in tables(allow.get("board"), "allow.board")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.board[{i}]");
        only(rule, &["area", "write", "read", "mode"], &place)?;
        let area = text(rule, "area", &place)?.to_string();
        let latest = match rule.get("mode") {
            None => false,
            Some(Value::String(mode)) if mode == "log" => false,
            Some(Value::String(mode)) if mode == "latest" => true,
            Some(_) => return Err(bad(format!("{place}: `mode` is \"log\" or \"latest\""))),
        };
        boards.push(BoardRule {
            area,
            writers: names(rule.get("write"), &place)?,
            readers: names(rule.get("read"), &place)?,
            latest,
        });
    }

    let mut tools = Vec::new();
    for (i, rule) in tables(allow.get("tool"), "allow.tool")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.tool[{i}]");
        only(rule, &["actor", "tool", "returns_untrusted"], &place)?;
        let tool = text(rule, "tool", &place)?.to_string();
        tools.push(ToolRule {
            actors: names(rule.get("actor"), &place)?,
            tool,
            returns_untrusted: flag(rule, "returns_untrusted", true, &place)?,
        });
    }

    // What a rule about things or about files says of kinds and sizes.
    let kinds = |rule: &Map<String, Value>, place: &str| -> Result<(Names, i64), Error> {
        let types = names(rule.get("types"), place)
            .ok()
            .filter(|types| types.iter().all(|kind| is_type_pattern(kind)))
            .ok_or_else(|| {
                bad(format!(
                    "{place}: `types` is a media type or a list of them, as \"image/png\", \"image/*\" or \"*/*\""
                ))
            })?;
        let max_bytes = rule
            .get("max_bytes")
            .and_then(integer)
            .filter(|bytes| (1..=MAX_THING_BYTES).contains(bytes))
            .ok_or_else(|| {
                bad(format!(
                    "{place}: `max_bytes` is a whole number between 1 and {MAX_THING_BYTES}"
                ))
            })?;
        Ok((types, max_bytes))
    };
    let mut things = Vec::new();
    for (i, rule) in tables(allow.get("thing"), "allow.thing")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.thing[{i}]");
        only(rule, &["actor", "types", "max_bytes"], &place)?;
        let (types, max_bytes) = kinds(rule, &place)?;
        things.push(ThingRule {
            actors: names(rule.get("actor"), &place)?,
            types,
            max_bytes,
        });
    }

    let mut files_in = Vec::new();
    for (i, rule) in tables(allow.get("file_in"), "allow.file_in")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.file_in[{i}]");
        only(
            rule,
            &[
                "to",
                "schema",
                "types",
                "max_bytes",
                "by",
                "makes",
                "max_made_bytes",
                "labels",
            ],
            &place,
        )?;
        let (types, max_bytes) = kinds(rule, &place)?;
        // A converter is named with what it makes and how much: all three, or none.
        let given = |key: &str| rule.get(key).is_some_and(|value| !value.is_null());
        let made = if given("by") || given("makes") || given("max_made_bytes") {
            let by = text(rule, "by", &place)?;
            let makes = text(rule, "makes", &place)?;
            let most = rule
                .get("max_made_bytes")
                .and_then(integer)
                .filter(|most| (1..=MAX_THING_BYTES).contains(most));
            let (true, true, Some(max_bytes)) = (is_converter_name(by), is_media_type(makes), most)
            else {
                return Err(bad(format!(
                    "{place}: `by` is a converter's name, `makes` a media type and `max_made_bytes` a whole number between 1 and {MAX_THING_BYTES}"
                )));
            };
            Some(Made {
                by: by.to_string(),
                makes: makes.to_string(),
                max_bytes,
            })
        } else {
            None
        };
        files_in.push(FileInRule {
            to: text(rule, "to", &place)?.to_string(),
            schema: text(rule, "schema", &place)?.to_string(),
            types,
            max_bytes,
            made,
            labels: labels(rule, "labels", false, &place)?,
        });
    }
    let mut files_out = Vec::new();
    for (i, rule) in tables(allow.get("file_out"), "allow.file_out")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.file_out[{i}]");
        only(
            rule,
            &["actor", "types", "max_bytes", "not_with", "hold", "vouch"],
            &place,
        )?;
        let (types, max_bytes) = kinds(rule, &place)?;
        let hold = flag(rule, "hold", false, &place)?;
        files_out.push(FileOutRule {
            actors: names(rule.get("actor"), &place)?,
            types,
            max_bytes,
            not_with: labels(rule, "not_with", true, &place)?,
            hold,
            vouch: vouched(rule, hold, &place)?,
        });
    }

    let mut signals = Vec::new();
    for (i, rule) in tables(allow.get("signal"), "allow.signal")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.signal[{i}]");
        only(rule, &["from", "signal"], &place)?;
        let signal = text(rule, "signal", &place)?.to_string();
        signals.push(SignalRule {
            senders: names(rule.get("from"), &place)?,
            signal,
        });
    }

    let mut stop_requests = Vec::new();
    for (i, rule) in tables(allow.get("stop_request"), "allow.stop_request")?
        .into_iter()
        .enumerate()
    {
        let place = format!("allow.stop_request[{i}]");
        only(rule, &["from", "target", "level"], &place)?;
        let mut levels = BTreeSet::new();
        for name in names(rule.get("level"), &place)? {
            levels.insert(
                StopLevel::parse(&name)
                    .ok_or_else(|| bad(format!("{place}: unknown stop level")))?,
            );
        }
        stop_requests.push(StopRequestRule {
            requesters: names(rule.get("from"), &place)?,
            targets: names(rule.get("target"), &place)?,
            levels,
        });
    }

    let mut stops = Vec::new();
    for (i, rule) in tables(top.get("stop"), "stop")?.into_iter().enumerate() {
        let place = format!("stop[{i}]");
        only(rule, &["when", "target", "level"], &place)?;
        let (Some(Value::Object(when)), Some(Value::String(target))) =
            (rule.get("when"), rule.get("target"))
        else {
            return Err(bad(format!("{place}: `when` and `target` are required")));
        };
        only(
            when,
            &["budget", "over", "window_ms", "signal"],
            &format!("{place}.when"),
        )?;
        let (budget, signal) = (present(when.get("budget")), present(when.get("signal")));
        let mut parsed = StopRule {
            target: target.clone(),
            level: StopLevel::Pause,
            budget: None,
            over: 0,
            window_ms: 0,
            signal: None,
        };
        match (budget, signal) {
            (Some(budget), None) => {
                let name = budget.as_str().filter(|name| COUNTERS.contains(name));
                parsed.budget = Some(
                    name.ok_or_else(|| bad(format!("{place}.when.budget: unknown counter")))?
                        .to_string(),
                );
                parsed.over = when
                    .get("over")
                    .and_then(integer)
                    .filter(|over| (1..=MAX_OVER).contains(over))
                    .ok_or_else(|| {
                        bad(format!(
                            "{place}.when: a budget needs `over` between 1 and {MAX_OVER}"
                        ))
                    })?;
                parsed.window_ms = when
                    .get("window_ms")
                    .and_then(integer)
                    .filter(|window| (1..=MAX_WINDOW_MS).contains(window))
                    .ok_or_else(|| {
                        bad(format!(
                            "{place}.when: a budget needs `window_ms`, whole, between 1 and {MAX_WINDOW_MS}"
                        ))
                    })?;
            }
            (None, Some(signal)) => {
                let name = signal
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| bad(format!("{place}.when.signal: expected a signal name")))?;
                if when.contains_key("over") || when.contains_key("window_ms") {
                    return Err(bad(format!(
                        "{place}.when: `over` and `window_ms` belong to a budget"
                    )));
                }
                parsed.signal = Some(name.to_string());
            }
            _ => {
                return Err(bad(format!(
                    "{place}.when: give exactly one of `budget` or `signal`"
                )))
            }
        }
        parsed.level = level(rule.get("level"), &place)?;
        stops.push(parsed);
    }

    Ok(Policy {
        version,
        schemas,
        messages,
        boards,
        tools,
        things,
        files_in,
        files_out,
        searches: search::parse(allow)?,
        queries: query::parse(allow)?,
        signals,
        stop_requests,
        stops,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub code: &'static str,
    pub text: String,
}

/// The groups of actors that can each reach every other of the group, and
/// itself, along the edges.
fn cycles(edges: &BTreeMap<&str, BTreeSet<&str>>) -> BTreeSet<Names> {
    let reach: BTreeMap<&str, BTreeSet<&str>> = edges
        .keys()
        .map(|&start| {
            let mut seen = BTreeSet::new();
            let mut stack: Vec<&str> = edges[start].iter().copied().collect();
            while let Some(node) = stack.pop() {
                if seen.insert(node) {
                    stack.extend(edges.get(node).into_iter().flatten().copied());
                }
            }
            (start, seen)
        })
        .collect();
    let mut groups = BTreeSet::new();
    for (&node, seen) in &reach {
        if seen.contains(node) {
            let mut group: Names = seen
                .iter()
                .filter(|other| reach.get(*other).is_some_and(|r| r.contains(node)))
                .map(|s| s.to_string())
                .collect();
            group.insert(node.to_string());
            groups.insert(group);
        }
    }
    groups
}

/// Check a policy against the actors before a run. An empty list means it may run.
pub fn check(policy: &Policy, manifests: &[ActorManifest]) -> Vec<Finding> {
    let actors: BTreeMap<&str, &ActorManifest> =
        manifests.iter().map(|m| (m.id.as_str(), m)).collect();
    let mut found = Vec::new();

    fn known(
        found: &mut Vec<Finding>,
        actors: &BTreeMap<&str, &ActorManifest>,
        ids: &Names,
        place: &str,
        all_ok: bool,
    ) {
        for id in ids {
            if !actors.contains_key(id.as_str()) && !(all_ok && id == ALL) {
                found.push(Finding {
                    code: "unknown-actor",
                    text: format!("{place}: no actor named {id:?}"),
                });
            }
        }
    }
    let both = |a: &Names, b: &Names| -> Names { a.union(b).cloned().collect() };

    for (i, first) in policy.messages.iter().enumerate() {
        for (k, later) in policy.messages.iter().enumerate().skip(i + 1) {
            let same = first.schema == later.schema
                && !first.senders.is_disjoint(&later.senders)
                && !first.receivers.is_disjoint(&later.receivers);
            // One that passes some senders over, for what they carry, leaves them to the rules
            // after it: unless the one after passes the same over.
            if same && first.hold != later.hold && first.not_with.is_subset(&later.not_with) {
                found.push(Finding {
                    code: "shadowed-rule",
                    text: format!(
                        "allow.message[{k}]: never applies where allow.message[{i}] matches first"
                    ),
                });
            }
            // What is held for an operator unless its sender carries a mark is not let
            // through unheld to one that does: a mark is not a way out of being held.
            if same && !first.not_with.is_empty() && first.hold && !later.hold {
                found.push(Finding {
                    code: "weaker-after",
                    text: format!(
                        "allow.message[{k}]: lets through unheld what allow.message[{i}] holds, for a sender that carries what that rule names"
                    ),
                });
            }
        }
    }

    for (i, rule) in policy.messages.iter().enumerate() {
        let place = format!("allow.message[{i}]");
        known(
            &mut found,
            &actors,
            &both(&rule.senders, &rule.receivers),
            &place,
            false,
        );
        if !policy.schemas.contains_key(&rule.schema) {
            found.push(Finding {
                code: "unknown-schema",
                text: format!("{place}: schema {:?} is not defined", rule.schema),
            });
        }
        for sender in &rule.senders {
            if actors
                .get(sender.as_str())
                .is_some_and(|m| !m.emits(&rule.schema))
            {
                found.push(Finding {
                    code: "no-port",
                    text: format!(
                        "{place}: {sender:?} has no output port for {:?}",
                        rule.schema
                    ),
                });
            }
        }
        for receiver in &rule.receivers {
            if actors
                .get(receiver.as_str())
                .is_some_and(|m| !m.accepts(&rule.schema))
            {
                found.push(Finding {
                    code: "no-port",
                    text: format!(
                        "{place}: {receiver:?} has no input port for {:?}",
                        rule.schema
                    ),
                });
            }
        }
    }

    let mut areas = BTreeSet::new();
    for (i, rule) in policy.boards.iter().enumerate() {
        let place = format!("allow.board[{i}]");
        known(
            &mut found,
            &actors,
            &both(&rule.writers, &rule.readers),
            &place,
            false,
        );
        if !areas.insert(rule.area.as_str()) {
            found.push(Finding {
                code: "duplicate-area",
                text: format!("{place}: area {:?} is defined twice", rule.area),
            });
        }
    }

    let quarantined = |id: &String| actors.get(id.as_str()).is_some_and(|m| m.reads_untrusted);

    for (i, rule) in policy.tools.iter().enumerate() {
        let place = format!("allow.tool[{i}]");
        known(&mut found, &actors, &rule.actors, &place, false);
        for id in rule.actors.iter().filter(|id| quarantined(id)) {
            found.push(Finding {
                code: "quarantine",
                text: format!("{place}: {id:?} reads untrusted data and may not call tools"),
            });
        }
    }

    for (i, rule) in policy.things.iter().enumerate() {
        let place = format!("allow.thing[{i}]");
        known(&mut found, &actors, &rule.actors, &place, false);
        // A policy made without the parser is held to what the parser holds one to.
        if rule.types.is_empty()
            || !rule.types.iter().all(|kind| is_type_pattern(kind))
            || !(1..=MAX_THING_BYTES).contains(&rule.max_bytes)
        {
            found.push(Finding {
                code: "bad-rule",
                text: format!("{place}: its types or its size are not ones a rule can have"),
            });
        }
    }

    let sound = |types: &Names, max_bytes: i64| {
        !types.is_empty()
            && types.iter().all(|kind| is_type_pattern(kind))
            && (1..=MAX_THING_BYTES).contains(&max_bytes)
    };
    for (i, rule) in policy.files_in.iter().enumerate() {
        let place = format!("allow.file_in[{i}]");
        let to = Names::from([rule.to.clone()]);
        known(&mut found, &actors, &to, &place, false);
        if !sound(&rule.types, rule.max_bytes) {
            found.push(Finding {
                code: "bad-rule",
                text: format!("{place}: its types or its size are not ones a rule can have"),
            });
        }
        // A file comes as a message with its name and the file, and nothing else.
        let shaped = policy.schemas.get(&rule.schema).is_some_and(|schema| {
            schema.fields.len() == 2
                && schema.fields.get("name").is_some_and(|kind| kind == "str")
                && schema
                    .fields
                    .get("file")
                    .is_some_and(|kind| thing_pattern(kind).is_some())
        });
        // A rule none of whose kinds its schema's `file` takes lets nothing in.
        let meets = policy
            .schemas
            .get(&rule.schema)
            .and_then(|schema| schema.fields.get("file"))
            .and_then(|kind| thing_pattern(kind))
            .is_none_or(|takes| match &rule.made {
                // What comes in is what the converter makes.
                Some(made) => type_matches(takes, &made.makes),
                None => rule
                    .types
                    .iter()
                    .any(|kind| type_matches(takes, kind) || type_matches(kind, takes)),
            });
        // A kind of file that one rule has made into something else, no
        // other rule takes as it is: which of the two a file met would go
        // by its size and by the order of the rules.
        for (k, other) in policy.files_in.iter().enumerate().skip(i + 1) {
            let shared = rule.types.iter().any(|a| {
                other
                    .types
                    .iter()
                    .any(|b| type_matches(a, b) || type_matches(b, a))
            });
            if shared && rule.made.is_some() != other.made.is_some() {
                found.push(Finding {
                    code: "unconverted",
                    text: format!("{place} and allow.file_in[{k}]: one has a kind of file made into something else, and the other takes it as it is"),
                });
            }
        }
        let made_sound = rule.made.as_ref().is_none_or(|made| {
            is_converter_name(&made.by)
                && is_media_type(&made.makes)
                && (1..=MAX_THING_BYTES).contains(&made.max_bytes)
        });
        if !made_sound {
            found.push(Finding {
                code: "bad-rule",
                text: format!("{place}: its converter, what it makes or how much are not ones a rule can have"),
            });
        }
        if shaped && !meets {
            found.push(Finding {
                code: "bad-rule",
                text: format!(
                    "{place}: schema {:?} takes no file of a kind the rule names",
                    rule.schema
                ),
            });
        }
        if !shaped {
            found.push(Finding {
                code: "unknown-schema",
                text: format!(
                    "{place}: schema {:?} is not one of a `name` that is `str` and a `file` that is a thing",
                    rule.schema
                ),
            });
        }
        if actors
            .get(rule.to.as_str())
            .is_some_and(|m| !m.accepts(&rule.schema))
        {
            found.push(Finding {
                code: "no-port",
                text: format!(
                    "{place}: {:?} has no input port for {:?}",
                    rule.to, rule.schema
                ),
            });
        }
    }
    for (i, rule) in policy.files_out.iter().enumerate() {
        let place = format!("allow.file_out[{i}]");
        known(&mut found, &actors, &rule.actors, &place, false);
        if !sound(&rule.types, rule.max_bytes) {
            found.push(Finding {
                code: "bad-rule",
                text: format!("{place}: its types or its size are not ones a rule can have"),
            });
        }
    }
    // A mark a rule names that nothing is ever marked with keeps no one back: a
    // word written wrongly would let through what it was meant to keep. The
    // kernel's own marks begin `untrusted:`; all others are a file's coming in.
    search::check(policy, &actors, &mut found);
    query::check(policy, &actors, &mut found);
    search::held_out(policy, &mut found);
    let given: Vec<&String> = policy
        .files_in
        .iter()
        .flat_map(|r| r.labels.iter())
        .chain(policy.searches.iter().flat_map(|r| r.labels.iter()))
        .chain(policy.queries.iter().flat_map(|r| r.labels.iter()))
        .collect();
    let marks = |pattern: &String| {
        let begins = pattern.strip_suffix('*');
        let own = crate::model::UNTRUSTED_PREFIX;
        pattern.starts_with(own)
            || begins.is_some_and(|begins| own.starts_with(begins))
            || given.iter().any(|label| label_matches(pattern, label))
    };
    let named = (policy.messages.iter().map(|r| &r.not_with).enumerate())
        .map(|(i, set)| (format!("allow.message[{i}]"), set))
        .chain(
            (policy.files_out.iter().map(|r| &r.not_with).enumerate())
                .map(|(i, set)| (format!("allow.file_out[{i}]"), set)),
        )
        .chain(
            (policy.queries.iter().map(|r| &r.not_with).enumerate())
                .map(|(i, set)| (format!("allow.query[{i}]"), set)),
        )
        .chain(
            (policy.messages.iter().map(|r| &r.vouch).enumerate())
                .map(|(i, set)| (format!("allow.message[{i}].vouch"), set)),
        )
        .chain(
            (policy.files_out.iter().map(|r| &r.vouch).enumerate())
                .map(|(i, set)| (format!("allow.file_out[{i}].vouch"), set)),
        );
    for (place, set) in named {
        for pattern in set.iter().filter(|pattern| !marks(pattern)) {
            found.push(Finding {
                code: "unmatched-label",
                text: format!("{place}: nothing is ever marked {pattern:?}"),
            });
        }
    }

    for (i, rule) in policy.stop_requests.iter().enumerate() {
        let place = format!("allow.stop_request[{i}]");
        known(
            &mut found,
            &actors,
            &both(&rule.requesters, &rule.targets),
            &place,
            false,
        );
        for id in rule.requesters.iter().filter(|id| quarantined(id)) {
            found.push(Finding {
                code: "quarantine",
                text: format!("{place}: {id:?} reads untrusted data and may not request stops"),
            });
        }
        for id in &rule.targets {
            if actors.get(id.as_str()).is_some_and(|m| m.cls.protected()) {
                found.push(Finding {
                    code: "protected-target",
                    text: format!("{place}: {id:?} cannot be the target of an actor's request"),
                });
            }
        }
    }

    let stopping: BTreeSet<&str> = policy
        .stops
        .iter()
        .filter_map(|r| r.signal.as_deref())
        .collect();
    for (i, rule) in policy.signals.iter().enumerate() {
        let place = format!("allow.signal[{i}]");
        known(&mut found, &actors, &rule.senders, &place, false);
        if stopping.contains(rule.signal.as_str()) {
            for id in rule.senders.iter().filter(|id| quarantined(id)) {
                found.push(Finding {
                    code: "quarantine",
                    text: format!(
                        "{place}: {id:?} reads untrusted data and {:?} stops an actor",
                        rule.signal
                    ),
                });
            }
        }
    }

    // A policy can be built without the parser, so what the parser refuses is
    // refused here as well: a run does not start on numbers that mean nothing.
    if policy.version < 0 {
        found.push(Finding {
            code: "bad-rule",
            text: "policy: `version` is not a whole number from zero up".into(),
        });
    }
    for (i, rule) in policy.stops.iter().enumerate() {
        let sound = match (&rule.budget, &rule.signal) {
            (Some(budget), None) => {
                COUNTERS.contains(&budget.as_str())
                    && (1..=MAX_OVER).contains(&rule.over)
                    && (1..=MAX_WINDOW_MS).contains(&rule.window_ms)
            }
            // `over` and `window_ms` belong to a budget; on a signal they are left at zero.
            (None, Some(signal)) => !signal.is_empty() && rule.over == 0 && rule.window_ms == 0,
            _ => false,
        };
        if !sound {
            found.push(Finding {
                code: "bad-rule",
                text: format!("stop[{i}]: not a budget within its limits, nor a named signal"),
            });
        }
    }

    for (i, rule) in policy.stops.iter().enumerate() {
        let place = format!("stop[{i}]");
        known(
            &mut found,
            &actors,
            &Names::from([rule.target.clone()]),
            &place,
            true,
        );
        let target = actors.get(rule.target.as_str());
        if target.is_some_and(|m| m.cls.protected()) {
            found.push(Finding {
                code: "protected-target",
                text: format!("{place}: a fallback or operator actor is never stopped by a rule"),
            });
        }
        if rule.level == StopLevel::Switch && target.is_none_or(|m| m.fallback.is_none()) {
            found.push(Finding {
                code: "no-fallback",
                text: format!("{place}: level \"switch\" needs a target with a fallback actor"),
            });
        }
    }

    for manifest in manifests {
        if manifest.on_stop == OnStop::Switch || manifest.fallback.is_some() {
            let fallback = manifest.fallback.as_deref().and_then(|id| actors.get(id));
            if fallback.is_none_or(|m| m.cls != ActorClass::Fallback) {
                found.push(Finding {
                    code: "no-fallback",
                    text: format!(
                        "actor {:?}: its fallback must be an existing actor of class fallback",
                        manifest.id
                    ),
                });
            }
        }
    }

    // A value goes round between actors by messages, and by the board: one
    // actor writes an area, another reads it and passes something on, by a
    // message or by an area of its own. A budget limits how fast an actor
    // does one of these, and pauses the actor that goes over it; nothing but
    // an operator lets it go on. So a pass is limited where a budget is on
    // it: on the sender's messages, on the writer's writing, on the
    // reader's reading. Those passes are left out, and a loop that is still
    // there has nothing in the policy to limit it. An actor reading what it
    // wrote itself is not a loop between actors.
    let stoppable: Names = manifests
        .iter()
        .filter(|m| !m.cls.protected())
        .map(|m| m.id.clone())
        .collect();
    let budgeted = |counter: &str| -> Names {
        let targets: BTreeSet<&str> = policy
            .stops
            .iter()
            .filter(|r| r.budget.as_deref() == Some(counter))
            .map(|r| r.target.as_str())
            .collect();
        let all = targets.contains(ALL);
        let on = |id: &&String| all || targets.contains(id.as_str());
        stoppable.iter().filter(on).cloned().collect()
    };
    let sending = budgeted("messages");
    let writing = budgeted("board_patches");
    let reading = budgeted("board_reads");
    let mut sends: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for rule in &policy.messages {
        for sender in rule.senders.iter().filter(|id| !sending.contains(*id)) {
            sends
                .entry(sender)
                .or_default()
                .extend(rule.receivers.iter().map(String::as_str));
        }
    }
    let mut writes: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for rule in &policy.boards {
        for writer in rule.writers.iter().filter(|id| !writing.contains(*id)) {
            let readers = rule.readers.iter();
            let readers = readers.filter(|reader| *reader != writer && !reading.contains(*reader));
            writes
                .entry(writer)
                .or_default()
                .extend(readers.map(String::as_str));
        }
    }
    for group in cycles(&sends) {
        let names: Vec<&str> = group.iter().map(String::as_str).collect();
        found.push(Finding {
            code: "unbounded-cycle",
            text: format!(
                "actors {} can message each other in a loop with no \"messages\" budget",
                names.join(", ")
            ),
        });
    }
    let mut both = sends;
    for (&writer, readers) in &writes {
        let passes = both.entry(writer).or_default();
        passes.extend(readers.iter().copied());
    }
    for group in cycles(&both) {
        let through_the_board = group.iter().any(|actor| {
            let readers = writes.get(actor.as_str());
            readers.is_some_and(|readers| readers.iter().any(|reader| group.contains(*reader)))
        });
        if through_the_board {
            let names: Vec<&str> = group.iter().map(String::as_str).collect();
            found.push(Finding {
                code: "unbounded-board-cycle",
                text: format!(
                    "actors {} can pass values round in a loop through the board with no budget on it: among them, put a \"board_patches\" budget on one that writes, a \"board_reads\" budget on one that reads, or a \"messages\" budget on one that sends",
                    names.join(", ")
                ),
            });
        }
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn policy() -> Policy {
        parse_policy(&json!({
            "version": 1,
            "stop": [
                {"when": {"budget": "messages", "over": 3, "window_ms": 60000}, "target": "@all", "level": "pause"},
                {"when": {"signal": "s"}, "target": "@all", "level": "pause"},
            ],
        }))
        .unwrap()
    }

    #[test]
    fn a_policy_built_without_the_parser_is_held_to_the_same_limits() {
        assert!(check(&policy(), &[]).is_empty());
        let spoil: [fn(&mut Policy); 13] = [
            |p| p.stops[1].over = -1,
            |p| p.stops[1].over = 1,
            |p| p.stops[1].window_ms = 60_000,
            |p| p.version = -7,
            |p| p.stops[0].window_ms = 0,
            |p| p.stops[0].window_ms = -1,
            |p| p.stops[0].window_ms = MAX_WINDOW_MS + 1,
            |p| p.stops[0].over = 0,
            |p| p.stops[0].over = MAX_OVER + 1,
            |p| p.stops[0].budget = Some("typo".into()),
            |p| p.stops[0].signal = Some("s".into()),
            |p| p.stops[1].signal = Some(String::new()),
            |p| p.stops[1].signal = None,
        ];
        for (n, spoil) in spoil.iter().enumerate() {
            let mut policy = policy();
            spoil(&mut policy);
            let codes: Vec<_> = check(&policy, &[]).iter().map(|f| f.code).collect();
            assert_eq!(codes, ["bad-rule"], "case {n}");
        }
    }

    #[test]
    fn a_converter_named_without_the_parser_is_held_to_the_same_limits() {
        let policy = || {
            parse_policy(&json!({
                "version": 1,
                "schema": {"file/1": {"name": "str", "file": "thing:text/*"}},
                "allow": {"file_in": [{
                    "to": "a", "schema": "file/1", "types": "application/pdf", "max_bytes": 10,
                    "by": "c", "makes": "text/plain", "max_made_bytes": 10,
                }]},
            }))
            .unwrap()
        };
        let actor = json!({"actor": {"id": "a", "class": "deliberative"}, "ports": {"in": {"f": "file/1"}}});
        let manifests = [crate::model::parse_manifest(&actor).unwrap()];
        assert!(check(&policy(), &manifests).is_empty());
        let spoil: [fn(&mut Made); 6] = [
            |made| made.by = "C".into(),
            |made| made.by = String::new(),
            |made| made.makes = "text".into(),
            |made| made.max_bytes = 0,
            |made| made.max_bytes = MAX_THING_BYTES + 1,
            // What is made is what the receiver's port must take.
            |made| made.makes = "image/png".into(),
        ];
        for (n, spoil) in spoil.iter().enumerate() {
            let mut policy = policy();
            spoil(policy.files_in[0].made.as_mut().unwrap());
            let codes: Vec<_> = check(&policy, &manifests).iter().map(|f| f.code).collect();
            assert!(
                !codes.is_empty() && codes.iter().all(|code| *code == "bad-rule"),
                "case {n}: {codes:?}"
            );
        }
    }

    #[test]
    fn loops_are_named_with_their_actors_and_in_order() {
        let manifests: Vec<ActorManifest> = [("a", "deliberative"), ("b", "deliberative"), ("c", "deliberative"), ("d", "fallback"), ("e", "deliberative")]
            .iter()
            .map(|(id, class)| {
                let actor = json!({"actor": {"id": id, "class": class}, "ports": {"in": {"t": "task/1"}, "out": {"t": "task/1"}}});
                crate::model::parse_manifest(&actor).unwrap()
            })
            .collect();
        let with = |stops: Value| {
            let policy = parse_policy(&json!({
                "version": 1,
                "schema": {"task/1": {"text": "str"}},
                "allow": {
                    "message": [
                        {"from": ["c", "e"], "to": ["c", "e"], "schema": "task/1"},
                        {"from": "a", "to": "a", "schema": "task/1"},
                    ],
                    "board": [
                        {"area": "x", "write": ["c", "a"], "read": ["a", "c", "b"]},
                        {"area": "y", "write": "b", "read": "a"},
                        {"area": "z", "write": "c", "read": "c"},
                        {"area": "u", "write": "d", "read": "e"},
                        {"area": "v", "write": "e", "read": "d"},
                    ],
                },
                "stop": stops,
            }))
            .unwrap();
            let found = check(&policy, &manifests);
            found
                .into_iter()
                .map(|f| (f.code, f.text))
                .collect::<Vec<_>>()
        };
        let on = |target: &str, budget: &str| json!({"when": {"budget": budget, "over": 5, "window_ms": 60000}, "target": target, "level": "pause"});
        let board = |names: &str| {
            let text = format!("actors {names} can pass values round in a loop through the board with no budget on it: among them, put a \"board_patches\" budget on one that writes, a \"board_reads\" budget on one that reads, or a \"messages\" budget on one that sends");
            ("unbounded-board-cycle", text)
        };
        let messages = |names: &str| {
            let text = format!(
                "actors {names} can message each other in a loop with no \"messages\" budget"
            );
            ("unbounded-cycle", text)
        };
        // With nothing on any of it: the loops of messages, then the loops
        // through the board, each group once and in the order of its names.
        // a, b and c hang together by the first area; d and e are joined to
        // them by c and e messaging.
        assert_eq!(
            with(json!([])),
            [messages("a"), messages("c, e"), board("a, b, c, d, e")]
        );
        // A budget on messages parts the two; one on something else does nothing.
        let parted = [board("a, b, c"), board("d, e")];
        assert_eq!(with(json!([on("@all", "messages")])), parted);
        assert_eq!(
            with(json!([on("@all", "messages"), on("@all", "steps")])),
            parted
        );
        // On writing: b alone leaves a and c, by the first area's second writer.
        assert_eq!(
            with(json!([on("@all", "messages"), on("b", "board_patches")])),
            [board("a, c"), board("d, e")]
        );
        // On everyone's writing: the fallback is not limited, but what e writes back to it is.
        assert_eq!(
            with(json!([on("@all", "messages"), on("@all", "board_patches")])),
            []
        );
        // On reading, likewise. And a budget on the fallback itself limits nothing.
        assert_eq!(
            with(json!([on("@all", "messages"), on("@all", "board_reads")])),
            []
        );
        assert_eq!(
            with(json!([
                on("@all", "messages"),
                on("a", "board_reads"),
                on("c", "board_reads")
            ])),
            [board("d, e")]
        );
        assert_eq!(
            with(json!([
                on("@all", "messages"),
                on("d", "board_patches"),
                on("d", "board_reads")
            ]))[2..],
            parted
        );
    }

    #[test]
    fn the_largest_window_does_not_overflow() {
        let mut policy = policy();
        policy.stops[0].window_ms = MAX_WINDOW_MS;
        assert_eq!(policy.stops[0].window_ns(), MAX_WINDOW_MS * 1_000_000);
        policy.stops[0].window_ms = i64::MAX;
        assert_eq!(policy.stops[0].window_ns(), i64::MAX);
    }
}
