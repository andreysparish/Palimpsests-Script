//! The kernel against the reference: every script in the shared vectors must
//! come out exactly as the Python reference kernel wrote it down.

use std::fs;
use std::path::Path;

use pscript_kernel::script::{load_scripts, run_script};
use serde_json::{json, Value};

/// Everything in the vector files, as one table.
fn vectors() -> Value {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vectors");
    let mut names: Vec<_> = fs::read_dir(&folder)
        .expect("vectors/ is part of the repository")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            name.starts_with("kernel-") && name.ends_with(".json")
        })
        .collect();
    names.sort();
    assert!(
        !names.is_empty(),
        "the vector files are made, not kept: run `python tools/gen_vectors.py --files` first"
    );
    let mut all = serde_json::Map::new();
    // What is spread over several files, in order.
    let (mut scripts, mut checks, mut malformed) = (Vec::new(), Vec::new(), Vec::new());
    for path in names {
        let text = fs::read_to_string(&path).expect("a vector file can be read");
        let Value::Object(part) = serde_json::from_str(&text).expect("a vector file is JSON")
        else {
            panic!("{} is not a table", path.display());
        };
        for (key, value) in part {
            if key == "scripts" {
                scripts.extend(value.as_array().cloned().unwrap_or_default());
            } else if key == "checks" {
                checks.extend(value.as_array().cloned().unwrap_or_default());
            } else if key == "malformed" {
                malformed.extend(value.as_array().cloned().unwrap_or_default());
            } else {
                all.insert(key, value);
            }
        }
    }
    // Each of the lists that are spread has something in every file of it that was read: a
    // list with nothing in it would hold nothing, and pass.
    assert!(
        checks.len() >= 20 && malformed.len() >= 100,
        "the vectors look truncated"
    );
    all.insert("scripts".into(), Value::Array(scripts));
    all.insert("checks".into(), Value::Array(checks));
    all.insert("malformed".into(), Value::Array(malformed));
    Value::Object(all)
}

fn list<'a>(vectors: &'a Value, key: &str) -> &'a Vec<Value> {
    vectors[key]
        .as_array()
        .unwrap_or_else(|| panic!("the vectors have no list `{key}`"))
}

/// Say where two results part, so a failure reads as a place and not as two walls of JSON.
fn first_difference(name: &str, got: &Value, want: &Value) -> Option<String> {
    for key in ["policy", "findings", "system", "states"] {
        if got[key] != want[key] {
            return Some(format!(
                "{name}: `{key}` is {} but the reference has {}",
                got[key], want[key]
            ));
        }
    }
    for key in ["outcomes", "events"] {
        let (got, want) = (got[key].as_array()?, want[key].as_array()?);
        for (i, (g, w)) in got.iter().zip(want).enumerate() {
            if g != w {
                return Some(format!(
                    "{name}: {key}[{i}] is\n  {g}\nbut the reference has\n  {w}"
                ));
            }
        }
        if got.len() != want.len() {
            return Some(format!(
                "{name}: {} {key}, the reference has {}",
                got.len(),
                want.len()
            ));
        }
    }
    (got != want).then(|| format!("{name}: results differ"))
}

#[test]
fn every_script_matches_the_reference() {
    let vectors = vectors();
    assert_eq!(vectors["format"], 1);
    let scripts = list(&vectors, "scripts");
    assert!(scripts.len() >= 20, "the vectors look truncated");
    let mut events = 0;
    for script in scripts {
        let name = script["name"].as_str().unwrap_or("?");
        let got = run_script(script);
        if let Some(difference) = first_difference(name, &got, &script["expect"]) {
            panic!("{difference}");
        }
        events += got["events"].as_array().map_or(0, Vec::len);
    }
    assert!(events > 300, "the scripts wrote only {events} events");
}

#[test]
fn the_check_finds_what_the_reference_finds() {
    let vectors = vectors();
    for item in list(&vectors, "checks") {
        let got = run_script(item);
        let want = &item["expect"];
        assert_eq!(
            got["policy"], want["policy"],
            "{}: policy digest",
            item["name"]
        );
        assert_eq!(
            got["findings"], want["findings"],
            "{}: findings",
            item["name"]
        );
    }
}

#[test]
fn malformed_policies_are_refused() {
    let vectors = vectors();
    for policy in list(&vectors, "malformed") {
        let got = run_script(&json!({"policy": policy, "actors": [], "ops": []}));
        assert_eq!(got, json!({"policy": "invalid"}), "accepted {policy}");
    }
}

#[test]
fn malformed_actors_are_refused() {
    let vectors = vectors();
    for actors in list(&vectors, "malformed_actors") {
        let got = run_script(&json!({"policy": {"version": 1}, "actors": actors, "ops": []}));
        assert_eq!(got, json!({"actors": "invalid"}), "accepted {actors}");
    }
}

#[test]
fn what_is_not_a_script_is_refused() {
    let vectors = vectors();
    for script in list(&vectors, "malformed_scripts") {
        assert_eq!(
            run_script(script),
            json!({"script": "invalid"}),
            "ran {script}"
        );
    }
}

#[test]
fn a_file_of_scripts_is_read_as_the_reference_reads_it() {
    let vectors = vectors();
    for text in list(&vectors, "unreadable") {
        let text = text.as_str().expect("a file is given as its text");
        assert!(
            load_scripts(text).is_err(),
            "read {}",
            &text[..text.len().min(60)]
        );
    }
    for text in list(&vectors, "readable") {
        let text = text.as_str().expect("a file is given as its text");
        assert!(
            load_scripts(text).is_ok(),
            "refused {}",
            &text[..text.len().min(60)]
        );
    }
}

/// What the reference wrote in every script is what the profile of events
/// says such events say: the profile built into this program, and read by it.
#[test]
fn every_event_of_the_vectors_follows_the_profile() {
    let vectors = vectors();
    let mut read = 0;
    for script in list(&vectors, "scripts") {
        for event in script["expect"]["events"].as_array().unwrap() {
            let mut fields = event.as_object().unwrap().clone();
            let kind = fields.remove("kind").unwrap();
            // Its place and its time are the record's, not the event's.
            fields.remove("seq");
            fields.remove("ts_ns");
            let followed = pscript_kernel::profile::follows(kind.as_str().unwrap(), &fields);
            assert_eq!(followed, Ok(()), "{}: {event}", script["name"]);
            read += 1;
        }
    }
    assert!(read > 1000, "the vectors look truncated");
}
