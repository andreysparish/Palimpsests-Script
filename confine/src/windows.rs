//! Confinement on Windows: the actor's program runs in an AppContainer.
//!
//! A process here does not confine itself, and no program of the system
//! does it either: the process is made confined, by whoever starts it. So
//! on Windows the launcher starts the actor's program through `run` and
//! waits for it, where on the other systems it becomes the program.
//!
//! An AppContainer is the system's own kind of confined process. One has a
//! name of its own, and is allowed only what is opened to that name or to
//! all AppContainers:
//!
//! - files: it can read and run what the system opens to all of them (the
//!   system's own directories and what is installed for every user), and
//!   nothing of a user's own files. `run` opens to it, by adding an entry
//!   for its name to their access lists, the paths given to read, the
//!   paths given to write, and the directory it starts in, as a place to
//!   stand and nothing more;
//! - no network, the machine's own addresses included (this is kept by the
//!   system's firewall service, and holds while that runs);
//! - nothing that is open in the launcher but its input and its outputs,
//!   and no console;
//! - no other process of the user: it cannot open one, to read, write, or
//!   end it;
//! - the user's settings (the registry) only to read, as far as the system
//!   shows them to every AppContainer.
//!
//! A path given to read whose access list this user may not change (a
//! program installed for everyone, say) is left as it is: the process has
//! of it what the system opens to every AppContainer. Adding an entry to a
//! directory writes it to everything under it, which takes time for a
//! large one. Two actors given exactly the same paths, started in the same
//! place, share a name and are not kept from each other.
//!
//! The system makes no such process unless the one that starts it has
//! `LOCALAPPDATA` in its environment, so the kernel passes that one on to
//! the launcher.
//!
//! What it leaves behind: the AppContainer is made known to the system
//! under its name (an entry in the user's settings, and an empty directory
//! among the user's local application data), and that and the entries in
//! the access lists stay when the run is over. The name is worked out from the paths, so the same run uses the
//! same name again and adds nothing new, and a name is allowed nothing that
//! was not given to a run with exactly these paths. Nothing here takes the
//! entries off again. A file `pscript-confine.lock` is left among the
//! user's local application data: it is what the launchers of this user
//! take turns by (see `turn`).
//!
//! The turns are among launchers that have the same `LOCALAPPDATA`: those
//! of one user, started as the kernel starts them. A process of that user
//! that holds the file keeps every confined process from starting; one is
//! then refused, after a minute, and not waited for without end.
//!
//! What it is not: tried anywhere but on the machines CI runs on; a limit
//! on memory, processor time or the number of processes; proof against a
//! link put where a path was between the look at the path and the entry
//! being added.
//!
//! The name and the command line are plain data: they are made, and
//! tested, on any system.

use std::path::Path;

use crate::Spec;

#[cfg(windows)]
mod sys;

/// Rights over files, as the system numbers them.
#[cfg(windows)]
mod rights {
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const GENERIC_EXECUTE: u32 = 0x2000_0000;
    const DELETE: u32 = 0x0001_0000;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const FILE_TRAVERSE: u32 = 0x20;
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    pub const READING: u32 = GENERIC_READ | GENERIC_EXECUTE;
    pub const WRITING: u32 = READING | GENERIC_WRITE | DELETE;
    /// To be in a directory, without seeing what is in it.
    pub const STANDING: u32 = FILE_TRAVERSE | FILE_READ_ATTRIBUTES | SYNCHRONIZE;
    /// Passed on to everything under a directory.
    pub const TO_ALL_UNDER: u32 = 3;
}

/// The name of the AppContainer for these paths and this place to start
/// in: the same for the same, another for any other.
///
/// It is a digest written out here (FNV-1a, twice, begun differently), so
/// that it is the same whatever this was built with. It is not one that
/// holds against someone choosing paths to make two names meet: the paths
/// are those of whoever describes the run.
pub fn container_name(spec: &Spec, starts_in: &Path) -> String {
    let part = |begun: u64| {
        let mut digest: u64 = begun;
        let mut take = |bytes: &[u8]| {
            for &byte in bytes {
                digest = (digest ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        // How many, and how long each is, go in too: so that no two
        // givings come to the same bytes.
        for paths in [&spec.reads, &spec.writes] {
            take(&(paths.len() as u64).to_le_bytes());
            for path in paths {
                let bytes = path.as_os_str().as_encoded_bytes();
                take(&(bytes.len() as u64).to_le_bytes());
                take(bytes);
            }
        }
        let starts_in = starts_in.as_os_str().as_encoded_bytes();
        take(&(starts_in.len() as u64).to_le_bytes());
        take(starts_in);
        // Last, and so needing no length: whose confinement this is.
        take(spec.apart.as_bytes());
        digest
    };
    format!(
        "pscript-{:016x}{:016x}",
        part(0xcbf2_9ce4_8422_2325),
        part(0x6c62_272e_07bb_0142)
    )
}

const QUOTE: u16 = b'"' as u16;
const BACKSLASH: u16 = b'\\' as u16;

/// The line a program is started with, as its own start-up code will take
/// it apart again: each part in quotes, a quote inside a part written with
/// a backslash before it, and backslashes doubled where a quote follows.
pub fn command_line(parts: &[Vec<u16>]) -> Result<Vec<u16>, String> {
    let mut line = Vec::new();
    for part in parts {
        if part.contains(&0) {
            return Err("a zero in an argument".into());
        }
        if !line.is_empty() {
            line.push(u16::from(b' '));
        }
        line.push(QUOTE);
        let mut backslashes = 0;
        for &unit in part {
            if unit == BACKSLASH {
                backslashes += 1;
            } else {
                if unit == QUOTE {
                    // The backslashes before it once more, and one for it.
                    line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
                }
                backslashes = 0;
            }
            line.push(unit);
        }
        // Those at the end stand before the closing quote.
        line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
        line.push(QUOTE);
    }
    Ok(line)
}

/// A path without the prefix that marks it as taken literally, where it
/// can be written without: a program is started by its plain name.
pub fn plain(path: &Path) -> std::path::PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}").into();
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.into(),
        _ => path.to_path_buf(),
    }
}

/// Whether a program is one the command interpreter runs: its line is taken
/// apart by other rules, and what is written here would not hold there.
pub fn is_batch(program: &Path) -> bool {
    program
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("bat") || extension.eq_ignore_ascii_case("cmd")
        })
}

/// The system's code for "access is denied".
#[cfg(windows)]
const DENIED: i32 = 5;

/// Whether an AppContainer can be had here.
#[cfg(windows)]
pub fn available() -> bool {
    let name: Vec<u16> = "pscript-probe".encode_utf16().collect();
    sys::derive(&name).is_ok()
}

/// The turn to change what processes are allowed: held by one at a time
/// among all that keep it in `dir`, until what this gives is let go of.
///
/// What a path allows is read, added to and written back. Two doing that
/// at once to the same place, as the processes of one run do to where
/// they all start, would leave the entry of one of them out, and its
/// process without what it was given.
pub fn turn(dir: &Path) -> Result<std::fs::File, String> {
    turn_within(dir, std::time::Duration::from_secs(60))
}

/// The same, waited for no longer than this.
pub fn turn_within(dir: &Path, waited: std::time::Duration) -> Result<std::fs::File, String> {
    let file = dir.join("pscript-confine.lock");
    let failed = |error: std::io::Error| format!("{}: {error}", file.display());
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&file)
        .map_err(failed)?;
    let until = std::time::Instant::now() + waited;
    loop {
        match held.try_lock() {
            Ok(()) => return Ok(held),
            Err(std::fs::TryLockError::WouldBlock) if std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(format!(
                    "{}: held by another for too long: nothing is opened to the confined process",
                    file.display()
                ));
            }
            Err(std::fs::TryLockError::Error(error)) => return Err(failed(error)),
        }
    }
}

/// Start the program in an AppContainer that is allowed what `spec` gives,
/// wait for it, and give the code it ended with.
#[cfg(windows)]
pub fn run(spec: &Spec, program: &Path, args: &[std::ffi::OsString]) -> Result<i32, String> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |text: &std::ffi::OsStr| -> Vec<u16> { text.encode_wide().collect() };
    if is_batch(program) {
        return Err(format!(
            "{}: a batch file is not started confined",
            program.display()
        ));
    }
    let Some(kept) = std::env::var_os("LOCALAPPDATA") else {
        return Err(
            "LOCALAPPDATA is not set: the system makes no confined process without it".into(),
        );
    };
    let starts_in = std::env::current_dir().map_err(|error| format!("where this is: {error}"))?;
    let name: Vec<u16> = container_name(spec, &starts_in).encode_utf16().collect();
    // One at a time from here until all is opened: see `turn`.
    let turn = turn(Path::new(&kept))?;
    let sid = sys::container(&name).map_err(|error| error.to_string())?;
    let opened = |path: &Path, wanted: u32, under: u32| {
        match sys::grant(&wide(path.as_os_str()), &sid, wanted, under) {
            Ok(()) => Ok(()),
            // What this user may not change the access list of, and is only
            // to be read: left as it is. The process then has of it what
            // the system opens to every AppContainer, or nothing.
            Err(error) if wanted != rights::WRITING && error.raw_os_error() == Some(DENIED) => {
                Ok(())
            }
            Err(error) => Err(format!(
                "{}: cannot be opened to the confined process: {error}",
                path.display()
            )),
        }
    };
    for (paths, allowed) in [
        (&spec.reads, rights::READING),
        (&spec.writes, rights::WRITING),
    ] {
        for path in paths {
            let real = path
                .canonicalize()
                .map_err(|error| format!("{}: {error}", path.display()))?;
            if real != *path {
                return Err(format!(
                    "{} leads to {}: a path is given as it really is, with no links in it",
                    path.display(),
                    real.display()
                ));
            }
            let under = if real.is_dir() {
                rights::TO_ALL_UNDER
            } else {
                0
            };
            opened(path, allowed, under)?;
        }
    }
    opened(&starts_in, rights::STANDING, 0)?;
    // Before the program is started: it is waited for, and others are not to wait for it.
    drop(turn);
    let program = plain(program);
    let mut parts = vec![wide(program.as_os_str())];
    parts.extend(args.iter().map(|arg| wide(arg)));
    let line = command_line(&parts)?;
    sys::start(&wide(program.as_os_str()), &line, &sid)
        .map(|code| code as i32)
        .map_err(|error| format!("the program cannot be started confined: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(parts: &[&str]) -> String {
        let parts: Vec<Vec<u16>> = parts
            .iter()
            .map(|part| part.encode_utf16().collect())
            .collect();
        String::from_utf16(&command_line(&parts).unwrap()).unwrap()
    }

    /// Take a line apart as a program's start-up code does.
    fn apart(line: &str) -> Vec<String> {
        let (mut parts, mut part, mut inside, mut any) = (Vec::new(), String::new(), false, false);
        let letters: Vec<char> = line.chars().collect();
        let mut at = 0;
        while at < letters.len() {
            let mut backslashes = 0;
            while at < letters.len() && letters[at] == '\\' {
                backslashes += 1;
                at += 1;
            }
            if at < letters.len() && letters[at] == '"' {
                part.extend(std::iter::repeat_n('\\', backslashes / 2));
                if backslashes % 2 == 1 {
                    part.push('"');
                } else {
                    inside = !inside;
                    any = true;
                }
                at += 1;
                continue;
            }
            part.extend(std::iter::repeat_n('\\', backslashes));
            if at == letters.len() {
                break;
            }
            if letters[at] == ' ' && !inside {
                if any || !part.is_empty() {
                    parts.push(std::mem::take(&mut part));
                }
                any = false;
            } else {
                part.push(letters[at]);
            }
            at += 1;
        }
        if any || !part.is_empty() {
            parts.push(part);
        }
        parts
    }

    #[test]
    fn the_turn_is_one_at_a_time_and_passed_on_when_let_go_of() {
        let dir = std::env::temp_dir().join(format!("pscript-turn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = turn(&dir).unwrap();
        // Another that would take it has to wait: asked without waiting, it is told so.
        let other = std::fs::File::open(dir.join("pscript-confine.lock")).unwrap();
        assert!(matches!(
            other.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        drop(other);
        // And one that waits only so long is refused when that is over.
        let refused = turn_within(&dir, std::time::Duration::from_millis(50)).unwrap_err();
        assert!(
            refused.contains("held by another for too long"),
            "{refused}"
        );
        let (said, heard) = std::sync::mpsc::channel();
        let waiting = {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let second = turn(&dir).unwrap();
                said.send(()).unwrap();
                drop(second);
            })
        };
        assert!(heard
            .recv_timeout(std::time::Duration::from_millis(200))
            .is_err());
        drop(first);
        heard
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        waiting.join().unwrap();
        // Where it cannot be kept there is no turn, and nothing is opened to anyone.
        assert!(turn(&dir.join("not-there")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_line_is_taken_apart_into_what_it_was_made_of() {
        assert_eq!(
            line(&["C:\\a b\\p.exe", "x", ""]),
            "\"C:\\a b\\p.exe\" \"x\" \"\""
        );
        assert_eq!(line(&["a\"b"]), "\"a\\\"b\"");
        assert_eq!(line(&["a\\"]), "\"a\\\\\"");
        assert_eq!(line(&["a\\\\\"b"]), "\"a\\\\\\\\\\\"b\"");
        let hard = [
            vec!["p", "plain", "two words", "", "tab\there"],
            vec!["p", "quote\"inside", "\"", "\"\"", "ends with quote\""],
            vec!["p", "back\\slash", "ends\\", "ends\\\\", "\\", "\\\\\""],
            vec!["p", "a\\\"b", "a\\\\\"b", "x\" \"y", "\" --flag \""],
            vec![
                "C:\\Program Files\\x\\p.exe",
                "C:\\dir\\",
                "\\\\?\\C:\\x y\\",
            ],
        ];
        for parts in hard {
            assert_eq!(apart(&line(&parts)), parts, "{}", line(&parts));
        }
        // A zero would end the line early: refused.
        assert!(command_line(&[vec![65, 0, 66]]).is_err());
        assert!(command_line(&[]).unwrap().is_empty());
    }

    #[test]
    fn the_name_is_the_same_for_the_same_and_another_for_any_other() {
        let spec = Spec {
            reads: vec!["C:\\run\\actor.exe".into(), "C:\\run\\given".into()],
            writes: vec!["C:\\run\\own".into()],
            apart: "worker".into(),
        };
        let here = Path::new("C:\\run");
        let name = container_name(&spec, here);
        assert_eq!(name, container_name(&spec.clone(), here));
        // A name the system takes: short, and of plain letters.
        assert!(name.len() == 40 && name.starts_with("pscript-"));
        assert!(name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-'));
        // Any other paths, or the same given another way, is another name.
        let mut others = vec![container_name(&spec, Path::new("C:\\other"))];
        let mut other = spec.clone();
        other.writes.clear();
        others.push(container_name(&other, here));
        let mut other = spec.clone();
        other.reads.push(other.writes.remove(0));
        others.push(container_name(&other, here));
        let mut other = spec.clone();
        other.reads.swap(0, 1);
        others.push(container_name(&other, here));
        others.push(container_name(&Spec::default(), here));
        // Two actors with the same program and paths are not in one container.
        let mut other = spec.clone();
        other.apart = "planner".into();
        others.push(container_name(&other, here));
        other.apart = String::new();
        others.push(container_name(&other, here));
        // Nor does a name make up for a start directory that differs by as much.
        other.apart = "orker".into();
        others.push(container_name(&other, Path::new("C:\\runw")));
        // A start directory of the same length is still another.
        others.push(container_name(&spec, Path::new("C:\\rux")));
        // Where one path ends and the next begins is part of it.
        for reads in [["C:\\ab", "C:\\c"], ["C:\\a", "bC:\\c"]] {
            let reads = reads.iter().map(Into::into).collect();
            let split = Spec {
                reads,
                writes: Vec::new(),
                apart: String::new(),
            };
            others.push(container_name(&split, here));
        }
        others.push(name);
        let all = others.len();
        others.sort();
        others.dedup();
        assert_eq!(others.len(), all);
    }

    #[test]
    fn a_program_is_started_by_its_plain_name() {
        for (given, plainly) in [
            (r"\\?\C:\a b\p.exe", r"C:\a b\p.exe"),
            (r"\\?\UNC\server\share\p.exe", r"\\server\share\p.exe"),
            (r"C:\a\p.exe", r"C:\a\p.exe"),
            (r"\\server\share\p.exe", r"\\server\share\p.exe"),
            // Not a drive: left as it is.
            (r"\\?\Volume{1234}\p.exe", r"\\?\Volume{1234}\p.exe"),
            (r"\\?\", r"\\?\"),
        ] {
            assert_eq!(plain(Path::new(given)), Path::new(plainly), "{given}");
        }
    }

    #[test]
    fn a_batch_file_is_known_by_its_ending() {
        for name in ["C:\\x\\run.bat", "run.CMD", "a b.Bat"] {
            assert!(is_batch(Path::new(name)), "{name}");
        }
        for name in ["C:\\x\\run.exe", "run", "bat", "run.bat.exe", "cmd.exe"] {
            assert!(!is_batch(Path::new(name)), "{name}");
        }
    }
}
