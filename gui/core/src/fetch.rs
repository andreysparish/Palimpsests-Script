//! A model's file brought from the network, by the program that does that.
//!
//! The window fetches nothing itself. `pscript fetch` does, and only what a
//! fetch policy allows: a file of its own that whoever keeps the machine
//! writes. The window asks that program what the policy allows, and where
//! it allows fetching, starts the program with an address and follows what
//! it says, a line at a time. It writes no policy and changes none.
//!
//! A fetch is stopped by ending the program's input, which it was started
//! to watch: it ends, says that it was stopped, and leaves nothing
//! half-written. What it says is read to the end all the same, so that a
//! file that had come whole before it was stopped is told as fetched and
//! not as stopped. A program that has not ended within a few seconds is
//! ended, and what it left half-written is removed.
//!
//! That it ended is always told, and soon after it has: what the program
//! may have left behind it, holding its output open, is not waited for.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use crate::{quiet, ran, shown, Failed};

/// What a fetch policy allows, as the program says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub allow: bool,
    pub hosts: Vec<String>,
    pub through: Vec<String>,
    pub at_most_bytes: u64,
    pub pinned: bool,
}

/// How long a fetch that is no longer followed is given to end by itself.
const ENDS_WITHIN: Duration = Duration::from_secs(5);
/// No line is read past this.
const LINE_AT_MOST: u64 = 64 * 1024;
const ADDRESS_AT_MOST: usize = 4096;

/// What the policy in a file allows. `None` if there is no such file: nothing is asked of
/// the program then, and nothing is fetched.
pub fn policy(pscript: &Path, file: &Path) -> Result<Option<Policy>, Failed> {
    match std::fs::symlink_metadata(file) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        // One that is there and cannot be looked at is not the same as none.
        Err(error) => {
            return Err(Failed::new(
                "policy",
                format!("{}: {error}", file.display()),
            ))
        }
    }
    let out = ran(
        "policy",
        Command::new(pscript)
            .args(["fetch", "--show", "--policy"])
            .arg(file),
        Duration::from_secs(20),
    )?;
    if !out.well {
        return Err(Failed::new("policy", shown(&out.err, 600)));
    }
    let line = out.out.lines().next().unwrap_or_default();
    match serde_json::from_str::<Said>(line) {
        Ok(Said::Policy(policy)) => Ok(Some(policy)),
        _ => Err(Failed::new(
            "policy",
            "the program did not say what the fetch policy allows",
        )),
    }
}

/// What is asked for: an address, and the SHA-256 the file is to have, if one was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub url: String,
    pub sha256: Option<String>,
}

impl Wanted {
    /// The host the address names, as it is written there: for a person to read before
    /// the fetch is begun.
    pub fn host(&self) -> &str {
        let rest = &self.url["https://".len()..];
        rest.split(['/', '?', '#']).next().unwrap_or_default()
    }

    /// What the address ends in, before any `?`: what the file would be called.
    pub fn name(&self) -> &str {
        let path = self.url.split(['?', '#']).next().unwrap_or_default();
        path["https://".len()..]
            .split_once('/')
            .map(|(_, path)| path.rsplit('/').next().unwrap_or_default())
            .unwrap_or_default()
    }
}

/// What a person typed, as it is handed to the program: an `https` address in plain letters,
/// which nothing in it can make the program take for anything else, and a SHA-256 or none.
pub fn wanted(url: &str, sha256: &str) -> Result<Wanted, Failed> {
    let url = url.trim();
    let plain = url.bytes().all(|byte| (b'!'..=b'~').contains(&byte));
    if !url.starts_with("https://") || !plain || url.len() > ADDRESS_AT_MOST {
        return Err(Failed::new(
            "fetch",
            "an address begins with https:// and is written in plain letters, with no spaces",
        ));
    }
    let sha256 = sha256.trim().to_ascii_lowercase();
    let sha256 = if sha256.is_empty() {
        None
    } else if sha256.len() == 64 && sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Some(sha256)
    } else {
        return Err(Failed::new(
            "fetch",
            "a SHA-256 is 64 of the digits 0 to 9 and a to f",
        ));
    };
    Ok(Wanted {
        url: url.to_string(),
        sha256,
    })
}

/// A line of the program's, as it is read.
#[derive(Debug, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
enum Said {
    Policy(Policy),
    Coming {
        bytes: u64,
        of: Option<u64>,
    },
    Fetched {
        file: String,
        name: String,
        bytes: u64,
        sha256: String,
        pinned: bool,
    },
    Refused {
        why: String,
    },
    Stopped,
}

/// What a fetch hands on as it goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Told {
    Coming {
        bytes: u64,
        of: Option<u64>,
    },
    Fetched {
        file: String,
        name: String,
        bytes: u64,
        sha256: String,
        pinned: bool,
    },
    Refused {
        why: String,
    },
    /// Told last. `stopped`: because it was no longer followed. `why`: what the program
    /// complained of, if it ended badly without saying that it refused.
    Ended {
        well: bool,
        stopped: bool,
        why: Option<String>,
    },
}

/// A fetch that was begun.
pub struct Fetching {
    /// The program's input: for as long as it is held open, the file is wanted.
    wanted: Mutex<Option<ChildStdin>>,
    stopped: Arc<AtomicBool>,
    child: Arc<Mutex<Child>>,
    waiting: Option<JoinHandle<()>>,
}

impl Fetching {
    /// Want the file no longer. The program ends when it next looks; if it has not within
    /// a few seconds, it is ended.
    pub fn stop(&self) {
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(mut wanted) = self.wanted.lock() {
            drop(wanted.take());
        }
        let child = self.child.clone();
        std::thread::spawn(move || {
            let until = Instant::now() + ENDS_WITHIN;
            loop {
                let Ok(mut child) = child.lock() else { return };
                match child.try_wait() {
                    Ok(None) if Instant::now() < until => {}
                    Ok(None) => {
                        let _ = child.kill();
                        return;
                    }
                    _ => return,
                }
                drop(child);
                std::thread::sleep(Duration::from_millis(50));
            }
        });
    }

    /// Wait until it has ended and its ending was told.
    pub fn wait(mut self) {
        if let Some(waiting) = self.waiting.take() {
            let _ = waiting.join();
        }
    }
}

/// How long a half-written file lies before it is taken to be nobody's: a fetch gives up on a
/// host that sends nothing well before this.
const LEFT_FOR: Duration = Duration::from_secs(600);

/// Whether a name is one a fetch gives a file while it comes: `.NAME.<digits>.<digits>.part`.
/// The first number is the fetching program's own.
fn half_written(name: &str) -> Option<&str> {
    let rest = name.strip_prefix('.')?.strip_suffix(".part")?;
    let (rest, stamp) = rest.rsplit_once('.')?;
    let (of, by) = rest.rsplit_once('.')?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    (!of.is_empty() && digits(by) && digits(stamp)).then_some(by)
}

/// Remove what fetches that were ended left half-written in a directory: files a fetch
/// named, and either the named program's own (`by`) or untouched for a good while. Nothing
/// else, no link, and nothing another fetch is still writing.
fn swept(to: &Path, by: Option<u32>, now: SystemTime) {
    let Ok(entries) = std::fs::read_dir(to) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(of) = half_written(&name.to_string_lossy()).map(str::to_string) else {
            continue;
        };
        let Ok(about) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let old = about
            .modified()
            .ok()
            .and_then(|written| now.duration_since(written).ok())
            .is_some_and(|since| since >= LEFT_FOR);
        if about.is_file() && (old || by.is_some_and(|by| by.to_string() == of)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Remove what fetches that were ended long ago left half-written in a directory.
pub fn sweep(to: &Path) {
    swept(to, None, SystemTime::now());
}

/// How long what a program printed is waited for once the program itself has ended.
const READ_WITHIN: Duration = Duration::from_secs(2);
/// How long a program that says no more, with nobody having stopped it, is given to end.
const SILENT_WITHIN: Duration = Duration::from_secs(20);

fn line_of(reader: &mut impl BufRead) -> Option<String> {
    let mut line = Vec::new();
    match reader.take(LINE_AT_MOST).read_until(b'\n', &mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(String::from_utf8_lossy(&line).into_owned()),
    }
}

/// Begin a fetch into the directory `to`, under the policy in `policy_file`. What it comes to
/// is handed to `tell` from a thread of the fetch's own; that it ended is told last, once.
pub fn begin<F>(
    pscript: &Path,
    policy_file: &Path,
    to: &Path,
    wanted: &Wanted,
    tell: F,
) -> Result<Fetching, Failed>
where
    F: Fn(Told) + Send + 'static,
{
    if !to.is_dir() {
        return Err(Failed::new(
            "fetch",
            format!("{} is not a directory", to.display()),
        ));
    }
    sweep(to);
    let mut command = Command::new(pscript);
    command
        .arg("fetch")
        .arg(&wanted.url)
        .arg("--policy")
        .arg(policy_file)
        .arg("--to")
        .arg(to)
        .arg("--json")
        .arg("--until-input-ends");
    if let Some(sha256) = &wanted.sha256 {
        command.arg("--sha256").arg(sha256);
    }
    let mut child = quiet(&mut command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| Failed::new("fetch", format!("{}: {error}", pscript.display())))?;
    let by = child.id();
    let input = child.stdin.take();
    let out = child.stdout.take();
    let err = child.stderr.take();
    let child = Arc::new(Mutex::new(child));
    let stopped = Arc::new(AtomicBool::new(false));

    // What it prints is read by threads of its own, so that nothing left holding its output
    // open can keep the ending from being told.
    let (line, lines) = channel::<String>();
    std::thread::spawn(move || {
        if let Some(out) = out {
            let mut reader = BufReader::new(out);
            while let Some(read) = line_of(&mut reader) {
                if line.send(read).is_err() {
                    return;
                }
            }
        }
    });
    let (complaint, complaints) = channel::<String>();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(mut err) = err {
            let _ = err.by_ref().take(64 * 1024).read_to_end(&mut text);
            let _ = complaint.send(String::from_utf8_lossy(&text).into_owned());
            let _ = std::io::copy(&mut err, &mut std::io::sink());
        }
    });

    let (asked, waited, into) = (stopped.clone(), child.clone(), to.to_path_buf());
    let waiting = std::thread::spawn(move || {
        let (mut refused, mut fetched, mut said_stopped) = (false, false, false);
        let mut heed = |line: &str| match serde_json::from_str::<Said>(line.trim_end()) {
            // How much has come is of no use to one who wants it no longer.
            Ok(Said::Coming { bytes, of }) => {
                if !asked.load(Ordering::SeqCst) {
                    tell(Told::Coming { bytes, of });
                }
            }
            // A file that came whole is told, whether or not it was still wanted.
            Ok(Said::Fetched {
                file,
                name,
                bytes,
                sha256,
                pinned,
            }) => {
                fetched = true;
                tell(Told::Fetched {
                    file,
                    name,
                    bytes,
                    sha256,
                    pinned,
                });
            }
            Ok(Said::Refused { why }) => {
                refused = true;
                tell(Told::Refused {
                    why: shown(&why, 1000),
                });
            }
            Ok(Said::Stopped) => said_stopped = true,
            // What is not a line of a fetch is not passed on as one.
            Ok(Said::Policy(_)) | Err(_) => {}
        };
        let ended = |child: &Mutex<Child>| -> Option<Option<i32>> {
            let mut child = child.lock().ok()?;
            match child.try_wait() {
                Ok(Some(status)) => Some(status.code()),
                Ok(None) => None,
                Err(_) => Some(None),
            }
        };
        // Until the program has ended. Its lines are heeded as they come.
        let mut silent_since: Option<Instant> = None;
        let code = loop {
            match lines.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => heed(&line),
                Err(RecvTimeoutError::Timeout) => {}
                // It says no more. One that then does not end is ended: it cannot be followed.
                Err(RecvTimeoutError::Disconnected) => {
                    let since = *silent_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= SILENT_WITHIN {
                        if let Ok(mut child) = waited.lock() {
                            let _ = child.kill();
                        }
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            if let Some(code) = ended(&waited) {
                break code;
            }
        };
        // What it printed last, for no longer than a moment: what it left behind it may hold
        // its output open for ever.
        let until = Instant::now() + READ_WITHIN;
        while let Ok(line) = lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
            heed(&line);
        }
        let complaint = complaints
            .recv_timeout(
                until
                    .saturating_duration_since(Instant::now())
                    .max(Duration::from_millis(100)),
            )
            .unwrap_or_default();
        let well = code == Some(0) && fetched;
        let stopped = !well && !refused && (said_stopped || asked.load(Ordering::SeqCst));
        if !well {
            // What it left half-written, if it was ended before it could remove it.
            swept(&into, Some(by), SystemTime::now());
        }
        let why = (!well && !refused && !stopped).then(|| {
            let said = shown(complaint.trim(), 600);
            if said.is_empty() {
                "the program ended without saying what it did".to_string()
            } else {
                said
            }
        });
        tell(Told::Ended { well, stopped, why });
    });
    Ok(Fetching {
        wanted: Mutex::new(input),
        stopped,
        child,
        waiting: Some(waiting),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_person_typed_is_an_https_address_in_plain_letters_and_a_sha256_or_none() {
        let sha = "AB".repeat(32);
        let asked = wanted("  https://h.example/m.gguf?x=1 \n", &format!(" {sha} ")).unwrap();
        assert_eq!(asked.url, "https://h.example/m.gguf?x=1");
        assert_eq!(asked.sha256.as_deref(), Some("ab".repeat(32).as_str()));
        assert_eq!(
            wanted("https://h.example/m.gguf", "  ").unwrap().sha256,
            None
        );
        let long = format!("https://h.example/{}", "a".repeat(4096));
        for url in [
            "",
            "--policy",
            "-x",
            "http://h.example/m.gguf",
            "HTTPS://h.example/m.gguf",
            "https://h.example/a b.gguf",
            "https://h.example/a\tb.gguf",
            "https://h.example/a\nb.gguf",
            "https://h.example/a\0b.gguf",
            "https://h.example/\u{e9}.gguf",
            "file:///etc/passwd",
            long.as_str(),
        ] {
            assert!(wanted(url, "").is_err(), "{url:?}");
        }
        for sha in [
            "abc",
            &"g".repeat(64),
            &"a".repeat(63),
            &"a".repeat(65),
            "--json",
        ] {
            assert!(wanted("https://h.example/m.gguf", sha).is_err(), "{sha:?}");
        }
    }

    #[test]
    fn the_host_and_the_name_of_what_is_asked_for_are_read_from_the_address() {
        for (url, host, name) in [
            (
                "https://h.example/org/m/resolve/main/x.gguf?download=true#f",
                "h.example",
                "x.gguf",
            ),
            ("https://h.example", "h.example", ""),
            ("https://h.example/", "h.example", ""),
            ("https://h.example?x=/y", "h.example", ""),
            ("https://u@h.example:8443/a/", "u@h.example:8443", ""),
        ] {
            let asked = wanted(url, "").unwrap();
            assert_eq!((asked.host(), asked.name()), (host, name), "{url}");
        }
    }

    #[test]
    fn only_what_a_fetch_left_half_written_long_ago_or_itself_is_swept() {
        assert_eq!(half_written(".m.gguf.12.34.part"), Some("12"));
        assert_eq!(
            half_written(".a.b.c.gguf.7.1767000000000000000.part"),
            Some("7")
        );
        for name in [
            "m.gguf",
            "m.part",
            ".part",
            ".hidden",
            ".m.part",
            ".m.12.part",
            ".m.x.34.part",
            ".m.12.x.part",
            ".12.34.part",
            "m.gguf.12.34.part",
            ".m.gguf.12.34.partx",
            ".m.gguf..34.part",
        ] {
            assert_eq!(half_written(name), None, "{name}");
        }
        let dir = std::env::temp_dir().join(format!("pscript-gui-sweep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".dir.1.2.part")).unwrap();
        for name in [
            ".m.gguf.12.34.part",
            ".n.gguf.99.34.part",
            "m.gguf",
            "m.part",
            ".foo.part",
            "fetched.jsonl",
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let left = || {
            let mut left: Vec<String> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            left.sort();
            left
        };
        // Written a moment ago: another fetch's, for all this one knows.
        sweep(&dir);
        assert_eq!(left().len(), 7);
        // One's own is removed at once, and no other.
        swept(&dir, Some(12), SystemTime::now());
        assert!(!left().contains(&".m.gguf.12.34.part".to_string()) && left().len() == 6);
        // Left for a good while, it is nobody's. What no fetch named stays, and what is no file.
        swept(&dir, None, SystemTime::now() + Duration::from_secs(590));
        assert_eq!(left().len(), 6);
        swept(&dir, None, SystemTime::now() + Duration::from_secs(610));
        assert_eq!(
            left(),
            [
                ".dir.1.2.part",
                ".foo.part",
                "fetched.jsonl",
                "m.gguf",
                "m.part"
            ]
        );
        sweep(&dir.join("nowhere"));
    }

    #[cfg(unix)]
    mod with_a_stand_in {
        use super::super::*;
        use std::os::unix::fs::PermissionsExt;
        use std::path::PathBuf;

        /// A directory with a program in it that stands in for `pscript`: it writes down how
        /// it was asked, and says what the test has it say.
        fn stand_in(test: &str, script: &str) -> (PathBuf, PathBuf) {
            let dir = std::env::temp_dir()
                .join(format!("pscript-gui-fetch-{}-{test}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("models")).unwrap();
            let program = dir.join("stand-in");
            let script = format!(
                "#!/bin/sh\nfor arg in \"$@\"; do echo \"$arg\" >> '{}'; done\n{script}\n",
                dir.join("asked").display()
            );
            std::fs::write(&program, script).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            (dir, program)
        }

        /// A program written a moment ago can be "busy" while another test starts one of its
        /// own: tried again, it is not.
        fn again<T>(mut what: impl FnMut() -> Result<T, Failed>) -> Result<T, Failed> {
            for _ in 0..100 {
                match what() {
                    Err(failed) if failed.why.contains("busy") => {
                        std::thread::sleep(Duration::from_millis(20))
                    }
                    other => return other,
                }
            }
            what()
        }

        type Kept = Arc<Mutex<Vec<Told>>>;

        fn begun(dir: &Path, program: &Path, asked: &Wanted) -> (Fetching, Kept) {
            let told: Kept = Arc::new(Mutex::new(Vec::new()));
            let fetching = again(|| {
                let keep = told.clone();
                let (policy, to) = (dir.join("fetch.toml"), dir.join("models"));
                begin(program, &policy, &to, asked, move |one| {
                    keep.lock().unwrap().push(one)
                })
            })
            .unwrap();
            (fetching, told)
        }

        fn told_by(dir: &Path, program: &Path, asked: &Wanted) -> Vec<Told> {
            let (fetching, told) = begun(dir, program, asked);
            fetching.wait();
            let told = told.lock().unwrap();
            told.clone()
        }

        /// Wait for the first thing a fetch tells, stop it, and say what it told and how long
        /// it took from the stop to its ending.
        fn stopped_after_its_first(dir: &Path, program: &Path) -> (Vec<Told>, Duration) {
            let asked = wanted("https://h.example/x.gguf", "").unwrap();
            let (fetching, told) = begun(dir, program, &asked);
            let began = Instant::now();
            while told.lock().unwrap().is_empty() {
                assert!(began.elapsed() < Duration::from_secs(30));
                std::thread::sleep(Duration::from_millis(10));
            }
            let stopped = Instant::now();
            fetching.stop();
            fetching.stop();
            fetching.wait();
            let told = told.lock().unwrap().clone();
            (told, stopped.elapsed())
        }

        const COMING: &str = "echo '{\"is\":\"coming\",\"bytes\":1,\"of\":10}'";
        const FETCHED: &str = "echo '{\"is\":\"fetched\",\"file\":\"/m/x.gguf\",\"name\":\"x.gguf\",\
            \"bytes\":10,\"sha256\":\"ab\",\"pinned\":true,\"hosts\":[\"h.example\"],\"url\":\"u\",\"when\":\"w\"}'";

        fn stopped() -> Told {
            Told::Ended {
                well: false,
                stopped: true,
                why: None,
            }
        }

        #[test]
        fn the_policy_is_what_the_program_says_and_none_where_there_is_no_file() {
            let (dir, program) = stand_in(
                "policy",
                "echo '{\"is\":\"policy\",\"allow\":true,\"hosts\":[\"h.example\"],\"through\":[],\
                 \"at_most_bytes\":20000000000,\"pinned\":true}'",
            );
            let file = dir.join("fetch.toml");
            assert_eq!(again(|| policy(&program, &file)).unwrap(), None);
            assert!(!dir.join("asked").exists(), "the program is not asked");
            std::fs::write(&file, b"version = 1\n").unwrap();
            let said = again(|| policy(&program, &file)).unwrap().unwrap();
            assert!(said.allow && said.pinned && said.hosts == ["h.example"]);
            assert_eq!(said.at_most_bytes, 20_000_000_000);
            let asked = std::fs::read_to_string(dir.join("asked")).unwrap();
            assert_eq!(
                asked,
                format!("fetch\n--show\n--policy\n{}\n", file.display())
            );
            // A program that complains, or says something else, is not taken to allow anything.
            let (dir, program) = stand_in("policy-bad", "echo 'error: version = 1' >&2; exit 2");
            std::fs::write(dir.join("fetch.toml"), b"x").unwrap();
            let failed = again(|| policy(&program, &dir.join("fetch.toml"))).unwrap_err();
            assert!(
                failed.what == "policy" && failed.why.contains("version = 1"),
                "{failed:?}"
            );
            let (dir, program) = stand_in("policy-odd", "echo '{\"is\":\"stopped\"}'");
            std::fs::write(dir.join("fetch.toml"), b"x").unwrap();
            assert!(again(|| policy(&program, &dir.join("fetch.toml"))).is_err());
            // A policy that is there and cannot be looked at is not the same as none.
            let under = dir.join("fetch.toml").join("under");
            assert!(again(|| policy(&program, &under)).is_err());
        }

        #[test]
        fn a_fetch_is_followed_to_its_end_and_asked_for_as_the_program_takes_it() {
            let script = format!(
                "echo '{{\"is\":\"coming\",\"bytes\":5,\"of\":10}}'\necho 'not a line of a fetch'\n\
                 echo '{{\"is\":\"coming\",\"bytes\":10,\"of\":null}}'\n{FETCHED}"
            );
            let (dir, program) = stand_in("whole", &script);
            // Left by a fetch long ago, and by one that may be going on beside this.
            let models = dir.join("models");
            std::fs::write(models.join(".x.gguf.1.2.part"), b"left").unwrap();
            std::fs::File::options()
                .write(true)
                .open(models.join(".x.gguf.1.2.part"))
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(3600))
                .unwrap();
            std::fs::write(models.join(".y.gguf.1.2.part"), b"coming").unwrap();
            let asked = wanted("https://h.example/x.gguf", &"a".repeat(64)).unwrap();
            let told = told_by(&dir, &program, &asked);
            assert_eq!(
                told,
                [
                    Told::Coming {
                        bytes: 5,
                        of: Some(10)
                    },
                    Told::Coming {
                        bytes: 10,
                        of: None
                    },
                    Told::Fetched {
                        file: "/m/x.gguf".into(),
                        name: "x.gguf".into(),
                        bytes: 10,
                        sha256: "ab".into(),
                        pinned: true
                    },
                    Told::Ended {
                        well: true,
                        stopped: false,
                        why: None
                    },
                ]
            );
            assert_eq!(
                std::fs::read_to_string(dir.join("asked")).unwrap(),
                format!(
                    "fetch\nhttps://h.example/x.gguf\n--policy\n{}\n--to\n{}\n--json\n\
                     --until-input-ends\n--sha256\n{}\n",
                    dir.join("fetch.toml").display(),
                    models.display(),
                    "a".repeat(64)
                )
            );
            assert!(!models.join(".x.gguf.1.2.part").exists(), "swept first");
            assert!(
                models.join(".y.gguf.1.2.part").exists(),
                "and not what may be another's"
            );
            // With no SHA-256 none is handed on.
            let (dir, program) = stand_in("unpinned", "exit 0");
            let told = told_by(
                &dir,
                &program,
                &wanted("https://h.example/x.gguf", "").unwrap(),
            );
            let asked = std::fs::read_to_string(dir.join("asked")).unwrap();
            assert!(!asked.contains("--sha256"));
            // Ending with 0 and no file said is not a file fetched.
            assert!(matches!(
                told.as_slice(),
                [Told::Ended {
                    well: false,
                    stopped: false,
                    why: Some(_)
                }]
            ));
        }

        #[test]
        fn a_refusal_is_told_as_one_and_a_complaint_as_why_it_ended() {
            let (dir, program) = stand_in(
                "refused",
                "echo '{\"is\":\"refused\",\"why\":\"the address is at evil.test\"}'; exit 2",
            );
            let asked = wanted("https://h.example/x.gguf", "").unwrap();
            assert_eq!(
                told_by(&dir, &program, &asked),
                [
                    Told::Refused {
                        why: "the address is at evil.test".into()
                    },
                    Told::Ended {
                        well: false,
                        stopped: false,
                        why: None
                    },
                ]
            );
            let (dir, program) = stand_in(
                "complaint",
                "echo 'error: --to: no such directory' >&2; exit 2",
            );
            assert_eq!(
                told_by(&dir, &program, &asked),
                [Told::Ended {
                    well: false,
                    stopped: false,
                    why: Some("error: --to: no such directory".into())
                }]
            );
            // Into what is not a directory nothing is begun, nor by a program that is not there.
            let policy = dir.join("fetch.toml");
            assert!(begin(&program, &policy, &dir.join("none"), &asked, |_| {}).is_err());
            assert!(begin(
                &dir.join("none"),
                &policy,
                &dir.join("models"),
                &asked,
                |_| {}
            )
            .is_err());
        }

        #[test]
        fn a_fetch_that_is_stopped_ends_when_its_input_does_and_says_so() {
            // As the program does: it watches its input, and ends when that ends.
            let script = format!(
                "{COMING}\ncat > /dev/null\n{COMING}\necho '{{\"is\":\"stopped\"}}'\nexit 2"
            );
            let (dir, program) = stand_in("stopped", &script);
            let (told, took) = stopped_after_its_first(&dir, &program);
            let first = Told::Coming {
                bytes: 1,
                of: Some(10),
            };
            assert_eq!(told, [first, stopped()]);
            assert!(
                took < Duration::from_secs(4),
                "it ended, and was not ended ({took:?})"
            );
        }

        #[test]
        fn a_file_that_came_whole_as_it_was_stopped_is_told_as_fetched() {
            // It does not look at its input in time: the file is whole and has its name.
            let (dir, program) = stand_in("whole-anyway", &format!("{COMING}\nsleep 1\n{FETCHED}"));
            let (told, _) = stopped_after_its_first(&dir, &program);
            assert_eq!(told.len(), 3, "{told:?}");
            assert!(matches!(told[1], Told::Fetched { .. }), "{told:?}");
            assert_eq!(
                told[2],
                Told::Ended {
                    well: true,
                    stopped: false,
                    why: None
                }
            );
        }

        #[test]
        fn a_fetch_that_does_not_end_when_stopped_is_ended_and_what_it_left_is_removed() {
            // It says a little and then nothing, whatever becomes of its input, and has a file
            // half-written under its own number beside one under another's.
            let script = format!(
                "echo x > \"$6/.x.gguf.$$.77.part\"\necho x > \"$6/.y.gguf.1.77.part\"\n{COMING}\n\
                 exec sleep 600"
            );
            let (dir, program) = stand_in("killed", &script);
            let (told, took) = stopped_after_its_first(&dir, &program);
            assert_eq!(told.last(), Some(&stopped()), "{told:?}");
            assert!(
                took >= Duration::from_secs(4) && took < Duration::from_secs(30),
                "{took:?}"
            );
            let left: Vec<String> = std::fs::read_dir(dir.join("models"))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert_eq!(
                left,
                [".y.gguf.1.77.part"],
                "its own is removed, and not another's"
            );
        }

        #[test]
        fn what_a_program_leaves_behind_it_does_not_keep_its_ending_from_being_told() {
            // The program is ended; what it started lives on and holds its output open.
            let (dir, program) = stand_in("left-behind", &format!("{COMING}\nsleep 40\necho late"));
            let (told, took) = stopped_after_its_first(&dir, &program);
            assert_eq!(told.last(), Some(&stopped()), "{told:?}");
            assert!(took < Duration::from_secs(20), "{took:?}");
            // And one that closes its output and goes on is not followed for ever.
            let (dir, program) = stand_in("silent", "exec > /dev/null 2>&1\nexec sleep 600");
            let began = Instant::now();
            let told = told_by(
                &dir,
                &program,
                &wanted("https://h.example/x.gguf", "").unwrap(),
            );
            assert!(matches!(
                told.as_slice(),
                [Told::Ended {
                    well: false,
                    stopped: false,
                    why: Some(_)
                }]
            ));
            assert!(
                began.elapsed() < Duration::from_secs(40),
                "{:?}",
                began.elapsed()
            );
        }
    }
}
