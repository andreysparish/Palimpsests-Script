//! A run going on: begun, read a line at a time, waited for.
//!
//! `pscript-run <run.json>` is started in the run's directory with its
//! output taken. Each line it prints is handed on as it comes; when its
//! process has ended, how it ended is handed on last. The window does not
//! end the process itself: a run is asked to end by its `end` file, or
//! stopped by its `stop` file, and ends when it has done what that asks.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;

use serde::Serialize;

use crate::line::{self, Line};
use crate::{quiet, ran, Failed};

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ended {
    /// What its program ended with: 0 to 6 as `pscript-run` says them, or
    /// None if the system ended it.
    pub code: Option<i32>,
}

/// What a run hands on as it goes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Told {
    Line { line: Line },
    Ended { ended: Ended },
}

/// A run that was begun.
pub struct Going {
    reading: Vec<JoinHandle<()>>,
    waiting: Option<JoinHandle<()>>,
}

impl Going {
    /// Wait until the run has ended and everything it printed was handed on.
    pub fn wait(mut self) {
        if let Some(waiting) = self.waiting.take() {
            let _ = waiting.join();
        }
        for reading in self.reading.drain(..) {
            let _ = reading.join();
        }
    }
}

/// No line is read past this: what follows is the next line's.
const LINE_AT_MOST: u64 = 4 << 20;

/// Read lines until there are no more, handing each on.
fn lines(from: impl Read, mut each: impl FnMut(&str)) {
    let mut reader = BufReader::new(from);
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader)
            .take(LINE_AT_MOST)
            .read_until(b'\n', &mut line)
        {
            Ok(0) | Err(_) => return,
            Ok(_) => each(&String::from_utf8_lossy(&line)),
        }
    }
}

/// Begin a run. Everything it comes to is handed to `tell`, from threads
/// of this run's own, in the order it came on each of its two outputs; that
/// it ended is told last.
pub fn begin<F>(pscript_run: &Path, directory: &Path, tell: F) -> Result<Going, Failed>
where
    F: Fn(Told) + Send + Sync + 'static,
{
    let description = directory.join("run.json");
    if !description.is_file() {
        return Err(Failed::new(
            "begin",
            format!("{} is not there", description.display()),
        ));
    }
    let mut command = Command::new(pscript_run);
    let mut child: Child = quiet(&mut command)
        .arg(&description)
        .current_dir(directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| Failed::new("begin", format!("{}: {error}", pscript_run.display())))?;
    let tell = std::sync::Arc::new(tell);
    let mut reading = Vec::new();
    if let Some(out) = child.stdout.take() {
        let tell = tell.clone();
        reading.push(std::thread::spawn(move || {
            lines(out, |text| {
                tell(Told::Line {
                    line: line::read(text),
                })
            })
        }));
    }
    if let Some(err) = child.stderr.take() {
        let tell = tell.clone();
        reading.push(std::thread::spawn(move || {
            lines(err, |text| {
                tell(Told::Line {
                    line: line::complaint(text),
                })
            })
        }));
    }
    let (done, read) = std::sync::mpsc::channel::<()>();
    let readers: Vec<JoinHandle<()>> = reading
        .into_iter()
        .map(|reader| {
            let done = done.clone();
            std::thread::spawn(move || {
                let _ = reader.join();
                let _ = done.send(());
            })
        })
        .collect();
    drop(done);
    let waiting = std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|status| status.code());
        // Everything it printed first: its ending is told last.
        while read.recv().is_ok() {}
        tell(Told::Ended {
            ended: Ended { code },
        });
    });
    Ok(Going {
        reading: readers,
        waiting: Some(waiting),
    })
}

/// Check the journal a run left, by the kernel's own program. What it said.
pub fn verify(pscript_run: &Path, journal: &Path, key: Option<&Path>) -> Result<String, Failed> {
    let mut command = Command::new(pscript_run);
    match key {
        Some(key) => command.arg("--key").arg(key),
        None => command.arg("--no-key"),
    };
    let out = ran(
        "verify",
        command.arg("--verify").arg(journal),
        std::time::Duration::from_secs(600),
    )?;
    let said = |text: &str| crate::shown(text, 4000);
    if !out.well {
        let why = said(&out.err);
        return Err(Failed::new(
            "verify",
            if why.is_empty() { said(&out.out) } else { why },
        ));
    }
    Ok(said(&out.out))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::sync::{Arc, Mutex};

    #[test]
    fn lines_are_handed_on_one_at_a_time_and_the_last_without_its_end() {
        let mut got = Vec::new();
        lines(&b"one\ntwo\r\n\nlast"[..], |line| {
            got.push(line.to_string())
        });
        assert_eq!(got, ["one\n", "two\r\n", "\n", "last"]);
        let mut none = 0;
        lines(&b""[..], |_| none += 1);
        assert_eq!(none, 0);
        // What is not text is read as text, with what it cannot be shown as.
        let mut odd = Vec::new();
        lines(&b"a\xffb\n"[..], |line| odd.push(line.to_string()));
        assert_eq!(odd, ["a\u{fffd}b\n"]);
    }

    #[test]
    fn a_run_that_is_not_there_is_not_begun() {
        let dir = std::env::temp_dir().join(format!("pscript-gui-run-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let failed = begin(Path::new("/nowhere/pscript-run"), &dir, |_| {})
            .err()
            .unwrap();
        assert!(failed.why.contains("run.json") && failed.what == "begin");
        std::fs::write(dir.join("run.json"), b"{}").unwrap();
        let failed = begin(Path::new("/nowhere/pscript-run"), &dir, |_| {})
            .err()
            .unwrap();
        assert!(failed.why.contains("/nowhere/pscript-run"));
        assert_eq!(
            verify(Path::new("/nowhere/pscript-run"), &dir.join("j"), None)
                .unwrap_err()
                .what,
            "verify"
        );
    }

    #[cfg(unix)]
    #[test]
    fn what_a_run_prints_is_told_as_it_is_and_its_ending_last() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("pscript-gui-run-told-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("run.json"), b"{}").unwrap();
        // What stands in for the kernel: it says where it is, prints as a run does, and ends with 6.
        let program = dir.join("stand-in");
        let script = "#!/bin/sh\necho \"run: $(basename \"$1\") in $(basename \"$PWD\")\"\n\
            echo 'actor_started {\"actor\":\"ear\"}'\necho 'pscript-run: a complaint' >&2\n\
            echo 'run_ended {\"how\":\"asked\"}'\nexit 6\n";
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let keep = told.clone();
        begin(&program, &dir, move |one| keep.lock().unwrap().push(one))
            .unwrap()
            .wait();
        let told = told.lock().unwrap();
        assert_eq!(
            told.last(),
            Some(&Told::Ended {
                ended: Ended { code: Some(6) }
            })
        );
        let out: Vec<_> = told
            .iter()
            .filter_map(|one| match one {
                Told::Line {
                    line: Line::Complaint { .. },
                }
                | Told::Ended { .. } => None,
                Told::Line { line } => Some(line.clone()),
            })
            .collect();
        let name = dir.file_name().unwrap().to_string_lossy();
        assert_eq!(
            out[0],
            Line::Said {
                text: format!("run: run.json in {name}")
            }
        );
        assert!(matches!(&out[1], Line::Event { kind, .. } if kind == "actor_started"));
        assert!(
            matches!(&out[2], Line::Event { kind, body } if kind == "run_ended" && body["how"] == "asked")
        );
        let complaints = told
            .iter()
            .filter(|one| {
                matches!(
                    one,
                    Told::Line {
                        line: Line::Complaint { .. }
                    }
                )
            })
            .count();
        assert_eq!((out.len(), complaints, told.len()), (3, 1, 5));
    }
}
