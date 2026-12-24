//! What the journal names by its digest, kept beside it.
//!
//! The journal holds digests alone: of a message's body, of what replaced
//! it, of a patch to the board, of a tool's arguments and of its result.
//! What they are digests of is kept here, one file each, named by the
//! digest: `<digest>.json` holds the canonical text, and the SHA-256 of the
//! file is its name. So what a record is about can be read again, and a
//! file can be removed (what it held was someone's to have removed, say)
//! without the journal ceasing to hold: the record then names something
//! that is no longer kept, and still says that it was said.
//!
//! A file is written whole or not at all, and is on the disk before the
//! record that names it is. What is there already under a digest is left
//! if it is what its name says, and written anew if it is not.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::canon;

/// The directory things are kept in.
#[derive(Debug)]
pub struct Bodies {
    dir: PathBuf,
}

/// What reading one kept thing back found.
#[derive(Debug, PartialEq, Eq)]
pub enum Kept {
    /// There, and what its name says it is.
    Whole,
    /// Not there: never kept, or removed since.
    Missing,
    /// There, and not what its name says it is.
    Changed,
}

/// Whether a text is a digest as the kernel writes one.
fn is_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

impl Bodies {
    /// Keep things in this directory, which is made if it is not there.
    pub fn open(dir: impl AsRef<Path>) -> Result<Self, String> {
        let dir = dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        if !fs::metadata(&dir).is_ok_and(|found| found.is_dir()) {
            return Err(format!("{}: not a directory", dir.display()));
        }
        Ok(Bodies { dir })
    }

    fn path(&self, digest: &str) -> PathBuf {
        self.dir.join(format!("{digest}.json"))
    }

    /// Keep a thing under its digest, on the disk before this returns.
    pub fn keep(&self, digest: &str, body: &Value) -> Result<(), String> {
        let text = canon::canonical(body);
        // The name is what the file is known by: it has to be the digest of what is in it.
        if canon::digest(body) != digest {
            return Err(format!(
                "{digest:?} is not the digest of what was given to keep"
            ));
        }
        let path = self.path(digest);
        let failed = |error: std::io::Error| format!("{}: {error}", path.display());
        // What is there already under the name is left only if it is what
        // the name says: anything else is not what the record will name,
        // whoever put it there, and the thing is written in its place.
        if self.look(digest) == Kept::Whole {
            return self.sync_dir().map_err(failed);
        }
        let making = self
            .dir
            .join(format!(".{digest}.{}.making", std::process::id()));
        let _ = fs::remove_file(&making);
        let written = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&making)
            .and_then(|mut file| {
                file.write_all(text.as_bytes())?;
                file.sync_all()
            })
            .and_then(|()| fs::rename(&making, &path));
        if let Err(error) = written {
            let _ = fs::remove_file(&making);
            return Err(failed(error));
        }
        self.sync_dir().map_err(failed)
    }

    /// The names in the directory, on the disk where a directory can be
    /// written through to it: also for a file that was there already, which
    /// a run that was cut off may have left with its name not yet written.
    fn sync_dir(&self) -> std::io::Result<()> {
        match fs::File::open(&self.dir) {
            Ok(dir) => dir.sync_all(),
            Err(_) => Ok(()),
        }
    }

    /// Whether what was kept under a digest is there and is what it was.
    pub fn look(&self, digest: &str) -> Kept {
        if !is_digest(digest) {
            return Kept::Missing;
        }
        let path = self.path(digest);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Kept::Missing,
            Ok(found) if found.is_file() => match fs::read(&path) {
                Ok(bytes) if canon::digest_of(&bytes) == digest => Kept::Whole,
                _ => Kept::Changed,
            },
            _ => Kept::Changed,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn dir(test: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("pscript-bodies-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        path
    }

    #[test]
    fn a_thing_is_kept_under_its_digest_and_is_what_its_name_says() {
        let dir = dir("kept");
        let bodies = Bodies::open(&dir).unwrap();
        let body = json!({"text": "привіт", "n": 7, "list": [1, {"a": null}]});
        let digest = canon::digest(&body);
        assert_eq!(bodies.look(&digest), Kept::Missing);
        bodies.keep(&digest, &body).unwrap();
        assert_eq!(bodies.look(&digest), Kept::Whole);
        let file = dir.join(format!("{digest}.json"));
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text, canon::canonical(&body));
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), body);
        // Nothing but the one file is left, and keeping it again changes nothing.
        let before = fs::metadata(&file).unwrap().modified().unwrap();
        bodies.keep(&digest, &body).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), before);
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [std::ffi::OsString::from(format!("{digest}.json"))]);
        // Removed, the thing is missing; changed, it is seen to be, and
        // keeping it again puts it back as it was.
        fs::write(&file, "{}").unwrap();
        assert_eq!(bodies.look(&digest), Kept::Changed);
        bodies.keep(&digest, &body).unwrap();
        assert_eq!(bodies.look(&digest), Kept::Whole);
        fs::write(&file, "{}").unwrap();
        fs::remove_file(&file).unwrap();
        assert_eq!(bodies.look(&digest), Kept::Missing);
        fs::create_dir(&file).unwrap();
        assert_eq!(bodies.look(&digest), Kept::Changed);
    }

    #[test]
    fn nothing_is_kept_under_a_name_that_is_not_its_digest() {
        let dir = dir("names");
        let bodies = Bodies::open(&dir).unwrap();
        let body = json!({"text": "x"});
        let digest = canon::digest(&body);
        for name in [
            "",
            "../outside",
            &digest[..63],
            &digest.to_uppercase(),
            &canon::digest(&json!({"text": "y"})),
        ] {
            assert!(bodies.keep(name, &body).is_err(), "{name:?}");
            assert_eq!(bodies.look(name), Kept::Missing, "{name:?}");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        assert!(!dir.parent().unwrap().join("outside.json").exists());
    }

    #[test]
    fn what_cannot_be_kept_is_said_and_leaves_nothing_half_made() {
        let dir = dir("cannot");
        let bodies = Bodies::open(&dir).unwrap();
        let body = json!({"text": "x"});
        let digest = canon::digest(&body);
        // Something that is not a file stands where the file would be.
        fs::create_dir_all(dir.join(format!("{digest}.json")).join("in the way")).unwrap();
        assert!(bodies.keep(&digest, &body).is_err());
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [std::ffi::OsString::from(format!("{digest}.json"))]);
        // And a directory that is a file cannot be kept in.
        let file = dir.join("file");
        fs::write(&file, "").unwrap();
        assert!(Bodies::open(&file).is_err());
    }
}
