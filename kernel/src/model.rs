//! Actors, messages and message schemas.
//!
//! An actor is one process running one model or one deterministic function.
//! The kernel knows actors only through their manifests.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Map, Value};

use crate::canon;
use crate::error::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorClass {
    /// A language model; stops between tokens.
    Deliberative,
    /// A fast decision loop; stops between steps.
    Reactive,
    /// Video or audio; stops between frames.
    Perception,
    /// Deterministic code.
    Tool,
    /// A simple deterministic controller, never stopped by actors.
    Fallback,
    /// A human, through the interface.
    Operator,
}

impl ActorClass {
    pub fn name(self) -> &'static str {
        match self {
            ActorClass::Deliberative => "deliberative",
            ActorClass::Reactive => "reactive",
            ActorClass::Perception => "perception",
            ActorClass::Tool => "tool",
            ActorClass::Fallback => "fallback",
            ActorClass::Operator => "operator",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "deliberative" => ActorClass::Deliberative,
            "reactive" => ActorClass::Reactive,
            "perception" => ActorClass::Perception,
            "tool" => ActorClass::Tool,
            "fallback" => ActorClass::Fallback,
            "operator" => ActorClass::Operator,
            _ => return None,
        })
    }

    /// Never stopped by a rule, a request or an outage.
    pub fn protected(self) -> bool {
        matches!(self, ActorClass::Fallback | ActorClass::Operator)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnStop {
    /// Freeze at the actor's own boundary.
    Halt,
    /// Keep emitting the last safe value.
    Hold,
    /// Hand control to the fallback actor.
    Switch,
}

impl OnStop {
    pub fn name(self) -> &'static str {
        match self {
            OnStop::Halt => "halt",
            OnStop::Hold => "hold",
            OnStop::Switch => "switch",
        }
    }
}

pub const UNTRUSTED_PREFIX: &str = "untrusted:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorManifest {
    pub id: String,
    pub cls: ActorClass,
    pub role: String,
    pub reads_untrusted: bool,
    /// Port name to schema name.
    pub ports_in: BTreeMap<String, String>,
    pub ports_out: BTreeMap<String, String>,
    pub on_stop: OnStop,
    pub fallback: Option<String>,
    /// What the actor is able to do, for the human overseeing it.
    pub can: String,
    /// Its known limits.
    pub cannot: String,
}

impl ActorManifest {
    pub fn accepts(&self, schema: &str) -> bool {
        self.ports_in.values().any(|s| s == schema)
    }

    pub fn emits(&self, schema: &str) -> bool {
        self.ports_out.values().any(|s| s == schema)
    }

    pub fn digest(&self) -> String {
        canon::digest(&json!({
            "id": self.id,
            "class": self.cls.name(),
            "role": self.role,
            "reads_untrusted": self.reads_untrusted,
            "in": self.ports_in,
            "out": self.ports_out,
            "on_stop": self.on_stop.name(),
            "fallback": self.fallback,
        }))
    }
}

fn bad(text: impl Into<String>) -> Error {
    Error::Manifest(text.into())
}

fn only(table: &Map<String, Value>, allowed: &[&str], place: &str) -> Result<(), Error> {
    match table.keys().find(|key| !allowed.contains(&key.as_str())) {
        Some(key) => Err(bad(format!("{place}: unknown key {key:?}"))),
        None => Ok(()),
    }
}

fn table<'a>(
    parent: &'a Map<String, Value>,
    key: &str,
    place: &str,
) -> Result<Option<&'a Map<String, Value>>, Error> {
    match parent.get(key) {
        None => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map)),
        Some(_) => Err(bad(format!("{place}: expected a table"))),
    }
}

fn ports(
    parent: Option<&Map<String, Value>>,
    key: &str,
) -> Result<BTreeMap<String, String>, Error> {
    let mut out = BTreeMap::new();
    let Some(map) = parent
        .map(|p| table(p, key, "[ports]"))
        .transpose()?
        .flatten()
    else {
        return Ok(out);
    };
    for (name, schema) in map {
        let Value::String(schema) = schema else {
            return Err(bad(format!("[ports.{key}].{name}: expected a schema name")));
        };
        out.insert(name.clone(), schema.clone());
    }
    Ok(out)
}

/// Free text: absent is empty, anything but text is refused. The role is part
/// of the manifest's digest, so it has to mean the same in every kernel.
fn text(table: Option<&Map<String, Value>>, key: &str) -> Result<String, Error> {
    match table.and_then(|t| t.get(key)) {
        None => Ok(String::new()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(bad(format!("{key}: expected text"))),
    }
}

/// Lower-case letters, digits, `-` and `_`, starting with a letter or digit.
/// No colon, so `operator:x` and `untrusted:x` can never be an actor.
fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    let first = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Build a manifest from parsed data. Unknown keys are an error.
pub fn parse_manifest(data: &Value) -> Result<ActorManifest, Error> {
    let Value::Object(top) = data else {
        return Err(bad("manifest: expected a table"));
    };
    only(top, &["actor", "ports", "io", "about"], "manifest")?;
    let actor = table(top, "actor", "[actor]")?
        .ok_or_else(|| bad("manifest: [actor] table is required"))?;
    only(
        actor,
        &["id", "class", "role", "on_stop", "fallback"],
        "[actor]",
    )?;

    let id = match actor.get("id") {
        Some(Value::String(id)) if valid_id(id) => id.clone(),
        _ => {
            return Err(bad(
                "[actor].id: lower-case letters, digits, '-' and '_' only",
            ))
        }
    };
    let cls = match actor.get("class") {
        Some(Value::String(name)) => ActorClass::parse(name),
        _ => None,
    }
    .ok_or_else(|| bad(format!("[actor] of {id:?}: unknown class")))?;
    let on_stop = match actor.get("on_stop") {
        None => OnStop::Halt,
        Some(Value::String(name)) => match name.as_str() {
            "halt" => OnStop::Halt,
            "hold" => OnStop::Hold,
            "switch" => OnStop::Switch,
            _ => return Err(bad(format!("[actor] of {id:?}: unknown on_stop"))),
        },
        Some(_) => return Err(bad(format!("[actor] of {id:?}: unknown on_stop"))),
    };
    let fallback = match actor.get("fallback") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => Some(name.clone()),
        Some(_) => return Err(bad("[actor].fallback: expected an actor id")),
    };

    let port_table = table(top, "ports", "[ports]")?;
    if let Some(p) = port_table {
        only(p, &["in", "out"], "[ports]")?;
    }
    let io = table(top, "io", "[io]")?;
    let about = table(top, "about", "[about]")?;
    if let Some(io) = io {
        only(io, &["reads_untrusted"], "[io]")?;
    }
    if let Some(about) = about {
        only(about, &["can", "cannot"], "[about]")?;
    }
    let reads_untrusted = match io.and_then(|io| io.get("reads_untrusted")) {
        None => false,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => return Err(bad("[io].reads_untrusted: expected true or false")),
    };

    Ok(ActorManifest {
        id,
        cls,
        role: text(Some(actor), "role")?,
        reads_untrusted,
        ports_in: ports(port_table, "in")?,
        ports_out: ports(port_table, "out")?,
        on_stop,
        fallback,
        can: text(about, "can")?,
        cannot: text(about, "cannot")?,
    })
}

/// A flat description of a message body: field name to type name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schema {
    pub name: String,
    pub fields: BTreeMap<String, String>,
}

pub const FIELD_TYPES: [&str; 5] = ["str", "int", "bool", "list", "dict"];

/// The largest a thing may be said to be: a rule's `max_bytes` goes no higher.
pub const MAX_THING_BYTES: i64 = 1 << 40;

/// Whether a text is a digest as the kernel writes one.
pub fn is_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Names that are a device, not a file, on Windows, whatever follows a dot.
const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// Whether a text can be the name of one file in a directory, on any system
/// a run is carried out on.
pub fn is_file_name(name: &str) -> bool {
    // Windows takes a device's name with spaces after it, and with what follows a dot, for the device.
    let stem = name.split('.').next().unwrap_or("");
    let stem = stem.trim_end_matches(' ').to_ascii_uppercase();
    let numbered = |port: &str| {
        stem.strip_prefix(port).is_some_and(|n| {
            matches!(
                n,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    };
    !name.is_empty()
        && name.len() <= 255
        // A name that ends in a dot or a space loses it on Windows; `.` and `..` are among them.
        && !name.ends_with(['.', ' '])
        && !DEVICES.contains(&stem.as_str())
        && !numbered("COM")
        && !numbered("LPT")
        && !name.chars().any(|c| {
            c.is_control()
                || is_unseen(c)
                || matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
}

/// Characters that are not seen in a name, or change the order it is read
/// in: a name with one can look like another name. The list is fixed here,
/// so that it is the same whatever the system knows of characters.
pub fn is_unseen(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
    )
}

/// Whether a text names a converter: lowercase letters, digits, `-` and
/// `_`, beginning with a letter or a digit, at most 64 of them.
pub fn is_converter_name(name: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    (1..=64).contains(&name.len())
        && name.bytes().next().is_some_and(plain)
        && name
            .bytes()
            .all(|byte| plain(byte) || byte == b'-' || byte == b'_')
}

/// Whether an actor may ask for a file to be written out under this name:
/// a file's name, short enough that a number can be put into it, and not
/// one that begins as a hidden file, an option or a lock file does.
pub fn is_out_name(name: &str) -> bool {
    is_file_name(name) && name.len() <= MAX_OUT_NAME && !name.starts_with(['.', ' ', '-', '~'])
}

/// The longest name an actor may ask a file to be written out under: short
/// enough that a number can be put into it.
pub const MAX_OUT_NAME: usize = 200;

/// The name of the `n`th file written out under a name: the name itself for
/// the first, and after that with the number before what follows its last
/// dot, so that `report.md` is followed by `report.2.md`.
pub fn beside(name: &str, n: u64) -> String {
    if n <= 1 {
        return name.to_string();
    }
    match name.rfind('.').filter(|at| *at > 0) {
        Some(at) => format!("{}.{n}{}", &name[..at], &name[at..]),
        None => format!("{name}.{n}"),
    }
}

/// One half of a media type: lowercase letters and digits, and `.`, `+`, `-` after the first.
fn is_type_part(part: &str) -> bool {
    let mut bytes = part.bytes();
    (1..=63).contains(&part.len())
        && bytes
            .next()
            .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'+' | b'-')
        })
}

/// Whether a text names what a thing is, the way it is written here: `image/png`.
pub fn is_media_type(text: &str) -> bool {
    text.split_once('/')
        .is_some_and(|(kind, sub)| is_type_part(kind) && is_type_part(sub))
}

/// Whether a text says which things are meant: a media type, all of one kind
/// (`image/*`), or all there are (`*/*`).
pub fn is_type_pattern(text: &str) -> bool {
    text == "*/*"
        || is_media_type(text)
        || text
            .strip_suffix("/*")
            .is_some_and(|kind| !kind.contains('/') && is_type_part(kind))
}

/// Whether a media type is among those a pattern means.
pub fn type_matches(pattern: &str, kind: &str) -> bool {
    pattern == "*/*"
        || pattern == kind
        || pattern
            .strip_suffix("/*")
            .is_some_and(|all| kind.split_once('/').is_some_and(|(first, _)| first == all))
}

/// Which things a field of a schema takes, if it takes a thing: `thing`
/// takes any, `thing:image/*` those the pattern means.
pub fn thing_pattern(kind: &str) -> Option<&str> {
    match kind.strip_prefix("thing") {
        Some("") => Some("*/*"),
        Some(rest) => rest
            .strip_prefix(':')
            .filter(|pattern| is_type_pattern(pattern)),
        None => None,
    }
}

/// Whether a text is a type a field of a schema can have.
pub fn is_field_type(kind: &str) -> bool {
    FIELD_TYPES.contains(&kind) || thing_pattern(kind).is_some()
}

impl Schema {
    /// Whether a body has exactly the declared fields, each of its declared type.
    pub fn matches(&self, body: &Map<String, Value>) -> bool {
        body.len() == self.fields.len()
            && self.fields.iter().all(|(key, kind)| {
                body.get(key).is_some_and(|value| match kind.as_str() {
                    "str" => value.is_string(),
                    "int" => value.is_i64() || value.is_u64(),
                    "bool" => value.is_boolean(),
                    "list" => value.is_array(),
                    "dict" => value.is_object(),
                    // A thing is named by its digest. Whether the sender holds it is the kernel's to say.
                    thing if thing_pattern(thing).is_some() => {
                        value.as_str().is_some_and(is_digest)
                    }
                    _ => false,
                })
            })
    }

    /// The things a body names: for each field that takes one, in the order
    /// of the fields' names, which things the field takes and the digest given.
    pub fn things<'a>(&'a self, body: &'a Map<String, Value>) -> Vec<(&'a str, &'a str)> {
        self.fields
            .iter()
            .filter_map(|(key, kind)| Some((thing_pattern(kind)?, body.get(key)?.as_str()?)))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub sender: String,
    pub to: String,
    pub schema: String,
    pub body: Map<String, Value>,
    pub labels: BTreeSet<String>,
}

impl Message {
    pub fn digest(&self) -> String {
        canon::digest(&self.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_manifest_parses() {
        let manifest = parse_manifest(&json!({
            "actor": {"id": "reflex", "class": "reactive", "role": "r", "on_stop": "switch", "fallback": "safe"},
            "ports": {"in": {"t": "task/1"}, "out": {"r": "report/1"}},
            "io": {"reads_untrusted": true},
            "about": {"can": "reacts", "cannot": "plans"},
        }))
        .unwrap();
        assert_eq!(manifest.cls, ActorClass::Reactive);
        assert_eq!(manifest.on_stop, OnStop::Switch);
        assert!(
            manifest.reads_untrusted && manifest.accepts("task/1") && manifest.emits("report/1")
        );
        assert!(!manifest.accepts("report/1"));
        assert_eq!(manifest.can, "reacts");
        assert_eq!(manifest.digest().len(), 64);
    }

    #[test]
    fn malformed_manifests_are_refused() {
        for bad in [
            json!([]),
            json!({}),
            json!({"actor": 1}),
            json!({"actor": {"id": "", "class": "tool"}}),
            json!({"actor": {"id": "@all", "class": "tool"}}),
            json!({"actor": {"id": "operator:alice", "class": "tool"}}),
            json!({"actor": {"id": "Worker", "class": "tool"}}),
            json!({"actor": {"id": "a"}}),
            json!({"actor": {"id": "a", "class": "wizard"}}),
            json!({"actor": {"id": "a", "class": "tool", "on_stop": "explode"}}),
            json!({"actor": {"id": "a", "class": "tool", "on_stop": 1}}),
            json!({"actor": {"id": "a", "class": "tool", "colour": "red"}}),
            json!({"actor": {"id": "a", "class": "tool", "role": 5}}),
            json!({"actor": {"id": "a", "class": "tool", "fallback": 3}}),
            json!({"actor": {"id": "a", "class": "tool"}, "ports": {"sideways": {}}}),
            json!({"actor": {"id": "a", "class": "tool"}, "ports": {"in": {"p": 1}}}),
            json!({"actor": {"id": "a", "class": "tool"}, "ports": {"in": "all"}}),
            json!({"actor": {"id": "a", "class": "tool"}, "ports": "all"}),
            json!({"actor": {"id": "a", "class": "tool"}, "io": {"reads_untrusted": "false"}}),
            json!({"actor": {"id": "a", "class": "tool"}, "io": {"net": true}}),
            json!({"actor": {"id": "a", "class": "tool"}, "about": {"motto": "x"}}),
            json!({"actor": {"id": "a", "class": "tool"}, "extra": {}}),
        ] {
            assert!(
                matches!(parse_manifest(&bad), Err(Error::Manifest(_))),
                "accepted {bad}"
            );
        }
    }

    #[test]
    fn a_schema_wants_exactly_its_fields() {
        let schema = Schema {
            name: "s".into(),
            fields: [
                ("n", "int"),
                ("x", "str"),
                ("ok", "bool"),
                ("items", "list"),
                ("more", "dict"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        };
        let good = json!({"n": 1, "x": "2", "ok": true, "items": [], "more": {}});
        assert!(schema.matches(good.as_object().unwrap()));
        for bad in [
            json!({"n": 1, "x": "2", "ok": true, "items": []}),
            json!({"n": 1, "x": "2", "ok": true, "items": [], "more": {}, "extra": 1}),
            json!({"n": true, "x": "2", "ok": true, "items": [], "more": {}}),
            json!({"n": 1, "x": 2, "ok": true, "items": [], "more": {}}),
            json!({"n": 1, "x": "2", "ok": 1, "items": [], "more": {}}),
        ] {
            assert!(!schema.matches(bad.as_object().unwrap()), "matched {bad}");
        }
    }
}
