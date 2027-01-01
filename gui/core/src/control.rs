//! A run's own files, as far as the window reads or writes them.
//!
//! A run is a directory: `run.json` says where its journal, its things and
//! its watchdog's directory are. In the watchdog's directory the run looks
//! for three files, and the window writes those three and no other: `end`
//! asks the run to end in order, `stop` is a full stop, and `resume` asks
//! it to let go on what is paused. The window also says
//! whether `stop` or `running` is there, since no run begins while one is.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::Failed;

pub const END_FILE: &str = "end";
pub const STOP_FILE: &str = "stop";
pub const RUNNING_FILE: &str = "running";
pub const RESUME_FILE: &str = "resume";
/// Under what name the window asks for what was paused to go on: the run records it.
pub const AS_WINDOW: &str = "window";
/// A run's description is not read past this.
const DESCRIPTION_AT_MOST: u64 = 16 << 20;

/// Where a run keeps what, as its description says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Places {
    pub directory: PathBuf,
    pub description: PathBuf,
    pub journal: PathBuf,
    pub key: Option<PathBuf>,
    pub watch: PathBuf,
    /// Where files are put in and written out, if the run takes files.
    pub files_in: Option<PathBuf>,
    pub files_out: Option<PathBuf>,
    /// Where the run shows what it holds for a person, if it shows it anywhere.
    pub held: Option<PathBuf>,
    pub actors: Vec<String>,
}

/// A place named in a run's description, from the run's directory. It is
/// under that directory: a description that names a place elsewhere, or by
/// way of `..`, is not one this window made, and is not followed.
fn under(directory: &Path, named: &str, what: &str) -> Result<PathBuf, Failed> {
    let path = Path::new(named);
    let plain = !named.is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    if !plain {
        return Err(Failed::new(
            "run",
            format!("the run's description names {what} outside its directory"),
        ));
    }
    Ok(directory.join(path))
}

/// Whether a place, as far as it is there, is truly under the run's directory: not by way of
/// a link that leads out of it. What is not there yet is the run's to make.
fn truly_under(root: &Path, place: &Path) -> bool {
    match crate::truly(place) {
        Ok(real) => real.starts_with(root),
        // A link that leads nowhere yet could lead anywhere later.
        Err(_) if place.symlink_metadata().is_ok() => false,
        Err(_) => place
            .parent()
            .is_none_or(|parent| parent == root || truly_under(root, parent)),
    }
}

/// Read where a run in this directory keeps what.
pub fn places(directory: &Path) -> Result<Places, Failed> {
    if !directory.is_absolute() {
        return Err(Failed::new(
            "run",
            "a run is named by its directory in full, from the root",
        ));
    }
    // The directory as it truly is: every place of the run is held to be under this.
    let directory = &crate::truly(directory)
        .map_err(|error| Failed::new("run", format!("{}: {error}", directory.display())))?;
    let description = directory.join("run.json");
    let size = std::fs::metadata(&description)
        .map_err(|error| Failed::new("run", format!("{}: {error}", description.display())))?
        .len();
    if size > DESCRIPTION_AT_MOST {
        return Err(Failed::new(
            "run",
            "the run's description is too large to be one",
        ));
    }
    let text = std::fs::read_to_string(&description)
        .map_err(|error| Failed::new("run", format!("{}: {error}", description.display())))?;
    let run: Value = serde_json::from_str(&text).map_err(|error| {
        Failed::new("run", format!("the run's description is not JSON: {error}"))
    })?;
    let named = |key: &str| run.get(key).and_then(Value::as_str);
    let journal = under(directory, named("journal").unwrap_or(""), "its journal")?;
    let key = named("journal_key")
        .map(|key| under(directory, key, "its key"))
        .transpose()?;
    let watch = run
        .get("watchdog")
        .and_then(|w| w.get("dir"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let watch = under(directory, watch, "its watchdog's directory")?;
    let things = named("things")
        .map(|things| under(directory, things, "its things"))
        .transpose()?;
    let held = named("held")
        .map(|held| under(directory, held, "what it holds"))
        .transpose()?;
    let actors = run
        .get("actors")
        .and_then(Value::as_array)
        .map(|actors| {
            actors
                .iter()
                .filter_map(|actor| actor.pointer("/manifest/actor/id").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    // Where files are put in and written out is under the things, and is held to as they are.
    let files_in = things.as_ref().map(|things| things.join("in"));
    let files_out = things.as_ref().map(|things| things.join("out"));
    let named = [
        Some(&journal),
        key.as_ref(),
        Some(&watch),
        things.as_ref(),
        files_in.as_ref(),
        files_out.as_ref(),
        held.as_ref(),
    ];
    if named
        .into_iter()
        .flatten()
        .any(|place| !truly_under(directory, place))
    {
        return Err(Failed::new(
            "run",
            "a place of the run leads outside its directory by a link",
        ));
    }
    Ok(Places {
        directory: directory.to_path_buf(),
        description,
        journal,
        key,
        watch,
        files_in,
        files_out,
        held,
        actors,
    })
}

/// What holds a run off, if anything does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Held {
    /// A full stop was made, and nobody has removed it.
    pub stopped: bool,
    /// A run is going on there, or one ended without being able to say so.
    pub running: bool,
}

pub fn held(places: &Places) -> Held {
    Held {
        stopped: places.watch.join(STOP_FILE).exists(),
        running: places.watch.join(RUNNING_FILE).exists(),
    }
}

/// Make one of the two files the run looks for. That it is there already
/// is not a failure: the run has been asked.
fn ask(places: &Places, file: &str, what: &'static str) -> Result<(), Failed> {
    std::fs::create_dir_all(&places.watch).map_err(|error| Failed::new(what, error.to_string()))?;
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(places.watch.join(file))
    {
        Ok(made) => made
            .sync_all()
            .map_err(|error| Failed::new(what, error.to_string())),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(Failed::new(what, error.to_string())),
    }
}

/// Ask the run to end in order.
pub fn ask_to_end(places: &Places) -> Result<(), Failed> {
    ask(places, END_FILE, "end")
}

/// A full stop: every actor's process is ended, and no run begins there
/// until someone removes the file.
pub fn full_stop(places: &Places) -> Result<(), Failed> {
    ask(places, STOP_FILE, "stop")
}

/// Ask the run to let go on what is paused. The file holds who asks,
/// which the run records; the run removes it when it has heeded it. One
/// that is there already was not heeded yet, and is left as it is, with
/// the name it holds: `false` then, `true` if this made the file.
pub fn set_going(places: &Places) -> Result<bool, Failed> {
    let failed = |error: std::io::Error| Failed::new("resume", error.to_string());
    std::fs::create_dir_all(&places.watch).map_err(failed)?;
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(places.watch.join(RESUME_FILE))
    {
        Ok(mut made) => made
            .write_all(format!("{AS_WINDOW}\n").as_bytes())
            .and_then(|()| made.sync_all())
            .map(|()| true)
            .map_err(failed),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(failed(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, description: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pscript-gui-control-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("run.json"), description).unwrap();
        crate::truly(&dir).unwrap()
    }

    const WHOLE: &str = r#"{"journal": "journal.pala", "journal_key": "keys/journal.key", "things": "things",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
        "actors": [{"manifest": {"actor": {"id": "ear"}}}, {"manifest": {"actor": {"id": "writer"}}}, {"odd": 1}]}"#;

    #[test]
    fn where_a_run_keeps_what_is_read_from_its_description() {
        let dir = run("whole", WHOLE);
        let places = places(&dir).unwrap();
        assert_eq!(places.journal, dir.join("journal.pala"));
        assert_eq!(places.key, Some(dir.join("keys").join("journal.key")));
        assert_eq!(places.watch, dir.join("watch"));
        assert_eq!(places.files_in, Some(dir.join("things").join("in")));
        assert_eq!(places.files_out, Some(dir.join("things").join("out")));
        assert_eq!(places.actors, ["ear", "writer"]);
        // A run that takes no files and has no key.
        let bare = run(
            "bare",
            r#"{"journal": "j.pala", "watchdog": {"dir": "watch"}, "actors": []}"#,
        );
        let places = super::places(&bare).unwrap();
        assert_eq!(
            (places.key, places.files_in, places.files_out),
            (None, None, None)
        );
        assert!(places.actors.is_empty());
    }

    #[test]
    fn a_description_that_names_a_place_outside_the_run_is_not_followed() {
        for (name, description) in [
            (
                "up",
                r#"{"journal": "../j.pala", "watchdog": {"dir": "watch"}}"#,
            ),
            (
                "root",
                r#"{"journal": "/etc/passwd", "watchdog": {"dir": "watch"}}"#,
            ),
            (
                "watch",
                r#"{"journal": "j.pala", "watchdog": {"dir": "../../watch"}}"#,
            ),
            (
                "things",
                r#"{"journal": "j.pala", "watchdog": {"dir": "watch"}, "things": "a/../../b"}"#,
            ),
            (
                "key",
                r#"{"journal": "j.pala", "watchdog": {"dir": "watch"}, "journal_key": "/k"}"#,
            ),
            ("none", r#"{"watchdog": {"dir": "watch"}}"#),
            ("nowatch", r#"{"journal": "j.pala"}"#),
            (
                "dot",
                r#"{"journal": "./j.pala", "watchdog": {"dir": "watch"}}"#,
            ),
        ] {
            let failed = places(&run(name, description)).unwrap_err();
            assert!(
                failed.why.contains("outside its directory"),
                "{name}: {}",
                failed.why
            );
        }
        assert!(places(&run("notjson", "run"))
            .unwrap_err()
            .why
            .contains("not JSON"));
        assert!(places(Path::new("relative/run"))
            .unwrap_err()
            .why
            .contains("in full"));
        // A place that is under the directory by its name and leads out of it by a link.
        #[cfg(unix)]
        {
            let dir = run("link", WHOLE);
            let outside = run("outside", "{}");
            std::os::unix::fs::symlink(&outside, dir.join("things")).unwrap();
            assert!(places(&dir).unwrap_err().why.contains("by a link"));
            std::fs::remove_file(dir.join("things")).unwrap();
            std::os::unix::fs::symlink(outside.join("j"), dir.join("journal.pala")).unwrap();
            // A link that leads nowhere yet could lead anywhere later.
            assert!(places(&dir).unwrap_err().why.contains("by a link"));
            std::fs::write(outside.join("j"), b"").unwrap();
            assert!(places(&dir).unwrap_err().why.contains("by a link"));
            std::fs::remove_file(dir.join("journal.pala")).unwrap();
            assert!(places(&dir).is_ok());
            // Where files go in and come out is held to in the same way.
            std::fs::create_dir(dir.join("things")).unwrap();
            std::os::unix::fs::symlink(&outside, dir.join("things").join("out")).unwrap();
            assert!(places(&dir).unwrap_err().why.contains("by a link"));
            std::fs::remove_file(dir.join("things").join("out")).unwrap();
            std::os::unix::fs::symlink(&outside, dir.join("things").join("in")).unwrap();
            assert!(places(&dir).unwrap_err().why.contains("by a link"));
            std::fs::remove_file(dir.join("things").join("in")).unwrap();
            assert!(places(&dir).is_ok());
            // A run reached by a link to its directory is the run it leads to.
            let by_link = outside.join("to-whole");
            std::os::unix::fs::symlink(run("real", WHOLE), &by_link).unwrap();
            assert_eq!(
                places(&by_link).unwrap().directory,
                crate::truly(&by_link).unwrap()
            );
        }
        assert_eq!(
            places(Path::new("/nowhere/at/all")).unwrap_err().what,
            "run"
        );
    }

    #[test]
    fn a_run_is_asked_to_end_or_stopped_by_the_file_it_looks_for() {
        let dir = run("ask", WHOLE);
        let places = places(&dir).unwrap();
        assert_eq!(
            held(&places),
            Held {
                stopped: false,
                running: false
            }
        );
        // The watchdog's directory is made if the run has not made it yet.
        ask_to_end(&places).unwrap();
        assert!(dir.join("watch").join("end").is_file());
        assert_eq!(
            held(&places),
            Held {
                stopped: false,
                running: false
            }
        );
        full_stop(&places).unwrap();
        assert_eq!(std::fs::read(dir.join("watch").join("stop")).unwrap(), b"");
        assert_eq!(
            held(&places),
            Held {
                stopped: true,
                running: false
            }
        );
        // Asked twice is asked: what is there is left as it is.
        std::fs::write(dir.join("watch").join("stop"), b"why").unwrap();
        full_stop(&places).unwrap();
        ask_to_end(&places).unwrap();
        assert_eq!(
            std::fs::read(dir.join("watch").join("stop")).unwrap(),
            b"why"
        );
        std::fs::write(dir.join("watch").join("running"), b"").unwrap();
        assert_eq!(
            held(&places),
            Held {
                stopped: true,
                running: true
            }
        );
        // What was paused is asked to go on under the window's name, and one not yet heeded is left.
        assert!(set_going(&places).unwrap());
        let resume = dir.join("watch").join("resume");
        assert_eq!(std::fs::read(&resume).unwrap(), b"window\n");
        std::fs::write(&resume, b"anna\n").unwrap();
        assert!(!set_going(&places).unwrap());
        assert_eq!(std::fs::read(&resume).unwrap(), b"anna\n");
        std::fs::remove_file(&resume).unwrap();
        // Nothing else was written there.
        let mut there: Vec<_> = std::fs::read_dir(dir.join("watch"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        there.sort();
        assert_eq!(there, ["end", "running", "stop"]);
    }
}
