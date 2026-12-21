//! An actor with no model in it, for tests: it does what a list tells it to.
//!
//! Run as `pscript-stub-actor steps.json answers.json`. The steps are a JSON
//! list; each is a request to send, or one of:
//!
//! - `{"stub": "until", "request": {...}}`: send the request again and again
//!   until its answer is `ok` with something in it;
//! - `{"stub": "raw", "text": "..."}`: send these bytes as a frame, whatever they are;
//! - `{"stub": "huge"}`: announce a frame far too large, then wait to be ended;
//! - `{"stub": "deaf", "count": n, "request": {...}}`: send the request n times and read no answers, then wait
//!   (with `"then": "go on"`, do not wait);
//! - `{"stub": "burst", "requests": [...]}`: send all of them at once, reading answers alongside;
//! - `{"stub": "env", "name": "..."}`: note what that environment variable holds;
//! - `{"stub": "child", "pid_file": "..."}`: start a process of its own and write its id there;
//! - `{"stub": "sleep", "ms": n}`.
//!
//! The answers it got are written to the second file when the list is done.

use std::io::{self, Write};
use std::process::ExitCode;
use std::thread::sleep;
use std::time::Duration;

use pscript_kernel::wire::{read_frame, write_frame, MAX_ANSWER, MAX_REQUEST};
use serde_json::{json, Value};

fn ask(id: &mut u64, request: &Value) -> Option<Value> {
    let mut request = request.clone();
    request["id"] = json!(*id);
    *id += 1;
    write_frame(
        &mut io::stdout(),
        request.to_string().as_bytes(),
        MAX_REQUEST,
    )
    .ok()?;
    serde_json::from_slice(&read_frame(&mut io::stdin(), MAX_ANSWER).ok()??).ok()
}

fn run(steps: &[Value]) -> Option<Vec<Value>> {
    let mut answers = Vec::new();
    let mut id = 0;
    for step in steps {
        match step["stub"].as_str() {
            None => answers.push(ask(&mut id, step)?),
            Some("until") => {
                for _ in 0..3000 {
                    let answer = ask(&mut id, &step["request"])?;
                    if answer["r"] == "ok" && !answer["v"].is_null() {
                        answers.push(answer);
                        break;
                    }
                    sleep(Duration::from_millis(5));
                }
            }
            Some("raw") => {
                write_frame(
                    &mut io::stdout(),
                    step["text"].as_str()?.as_bytes(),
                    MAX_REQUEST,
                )
                .ok()?;
                answers.push(
                    serde_json::from_slice(&read_frame(&mut io::stdin(), MAX_ANSWER).ok()??)
                        .ok()?,
                );
            }
            Some("huge") => {
                let mut out = io::stdout();
                out.write_all(&[0xFF; 4]).and_then(|()| out.flush()).ok()?;
                sleep(Duration::from_secs(60));
            }
            Some("deaf") => {
                for _ in 0..step["count"].as_u64()? {
                    write_frame(
                        &mut io::stdout(),
                        step["request"].to_string().as_bytes(),
                        MAX_REQUEST,
                    )
                    .ok()?;
                }
                if step["then"] != "go on" {
                    sleep(Duration::from_secs(60));
                }
            }
            Some("burst") => {
                // Send every request before reading any answer, with a reader alongside.
                let requests = step["requests"].as_array()?.clone();
                let count = requests.len();
                let reader = std::thread::spawn(move || {
                    let mut got = Vec::new();
                    for _ in 0..count {
                        let frame = read_frame(&mut io::stdin(), MAX_ANSWER).ok()??;
                        got.push(serde_json::from_slice::<Value>(&frame).ok()?);
                    }
                    Some(got)
                });
                for mut request in requests {
                    request["id"] = json!(id);
                    id += 1;
                    write_frame(
                        &mut io::stdout(),
                        request.to_string().as_bytes(),
                        MAX_REQUEST,
                    )
                    .ok()?;
                }
                answers.extend(reader.join().ok()??);
            }
            Some("env") => answers.push(json!(std::env::var(step["name"].as_str()?).ok())),
            Some("child") => {
                // Start something that would outlive this process, and say what it is.
                let child = std::process::Command::new("sleep")
                    .arg("300")
                    .spawn()
                    .ok()?;
                std::fs::write(step["pid_file"].as_str()?, child.id().to_string()).ok()?;
            }
            Some("sleep") => sleep(Duration::from_millis(step["ms"].as_u64()?)),
            Some(_) => return None,
        }
    }
    Some(answers)
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(steps), Some(out)) = (args.next(), args.next()) else {
        return ExitCode::from(2);
    };
    let Some(steps) = std::fs::read(steps)
        .ok()
        .and_then(|text| serde_json::from_slice::<Vec<Value>>(&text).ok())
    else {
        return ExitCode::from(2);
    };
    let written = run(&steps).map(|answers| std::fs::write(out, Value::Array(answers).to_string()));
    match written {
        Some(Ok(())) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
