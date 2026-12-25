//! The profile of the events a run's journal holds.
//!
//! PALA-1 says how records are laid down and linked; what the body of an
//! `EVENT` record says is a profile's. This project's is kept in
//! `profile/pscript-events.json`, with a version: which events there are,
//! and for each one which fields it has and what each field holds. That
//! file is built into this program, and every event a run writes names the
//! profile and version it was written under.
//!
//! A journal read back is held against the profile its events name: an
//! event of a kind the profile does not have, with a field too many or too
//! few, or with a field that holds something else, is told. Events that
//! name another version are counted and not judged: this program does not
//! know what they should say.
//!
//! Version 1 is what the first release, 0.1.0, writes, and is fixed: a
//! change to what an event says is a new version. Version 0 was what was
//! written before that release and was not fixed.

use std::sync::OnceLock;

use serde_json::{Map, Value};

/// The profile's file, as it was when this program was built.
const TEXT: &str = include_str!("../../profile/pscript-events.json");

/// The profile, read once.
fn profile() -> &'static Value {
    static READ: OnceLock<Value> = OnceLock::new();
    READ.get_or_init(|| serde_json::from_str(TEXT).unwrap_or(Value::Null))
}

/// What events written by this program say their profile is.
pub fn name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        let profile = profile();
        format!(
            "{}/{}",
            profile["profile"].as_str().unwrap_or("?"),
            profile["version"].as_u64().unwrap_or(u64::MAX)
        )
    })
}

/// Whether a value is what a type of the profile says.
fn is(value: &Value, kind: &str) -> bool {
    let (kind, or_null) = match kind.strip_suffix('?') {
        Some(kind) => (kind, true),
        None => (kind, false),
    };
    if value.is_null() {
        return or_null;
    }
    let text = |value: &Value| value.is_string();
    match kind {
        "text" => text(value),
        "int" => value.is_i64() || value.is_u64(),
        "count" => value.is_u64(),
        "bool" => value.is_boolean(),
        "digest" => value.as_str().is_some_and(|digest| {
            digest.len() == 64
                && digest
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        }),
        "texts" => value.as_array().is_some_and(|list| list.iter().all(text)),
        _ => match kind.strip_prefix("set:") {
            Some(set) => profile()["sets"][set]
                .as_array()
                .is_some_and(|set| value.is_string() && set.contains(value)),
            None => false,
        },
    }
}

/// Whether an event is one the profile has, and says what the profile says
/// such an event says: every field it must have, none it does not know.
pub fn follows(kind: &str, fields: &Map<String, Value>) -> Result<(), String> {
    let Some(event) = profile()["events"].get(kind) else {
        return Err(format!("the profile has no event {kind:?}"));
    };
    let empty = Map::new();
    let must = event["fields"].as_object().unwrap_or(&empty);
    let may = event["may"].as_object().unwrap_or(&empty);
    for (field, value) in fields {
        let Some(kind_of) = must.get(field).or_else(|| may.get(field)) else {
            return Err(format!("{kind}: the profile has no field {field:?} for it"));
        };
        let kind_of = kind_of.as_str().unwrap_or("");
        if !is(value, kind_of) {
            return Err(format!("{kind}: {field:?} is not {kind_of}"));
        }
    }
    match must.keys().find(|field| !fields.contains_key(*field)) {
        Some(field) => Err(format!("{kind}: {field:?} is not there")),
        None => Ok(()),
    }
}

/// What reading one event's body against the profile found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    /// It names no profile: it was not written under one.
    Unnamed,
    /// It names a profile or a version this program does not have.
    Other(String),
    /// It names this profile, and says what the profile says.
    Follows,
    /// It names this profile, and does not follow it: why.
    Not(String),
}

/// Hold the body of an `EVENT` record against the profile it names.
pub fn look(body: &[u8]) -> Look {
    let Ok(Value::Object(table)) = serde_json::from_slice::<Value>(body) else {
        return Look::Unnamed;
    };
    let as_written = serde_json::to_vec(&table).is_ok_and(|written| written == body);
    let body = table;
    match body.get("profile") {
        None => return Look::Unnamed,
        Some(Value::String(named)) if named == name() => {}
        Some(Value::String(named)) => return Look::Other(named.clone()),
        Some(_) => return Look::Not("\"profile\" is not text".into()),
    }
    // A run writes a body one way: every name once, in order, nothing
    // between. A body that reads the same and is written otherwise could
    // be read otherwise by another reader.
    if !as_written {
        return Look::Not("the body is not written as a run writes one".into());
    }
    let known = ["clock_ns", "fields", "kind", "profile"];
    if let Some(other) = body.keys().find(|key| !known.contains(&key.as_str())) {
        return Look::Not(format!(
            "the body has {other:?}, which the profile does not know"
        ));
    }
    if body.get("clock_ns").is_some_and(|clock| !clock.is_i64()) {
        return Look::Not("\"clock_ns\" is not a whole number".into());
    }
    match (body.get("kind"), body.get("fields")) {
        (Some(Value::String(kind)), Some(Value::Object(fields))) => match follows(kind, fields) {
            Ok(()) => Look::Follows,
            Err(why) => Look::Not(why),
        },
        _ => {
            Look::Not("the body has no \"kind\" that is text and \"fields\" that is a table".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fields(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    /// The file is one this program can go by: nothing in it is of a kind `is` does not know.
    #[test]
    fn the_profile_is_whole_and_names_itself() {
        let profile = profile();
        assert_eq!(name(), "pscript-events/1");
        let sets = profile["sets"].as_object().unwrap();
        let events = profile["events"].as_object().unwrap();
        assert!(!events.is_empty());
        for (kind, event) in events {
            assert!(
                event["says"].as_str().is_some_and(|says| !says.is_empty()),
                "{kind}"
            );
            let known = ["fields", "may", "says"];
            assert!(
                event
                    .as_object()
                    .unwrap()
                    .keys()
                    .all(|key| known.contains(&key.as_str())),
                "{kind}"
            );
            let must = event["fields"].as_object().unwrap();
            let empty = Map::new();
            let may = event["may"].as_object().unwrap_or(&empty);
            assert!(!must.is_empty(), "{kind}");
            for (field, kind_of) in must.iter().chain(may) {
                assert!(
                    !(must.contains_key(field) && may.contains_key(field)),
                    "{kind} {field}"
                );
                let kind_of = kind_of.as_str().unwrap();
                let plain = kind_of.strip_suffix('?').unwrap_or(kind_of);
                let known = ["text", "int", "count", "bool", "digest", "texts"].contains(&plain)
                    || plain
                        .strip_prefix("set:")
                        .is_some_and(|set| sets.contains_key(set));
                assert!(known, "{kind} {field}: {kind_of}");
            }
        }
        for (name, set) in sets {
            assert!(
                set.as_array()
                    .is_some_and(|set| set.iter().all(Value::is_string)),
                "{name}"
            );
        }
    }

    #[test]
    fn an_event_follows_the_profile_or_is_told_why_not() {
        let digest = "0".repeat(64);
        let good = json!({"actor": "a", "class": "tool", "fallback": null, "manifest": digest, "on_stop": "halt", "reads_untrusted": false});
        assert_eq!(follows("actor_started", &fields(good.clone())), Ok(()));
        let changed = |field: &str, value: Value| {
            let mut event = fields(good.clone());
            if value == json!("-") {
                event.remove(field);
            } else {
                event.insert(field.into(), value);
            }
            follows("actor_started", &event).unwrap_err()
        };
        for (field, value, why) in [
            ("actor", json!(7), "\"actor\" is not text"),
            ("actor", json!(null), "\"actor\" is not text"),
            ("actor", json!("-"), "\"actor\" is not there"),
            ("class", json!("model"), "\"class\" is not set:class"),
            ("class", json!(["tool"]), "\"class\" is not set:class"),
            ("fallback", json!(false), "\"fallback\" is not text?"),
            (
                "manifest",
                json!("0".repeat(63)),
                "\"manifest\" is not digest",
            ),
            (
                "manifest",
                json!("0".repeat(65)),
                "\"manifest\" is not digest",
            ),
            (
                "manifest",
                json!("A".repeat(64)),
                "\"manifest\" is not digest",
            ),
            (
                "manifest",
                json!("g".repeat(64)),
                "\"manifest\" is not digest",
            ),
            ("on_stop", json!("pause"), "\"on_stop\" is not set:on_stop"),
            (
                "reads_untrusted",
                json!(0),
                "\"reads_untrusted\" is not bool",
            ),
            ("more", json!(1), "no field \"more\""),
        ] {
            let error = changed(field, value.clone());
            assert!(error.contains(why), "{field} {value}: {error}");
        }
        assert!(follows("actor_begun", &fields(good))
            .unwrap_err()
            .contains("no event"));
        // Whole numbers, lists of text, and what may be left out or be null.
        let read = json!({"actor": "a", "age_ns": null, "area": "n", "key": "k", "labels": [], "present": false});
        assert_eq!(follows("board_read", &fields(read.clone())), Ok(()));
        for (field, value) in [
            ("age_ns", json!(1.5)),
            ("age_ns", json!("1")),
            ("labels", json!(["a", 1])),
            ("labels", json!("a")),
        ] {
            let mut event = fields(read.clone());
            event.insert(field.into(), value);
            assert!(follows("board_read", &event).is_err(), "{field}");
        }
        let effect =
            json!({"actor": "a", "cause": "c", "rule": null, "state": "paused", "was": "running"});
        assert_eq!(follows("stop_effect", &fields(effect.clone())), Ok(()));
        for to in [json!(null), json!("b")] {
            let mut event = fields(effect.clone());
            event.insert("to".into(), to);
            assert_eq!(follows("stop_effect", &event), Ok(()));
        }
    }

    #[test]
    fn a_body_is_held_against_the_profile_it_names() {
        let body = |value: Value| look(value.to_string().as_bytes());
        let ended = json!({"ended_with_it": [], "how": "done", "run": 1});
        let good = json!({"kind": "run_ended", "fields": ended, "profile": name()});
        assert_eq!(body(good.clone()), Look::Follows);
        let with = |key: &str, value: Value| {
            let mut changed = good.clone();
            changed[key] = value;
            changed
        };
        assert_eq!(body(with("clock_ns", json!(-5))), Look::Follows);
        // Written otherwise than a run writes it: a name twice, names out of order, space between.
        let text = good.to_string();
        for other in [
            text.replacen("{\"fields\"", "{\"kind\":\"note\",\"fields\"", 1),
            text.replacen("\"run\":1", "\"run\":\"x\",\"run\":1", 1),
            text.replacen(",\"profile\"", ",\"profile\":\"other/1\",\"profile\"", 1),
            text.replacen("{\"fields\"", "{ \"fields\"", 1),
            text.clone() + "\n",
            format!(
                "{{\"profile\":{:?},\"kind\":\"run_ended\",\"fields\":{ended}}}",
                name()
            ),
        ] {
            assert_ne!(other, text);
            assert!(matches!(look(other.as_bytes()), Look::Not(_)), "{other}");
        }
        // What does not name the profile is not read against it, however it is written.
        assert_eq!(look((text.clone() + "x").as_bytes()), Look::Unnamed);
        // A count is not below zero.
        let below = json!({"ended_with_it": [], "how": "done", "run": -1});
        assert!(matches!(body(with("fields", below)), Look::Not(_)));
        assert_eq!(
            body(json!({"kind": "run_ended", "fields": ended})),
            Look::Unnamed
        );
        assert_eq!(look(b"not json"), Look::Unnamed);
        assert_eq!(look(b"[]"), Look::Unnamed);
        assert_eq!(
            body(with("profile", json!("pscript-events/7"))),
            Look::Other("pscript-events/7".into())
        );
        assert_eq!(
            body(with("profile", json!("other/0"))),
            Look::Other("other/0".into())
        );
        for changed in [
            with("profile", json!(0)),
            with("more", json!(1)),
            with("clock_ns", json!("5")),
            with("clock_ns", json!(1.5)),
            with("kind", json!(7)),
            with("kind", json!("run_over")),
            with("fields", json!([])),
            with("fields", json!({"how": "done", "run": 1})),
            with(
                "fields",
                json!({"ended_with_it": [], "how": "done", "run": "1"}),
            ),
        ] {
            assert!(matches!(body(changed.clone()), Look::Not(_)), "{changed}");
        }
    }
}
