//! The two programs the window runs, and where they are.
//!
//! `pscript` (the Python package's command) makes runs; `pscript-run` (the
//! kernel) carries them out. Each is looked for where the person said it
//! is, then (by the shell) among the programs the window was installed
//! with, then beside the window's own program, then along `PATH`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::{ran, shown, Failed};

/// Where the two programs are, as far as they were found.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Tools {
    pub pscript: Option<PathBuf>,
    pub pscript_run: Option<PathBuf>,
    /// What `pscript --version` printed, if it could be run.
    pub version: Option<String>,
}

/// A program's file name on this system.
fn named(program: &str) -> String {
    if cfg!(windows) {
        format!("{program}.exe")
    } else {
        program.to_string()
    }
}

/// The program of this name in one of these directories: the first there is.
pub fn among(program: &str, places: &[PathBuf]) -> Option<PathBuf> {
    let name = named(program);
    places
        .iter()
        .map(|place| place.join(&name))
        .find(|file| file.is_file())
}

/// The directories of `PATH`, in its order.
pub fn path_of(var: Option<&OsStr>) -> Vec<PathBuf> {
    var.map(|path| {
        std::env::split_paths(path)
            .filter(|p| !p.as_os_str().is_empty())
            .collect()
    })
    .unwrap_or_default()
}

/// Find a program: where it was said to be if that is a file, else beside
/// the window's program, else along `PATH`. What was said and is not there
/// is not passed over for another: the person named it.
pub fn find(
    program: &str,
    said: Option<&Path>,
    beside: Option<&Path>,
    path: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(said) = said {
        return said.is_file().then(|| said.to_path_buf());
    }
    let mut places: Vec<PathBuf> = beside.map(Path::to_path_buf).into_iter().collect();
    places.extend(path.iter().cloned());
    among(program, &places)
}

/// What `pscript --version` prints: `Failed` if it cannot be run or fails.
pub fn version(pscript: &Path) -> Result<String, Failed> {
    // A file that was named and is not the program may never end: it is given ten seconds.
    let out = ran(
        "tools",
        Command::new(pscript).arg("--version"),
        Duration::from_secs(10),
    )?;
    if !out.well {
        return Err(Failed::new("tools", shown(&out.err, 400)));
    }
    Ok(shown(&out.out, 100))
}

/// Find both programs and ask the first which it is.
pub fn probe(
    said_pscript: Option<&Path>,
    said_run: Option<&Path>,
    beside: Option<&Path>,
    path: &[PathBuf],
) -> Tools {
    let pscript = find("pscript", said_pscript, beside, path);
    let pscript_run = find("pscript-run", said_run, beside, path);
    let version = pscript.as_deref().and_then(|file| version(file).ok());
    Tools {
        pscript,
        pscript_run,
        version,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pscript-gui-tools-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_program_is_found_where_it_was_said_to_be_then_beside_then_along_the_path() {
        let (beside, first, second) = (place("beside"), place("first"), place("second"));
        let name = named("pscript");
        for dir in [&beside, &second] {
            std::fs::write(dir.join(&name), b"").unwrap();
        }
        let path = vec![first.clone(), second.clone()];
        assert_eq!(
            find("pscript", None, Some(&beside), &path),
            Some(beside.join(&name))
        );
        assert_eq!(find("pscript", None, None, &path), Some(second.join(&name)));
        assert_eq!(
            find("pscript", None, Some(&first), std::slice::from_ref(&first)),
            None
        );
        // What was said is taken if it is a file, and nothing else in its place if it is not.
        let said = second.join(&name);
        assert_eq!(
            find("pscript", Some(&said), Some(&beside), &path),
            Some(said)
        );
        assert_eq!(
            find("pscript", Some(&first.join("none")), Some(&beside), &path),
            None
        );
        // A directory of the program's name is not the program.
        std::fs::create_dir(first.join(&name)).unwrap();
        assert_eq!(find("pscript", None, None, &path), Some(second.join(&name)));
    }

    #[test]
    fn the_path_is_read_in_its_order_and_without_its_empty_places() {
        let joined = std::env::join_paths(["/a", "", "/b"]).unwrap();
        assert_eq!(
            path_of(Some(&joined)),
            vec![PathBuf::from("/a"), PathBuf::from("/b")]
        );
        assert!(path_of(None).is_empty());
    }

    #[test]
    fn a_program_that_is_not_there_is_not_asked_which_it_is() {
        let tools = probe(Some(Path::new("/nowhere/pscript")), None, None, &[]);
        assert_eq!(
            tools,
            Tools {
                pscript: None,
                pscript_run: None,
                version: None
            }
        );
        assert_eq!(
            version(Path::new("/nowhere/pscript")).unwrap_err().what,
            "tools"
        );
    }
}
