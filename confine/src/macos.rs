//! Confinement on macOS: the system's own sandbox, given a profile.
//!
//! A process here does not confine itself. The actor's program is started
//! through `/usr/bin/sandbox-exec`, a program of the system that puts a
//! profile on itself and then becomes the program it was given: so the
//! actor's program begins confined or not at all, as on Linux, and no
//! system call is made from this crate.
//!
//! The profile refuses everything and then allows by name. What it allows:
//!
//! - reading and running what lies under the system's own directories
//!   (which here takes in everything installed for all users, under
//!   `/Library` and `/opt`), the paths given to read, and the paths given
//!   to write; writing only the last;
//! - seeing that a file is there, anywhere, without opening it: the system
//!   needs that to find anything at all;
//! - starting processes, and signals among the processes under the same
//!   profile;
//! - reading the system's settings (`sysctl`), all of them: among them is
//!   the list of the machine's processes, and what the user's other
//!   processes were started with. Narrowing that to the names a program
//!   needs is not done yet.
//!
//! Everything else is refused because it is not named: the network and
//! named local sockets, services of the system reached by name, signals to
//! processes outside, and the mode, owner and times of files not given to
//! write.
//!
//! The profile names paths as they really are. The system checks the real
//! path of what is opened, so a link put where a path was gives nothing: it
//! leads to a path that is not named.
//!
//! A profile the system does not take, or a program it will not start
//! under it, ends with `sandbox-exec`'s own code, not the launcher's. The
//! directory a program starts in is not opened to it: it can stand there
//! and name what is in it, and may not be able to ask where it is.
//!
//! `sandbox-exec` is marked as deprecated by its maker and has been for
//! years, while the system's own programs go on using the same mechanism.
//! If it goes, a run that wants confinement here does not begin.
//!
//! The text of a profile is plain data: it is made, and tested, on any
//! system.

use std::path::Path;

/// The program of the system a confined program is started through.
pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// Where the system keeps its programs and what they are made of.
pub(crate) const SYSTEM: [&str; 8] = [
    "/usr",
    "/bin",
    "/sbin",
    "/System",
    "/Library",
    "/opt",
    "/private/var/db/dyld",
    "/private/var/db/timezone",
];
/// The second name of the volume the users' own files are on.
const DATA_VOLUME: &str = "/System/Volumes/Data";
/// Devices a program reads to run at all.
const DEVICES: [&str; 4] = ["/dev/null", "/dev/zero", "/dev/random", "/dev/urandom"];

/// A path as the profile's language writes a text. A path that cannot be
/// written there without doubt is refused.
fn quoted(path: &Path) -> Result<String, String> {
    let text = path
        .to_str()
        .filter(|text| text.starts_with('/') && !text.chars().any(char::is_control))
        .ok_or_else(|| {
            format!(
                "{}: cannot be named in a profile: it must be whole, and plain text",
                path.display()
            )
        })?;
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for letter in text.chars() {
        if letter == '"' || letter == '\\' {
            quoted.push('\\');
        }
        quoted.push(letter);
    }
    quoted.push('"');
    Ok(quoted)
}

/// One path of the profile: everything under a directory, or one file.
fn named(path: &Path, is_dir: bool) -> Result<String, String> {
    let kind = if is_dir { "subpath" } else { "literal" };
    Ok(format!("({kind} {})", quoted(path)?))
}

/// The profile for these paths. Each comes with whether it is a directory.
pub fn profile(reads: &[(&Path, bool)], writes: &[(&Path, bool)]) -> Result<String, String> {
    let mut lines = vec![
        "(version 1)".to_string(),
        "(deny default)".into(),
        "(allow process-fork)".into(),
        "(allow signal (target same-sandbox))".into(),
        "(allow process-info* (target same-sandbox))".into(),
        "(allow sysctl-read)".into(),
        "(allow file-read-metadata)".into(),
    ];
    let system: Vec<String> = SYSTEM
        .iter()
        .map(|path| named(Path::new(path), true))
        .collect::<Result<_, _>>()?;
    lines.push(format!(
        "(allow file-read* file-map-executable process-exec {})",
        system.join(" ")
    ));
    // The volume the users' own files are on shows under the system's
    // directories by a second name: not by that name either.
    lines.push(format!(
        "(deny file-read* file-map-executable process-exec {})",
        named(Path::new(DATA_VOLUME), true)?
    ));
    lines.push("(allow file-read* (literal \"/\"))".into());
    let devices: Vec<String> = DEVICES
        .iter()
        .map(|path| named(Path::new(path), false))
        .collect::<Result<_, _>>()?;
    lines.push(format!("(allow file-read* {})", devices.join(" ")));
    lines.push("(allow file-write-data (literal \"/dev/null\"))".into());
    for (path, is_dir) in reads {
        lines.push(format!(
            "(allow file-read* file-map-executable process-exec {})",
            named(path, *is_dir)?
        ));
    }
    for (path, is_dir) in writes {
        lines.push(format!(
            "(allow file-read* file-write* file-map-executable process-exec {})",
            named(path, *is_dir)?
        ));
    }
    Ok(lines.join("\n"))
}

/// The profile for a `Spec`, with each path looked at: it must be there,
/// and be given as it really is.
#[cfg(target_os = "macos")]
pub fn profile_of(spec: &crate::Spec) -> Result<String, String> {
    fn looked_at(paths: &[std::path::PathBuf]) -> Result<Vec<(&Path, bool)>, String> {
        paths
            .iter()
            .map(|path| {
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
                Ok((path.as_path(), real.is_dir()))
            })
            .collect()
    }
    profile(&looked_at(&spec.reads)?, &looked_at(&spec.writes)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_refuses_everything_and_names_what_it_allows() {
        let reads = [
            (Path::new("/Users/someone/run/actor"), false),
            (Path::new("/Users/someone/run/given"), true),
        ];
        let writes = [(Path::new("/Users/someone/run/own"), true)];
        let text = profile(&reads, &writes).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(&lines[..2], ["(version 1)", "(deny default)"]);
        // Nothing is allowed without a name but what is listed here.
        let bare: Vec<&str> = lines[2..]
            .iter()
            .copied()
            .filter(|line| !line.contains('"'))
            .collect();
        assert_eq!(
            bare,
            [
                "(allow process-fork)",
                "(allow signal (target same-sandbox))",
                "(allow process-info* (target same-sandbox))",
                "(allow sysctl-read)",
                "(allow file-read-metadata)",
            ]
        );
        // No line allows the network, or services by name, to anything.
        for word in ["network", "mach", "ipc", "iokit", "system-socket"] {
            assert!(!text.contains(word), "{word}");
        }
        // What was given: a file is that file, a directory all under it.
        assert!(lines
            .contains(&"(allow file-read* file-map-executable process-exec (literal \"/Users/someone/run/actor\"))"));
        assert!(lines
            .contains(&"(allow file-read* file-map-executable process-exec (subpath \"/Users/someone/run/given\"))"));
        assert!(lines.contains(
            &"(allow file-read* file-write* file-map-executable process-exec (subpath \"/Users/someone/run/own\"))"
        ));
        // The users' volume by its second name is refused after the
        // system's directories are allowed, and before anything given.
        let at = |start: &str| {
            lines
                .iter()
                .position(|line| line.starts_with(start))
                .unwrap()
        };
        let refused = at(
            "(deny file-read* file-map-executable process-exec (subpath \"/System/Volumes/Data\"))",
        );
        assert!(
            at("(allow file-read* file-map-executable process-exec (subpath \"/usr\")") < refused
        );
        assert!(
            refused < at("(allow file-read* file-map-executable process-exec (literal \"/Users")
        );
        assert_eq!(text.matches("(deny ").count(), 2);
        // Writing is allowed there, to nothing among the devices but the
        // one that takes anything, and nowhere else.
        let writing: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|line| line.contains("file-write"))
            .collect();
        assert_eq!(
            writing,
            [
                "(allow file-write-data (literal \"/dev/null\"))",
                "(allow file-read* file-write* file-map-executable process-exec (subpath \"/Users/someone/run/own\"))",
            ]
        );
        // The brackets close.
        let depth = text.chars().fold(0_i32, |depth, letter| match letter {
            '(' => depth + 1,
            ')' => depth - 1,
            _ => depth,
        });
        assert_eq!(depth, 0);
        // With nothing given, nothing of the user's is named.
        let none = profile(&[], &[]).unwrap();
        assert!(!none.contains("/Users") && !none.contains("file-write*"));
    }

    #[test]
    fn a_path_is_written_so_that_it_stays_one_text() {
        assert_eq!(
            quoted(Path::new("/a b/c\"d\\e")).unwrap(),
            "\"/a b/c\\\"d\\\\e\""
        );
        // What would end the text early, or is not a whole path, is refused.
        for path in ["/a\nb", "/a\tb", "/a\u{7f}", "relative/path", ""] {
            assert!(quoted(Path::new(path)).is_err(), "{path:?}");
            assert!(profile(&[(Path::new(path), false)], &[]).is_err());
            assert!(profile(&[], &[(Path::new(path), true)]).is_err());
        }
        // A quote in a path cannot open a rule of its own.
        let sly = Path::new("/x\") (allow network*) (literal \"/y");
        let text = profile(&[(sly, false)], &[]).unwrap();
        // One line more than with nothing given, and that line is one rule.
        assert_eq!(
            text.lines().count(),
            profile(&[], &[]).unwrap().lines().count() + 1
        );
        let last = text.lines().last().unwrap();
        assert!(last
            .starts_with("(allow file-read* file-map-executable process-exec (literal \"/x\\\""));
        assert!(text.contains("(literal \"/x\\\") (allow network*) (literal \\\"/y\")"));
    }
}
