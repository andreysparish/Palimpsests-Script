//! Run a script of kernel calls and report what happened.
//!
//! A script is plain data: a policy, the actor manifests, and a list of
//! calls, each with the time at which it is made. Running one gives the
//! outcome of every call, the journal, and the final states. The Python
//! reference kernel has the same runner; for the same script the two must
//! give the same result.
//!
//! Time moves only between calls: every clock reading inside one call
//! returns that call's time.

use std::cell::Cell;
use std::rc::Rc;

use serde_json::{json, Map, Value};

use crate::error::Error;
use crate::journal::MemoryJournal;
use crate::kernel::Kernel;
use crate::model::{parse_manifest, Message};
use crate::policy::{check, parse_policy, StopLevel};

type Outcome = Result<Value, Error>;

/// One kind of value a call may carry.
#[derive(Clone, Copy)]
enum Kind {
    Text,
    /// A whole number from zero up.
    Id,
    Table,
    Flag,
    Texts,
    Any,
}

use Kind::{Any, Flag, Id, Table, Text, Texts};

type Shape = (
    &'static [(&'static str, Kind)],
    &'static [(&'static str, Kind)],
);

/// What each call takes: the names that must be there, then the ones that may be.
fn shape(name: &str) -> Option<Shape> {
    Some(match name {
        "start" | "watchdog_reset" => (&[], &[]),
        "send" => (
            &[
                ("from", Text),
                ("to", Text),
                ("schema", Text),
                ("body", Table),
            ],
            &[("labels", Texts)],
        ),
        "recv" | "bad_request" | "step" => (&[("actor", Text)], &[]),
        "put" => (
            &[
                ("actor", Text),
                ("digest", Text),
                ("type", Text),
                ("size", Id),
            ],
            &[],
        ),
        "ask_put" => (&[("actor", Text), ("type", Text)], &[]),
        "kept" => (
            &[
                ("actor", Text),
                ("digest", Text),
                ("type", Text),
                ("size", Id),
            ],
            &[],
        ),
        "drop" => (&[("actor", Text), ("digest", Text)], &[]),
        "arrive" => (
            &[
                ("name", Text),
                ("digest", Text),
                ("type", Text),
                ("size", Id),
            ],
            &[],
        ),
        "arrive_made" => (
            &[
                ("name", Text),
                ("digest", Text),
                ("type", Text),
                ("size", Id),
                ("from", Text),
                ("from_type", Text),
                ("from_size", Id),
            ],
            &[],
        ),
        "refuse_file" => (&[("name", Text), ("type", Text), ("reason", Text)], &[]),
        "emit" => (&[("actor", Text), ("name", Text), ("digest", Text)], &[]),
        "refuse_thing" => (&[("actor", Text), ("reason", Text)], &[]),
        "approve" | "reject" => (&[("hold", Id), ("operator", Text)], &[]),
        "vouch" => (&[("hold", Id), ("operator", Text), ("labels", Texts)], &[]),
        "replace" => (&[("hold", Id), ("operator", Text), ("body", Table)], &[]),
        "board_patch" => (&[("actor", Text), ("area", Text), ("patch", Table)], &[]),
        "board_read" => (&[("actor", Text), ("area", Text)], &[("key", Text)]),
        "tool_call" => (&[("actor", Text), ("tool", Text), ("args", Table)], &[]),
        "tool_result" => (&[("actor", Text), ("call", Id), ("result", Any)], &[]),
        "search" => (
            &[("actor", Text), ("collection", Text), ("query", Text)],
            &[],
        ),
        "search_answer" => (&[("ask", Id), ("passages", Any)], &[]),
        "search_fail" => (&[("ask", Id), ("reason", Text)], &[]),
        "query" => (
            &[
                ("actor", Text),
                ("source", Text),
                ("query", Text),
                ("params", Table),
            ],
            &[],
        ),
        "query_free" => (&[("actor", Text), ("source", Text), ("sql", Text)], &[]),
        "query_answer" => (&[("ask", Id), ("answer", Any)], &[]),
        "query_fail" => (&[("ask", Id), ("reason", Text)], &[]),
        "request_stop" => (
            &[("by", Text), ("target", Text), ("level", Text)],
            &[("why", Text)],
        ),
        "operator_stop" => (
            &[("operator", Text), ("target", Text), ("level", Text)],
            &[("why", Text)],
        ),
        "operator_resume" => (&[("operator", Text), ("target", Text)], &[]),
        "name_model" => (
            &[
                ("actor", Text),
                ("name", Text),
                ("digest", Text),
                ("size", Id),
                ("checked", Text),
            ],
            &[("from", Text)],
        ),
        "actor_exit" => (&[("actor", Text), ("reason", Text)], &[]),
        "signal" => (&[("actor", Text), ("signal", Text)], &[("detail", Text)]),
        "full_stop" | "watchdog_stop" => (&[("operator", Text)], &[("via", Text)]),
        "reset_full_stop" | "recover_journal" => (&[("operator", Text)], &[]),
        "end_run" => (&[("how", Text)], &[]),
        "journal" => (
            &[],
            &[
                ("broken", Flag),
                ("fail_kind", Text),
                ("fail_keep", Flag),
                ("fail_give", Flag),
                ("fail_leave", Flag),
                ("fail_left", Flag),
                ("no_leave", Flag),
            ],
        ),
        _ => return None,
    })
}

fn is(kind: Kind, value: &Value) -> bool {
    match kind {
        Text => value.is_string(),
        Id => whole(value).is_some_and(|id| id >= 0),
        Table => value.is_object(),
        Flag => value.is_boolean(),
        Texts => value
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string)),
        Any => true,
    }
}

/// A whole number that fits 64 bits, written as one: not a fraction, not a flag.
fn whole(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) if !number.is_f64() => number.as_i64(),
        _ => None,
    }
}

/// Refuse a call that is not written the way its kind is written.
///
/// A runner that guessed at a mistyped argument would make two kernels look
/// different, or the same, for reasons that have nothing to do with them.
fn shaped(op: &Value) -> Result<&str, Error> {
    let wrong = |what: &str| Error::Script(format!("the call is not well written: {what}"));
    let name = op
        .get("op")
        .and_then(Value::as_str)
        .ok_or_else(|| wrong("op"))?;
    let (needed, optional) = shape(name).ok_or_else(|| wrong("op"))?;
    for (key, kind) in needed {
        if !op.get(key).is_some_and(|value| is(*kind, value)) {
            return Err(wrong(key));
        }
    }
    for (key, kind) in optional {
        if op.get(key).is_some_and(|value| !is(*kind, value)) {
            return Err(wrong(key));
        }
    }
    if needed.iter().any(|(key, _)| *key == "level") {
        level(op)?;
    }
    Ok(name)
}

fn missing(key: &str) -> Error {
    Error::Script(format!("the call needs `{key}`"))
}

fn text<'a>(op: &'a Value, key: &str) -> Result<&'a str, Error> {
    op.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| missing(key))
}

fn text_or<'a>(op: &'a Value, key: &str, default: &'a str) -> &'a str {
    op.get(key).and_then(Value::as_str).unwrap_or(default)
}

fn table<'a>(op: &'a Value, key: &str) -> Result<&'a Map<String, Value>, Error> {
    op.get(key)
        .and_then(Value::as_object)
        .ok_or_else(|| missing(key))
}

fn id(op: &Value, key: &str) -> Result<i64, Error> {
    op.get(key).and_then(whole).ok_or_else(|| missing(key))
}

fn level(op: &Value) -> Result<StopLevel, Error> {
    StopLevel::parse(text(op, "level")?).ok_or_else(|| Error::Script("unknown stop level".into()))
}

fn call(kernel: &mut Kernel<MemoryJournal>, op: &Value) -> Outcome {
    let done = |_: ()| Value::Null;
    match shaped(op)? {
        "start" => kernel.start().map(done),
        "send" => {
            let labels = match op.get("labels") {
                None => Default::default(),
                Some(Value::Array(items)) => items
                    .iter()
                    .map(|item| item.as_str().map(str::to_string))
                    .collect::<Option<_>>()
                    .ok_or_else(|| missing("labels"))?,
                Some(_) => return Err(missing("labels")),
            };
            let message = Message {
                sender: text(op, "from")?.to_string(),
                to: text(op, "to")?.to_string(),
                schema: text(op, "schema")?.to_string(),
                body: table(op, "body")?.clone(),
                labels,
            };
            kernel.send(message).map(|hold| json!(hold))
        }
        "recv" => kernel
            .recv(text(op, "actor")?)
            .map(|message| match message {
                None => Value::Null,
                Some(message) => {
                    json!({"from": message.sender, "body": message.body, "labels": message.labels})
                }
            }),
        "bad_request" => Err(kernel.refuse_call(text(op, "actor")?)),
        "step" => kernel.step(text(op, "actor")?).map(|()| Value::Null),
        "put" => kernel
            .put(
                text(op, "actor")?,
                text(op, "digest")?,
                text(op, "type")?,
                id(op, "size")?,
            )
            .map(done),
        "ask_put" => kernel
            .ask_put(text(op, "actor")?, text(op, "type")?)
            .map(|most| json!(most)),
        "kept" => kernel
            .kept(
                text(op, "actor")?,
                text(op, "digest")?,
                text(op, "type")?,
                id(op, "size")?,
            )
            .map(done),
        "drop" => kernel
            .drop_thing(text(op, "actor")?, text(op, "digest")?)
            .map(done),
        "arrive" => kernel
            .arrive(
                text(op, "name")?,
                text(op, "digest")?,
                text(op, "type")?,
                id(op, "size")?,
            )
            .map(|to| json!(to)),
        "arrive_made" => kernel
            .arrive_made(
                text(op, "name")?,
                text(op, "digest")?,
                text(op, "type")?,
                id(op, "size")?,
                (
                    text(op, "from")?,
                    text(op, "from_type")?,
                    id(op, "from_size")?,
                ),
            )
            .map(|to| json!(to)),
        "refuse_file" => {
            Err(kernel.refuse_file(text(op, "name")?, text(op, "type")?, text(op, "reason")?))
        }
        "emit" => kernel
            .emit(text(op, "actor")?, text(op, "name")?, text(op, "digest")?)
            .map(|left| match left {
                crate::kernel::files::Left::As(written) => json!(written),
                crate::kernel::files::Left::Held(hold) => json!(hold),
            }),
        "refuse_thing" => Err(kernel.refuse_thing(text(op, "actor")?, text(op, "reason")?)),
        "approve" => kernel
            .approve(id(op, "hold")?, text(op, "operator")?)
            .map(done),
        "reject" => kernel
            .reject(id(op, "hold")?, text(op, "operator")?)
            .map(done),
        "vouch" => {
            let off: Vec<String> = (op.get("labels").and_then(Value::as_array))
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .ok_or_else(|| missing("labels"))?;
            kernel
                .vouch(id(op, "hold")?, text(op, "operator")?, &off)
                .map(done)
        }
        "replace" => kernel
            .replace(
                id(op, "hold")?,
                text(op, "operator")?,
                table(op, "body")?.clone(),
            )
            .map(done),
        "board_patch" => kernel
            .board_patch(
                text(op, "actor")?,
                text(op, "area")?,
                table(op, "patch")?.clone(),
            )
            .map(done),
        "board_read" => kernel
            .board_read(
                text(op, "actor")?,
                text(op, "area")?,
                text_or(op, "key", "value"),
            )
            .map(|entry| json!(entry.map(|(value, age)| json!([value, age])))),
        "tool_call" => kernel
            .tool_call(text(op, "actor")?, text(op, "tool")?, table(op, "args")?)
            .map(|call| json!(call)),
        "tool_result" => {
            let result = op.get("result").ok_or_else(|| missing("result"))?;
            kernel
                .tool_result(text(op, "actor")?, id(op, "call")?, result)
                .map(done)
        }
        "search" => kernel
            .search(
                text(op, "actor")?,
                text(op, "collection")?,
                text(op, "query")?,
            )
            .map(|ask| json!(ask)),
        "search_answer" => {
            let passages = op.get("passages").ok_or_else(|| missing("passages"))?;
            kernel
                .search_answer(id(op, "ask")?, passages)
                .map(|digest| json!(digest))
        }
        "search_fail" => kernel
            .search_fail(id(op, "ask")?, text(op, "reason")?)
            .map(done),
        "query" => kernel
            .query(
                text(op, "actor")?,
                text(op, "source")?,
                text(op, "query")?,
                table(op, "params")?,
            )
            .map(|ask| json!(ask)),
        "query_free" => kernel
            .query_free(text(op, "actor")?, text(op, "source")?, text(op, "sql")?)
            .map(|ask| json!(ask)),
        "query_answer" => {
            let answer = op.get("answer").ok_or_else(|| missing("answer"))?;
            kernel
                .query_answer(id(op, "ask")?, answer)
                .map(|digest| json!(digest))
        }
        "query_fail" => kernel
            .query_fail(id(op, "ask")?, text(op, "reason")?)
            .map(done),
        "request_stop" => kernel
            .request_stop(
                text(op, "by")?,
                text(op, "target")?,
                level(op)?,
                text_or(op, "why", ""),
            )
            .map(|stopped| json!(stopped)),
        "operator_stop" => kernel
            .operator_stop(
                text(op, "operator")?,
                text(op, "target")?,
                level(op)?,
                text_or(op, "why", ""),
            )
            .map(done),
        "operator_resume" => kernel
            .operator_resume(text(op, "operator")?, text(op, "target")?)
            .map(done),
        "name_model" => kernel
            .name_model(
                text(op, "actor")?,
                text(op, "name")?,
                text(op, "digest")?,
                id(op, "size")?,
                text(op, "checked")?,
                op.get("from").and_then(Value::as_str),
            )
            .map(done),
        "actor_exit" => kernel
            .actor_exit(text(op, "actor")?, text(op, "reason")?)
            .map(done),
        "signal" => kernel
            .signal(
                text(op, "actor")?,
                text(op, "signal")?,
                text_or(op, "detail", ""),
            )
            .map(done),
        "full_stop" => {
            kernel.full_stop(text(op, "operator")?, text_or(op, "via", "interface"));
            Ok(Value::Null)
        }
        "reset_full_stop" => kernel
            .reset_full_stop(text(op, "operator")?, None)
            .map(done),
        "recover_journal" => kernel
            .recover_journal(text(op, "operator")?, None)
            .map(done),
        "end_run" => kernel.end_run(text(op, "how")?).map(done),
        "journal" => {
            // Not a kernel call: sets how the journal behaves from here on.
            let journal = kernel.journal_mut();
            journal.broken = op.get("broken").and_then(Value::as_bool).unwrap_or(false);
            journal.fail_kind = op
                .get("fail_kind")
                .and_then(Value::as_str)
                .map(str::to_string);
            journal.fail_keep = op
                .get("fail_keep")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            journal.fail_give = op
                .get("fail_give")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            journal.fail_leave = op
                .get("fail_leave")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            journal.fail_left = op
                .get("fail_left")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            journal.no_leave = op.get("no_leave").and_then(Value::as_bool).unwrap_or(false);
            Ok(Value::Null)
        }
        "watchdog_stop" => {
            kernel.watchdog_full_stop(text(op, "operator")?, text_or(op, "via", "button"));
            Ok(Value::Null)
        }
        "watchdog_reset" => {
            kernel.watchdog_reset();
            Ok(Value::Null)
        }
        other => Err(Error::Script(format!("unknown op {other:?}"))),
    }
}

fn well_formed(script: &Value) -> bool {
    let list = |key| match script.get(key) {
        None => Some(&[][..]),
        Some(Value::Array(items)) => Some(items.as_slice()),
        Some(_) => None,
    };
    script.is_object()
        && list("actors").is_some()
        && list("ops").is_some_and(|ops| {
            ops.iter()
                .all(|op| op.is_object() && op.get("t").and_then(whole).is_some())
        })
}

/// Run one script. The result is plain data and can be compared as it is.
pub fn run_script(script: &Value) -> Value {
    if !well_formed(script) {
        return json!({"script": "invalid"});
    }
    let Ok(policy) = parse_policy(script.get("policy").unwrap_or(&Value::Null)) else {
        return json!({"policy": "invalid"});
    };
    let empty = Vec::new();
    let actors = script
        .get("actors")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let Ok(manifests) = actors
        .iter()
        .map(parse_manifest)
        .collect::<Result<Vec<_>, _>>()
    else {
        return json!({"actors": "invalid"});
    };
    let digest = policy.digest();
    let mut findings: Vec<&str> = check(&policy, &manifests)
        .iter()
        .map(|finding| finding.code)
        .collect();
    findings.sort_unstable();

    let now = Rc::new(Cell::new(0_i64));
    let clock = Rc::clone(&now);
    let journal = MemoryJournal::default();
    let Ok(mut kernel) = Kernel::new(policy, manifests, journal, Box::new(move || clock.get()))
    else {
        return json!({"actors": "invalid"});
    };
    let mut outcomes = Vec::new();
    for op in script
        .get("ops")
        .and_then(Value::as_array)
        .unwrap_or(&empty)
    {
        now.set(op.get("t").and_then(whole).unwrap_or(0));
        outcomes.push(match call(&mut kernel, op) {
            Ok(value) => json!({"r": "ok", "v": value}),
            Err(error) => json!({"r": error.name()}),
        });
    }
    let events: Vec<Value> = kernel
        .journal()
        .events
        .iter()
        .map(|event| event.to_value())
        .collect();
    let states: Map<String, Value> = kernel
        .states()
        .map(|(actor, state)| (actor.to_string(), json!(state.name())))
        .collect();
    // What the journal was given to keep, by its digest: the digests alone.
    let kept: Vec<&String> = kernel.journal().kept.keys().collect();
    json!({
        "policy": digest,
        "findings": findings,
        "outcomes": outcomes,
        "events": events,
        "kept": kept,
        "states": states,
        "system": kernel.system().name(),
    })
}

/// How deep a file of scripts may nest, counting the list of scripts as one.
pub const MAX_FILE_DEPTH: usize = 100;

/// Past this a number is refused, well before the edge where two readers of
/// decimal text could round to different sides of the largest float.
const LARGEST: f64 = 1e300;

fn readable(value: &Value, depth: usize) -> Result<(), String> {
    if depth > MAX_FILE_DEPTH {
        return Err("nested too deeply".into());
    }
    match value {
        Value::Number(number) => match number.as_f64() {
            Some(zero) if number.is_f64() && zero == 0.0 && zero.is_sign_negative() => {
                Err("-0 is not a number every reader agrees on".into())
            }
            Some(large) if number.is_f64() && large.abs() > LARGEST => {
                Err("a number out of range".into())
            }
            _ => Ok(()),
        },
        Value::Array(items) => items.iter().try_for_each(|item| readable(item, depth + 1)),
        Value::Object(map) => map.values().try_for_each(|item| readable(item, depth + 1)),
        _ => Ok(()),
    }
}

/// A value read from text, refusing a table that gives a key twice: readers
/// differ on which of the two they keep.
struct Strict(Value);

impl<'de> serde::Deserialize<'de> for Strict {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Reading;

        impl<'de> serde::de::Visitor<'de> for Reading {
            type Value = Value;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON value")
            }

            fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
                Ok(Value::Bool(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
                Ok(value.into())
            }

            fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
                Ok(value.into())
            }

            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Value, E> {
                serde_json::Number::from_f64(value)
                    .map(Value::Number)
                    .ok_or_else(|| E::custom("a number out of range"))
            }

            fn visit_str<E>(self, value: &str) -> Result<Value, E> {
                Ok(Value::String(value.to_string()))
            }

            fn visit_unit<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Value, A::Error> {
                let mut items = Vec::new();
                while let Some(Strict(item)) = seq.next_element()? {
                    items.push(item);
                }
                Ok(Value::Array(items))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Value, A::Error> {
                let mut table = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    let Strict(item) = map.next_value()?;
                    if table.insert(key, item).is_some() {
                        return Err(serde::de::Error::custom("a key given twice in one table"));
                    }
                }
                Ok(Value::Object(table))
            }
        }

        from.deserialize_any(Reading).map(Strict)
    }
}

/// Read a file of scripts: a JSON list. Says why for a file no kernel should run.
///
/// Refused here, so that every reader refuses the same files: zero with a
/// minus sign, numbers out of range, NaN and the infinities, text that is
/// not valid Unicode, a key given twice in one table, and nesting deeper
/// than `MAX_FILE_DEPTH`.
pub fn load_scripts(text: &str) -> Result<Vec<Value>, String> {
    let Strict(value) = serde_json::from_str(text).map_err(|error| error.to_string())?;
    readable(&value, 1)?;
    match value {
        Value::Array(scripts) => Ok(scripts),
        _ => Err("expected a list of scripts".into()),
    }
}
