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
//! - `{"stub": "sleep", "ms": n}`;
//! - `{"stub": "make", "path": "...", "text": "..."}`: write that text into a file there, and note `"done"` or `"refused"`
//!   (with `"times": n`, the text that many times over);
//! - `{"stub": "take", "mb": n}`: ask for that much memory and write to all of it, and note `"done"` or `"refused"`;
//! - `{"stub": "spin", "ms": n}`: keep a processor busy for that long;
//! - `{"stub": "text", "path": "..."}`: note what the file there holds, or null if it cannot be read as text;
//! - `{"stub": "try", ...}`: try something the operating system may refuse, and note `"done"` or
//!   `"refused"`: `"read": path`, `"write": path` (a file is made there), `"append": path` (to a file that is there), `"remove": path`,
//!   `"link": [file, name]` (a second name for a file), `"connect": "host:port"` (TCP), `"datagram": "host:port"` (UDP), `"local": path` (a local socket
//!   that has that name), `"pair": "stream"` or `"pair": "datagram"` (two local sockets joined), or `"run": [program, argument, ...]` (done if it ends well).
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

/// Whether a local socket of that name can be reached.
fn local(path: &str) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::net::UnixStream::connect(path).is_ok()
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// Whether two local sockets joined to each other can be had.
fn pair(stream: bool) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::net::{UnixDatagram, UnixStream};
        if stream {
            UnixStream::pair().is_ok()
        } else {
            UnixDatagram::pair().is_ok()
        }
    }
    #[cfg(not(unix))]
    {
        stream
    }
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
            Some("make") => {
                let times = step["times"].as_u64().unwrap_or(1) as usize;
                let made =
                    std::fs::write(step["path"].as_str()?, step["text"].as_str()?.repeat(times));
                answers.push(json!(if made.is_ok() { "done" } else { "refused" }));
            }
            Some("take") => {
                let bytes = (step["mb"].as_u64()? as usize) << 20;
                let mut taken: Vec<u8> = Vec::new();
                let done = taken.try_reserve_exact(bytes).is_ok();
                if done {
                    // Written to, a page at a time: memory that was only asked for is not yet had.
                    taken.resize(bytes, 0);
                    for at in (0..bytes).step_by(4096) {
                        taken[at] = 1;
                    }
                    std::hint::black_box(&taken);
                }
                answers.push(json!(if done { "done" } else { "refused" }));
            }
            Some("spin") => {
                let until = std::time::Instant::now() + Duration::from_millis(step["ms"].as_u64()?);
                let mut turns = 0u64;
                while std::time::Instant::now() < until {
                    turns = std::hint::black_box(turns.wrapping_add(1));
                }
            }
            Some("text") => {
                answers.push(json!(std::fs::read_to_string(step["path"].as_str()?).ok()))
            }
            Some("try") => {
                let done = if let Some(path) = step["read"].as_str() {
                    std::fs::read(path).is_ok() || std::fs::read_dir(path).is_ok()
                } else if let Some(path) = step["write"].as_str() {
                    std::fs::write(path, b"written by an actor").is_ok()
                } else if let Some(path) = step["append"].as_str() {
                    std::fs::OpenOptions::new()
                        .append(true)
                        .open(path)
                        .and_then(|mut file| file.write_all(b"added by an actor"))
                        .is_ok()
                } else if let Some(path) = step["remove"].as_str() {
                    std::fs::remove_file(path).is_ok()
                } else if let Some(names) = step["link"].as_array() {
                    std::fs::hard_link(names.first()?.as_str()?, names.get(1)?.as_str()?).is_ok()
                } else if let Some(to) = step["connect"].as_str() {
                    std::net::TcpStream::connect(to).is_ok()
                } else if let Some(to) = step["datagram"].as_str() {
                    std::net::UdpSocket::bind("127.0.0.1:0")
                        .and_then(|socket| socket.send_to(b"from an actor", to))
                        .is_ok()
                } else if let Some(path) = step["local"].as_str() {
                    local(path)
                } else if let Some(kind) = step["pair"].as_str() {
                    pair(kind == "stream")
                } else {
                    let words = step["run"].as_array()?;
                    let mut words = words.iter().map(Value::as_str);
                    std::process::Command::new(words.next()??)
                        .args(words.collect::<Option<Vec<_>>>()?)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status()
                        .is_ok_and(|status| status.success())
                };
                answers.push(json!(if done { "done" } else { "refused" }));
            }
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
