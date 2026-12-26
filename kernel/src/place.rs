//! Where a run keeps what is its own, held against where else it keeps things and against what
//! its actors can read.

use std::path::{Path, PathBuf};

/// Where a path really is: through links, as far as it is there.
pub fn really(path: &Path) -> PathBuf {
    led(path, 0)
}

/// How many links a name is followed through before it is taken as it stands.
const LINKS: usize = 40;

fn led(path: &Path, links: usize) -> PathBuf {
    if let Ok(real) = path.canonicalize() {
        return real;
    }
    // A link to what is not there yet leads where it says: what is made by that name is made there.
    if let (Ok(to), true) = (std::fs::read_link(path), links < LINKS) {
        let to = path.parent().map_or(to.clone(), |parent| parent.join(&to));
        return led(&to, links + 1);
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
            led(parent, links).join(name)
        }
        _ => path.to_path_buf(),
    }
}

/// A directory of its own: nothing else the run names is in it or around it. The places are given
/// as they really are, each with what it is called.
pub fn own(what: &str, named: &[(PathBuf, &str)]) -> Result<(), String> {
    let Some((dir, _)) = named.iter().find(|(_, name)| *name == what) else {
        return Ok(());
    };
    match named
        .iter()
        .find(|(other, name)| *name != what && (other.starts_with(dir) || dir.starts_with(other)))
    {
        Some((_, other)) => Err(format!(
            "{what} is a directory of its own: {other} is in it or around it"
        )),
        None => Ok(()),
    }
}

/// Whether a place is one that every confined process can read here, whatever it is given.
pub fn read_by_all(path: &Path) -> Option<PathBuf> {
    pscript_confine::read_by_all()
        .into_iter()
        .map(|root| root.canonicalize().unwrap_or(root))
        .find(|root| path.starts_with(root))
}

/// What a run keeps from its actors is not where every one of them can read it.
pub fn apart(named: &[(PathBuf, &str)]) -> Result<(), String> {
    for (path, what) in named {
        if let Some(root) = read_by_all(path) {
            return Err(format!(
                "{what} is in {}, which every actor's process can read however it is confined: it is kept elsewhere",
                root.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_of_its_own_has_nothing_else_in_it_or_around_it() {
        let at = |path: &str, what: &'static str| (PathBuf::from(path), what);
        let apart = [
            at("/run/held", "\"held\""),
            at("/run/journal.pala", "the journal"),
        ];
        assert_eq!(own("\"held\"", &apart), Ok(()));
        assert_eq!(own("\"things\"", &apart), Ok(()));
        let within = [
            at("/run/held", "\"held\""),
            at("/run/held/j.pala", "the journal"),
        ];
        assert!(own("\"held\"", &within)
            .unwrap_err()
            .contains("the journal is in it or around it"));
        let around = [at("/run/a/held", "\"held\""), at("/run/a", "\"things\"")];
        assert!(own("\"held\"", &around)
            .unwrap_err()
            .contains("\"things\" is in it or around it"));
        // A name that only begins as another does is another place.
        let beside = [at("/run/held", "\"held\""), at("/run/held-2", "\"bodies\"")];
        assert_eq!(own("\"held\"", &beside), Ok(()));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_what_is_not_there_yet_leads_where_it_says() {
        let dir = std::env::temp_dir().join(format!("pscript-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("there")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let link = |to: &str, name: &str| std::os::unix::fs::symlink(to, dir.join(name)).unwrap();
        link("there/j.pala", "journal");
        link("/nowhere-at-all/x/j.pala", "far");
        link("round-2", "round-1");
        link("round-1", "round-2");
        assert_eq!(
            really(&dir.join("journal")),
            dir.join("there").join("j.pala")
        );
        assert_eq!(
            really(&dir.join("far")),
            Path::new("/nowhere-at-all/x/j.pala")
        );
        assert_eq!(
            really(&dir.join("far").join("more")),
            Path::new("/nowhere-at-all/x/j.pala/more")
        );
        // What is there, and what is not and is no link, are as before.
        assert_eq!(
            really(&dir.join("there").join("new")),
            dir.join("there").join("new")
        );
        // Links that lead round to each other end somewhere.
        assert!(really(&dir.join("round-1")).starts_with(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_kept_from_actors_is_not_where_all_of_them_read() {
        let Some(root) = pscript_confine::read_by_all().into_iter().next() else {
            return;
        };
        let root = root.canonicalize().unwrap_or(root);
        let inside = [(root.join("x").join("held"), "\"held\"")];
        let said = apart(&inside).unwrap_err();
        assert!(
            said.contains("\"held\" is in") && said.contains("every actor"),
            "{said}"
        );
        let outside = [(std::env::temp_dir().join("held"), "\"held\"")];
        assert_eq!(apart(&outside), Ok(()));
    }
}
