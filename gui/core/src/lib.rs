//! What the window does that is not drawing: all of it, so that it can be
//! tried without a window.
//!
//! The window is a program beside the kernel, not a part of it. It does
//! nothing a person at a terminal could not do, and nothing more:
//!
//! - it runs `pscript profiles` and `pscript init` to make a run;
//! - it runs `pscript-run` and reads what that prints, a line at a time;
//! - it puts files into the run's `things/in` and lists `things/out`;
//! - it asks a run to end, or stops it in full, by the two files the run
//!   looks for in its watchdog's directory, `end` and `stop`;
//! - it runs `pscript-run --verify` on the journal a run left.
//!
//! It does not read the journal itself, does not write to it, and does
//! not speak to an actor.

pub mod control;
pub mod fetch;
pub mod files;
pub mod held;
pub mod line;
pub mod make;
pub mod models;
pub mod rules;
pub mod run;
pub mod tools;

/// Why something could not be done, in words for the person at the window.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Failed {
    /// Which of the things the window does this was: a word a catalog of
    /// sentences can be keyed by.
    pub what: &'static str,
    /// What was said of it: by the system, or by the program that was run.
    pub why: String,
}

impl Failed {
    pub fn new(what: &'static str, why: impl Into<String>) -> Self {
        Failed {
            what,
            why: why.into(),
        }
    }
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.what, self.why)
    }
}

impl std::error::Error for Failed {}

/// A program about to be started, set so that no console window is opened for it: the
/// window is not a console program, and on Windows each program it started would otherwise
/// open one of its own, and be ended when someone closed it.
pub fn quiet(command: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW
        command.creation_flags(0x0800_0000);
    }
    command
}

/// A path as Windows writes it in full (`\\?\C:\…`), written the way a person and other
/// programs know it (`C:\…`). Paths of other kinds are left as they are.
pub fn plainly(path: &str) -> &str {
    match path.strip_prefix(r"\\?\") {
        Some(rest)
            if rest.as_bytes().get(1) == Some(&b':') && rest.as_bytes().get(2) == Some(&b'\\') =>
        {
            rest
        }
        _ => path,
    }
}

/// Where a path truly is, with every link in it followed: and written the plain way.
pub fn truly(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let real = path.canonicalize()?;
    Ok(match real.to_str() {
        Some(text) => std::path::PathBuf::from(plainly(text)),
        None => real,
    })
}

/// What a program that was run to its end came to.
pub struct Ran {
    pub well: bool,
    pub out: String,
    pub err: String,
}

/// Run a program to its end, with nothing on its input, and take what it printed. It is
/// given so long and no longer: one that has not ended by then is ended, and that is said.
pub fn ran(
    what: &'static str,
    command: &mut std::process::Command,
    within: std::time::Duration,
) -> Result<Ran, Failed> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = quiet(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| Failed::new(what, format!("the program could not be run: {error}")))?;
    // What it prints is read as it comes, so that it is never held up for want of a reader;
    // and is waited for no longer than the program is: a program can end and leave another
    // behind it that keeps its output open.
    let reader = |pipe: Option<Box<dyn Read + Send>>| {
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.by_ref().take(8 << 20).read_to_end(&mut text);
                let _ = tell.send(String::from_utf8_lossy(&text).into_owned());
                // What is past what is kept is read and let go, so that the program can end.
                let _ = std::io::copy(&mut pipe, &mut std::io::sink());
            }
        });
        told
    };
    let out = reader(
        child
            .stdout
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
    );
    let err = reader(
        child
            .stderr
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
    );
    let until = std::time::Instant::now() + within;
    let late = || {
        Failed::new(
            what,
            format!(
                "the program had not ended after {} seconds",
                within.as_secs()
            ),
        )
    };
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(late());
            }
            Err(error) => return Err(Failed::new(what, error.to_string())),
        }
    };
    let left = |told: std::sync::mpsc::Receiver<String>| {
        let wait = until
            .saturating_duration_since(std::time::Instant::now())
            .max(std::time::Duration::from_millis(200));
        told.recv_timeout(wait).map_err(|_| late())
    };
    Ok(Ran {
        well: status.success(),
        out: left(out)?,
        err: left(err)?,
    })
}

/// What a program wrote that a person can be shown: no more than so many
/// letters, and nothing in it that moves the cursor or changes colour.
pub fn shown(text: &str, most: usize) -> String {
    let clean: String = text
        .chars()
        .map(|c| {
            if c == '\n' || c == '\t' || !c.is_control() {
                c
            } else {
                ' '
            }
        })
        .collect();
    let clean = clean.trim();
    match clean.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", &clean[..at]),
        None => clean.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_written_in_full_is_written_plainly() {
        assert_eq!(plainly(r"\\?\C:\Users\a b\run"), r"C:\Users\a b\run");
        assert_eq!(plainly(r"\\?\UNC\server\share"), r"\\?\UNC\server\share");
        assert_eq!(plainly(r"C:\run"), r"C:\run");
        assert_eq!(plainly("/home/a/run"), "/home/a/run");
        assert_eq!(plainly(r"\\?\"), r"\\?\");
        let here = std::env::temp_dir();
        assert_eq!(
            truly(&here).unwrap(),
            std::path::PathBuf::from(plainly(here.canonicalize().unwrap().to_str().unwrap()))
        );
        assert!(truly(std::path::Path::new("/nowhere/at/all")).is_err());
    }

    #[test]
    fn what_is_shown_is_text_and_no_longer_than_it_may_be() {
        assert_eq!(shown("  a\u{1b}[1mb\r\n", 10), "a [1mb");
        assert_eq!(shown("abcdef", 3), "abc…");
        assert_eq!(shown("абв", 3), "абв");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_is_run_to_its_end_and_no_longer_than_it_is_given() {
        use std::process::Command;
        use std::time::Duration;
        let ran = ran(
            "x",
            Command::new("sh").args(["-c", "echo out; echo err >&2; exit 3"]),
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(
            (ran.well, ran.out.as_str(), ran.err.as_str()),
            (false, "out\n", "err\n")
        );
        let well = super::ran("x", &mut Command::new("true"), Duration::from_secs(10)).unwrap();
        assert!(well.well && well.out.is_empty());
        // One that does not end is ended, and that is said; one that prints a great deal is not held up.
        let began = std::time::Instant::now();
        let failed = super::ran(
            "x",
            Command::new("sleep").arg("30"),
            Duration::from_millis(200),
        )
        .err()
        .unwrap();
        assert!(failed.why.contains("had not ended") && began.elapsed() < Duration::from_secs(5));
        let much = super::ran(
            "x",
            Command::new("sh").args(["-c", "head -c 3000000 /dev/zero | tr '\\0' a"]),
            Duration::from_secs(20),
        )
        .unwrap();
        assert_eq!(much.out.len(), 3_000_000);
        // One that ends and leaves another behind it holding its output is not waited for past its time.
        let began = std::time::Instant::now();
        let left = super::ran(
            "x",
            Command::new("sh").args(["-c", "sleep 6 & exit 0"]),
            Duration::from_secs(1),
        );
        assert!(
            left.err().unwrap().why.contains("had not ended")
                && began.elapsed() < Duration::from_secs(4)
        );
        assert_eq!(
            super::ran(
                "x",
                &mut Command::new("/nowhere/at/all"),
                Duration::from_secs(1)
            )
            .err()
            .unwrap()
            .what,
            "x"
        );
    }
}
