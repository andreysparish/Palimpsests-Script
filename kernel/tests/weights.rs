//! The models' files of a run: held to what the description says of them before it begins,
//! and named on its record.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use pscript_kernel::pala::verify_file;
use pscript_kernel::weights::sha256_of;
use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

/// An empty directory for one test.
fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-named-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

/// A model's file with these bytes, and what a description says of it as it is now.
fn model(dir: &Path, name: &str, bytes: &[u8]) -> Value {
    let file = dir.join(name);
    fs::write(&file, bytes).unwrap();
    said_of(&file)
}

fn said_of(file: &Path) -> Value {
    let about = fs::metadata(file).unwrap();
    let written = about
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap();
    json!({
        "file": file,
        "sha256": sha256_of(file, || {}).unwrap(),
        "bytes": about.len(),
        "modified_ns": written.as_nanos() as u64,
    })
}

/// A run of two actors that do one thing each and end; `change` has the last word on its
/// description.
fn described(dir: &Path, change: impl FnOnce(&mut Value)) -> PathBuf {
    let actor = |id: &str, steps: Value| {
        let steps_file = dir.join(format!("{id}.steps.json"));
        fs::write(&steps_file, steps.to_string()).unwrap();
        let mut manifest = json!({"actor": {"id": id, "class": "deliberative"}});
        match id {
            "planner" => manifest["ports"] = json!({"out": {"tasks": "task/1"}}),
            _ => manifest["ports"] = json!({"in": {"tasks": "task/1"}}),
        }
        json!({
            "manifest": manifest,
            "program": STUB,
            "args": [steps_file, dir.join(format!("{id}.answers.json"))],
        })
    };
    let send = json!({"op": "send", "to": "worker", "schema": "task/1", "body": {"text": "go"}});
    let mut run = json!({
        "policy": {
            "version": 1,
            "schema": {"task/1": {"text": "str"}},
            "allow": {"message": [{"from": "planner", "to": "worker", "schema": "task/1"}]},
        },
        "actors": [
            actor("planner", json!([send])),
            actor("worker", json!([{"stub": "until", "request": {"op": "recv"}}])),
        ],
        "journal": "journal.pala",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
        // These tests are of the run; confinement has tests of its own.
        "confine": "none",
    });
    change(&mut run);
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    file
}

fn run(file: &Path) -> (String, Option<i32>) {
    let done = Command::new(RUN).arg(file).output().unwrap();
    (String::from_utf8(done.stdout).unwrap(), done.status.code())
}

/// The lines of what a run said that begin with this.
fn lines<'a>(said: &'a str, with: &str) -> Vec<&'a str> {
    said.lines().filter(|line| line.starts_with(with)).collect()
}

#[test]
fn the_models_of_a_run_are_named_on_its_record_before_anything_is_asked_of_an_actor() {
    let dir = dir("named");
    let toy = model(&dir, "toy-q4.gguf", b"GGUF and what follows");
    let mut eye = model(&dir, "mmproj.gguf", b"GGUF of another kind");
    eye["from"] = json!("https://models.example.org/org/toy/mmproj.gguf");
    let tiny = model(&dir, "ggml-tiny.bin", b"lmgg");
    let file = described(&dir, |run| {
        run["actors"][0]["models"] = json!([tiny]);
        run["actors"][1]["models"] = json!([toy, eye]);
    });
    let (said, code) = run(&file);
    assert_eq!(code, Some(0), "{said}");
    let named = lines(&said, "model_named ");
    let sha = |one: &Value| one["sha256"].as_str().unwrap().to_string();
    assert_eq!(
        named,
        [
            format!(
                "model_named {{\"actor\":\"planner\",\"checked\":\"size-and-date\",\"digest\":\"{}\",\"from\":null,\"name\":\"ggml-tiny.bin\",\"size\":4}}",
                sha(&tiny)
            ),
            format!(
                "model_named {{\"actor\":\"worker\",\"checked\":\"size-and-date\",\"digest\":\"{}\",\"from\":null,\"name\":\"toy-q4.gguf\",\"size\":21}}",
                sha(&toy)
            ),
            format!(
                "model_named {{\"actor\":\"worker\",\"checked\":\"size-and-date\",\"digest\":\"{}\",\"from\":\"https://models.example.org/org/toy/mmproj.gguf\",\"name\":\"mmproj.gguf\",\"size\":20}}",
                sha(&eye)
            ),
        ],
        "{said}"
    );
    // After the actors are taken in, and before the first thing any of them does.
    let at = |what: &str| {
        said.find(what)
            .unwrap_or_else(|| panic!("no {what} in {said}"))
    };
    assert!(
        at("actor_started {\"actor\":\"worker\"") < at("model_named {"),
        "{said}"
    );
    assert!(
        said.rfind("model_named {").unwrap() < at("message {"),
        "{said}"
    );
    // No path is on the record: the name, and what the file is.
    assert!(
        !named
            .iter()
            .any(|line| line.contains(dir.to_str().unwrap())),
        "{said}"
    );
    // The journal is whole, and every event in it is one its profile knows.
    let journal = verify_file(dir.join("journal.pala")).unwrap();
    assert!(journal.chain_ok() && journal.whole());
    let verified = Command::new(RUN)
        .arg("--verify")
        .arg(dir.join("journal.pala"))
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&verified.stdout).into_owned();
    assert!(verified.status.success(), "{report}");
    // Read whole when the run says so: the record says which was done.
    let file = described(&dir, |run| {
        run["actors"][1]["models"] = json!([toy]);
        run["check_models"] = json!("sha256");
    });
    let (said, code) = run(&file);
    assert_eq!(code, Some(0), "{said}");
    let named = lines(&said, "model_named ");
    assert!(
        named.len() == 1 && named[0].contains("\"checked\":\"sha256\""),
        "{said}"
    );
    assert_eq!(lines(&said, "reading the model's file ").len(), 1, "{said}");
    // A run that names none says nothing of models.
    let (said, code) = run(&described(&dir, |_| {}));
    assert!(code == Some(0) && !said.contains("model"), "{said}");
}

#[test]
fn a_run_does_not_begin_with_a_models_file_that_is_not_the_one_it_was_made_for() {
    let dir = dir("other");
    let toy = model(&dir, "toy.gguf", b"GGUF and what follows");
    let file = dir.join("toy.gguf");
    let refused = |said: &str, code: Option<i32>, why: &str| {
        let first = lines(said, "refused: ");
        assert!(
            first.len() == 1 && first[0].contains(why) && first[0].contains("\"worker\""),
            "{why}: {said}"
        );
        assert!(code.is_some_and(|code| code != 0), "{said}");
        // Nothing was started, and nothing is on any record.
        assert!(
            !said.contains("actor_started") && !said.contains("policy_loaded"),
            "{said}"
        );
        assert!(!dir.join("journal.pala").exists() && !dir.join("watch").join("running").exists());
    };
    let with = |check: &str| {
        let toy = toy.clone();
        let check = check.to_string();
        described(&dir, move |run| {
            run["actors"][1]["models"] = json!([toy]);
            run["check_models"] = json!(check);
        })
    };
    // Written since, with other bytes of the same length: by its date in the quick check,
    // by its SHA-256 when it is read whole.
    fs::write(&file, b"GGUF and what fellows").unwrap();
    // Its date is set on, and not waited for: a file system may keep dates by the second.
    let was = toy["modified_ns"].as_u64().unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_nanos(was) + Duration::from_secs(4))
        .unwrap();
    let (said, code) = run(&with("size-and-date"));
    refused(&said, code, "written since");
    let (said, code) = run(&with("sha256"));
    refused(&said, code, "has the SHA-256");
    // Given its old date back, the quick check takes it for the one, as it says it would;
    // read whole, it is not.
    let was = toy["modified_ns"].as_u64().unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_nanos(was))
        .unwrap();
    let (said, code) = run(&with("sha256"));
    refused(&said, code, "has the SHA-256");
    let (said, code) = run(&with("size-and-date"));
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(lines(&said, "model_named ").len(), 1, "{said}");
    fs::remove_file(dir.join("journal.pala")).unwrap();
    let _ = fs::remove_file(dir.join("journal.pala.head"));
    let _ = fs::remove_dir_all(dir.join("journal.pala.bodies"));
    // Another length, and not there at all.
    fs::write(&file, b"GGUF").unwrap();
    let (said, code) = run(&with("size-and-date"));
    refused(&said, code, "bytes long");
    fs::remove_file(&file).unwrap();
    let (said, code) = run(&with("sha256"));
    refused(&said, code, "cannot be looked at");
}

#[test]
fn a_description_that_says_its_models_amiss_is_refused() {
    let dir = dir("amiss");
    let toy = model(&dir, "toy.gguf", b"GGUF");
    for (change, why) in [
        (json!({"check_models": "by-eye"}), "\"check_models\" is"),
        (json!({"check_models": true}), "\"check_models\" is"),
        (
            json!({"models": "toy.gguf"}),
            "the actor \"worker\": \"models\" is a list",
        ),
        (
            json!({"models": [{"file": "toy.gguf"}]}),
            "the actor \"worker\": a model's file is said by",
        ),
        (
            json!({"models": [{"file": "toy.gguf", "sha256": "x", "bytes": 4, "modified_ns": 1}]}),
            "a model's file is said by",
        ),
    ] {
        let toy = toy.clone();
        let file = described(&dir, move |run| {
            for (key, value) in change.as_object().unwrap() {
                if key == "models" {
                    run["actors"][1]["models"] = value.clone();
                } else {
                    run[key] = value.clone();
                }
            }
            let _ = toy;
        });
        let (said, code) = run(&file);
        assert!(
            said.contains("refused: ") && said.contains(why),
            "{why}: {said}"
        );
        assert!(
            code.is_some_and(|code| code != 0) && !said.contains("actor_started"),
            "{said}"
        );
    }
    // A path that is not absolute is from where the description is.
    let mut near = toy.clone();
    near["file"] = json!("toy.gguf");
    let file = described(&dir, |run| run["actors"][1]["models"] = json!([near]));
    let (said, code) = run(&file);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(lines(&said, "model_named ").len(), 1, "{said}");
}
