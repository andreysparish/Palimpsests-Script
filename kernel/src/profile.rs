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
//! change to what an event says is a new version. It is kept as it was,
//! in `profile/pscript-events-1.json`, and a journal whose events name it
//! is held against it. The file a run writes under now is the one being
//! worked on, and is not fixed until the next release. Version 0 was what
//! was written before the first release and was not fixed: this program
//! does not have it.

use std::sync::OnceLock;

use serde_json::{Map, Value};

/// The profile's files, as they were when this program was built: the one
/// a run writes under first, then the versions fixed before it.
const TEXTS: [&str; 2] = [
    include_str!("../../profile/pscript-events.json"),
    include_str!("../../profile/pscript-events-1.json"),
];

/// The profiles this program has, each with the name events give it, read once.
fn profiles() -> &'static [(String, Value)] {
    static READ: OnceLock<Vec<(String, Value)>> = OnceLock::new();
    READ.get_or_init(|| {
        TEXTS
            .iter()
            .map(|text| {
                let profile: Value = serde_json::from_str(text).unwrap_or(Value::Null);
                // One that is not fixed yet says so in its name: a journal of
                // a build between releases is not taken for one of a release.
                let name = format!(
                    "{}/{}{}",
                    profile["profile"].as_str().unwrap_or("?"),
                    profile["version"].as_u64().unwrap_or(u64::MAX),
                    if profile["fixed"] == Value::Bool(false) {
                        "-dev"
                    } else {
                        ""
                    }
                );
                (name, profile)
            })
            .collect()
    })
}

/// The profile a run writes under.
fn profile() -> &'static Value {
    &profiles()[0].1
}

/// What events written by this program say their profile is.
pub fn name() -> &'static str {
    &profiles()[0].0
}

/// The names of the profiles a journal can be held against: the one a run
/// writes under, and those fixed before it.
pub fn known() -> Vec<&'static str> {
    let mut names: Vec<&str> = profiles().iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    names
}

/// Whether a value is what a type of a profile says.
fn is(profile: &Value, value: &Value, kind: &str) -> bool {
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
            Some(set) => profile["sets"][set]
                .as_array()
                .is_some_and(|set| value.is_string() && set.contains(value)),
            None => false,
        },
    }
}

/// Whether an event is one the profile has, and says what the profile says
/// such an event says: every field it must have, none it does not know.
pub fn follows(kind: &str, fields: &Map<String, Value>) -> Result<(), String> {
    follows_in(profile(), kind, fields)
}

/// The same, of one of the profiles this program has.
fn follows_in(profile: &Value, kind: &str, fields: &Map<String, Value>) -> Result<(), String> {
    let Some(event) = profile["events"].get(kind) else {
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
        if !is(profile, value, kind_of) {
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
    /// It names a profile this program has, and says what that says.
    Follows,
    /// It names a profile this program has, and does not follow it: why.
    Not(String),
}

/// Hold the body of an `EVENT` record against the profile it names.
pub fn look(body: &[u8]) -> Look {
    let Ok(Value::Object(table)) = serde_json::from_slice::<Value>(body) else {
        return Look::Unnamed;
    };
    let as_written = serde_json::to_vec(&table).is_ok_and(|written| written == body);
    let body = table;
    let named = match body.get("profile") {
        None => return Look::Unnamed,
        Some(Value::String(named)) => named,
        Some(_) => return Look::Not("\"profile\" is not text".into()),
    };
    // A run writes a body one way: every name once, in order, nothing
    // between. A body that reads the same and is written otherwise could
    // be read otherwise by another reader: so this is asked of every body
    // that names a profile, also one this program does not have.
    if !as_written {
        return Look::Not("the body is not written as a run writes one".into());
    }
    // By the whole name, as it is written.
    let Some((_, profile)) = profiles().iter().find(|(name, _)| name == named) else {
        return Look::Other(named.clone());
    };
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
        (Some(Value::String(kind)), Some(Value::Object(fields))) => {
            match follows_in(profile, kind, fields) {
                Ok(()) => Look::Follows,
                Err(why) => Look::Not(why),
            }
        }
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
        assert_eq!(name(), "pscript-events/2-dev");
        assert_eq!(known(), ["pscript-events/1", "pscript-events/2-dev"]);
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

    /// Version 1 is the file that was fixed with release 0.1.0, byte for
    /// byte, and an event that names it is held against it and not against
    /// what is being worked on.
    #[test]
    fn version_1_is_as_it_was_fixed_and_is_what_its_events_are_held_against() {
        use sha2::{Digest, Sha256};
        let fixed = crate::canon::hex(&Sha256::digest(TEXTS[1].as_bytes()));
        assert_eq!(
            fixed,
            "3ff085adfe57f6abffce6e40a62f1bffd519c608a2bc13b5cb40b06515ed9ce1"
        );
        assert_eq!(profiles()[1].0, "pscript-events/1");
        let body = |profile: &str, kind: &str, fields: Value| {
            serde_json::to_vec(
                &json!({"clock_ns": 1, "fields": fields, "kind": kind, "profile": profile}),
            )
            .unwrap()
        };
        let ended = json!({"ended_with_it": [], "how": "done", "run": 1});
        let now = name();
        for profile in ["pscript-events/1", now] {
            assert_eq!(
                look(&body(profile, "run_ended", ended.clone())),
                Look::Follows
            );
        }
        // An event version 1 does not have, said to be of version 1.
        let dropped = json!({"actor": "a", "digest": "0".repeat(64)});
        assert_eq!(
            look(&body(now, "thing_dropped", dropped.clone())),
            Look::Follows
        );
        assert!(matches!(
            look(&body("pscript-events/1", "thing_dropped", dropped)),
            Look::Not(_)
        ));
        // And what version 1 does not let a refusal say.
        let denied = json!({"actor": "a", "reason": "r", "what": "file", "name": "a.txt"});
        assert_eq!(look(&body(now, "denied", denied.clone())), Look::Follows);
        assert!(matches!(
            look(&body("pscript-events/1", "denied", denied)),
            Look::Not(_)
        ));
        // A name is taken whole: what is near one this program has is another. Version 2 by
        // its fixed name is not had either, while it is not fixed.
        let others = [
            "pscript-events/0",
            "pscript-events/2",
            "pscript-events/3",
            "pscript-events",
            "other/1",
            "pscript-events/01",
            "pscript-events/1 ",
            " pscript-events/1",
            "PSCRIPT-EVENTS/1",
            "pscript-events/1.0",
            "pscript-events/2-dev/1",
            "pscript-events/10",
            "pscript-events/2-DEV",
            "",
        ];
        for other in others {
            assert_eq!(
                look(&body(other, "run_ended", ended.clone())),
                Look::Other(other.into())
            );
        }
        // A body that is not written as a run writes one is told, whatever profile it names.
        let twice = br#"{"clock_ns":1,"fields":{},"kind":"run_ended","profile":"pscript-events/2-dev","profile":"pscript-events/9"}"#;
        assert!(matches!(look(twice), Look::Not(_)));
        let spaced = br#"{"fields": {}, "kind": "x", "profile": "pscript-events/9"}"#;
        assert!(matches!(look(spaced), Look::Not(_)));
    }
}
