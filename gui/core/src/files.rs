//! The files a run takes in and writes out, as the window handles them.
//!
//! Files are put into the run's `in` by being copied there: the run takes
//! a file when it has stood unchanged from one look to the next, so one
//! still being copied is not taken half written. What the run wrote into
//! its `out` is listed, and a text among it can be read to be shown.
//!
//! The window names a file in these directories by its name alone, and no
//! name is taken that could be a path: nothing here reads or writes
//! outside the two directories.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::Failed;

/// A file in `in` or `out`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listed {
    pub name: String,
    pub size: u64,
    /// When it was last written, in milliseconds since 1970: 0 if the system does not say.
    pub written_ms: u64,
}

/// No more files than this are listed.
pub const LISTED_AT_MOST: usize = 2000;
/// No more of a text than this is read to be shown.
pub const SHOWN_AT_MOST: u64 = 256 * 1024;

/// Whether a name is one file's name and nothing else: no separator, no
/// drive, not `.` or `..`, nothing that is not printed.
pub fn is_name(name: &str) -> bool {
    // Names that Windows takes for a device, whatever follows a dot in them; and names it
    // reads without their last dot or space, as another name.
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let numbered = stem.chars().count() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.ends_with(|c: char| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³'));
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || numbered;
    !name.is_empty()
        && name.len() <= 255
        && name != "."
        && name != ".."
        && !device
        && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', ':', '\0'])
        && !name.chars().any(char::is_control)
}

/// The files in a directory, newest first: files only, and none reached by a link.
pub fn list(directory: &Path) -> Result<Vec<Listed>, Failed> {
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        // Not made yet: the run makes it when it begins.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(Failed::new(
                "files",
                format!("{}: {error}", directory.display()),
            ))
        }
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        // What the entry is, not what a link at its name leads to.
        let Ok(about) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !about.is_file() || !is_name(&name) {
            continue;
        }
        let written_ms = about
            .modified()
            .ok()
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_millis() as u64);
        files.push(Listed {
            name,
            size: about.len(),
            written_ms,
        });
    }
    files.sort_by(|a, b| {
        b.written_ms
            .cmp(&a.written_ms)
            .then_with(|| a.name.cmp(&b.name))
    });
    files.truncate(LISTED_AT_MOST);
    Ok(files)
}

/// A word a person wrote is no longer than this, as bytes.
pub const NOTE_AT_MOST: usize = 64 << 10;

/// Put what a person wrote into a run's `in`, as a text file. The name it has there.
///
/// It is written whole beside `in` and then moved into it, so that a run that looks while it
/// is being written does not take half of it. `when` is the time, in milliseconds: the file is
/// named by it, and a name already there is not written over.
pub fn put_text(files_in: &Path, text: &str, when: u64) -> Result<String, Failed> {
    let fail = |why: String| Failed::new("put", why);
    let text = text.trim();
    if text.is_empty() {
        return Err(fail("there is nothing written to give the run".to_string()));
    }
    if text.len() > NOTE_AT_MOST {
        return Err(fail(format!(
            "what is written is longer than {NOTE_AT_MOST} bytes: give it as a file"
        )));
    }
    if text.chars().any(|c| c == '\0') {
        return Err(fail("what is written is not text".to_string()));
    }
    let Some(beside) = files_in.parent() else {
        return Err(fail("this run takes no files".to_string()));
    };
    std::fs::create_dir_all(files_in).map_err(|error| fail(error.to_string()))?;
    // Under a name of its own, which no other writing of this program or another has.
    static WRITTEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nth = WRITTEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let whole = beside.join(format!(".note-{when}-{}-{nth}.tmp", std::process::id()));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&whole)
        .and_then(|mut made| std::io::Write::write_all(&mut made, format!("{text}\n").as_bytes()));
    if let Err(error) = written {
        let _ = std::fs::remove_file(&whole);
        return Err(fail(error.to_string()));
    }
    for n in 1..=999u32 {
        let name = if n == 1 {
            format!("note-{when}.md")
        } else {
            format!("note-{when} ({n}).md")
        };
        let target = files_in.join(&name);
        // A link to it under the new name, which fails if the name is taken; then its first
        // name is let go. Where files cannot have two names, it is written under the new one.
        let put = std::fs::hard_link(&whole, &target).or_else(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                return Err(error);
            }
            let mut made = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)?;
            std::io::Write::write_all(&mut made, format!("{text}\n").as_bytes())
        });
        match put {
            Ok(()) => {
                let _ = std::fs::remove_file(&whole);
                return Ok(name);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                let _ = std::fs::remove_file(&whole);
                return Err(fail(error.to_string()));
            }
        }
    }
    let _ = std::fs::remove_file(&whole);
    Err(fail("there are too many notes of that moment".to_string()))
}

/// Copy a file into a run's `in`, under its own name. The name it has there.
///
/// A file of that name already there is not written over: the copy is given
/// a name beside it (`talk (2).mp3`).
pub fn put_in(files_in: &Path, source: &Path) -> Result<String, Failed> {
    let about = std::fs::metadata(source)
        .map_err(|error| Failed::new("put", format!("{}: {error}", source.display())))?;
    if !about.is_file() {
        return Err(Failed::new(
            "put",
            format!("{} is not a file", source.display()),
        ));
    }
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| is_name(name));
    let Some(name) = name else {
        return Err(Failed::new("put", "the file's name is not one a run takes"));
    };
    std::fs::create_dir_all(files_in).map_err(|error| Failed::new("put", error.to_string()))?;
    let (stem, ending) = match name.rfind('.') {
        Some(at) if at > 0 => (&name[..at], &name[at..]),
        _ => (name, ""),
    };
    for n in 1..=999u32 {
        let as_name = if n == 1 {
            name.to_string()
        } else {
            format!("{stem} ({n}){ending}")
        };
        let target = files_in.join(&as_name);
        let mut made = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(made) => made,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(Failed::new("put", error.to_string())),
        };
        let copied =
            std::fs::File::open(source).and_then(|mut from| std::io::copy(&mut from, &mut made));
        if let Err(error) = copied.and_then(|_| made.sync_all()) {
            drop(made);
            // Not the half of it.
            let _ = std::fs::remove_file(&target);
            return Err(Failed::new("put", error.to_string()));
        }
        return Ok(as_name);
    }
    Err(Failed::new(
        "put",
        "there are too many files of that name there already",
    ))
}

/// The program of the system that shows a directory in its file manager, and what it is given.
pub fn revealing(directory: &Path) -> (&'static str, Vec<std::ffi::OsString>) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    (program, vec![directory.as_os_str().to_os_string()])
}

/// Show a directory in the system's file manager. It is made first if it is not there yet.
pub fn reveal(directory: &Path) -> Result<(), Failed> {
    std::fs::create_dir_all(directory).map_err(|error| Failed::new("reveal", error.to_string()))?;
    let (program, args) = revealing(directory);
    std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| Failed::new("reveal", format!("{program}: {error}")))
}

/// A text the run wrote out, to be shown: its letters, and whether there was more than is shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Text {
    pub text: String,
    pub cut: bool,
}

/// Where a file of this name in this directory is, if it is a file there and not a link.
pub fn named(directory: &Path, name: &str) -> Result<PathBuf, Failed> {
    if !is_name(name) {
        return Err(Failed::new("files", "that is not the name of a file there"));
    }
    let file = directory.join(name);
    match std::fs::symlink_metadata(&file) {
        Ok(about) if about.is_file() => {}
        Ok(_) => return Err(Failed::new("files", "that is not a file")),
        Err(error) => return Err(Failed::new("files", error.to_string())),
    }
    // And where it truly is, is in that directory as it truly is.
    let real =
        |path: &Path| crate::truly(path).map_err(|error| Failed::new("files", error.to_string()));
    let (file, directory) = (real(&file)?, real(directory)?);
    if file.parent() != Some(directory.as_path()) {
        return Err(Failed::new("files", "that is not a file there"));
    }
    Ok(file)
}

/// Read a text among what a run wrote out.
pub fn read_text(files_out: &Path, name: &str) -> Result<Text, Failed> {
    let file = named(files_out, name)?;
    let mut data = Vec::new();
    std::fs::File::open(&file)
        .and_then(|from| from.take(SHOWN_AT_MOST + 1).read_to_end(&mut data))
        .map_err(|error| Failed::new("files", error.to_string()))?;
    let cut = data.len() as u64 > SHOWN_AT_MOST;
    data.truncate(SHOWN_AT_MOST as usize);
    if data.contains(&0) {
        return Err(Failed::new("files", "that file is not text"));
    }
    let text = String::from_utf8_lossy(&data);
    // Shown as text: nothing that moves a cursor.
    let text = text
        .chars()
        .map(|c| {
            if c == '\n' || c == '\t' || !c.is_control() {
                c
            } else {
                ' '
            }
        })
        .collect();
    Ok(Text { text, cut })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pscript-gui-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_name_is_one_files_name_and_nothing_else() {
        for name in ["talk.mp3", "звіт 1.md", "a (2).txt", ".hidden", "no ending"] {
            assert!(is_name(name), "{name}");
        }
        let long = "x".repeat(256);
        for name in ["COM", "COM10", "CONSOLE", "nulls.txt", "LPTx", "a.b"] {
            assert!(is_name(name), "{name}");
        }
        for name in [
            "CON",
            "nul",
            "NUL.txt",
            "com1",
            "LPT9.md",
            "aux.tar.gz",
            "a.",
            "a ",
            "prn ",
            "conin$",
            "COM¹",
            "lpt²",
        ] {
            assert!(!is_name(name), "{name:?}");
        }
        for name in [
            "", ".", "..", "a/b", "a\\b", "C:x", "a\0b", "a\nb", "../a", &long,
        ] {
            assert!(!is_name(name), "{name:?}");
        }
    }

    #[test]
    fn the_files_of_a_directory_are_listed_and_nothing_else_there() {
        let dir = place("list");
        assert_eq!(list(&dir.join("not-made-yet")).unwrap(), []);
        std::fs::write(dir.join("b.md"), b"12345").unwrap();
        std::fs::write(dir.join("a.md"), b"1").unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", dir.join("link.md")).unwrap();
        let listed = list(&dir).unwrap();
        let mut names: Vec<_> = listed
            .iter()
            .map(|file| (file.name.as_str(), file.size))
            .collect();
        names.sort();
        assert_eq!(names, [("a.md", 1), ("b.md", 5)]);
        assert!(listed.iter().all(|file| file.written_ms > 0));
    }

    #[test]
    fn a_file_is_put_in_under_its_name_and_never_over_another() {
        let (from, into) = (place("from"), place("into").join("in"));
        std::fs::write(from.join("talk.mp3"), b"sound").unwrap();
        assert_eq!(put_in(&into, &from.join("talk.mp3")).unwrap(), "talk.mp3");
        assert_eq!(std::fs::read(into.join("talk.mp3")).unwrap(), b"sound");
        std::fs::write(from.join("talk.mp3"), b"another").unwrap();
        assert_eq!(
            put_in(&into, &from.join("talk.mp3")).unwrap(),
            "talk (2).mp3"
        );
        assert_eq!(
            put_in(&into, &from.join("talk.mp3")).unwrap(),
            "talk (3).mp3"
        );
        assert_eq!(std::fs::read(into.join("talk.mp3")).unwrap(), b"sound");
        assert_eq!(
            std::fs::read(into.join("talk (2).mp3")).unwrap(),
            b"another"
        );
        // A name without an ending, and one that begins with a dot.
        std::fs::write(from.join("notes"), b"n").unwrap();
        std::fs::write(from.join(".env"), b"e").unwrap();
        put_in(&into, &from.join("notes")).unwrap();
        assert_eq!(put_in(&into, &from.join("notes")).unwrap(), "notes (2)");
        put_in(&into, &from.join(".env")).unwrap();
        assert_eq!(put_in(&into, &from.join(".env")).unwrap(), ".env (2)");
        // What is not a file is not put in.
        assert!(put_in(&into, &from).unwrap_err().why.contains("not a file"));
        assert_eq!(put_in(&into, &from.join("none")).unwrap_err().what, "put");
    }

    #[test]
    fn a_directory_is_shown_by_the_systems_own_program_and_given_as_one_argument() {
        let (program, args) = revealing(Path::new("/runs/a b; rm -rf x"));
        assert!(["explorer", "open", "xdg-open"].contains(&program));
        assert_eq!(args, [std::ffi::OsString::from("/runs/a b; rm -rf x")]);
    }

    #[test]
    fn a_text_written_out_is_read_to_be_shown_and_nothing_outside_is() {
        let dir = place("read");
        std::fs::write(dir.join("heard-1.md"), "Добрий день.\x1b[2J\n").unwrap();
        let text = read_text(&dir, "heard-1.md").unwrap();
        assert_eq!(
            text,
            Text {
                text: "Добрий день. [2J\n".into(),
                cut: false
            }
        );
        std::fs::write(dir.join("long.md"), vec![b'x'; SHOWN_AT_MOST as usize + 5]).unwrap();
        let long = read_text(&dir, "long.md").unwrap();
        assert!(long.cut && long.text.len() == SHOWN_AT_MOST as usize);
        std::fs::write(dir.join("whole.md"), vec![b'x'; SHOWN_AT_MOST as usize]).unwrap();
        assert!(!read_text(&dir, "whole.md").unwrap().cut);
        std::fs::write(dir.join("picture.bin"), b"a\0b").unwrap();
        assert!(read_text(&dir, "picture.bin")
            .unwrap_err()
            .why
            .contains("not text"));
        for name in ["../read/heard-1.md", "/etc/passwd", "", ".."] {
            assert!(
                read_text(&dir, name)
                    .unwrap_err()
                    .why
                    .contains("not the name"),
                "{name}"
            );
        }
        std::fs::create_dir(dir.join("sub")).unwrap();
        assert!(read_text(&dir, "sub")
            .unwrap_err()
            .why
            .contains("not a file"));
        assert_eq!(read_text(&dir, "none.md").unwrap_err().what, "files");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/passwd", dir.join("link.md")).unwrap();
            assert!(read_text(&dir, "link.md")
                .unwrap_err()
                .why
                .contains("not a file"));
        }
    }

    #[test]
    fn what_a_person_wrote_is_put_in_whole_as_a_text_file() {
        let dir = std::env::temp_dir().join(format!("pscript-gui-note-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files_in = dir.join("things").join("in");
        assert_eq!(
            put_text(&files_in, "  What does it say?\n\n", 1_767_000_000).unwrap(),
            "note-1767000000.md"
        );
        assert_eq!(
            std::fs::read_to_string(files_in.join("note-1767000000.md")).unwrap(),
            "What does it say?\n"
        );
        // A second of the same moment is put beside the first, not over it; and in any language.
        assert_eq!(
            put_text(&files_in, "Що тут сказано?", 1_767_000_000).unwrap(),
            "note-1767000000 (2).md"
        );
        assert_eq!(
            std::fs::read_to_string(files_in.join("note-1767000000 (2).md")).unwrap(),
            "Що тут сказано?\n"
        );
        // Nothing is left beside `in` of the writing.
        let beside: Vec<_> = std::fs::read_dir(dir.join("things"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(beside, ["in"]);
        for (text, why) in [
            ("", "nothing written"),
            ("  \n ", "nothing written"),
            ("a\0b", "not text"),
        ] {
            assert!(
                put_text(&files_in, text, 1).unwrap_err().why.contains(why),
                "{text:?}"
            );
        }
        let long = "x".repeat(NOTE_AT_MOST + 1);
        assert!(put_text(&files_in, &long, 1)
            .unwrap_err()
            .why
            .contains("longer than"));
        assert_eq!(
            put_text(&files_in, &"x".repeat(NOTE_AT_MOST), 2).unwrap(),
            "note-2.md"
        );
        assert_eq!(list(&files_in).unwrap().len(), 3);
    }
}
