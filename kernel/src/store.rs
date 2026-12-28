//! Where things are: the store they are kept in, and each actor's two
//! directories.
//!
//! A thing's bytes never go through an actor's channel to the kernel. An
//! actor that has something for the kernel to keep writes a file into its
//! `out` directory and asks, by the file's name; the kernel reads the file
//! into the store, where it is known by the SHA-256 of what was read, and
//! no actor is given the store. A thing an actor is handed appears in its
//! `in` directory under its digest, which the actor can read and cannot
//! write.
//!
//! ```text
//! <things>/store/<digest>          every thing kept, one file each
//! <things>/box/<actor>/in/<digest> what the actor was handed: a copy of its own
//! <things>/box/<actor>/out/<name>  what the actor has for the kernel to keep
//! <things>/in/<name>              files put there for the run to take in
//! <things>/in/taken/<name>        where a file is moved once it was taken in
//! <things>/out/<name>             things written out of the run as files
//! <things>/leaving/<digest>       a thing being made ready to be written out
//! <things>/convert/<once>/in/<digest>   a file a converter is given to read
//! <things>/convert/<once>/out/made      what the converter makes of it
//!
//! `<once>` is a name made for one conversion and not used again, which
//! nothing that ran before can have known: what an earlier converter left
//! behind, a file or a process, has no part in a later one.
//! <things>/lock                    held by the run that is using the directory
//! ```
//!
//! What an actor asks to have kept is taken as it is while it is read, and
//! nothing the actor does to its file afterwards changes what was kept:
//! the store's file is one the kernel wrote, not the actor's file moved.
//! The name an actor gives is one name in its `out` directory and nothing
//! else. What stands there is opened without following a link and without
//! waiting, and must then be a file with no other name. That last is as
//! good as the moment it is looked at: an actor that can make a second
//! name for a file it cannot read can, with luck, have that file read. It
//! is confinement that keeps an actor from making one.
//!
//! What an actor is handed is a copy, made for it and nobody else: the
//! store's file is read whole, held against its digest as it is read, and
//! written into the actor's `in` directory. So nothing an actor does to
//! what it was handed reaches the store or another actor, and a thing that
//! is no longer what its name says is not handed over.
//!
//! What an actor confined by the system can still find out: that a file of
//! some name and size is in the store or in another actor's directory, by
//! asking the system about the name. It can read none of them, and can
//! name in a message only what it holds.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::bodies::Kept;
use crate::canon;
use crate::model::{beside, is_digest, is_file_name, is_out_name};

/// How much of a file is read before the caller is told that work goes on.
const AT_ONCE: usize = 1 << 20;
/// How much of a file is written before it is made sure of on the disk.
const SURE_EVERY: u64 = 4 << 20;

/// The store and the actors' directories.
#[derive(Debug)]
pub struct Things {
    store: PathBuf,
    boxes: BTreeMap<String, (PathBuf, PathBuf)>,
    /// Where files are put for the run to take in, and where things are written out as files.
    files: (PathBuf, PathBuf),
    /// Where a thing is made ready to be written out, and the one that is
    /// ready and not yet let be seen: the name it will have, and its digest.
    leaving: (PathBuf, Mutex<Option<(String, String)>>),
    /// Where converters are given a place each.
    convert: PathBuf,
    /// What each thing's file in the store was when it was last read whole.
    seen: Mutex<BTreeMap<String, Stamp>>,
    /// Held while this is in use: one run to a directory.
    _lock: fs::File,
}

/// What a file is known by without reading it: its length, when it was last
/// changed, and, where the system says, which file it is and when anything
/// about it last changed, which is not a time its owner can set.
type Stamp = (u64, Option<SystemTime>, (u64, i64, i64));

fn stamp(path: &Path) -> Option<Stamp> {
    let found = fs::symlink_metadata(path).ok()?;
    #[cfg(unix)]
    let which = {
        use std::os::unix::fs::MetadataExt;
        (found.ino(), found.ctime(), found.ctime_nsec())
    };
    #[cfg(not(unix))]
    let which = (0, 0, 0);
    found
        .is_file()
        .then(|| (found.len(), found.modified().ok(), which))
}

/// What reading an actor's file into the store came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    /// Kept: its digest and its size. `new` if the store did not have it.
    Kept {
        digest: String,
        size: u64,
        new: bool,
    },
    /// The name is not one name in the actor's directory.
    BadName,
    /// Nothing that is a file of the actor's own stands under the name.
    NotAFile,
    /// It is larger than the most that was to be read.
    TooLarge,
}

static MAKING: AtomicU64 = AtomicU64::new(0);

/// The place of one conversion: its directory, the two in it that the
/// converter reads and writes, the file it is given and the file it makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converting {
    pub dir: PathBuf,
    pub reads: PathBuf,
    pub writes: PathBuf,
    pub from: PathBuf,
    pub to: PathBuf,
}

/// How many files and directories of a conversion's place are cleared in one go.
const CLEARED_AT_MOST: u64 = 20_000;
/// How many places that earlier runs left are cleared as a run begins.
const CLEARED_PLACES: usize = 16;

/// A name for one conversion's place: not used before, and not to be known
/// beforehand. The time, the process and a count go into it, and a number
/// the standard library keys with what it drew from the system's randomness.
pub(crate) fn once() -> String {
    use std::hash::{BuildHasher, RandomState};
    let mut hash = Sha256::new();
    hash.update(b"pscript conversion");
    hash.update(std::process::id().to_le_bytes());
    hash.update(MAKING.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    hash.update(now.map_or(0, |now| now.as_nanos()).to_le_bytes());
    hash.update(RandomState::new().hash_one(0_u8).to_le_bytes());
    hash.finalize()[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Remove a directory and what is in it, following no link, at most so
/// many files and directories of it, and saying that the kernel is alive
/// as it goes. Says whether all of it went.
pub(crate) fn cleared(dir: &Path, at_most: u64, beat: &mut dyn FnMut()) -> bool {
    let mut done = 0u64;
    // Directories still to be emptied; one that was looked into is removed when it comes up again.
    let mut open = vec![(dir.to_path_buf(), false)];
    let mut taken = 0u64;
    while let Some((path, looked)) = open.pop() {
        // Said while directories with nothing in them are removed too, however many there are.
        taken += 1;
        if taken.is_multiple_of(256) {
            beat();
        }
        if looked {
            if fs::remove_dir(&path).is_err() {
                return false;
            }
            continue;
        }
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return false,
            Ok(found) if !found.is_dir() => {
                if release(&path).is_err() {
                    return false;
                }
                continue;
            }
            Ok(_) => {}
        }
        let Ok(entries) = fs::read_dir(&path) else {
            return false;
        };
        open.push((path, true));
        for entry in entries {
            done += 1;
            if done.is_multiple_of(256) {
                beat();
            }
            let Ok(entry) = entry else { return false };
            if done > at_most {
                return false;
            }
            let inner = entry.path();
            // What is said to be a directory is looked into; a link to one is removed as the link it is.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                open.push((inner, false));
            } else if release(&inner).is_err() {
                return false;
            }
        }
    }
    true
}

fn failed(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Make a directory that is this user's alone, and give it as it really is.
fn made(dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|error| failed(dir, error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    match fs::symlink_metadata(dir) {
        Ok(found) if found.is_dir() => dir.canonicalize().map_err(|error| failed(dir, error)),
        _ => Err(failed(dir, "not a directory")),
    }
}

fn sync_dir(dir: &Path) {
    if let Ok(dir) = fs::File::open(dir) {
        let _ = dir.sync_all();
    }
}

/// Whether a file has the one name it was found under and no other.
fn one_name(found: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::MetadataExt::nlink(found) == 1
    }
    #[cfg(not(unix))]
    {
        found.is_file()
    }
}

/// What a file is opened with besides for reading, so that a link is not
/// followed and nothing makes the opener wait; `None` where that cannot be
/// said, and nothing is opened for an actor there.
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "x86", target_arch = "riscv64")
))]
const UNFOLLOWED: Option<i32> = Some(0o400000 | 0o4000);
#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
const UNFOLLOWED: Option<i32> = Some(0o100000 | 0o4000);
#[cfg(target_os = "macos")]
const UNFOLLOWED: Option<i32> = Some(0x0100 | 0x0004);
#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        all(
            target_os = "linux",
            any(
                target_arch = "x86_64",
                target_arch = "x86",
                target_arch = "riscv64",
                target_arch = "aarch64",
                target_arch = "arm"
            )
        )
    ))
))]
const UNFOLLOWED: Option<i32> = None;

/// Open what stands under a path if it is a file: never through a link, and
/// never waiting. With `own`, only a file that has no other name.
fn open_file(path: &Path, own: bool) -> Result<Option<fs::File>, String> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let Some(flags) = UNFOLLOWED else {
            return Err(
                "things are not kept on this system: a file cannot be opened safely".into(),
            );
        };
        options.custom_flags(flags);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT: a link is opened as the link it is, and then is no file.
        options.custom_flags(0x0020_0000);
    }
    let Ok(file) = options.open(path) else {
        return Ok(None);
    };
    // What is asked now is asked of what was opened, not of the name again.
    let whole = file
        .metadata()
        .is_ok_and(|opened| opened.is_file() && (!own || one_name(&opened)));
    Ok(whole.then_some(file))
}

impl Things {
    /// The store and the directories of these actors under `root`, made if
    /// they are not there, for this run alone. What a run before left in
    /// the actors' `in` directories is removed: in a new run nobody holds
    /// anything yet.
    pub fn open(root: impl AsRef<Path>, actors: &[&str]) -> Result<Self, String> {
        let root = made(root.as_ref())?;
        let lock = root.join("lock");
        let held = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock)
            .map_err(|error| failed(&lock, error))?;
        if held.try_lock().is_err() {
            return Err(failed(&root, "in use by another run"));
        }
        // Each place is where its name says, not where a link put there leads.
        let within = |path: PathBuf| -> Result<PathBuf, String> {
            match made(&path)? {
                real if real == path => Ok(real),
                real => Err(failed(
                    &path,
                    format!("leads elsewhere: {}", real.display()),
                )),
            }
        };
        let store = within(root.join("store"))?;
        let all = within(root.join("box"))?;
        let files = (within(root.join("in"))?, within(root.join("out"))?);
        within(files.0.join("taken"))?;
        // What a run that was cut off left half made is not left there:
        // what was being made ready to leave, and what was being read in.
        let leaving = within(root.join("leaving"))?;
        // What conversions that were cut off left is cleared as far as it
        // can be; what cannot be is in no one's way.
        let convert = within(root.join("convert"))?;
        // No more of it than a set number of files: a run is not kept from
        // beginning by how much was left.
        for entry in fs::read_dir(&convert)
            .into_iter()
            .flatten()
            .flatten()
            .take(CLEARED_PLACES)
        {
            cleared(&entry.path(), CLEARED_AT_MOST, &mut || ());
        }
        for (dir, all) in [(&leaving, true), (&store, false)] {
            for entry in fs::read_dir(dir).map_err(|error| failed(dir, error))? {
                let path = entry.map_err(|error| failed(dir, error))?.path();
                let name = path.file_name().and_then(|name| name.to_str());
                if all
                    || name.is_some_and(|name| name.starts_with('.') && name.ends_with(".making"))
                {
                    release(&path).map_err(|error| failed(&path, error))?;
                }
            }
        }
        let mut boxes = BTreeMap::new();
        for actor in actors {
            if !is_file_name(actor) {
                return Err(format!(
                    "{actor:?} cannot name a directory on every system: things are not kept for it"
                ));
            }
            let own = within(all.join(actor))?;
            let (inbox, outbox) = (within(own.join("in"))?, within(own.join("out"))?);
            for entry in fs::read_dir(&inbox).map_err(|error| failed(&inbox, error))? {
                let path = entry.map_err(|error| failed(&inbox, error))?.path();
                release(&path).map_err(|error| failed(&path, error))?;
            }
            boxes.insert(actor.to_string(), (inbox, outbox));
        }
        Ok(Things {
            store,
            boxes,
            files,
            leaving: (leaving, Mutex::default()),
            convert,
            seen: Mutex::default(),
            _lock: held,
        })
    }

    /// The directory the things are kept in.
    pub fn store(&self) -> &Path {
        &self.store
    }

    /// Where an actor finds the things it was handed.
    pub fn inbox(&self, actor: &str) -> Option<&Path> {
        self.boxes.get(actor).map(|(inbox, _)| inbox.as_path())
    }

    /// Where an actor writes what it has for the kernel to keep.
    pub fn outbox(&self, actor: &str) -> Option<&Path> {
        self.boxes.get(actor).map(|(_, outbox)| outbox.as_path())
    }

    /// Where a thing of this digest is kept, if it is: for an operator to read it there.
    pub fn kept_at(&self, digest: &str) -> PathBuf {
        self.path(digest)
    }

    fn path(&self, digest: &str) -> PathBuf {
        self.store.join(digest)
    }

    /// Whether a thing is in the store and is what its name says. The file
    /// is read whole; `beat` is called as the reading goes on.
    pub fn look(&self, digest: &str, beat: &mut dyn FnMut()) -> Kept {
        if !is_digest(digest) {
            return Kept::Missing;
        }
        let path = self.path(digest);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Kept::Missing,
            Ok(found) if found.is_file() => match digest_of_file(&path, beat) {
                Some(found) if found == digest => {
                    self.saw(digest);
                    Kept::Whole
                }
                _ => Kept::Changed,
            },
            _ => Kept::Changed,
        }
    }

    /// Note what a thing's file is, now that it has been read whole.
    fn saw(&self, digest: &str) {
        if let (Some(stamp), Ok(mut seen)) = (stamp(&self.path(digest)), self.seen.lock()) {
            seen.insert(digest.to_string(), stamp);
        }
    }

    /// Whether a thing's file is still the file that was last read whole.
    fn as_seen(&self, digest: &str) -> bool {
        let seen = self
            .seen
            .lock()
            .ok()
            .and_then(|seen| seen.get(digest).copied());
        // Only where the system keeps a time that cannot be set back.
        cfg!(unix) && seen.is_some() && seen == stamp(&self.path(digest))
    }

    /// Read the file an actor named in its `out` directory into the store.
    ///
    /// At most `limit` bytes are read; a file that is or turns out to be
    /// larger is not kept. `beat` is called as the reading goes on, so that
    /// a long one does not look like silence. An error is the store
    /// failing, not the actor's file being what it should not be.
    pub fn take(
        &self,
        actor: &str,
        name: &str,
        limit: u64,
        beat: &mut dyn FnMut(),
    ) -> Result<Taken, String> {
        match self.outbox(actor) {
            Some(outbox) => self.take_at(outbox, true, name, limit, beat),
            None => Ok(Taken::NotAFile),
        }
    }

    /// Where files are put for the run to take in.
    pub fn files_in(&self) -> &Path {
        &self.files.0
    }

    /// Where things are written out of the run as files.
    pub fn files_out(&self) -> &Path {
        &self.files.1
    }

    /// Read a file someone put in for the run into the store, as `take`
    /// reads an actor's: it is a person's file, so it may have other names.
    pub fn take_in(&self, name: &str, limit: u64, beat: &mut dyn FnMut()) -> Result<Taken, String> {
        self.take_at(&self.files.0, false, name, limit, beat)
    }

    /// Move a file that was taken in out of the way, under its name or one
    /// beside it: it is in the store now, and is not taken in again. No
    /// file that is there is replaced.
    pub fn taken_in(&self, name: &str) -> Result<(), String> {
        let (from, aside) = (self.files.0.join(name), self.files.0.join("taken"));
        for n in 1..=10_000 {
            let to = aside.join(beside(name, n));
            if fs::symlink_metadata(&to).is_ok() {
                continue;
            }
            // A second name and then the first removed: unlike a renaming, that does not replace.
            return match fs::hard_link(&from, &to) {
                Ok(()) => fs::remove_file(&from).map_err(|error| failed(&from, error)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                // Where a file has no second names it is renamed.
                Err(_) => fs::rename(&from, &to).map_err(|error| failed(&from, error)),
            };
        }
        Err(failed(&from, "no name is free for it"))
    }

    /// Make a place for one conversion and put a thing there for the
    /// converter to read: a copy of its own, read from the store and held
    /// against its digest.
    pub fn to_convert(&self, digest: &str, beat: &mut dyn FnMut()) -> Result<Converting, String> {
        let gone = || format!("{digest}: not in the store, or not what its name says");
        if !is_digest(digest) {
            return Err(gone());
        }
        let mut file = open_file(&self.path(digest), false)?.ok_or_else(gone)?;
        let dir = self.convert.join(once());
        let (reads, writes) = (dir.join("in"), dir.join("out"));
        // New, each of them: not a place that something has stood in before.
        for made in [&dir, &reads, &writes] {
            fs::create_dir(made).map_err(|error| failed(made, error))?;
        }
        let place = Converting {
            from: reads.join(digest),
            to: writes.join("made"),
            dir,
            reads,
            writes,
        };
        match copy_hashed(&mut file, &place.from, u64::MAX, beat) {
            Ok(Some((found, _))) if found == digest => Ok(place),
            other => {
                self.converted(&place, beat);
                Err(match other {
                    Err(Some(why)) => why,
                    _ => gone(),
                })
            }
        }
    }

    /// Read what a converter made into the store, at most `limit` bytes of
    /// it: a file, and no other name for a file that is somewhere else.
    pub fn take_made(
        &self,
        place: &Converting,
        limit: u64,
        beat: &mut dyn FnMut(),
    ) -> Result<Taken, String> {
        self.take_at(&place.writes, true, "made", limit, beat)
    }

    /// Clear a conversion's place away. Says whether all of it went: a
    /// converter can leave more than is cleared in one go, or what cannot
    /// be removed, and that is left where it is, in a place no later
    /// conversion uses.
    pub fn converted(&self, place: &Converting, beat: &mut dyn FnMut()) -> bool {
        cleared(&place.dir, CLEARED_AT_MOST, beat)
    }

    /// Where a thing stands while it is made ready to be written out.
    fn ready_at(&self, digest: &str) -> PathBuf {
        self.leaving.0.join(digest)
    }

    /// Make a thing ready to be written out: a copy of its own, read from
    /// the store and held against its digest. This is the long part, and
    /// `beat` is called as it goes; `leave` does it itself if it was not done.
    pub fn ready(&self, digest: &str, beat: &mut dyn FnMut()) -> Result<(), String> {
        let gone = || format!("{digest}: not in the store, or not what its name says");
        if !is_digest(digest) {
            return Err(gone());
        }
        let making = self.ready_at(digest);
        release(&making).map_err(|error| failed(&making, error))?;
        let mut file = open_file(&self.path(digest), false)?.ok_or_else(gone)?;
        match copy_hashed(&mut file, &making, u64::MAX, beat) {
            Ok(Some((found, _))) if found == digest => Ok(()),
            other => {
                let _ = release(&making);
                Err(match other {
                    Err(Some(why)) => why,
                    _ => gone(),
                })
            }
        }
    }

    /// Give up a thing made ready that is not going to leave.
    pub fn unready(&self, digest: &str) {
        if is_digest(digest) {
            let _ = release(&self.ready_at(digest));
        }
    }

    /// Say under which name a thing will be written out: this one, or one
    /// beside it if a file of that name is there. Nothing is to be seen
    /// under the name yet; the thing is made ready if it is not.
    pub fn leave(&self, digest: &str, name: &str) -> Result<String, String> {
        if !is_digest(digest) || !is_out_name(name) {
            return Err(format!("{name:?}: not a name to write {digest} out under"));
        }
        if fs::symlink_metadata(self.ready_at(digest)).is_err() {
            self.ready(digest, &mut || {})?;
        }
        let out = &self.files.1;
        let written = (1..=10_000)
            .map(|n| beside(name, n))
            .find(|free| fs::symlink_metadata(out.join(free)).is_err())
            .ok_or_else(|| failed(out, "no name is free"))?;
        *lock(&self.leaving.1) = Some((written.clone(), digest.to_string()));
        Ok(written)
    }

    /// Let the thing made ready be seen under the name it was given. A file
    /// that has come to stand there meanwhile is not written over.
    pub fn left(&self, written: &str) -> Result<(), String> {
        let to = self.files.1.join(written);
        let Some((_, digest)) = lock(&self.leaving.1)
            .take()
            .filter(|ready| ready.0 == written)
        else {
            return Err(failed(&to, "nothing was made ready under this name"));
        };
        let making = self.ready_at(&digest);
        // A second name and then the first removed: unlike a renaming, that does not replace.
        let seen = fs::hard_link(&making, &to).or_else(|error| {
            // Where a file has no second names it is moved, if nothing stands there:
            // nothing here takes long, so nothing here is silence.
            match fs::symlink_metadata(&to) {
                Err(_) if error.kind() != std::io::ErrorKind::AlreadyExists => {
                    fs::rename(&making, &to)
                }
                _ => Err(std::io::ErrorKind::AlreadyExists.into()),
            }
        });
        let _ = release(&making);
        // Removing the first name of a file may take from it that it is read-only.
        if seen.is_ok() {
            read_only(&to);
        }
        sync_dir(&self.files.1);
        seen.map_err(|error| failed(&to, error))
    }

    /// Read what stands under a name in a directory into the store.
    fn take_at(
        &self,
        dir: &Path,
        own: bool,
        name: &str,
        limit: u64,
        beat: &mut dyn FnMut(),
    ) -> Result<Taken, String> {
        if !is_file_name(name) {
            return Ok(Taken::BadName);
        }
        let Some(mut file) = open_file(&dir.join(name), own)? else {
            return Ok(Taken::NotAFile);
        };
        // Said to be too large already: not read at all.
        if file.metadata().is_ok_and(|found| found.len() > limit) {
            return Ok(Taken::TooLarge);
        }
        let making = self.store.join(format!(
            ".{}.{}.making",
            std::process::id(),
            MAKING.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_file(&making);
        let read = copy_hashed(&mut file, &making, limit, beat);
        let (digest, size) = match read {
            Ok(Some(read)) => read,
            other => {
                let _ = release(&making);
                return other.map(|_| Taken::TooLarge).or_else(|why| match why {
                    // What the actor's file gives is the actor's doing: a failure to read it is no thing.
                    None => Ok(Taken::NotAFile),
                    Some(why) => Err(why),
                });
            }
        };
        // There already, and still the file that was read whole: it is not read again.
        let new = !self.as_seen(&digest) && self.look(&digest, beat) != Kept::Whole;
        if new {
            let path = self.path(&digest);
            // What stands under the name and is not the thing is not left there.
            let _ = release(&path);
            if let Err(error) = fs::rename(&making, &path) {
                let _ = release(&making);
                return Err(failed(&path, error));
            }
            self.saw(&digest);
        } else {
            let _ = release(&making);
        }
        sync_dir(&self.store);
        Ok(Taken::Kept { digest, size, new })
    }

    /// Take out of the store a thing that was read into it and then not
    /// allowed: nothing names it.
    pub fn forget(&self, digest: &str) {
        if is_digest(digest) {
            let _ = release(&self.path(digest));
            if let Ok(mut seen) = self.seen.lock() {
                seen.remove(digest);
            }
        }
    }

    /// Remove the file an actor had kept from its `out` directory.
    pub fn taken(&self, actor: &str, name: &str) {
        if let Some(outbox) = self.outbox(actor).filter(|_| is_file_name(name)) {
            let _ = fs::remove_file(outbox.join(name));
        }
    }

    /// Put a thing where the actor it is handed to can read it: a copy of
    /// its own, read from the store and held against the digest as it is
    /// read. `beat` is called as the copying goes on.
    pub fn give(&self, actor: &str, digest: &str, beat: &mut dyn FnMut()) -> Result<(), String> {
        let inbox = self
            .inbox(actor)
            .ok_or_else(|| format!("{actor:?} has no directory for things"))?;
        let gone = || format!("{digest}: not in the store, or not what its name says");
        if !is_digest(digest) {
            return Err(gone());
        }
        let (from, to) = (self.path(digest), inbox.join(digest));
        // There from an earlier handing over, which was held to the digest then.
        if self.given(actor, digest).is_ok() {
            return Ok(());
        }
        release(&to).map_err(|error| failed(&to, error))?;
        let making = inbox.join(format!(
            ".{digest}.{}.making",
            MAKING.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = release(&making);
        let mut file = open_file(&from, false)?.ok_or_else(gone)?;
        let copied = match copy_hashed(&mut file, &making, u64::MAX, beat) {
            Ok(Some((found, _))) if found == digest => {
                fs::rename(&making, &to).map_err(|error| failed(&to, error))
            }
            Ok(_) | Err(None) => Err(gone()),
            Err(Some(why)) => Err(why),
        };
        if copied.is_err() {
            let _ = release(&making);
        }
        sync_dir(inbox);
        copied
    }

    /// Whether a thing is where the actor it was handed to reads it, and its
    /// file in the store is there. Asked just before the handing over is
    /// recorded; nothing is read.
    pub fn given(&self, actor: &str, digest: &str) -> Result<(), String> {
        let there = self
            .inbox(actor)
            .filter(|_| is_digest(digest))
            .and_then(|inbox| stamp(&inbox.join(digest)));
        match (there, stamp(&self.path(digest))) {
            (Some(there), Some(kept)) if there.0 == kept.0 => Ok(()),
            _ => Err(format!(
                "{digest}: not where {actor:?} reads it, or no longer in the store"
            )),
        }
    }

    /// Take a thing out of an actor's `in` directory.
    pub fn drop_from(&self, actor: &str, digest: &str) {
        if let Some(inbox) = self.inbox(actor).filter(|_| is_digest(digest)) {
            let _ = release(&inbox.join(digest));
        }
    }
}

/// Write what a file gives into a new file that cannot be written again,
/// and give the digest and the length of what was written: `None` if it
/// gave more than `limit`. The error is `None` where the file could not be
/// read, and says what failed where the new file could not be written.
fn copy_hashed(
    from: &mut fs::File,
    to: &Path,
    limit: u64,
    beat: &mut dyn FnMut(),
) -> Result<Option<(String, u64)>, Option<String>> {
    let wrote = |error: std::io::Error| Some(failed(to, error));
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .map_err(wrote)?;
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut buffer = vec![0; AT_ONCE];
    loop {
        let read = match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(None),
        };
        size += read as u64;
        if size > limit {
            return Ok(None);
        }
        hash.update(&buffer[..read]);
        out.write_all(&buffer[..read]).map_err(wrote)?;
        beat();
        // Made sure of piece by piece: making sure of a large file all at
        // once, at the end, can take longer than a kernel may be silent.
        if size / SURE_EVERY != (size - read as u64) / SURE_EVERY {
            out.sync_data().map_err(wrote)?;
            beat();
        }
    }
    out.sync_all().map_err(wrote)?;
    drop(out);
    read_only(to);
    Ok(Some((canon::hex(&hash.finalize()), size)))
}

fn read_only(path: &Path) {
    if let Ok(found) = fs::metadata(path) {
        let mut permissions = found.permissions();
        permissions.set_readonly(true);
        let _ = fs::set_permissions(path, permissions);
    }
}

/// Remove a file, read-only or not; nothing there is no failure.
fn release(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
        Ok(found) if found.is_dir() => return fs::remove_dir_all(path),
        Ok(_found) => {
            // Windows removes no file that is read-only.
            #[cfg(windows)]
            {
                let mut permissions = _found.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                let _ = fs::set_permissions(path, permissions);
            }
        }
    }
    fs::remove_file(path)
}

/// The SHA-256 of a file's bytes, if it is a file that can be read.
pub fn digest_of_file(path: &Path, beat: &mut dyn FnMut()) -> Option<String> {
    let mut file = open_file(path, false).ok()??;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; AT_ONCE];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Some(canon::hex(&hash.finalize())),
            Ok(read) => {
                hash.update(&buffer[..read]);
                beat();
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(test: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("pscript-store-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        path
    }

    fn of(text: &str) -> String {
        canon::digest_of(text.as_bytes())
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn kept(things: &Things, actor: &str, name: &str, limit: u64) -> Taken {
        things.take(actor, name, limit, &mut || {}).unwrap()
    }

    #[test]
    fn a_file_is_read_into_the_store_under_the_digest_of_what_was_read() {
        let dir = dir("take");
        let things = Things::open(&dir, &["a", "b"]).unwrap();
        let (text, out) = (
            "what the actor wrote",
            things.outbox("a").unwrap().to_path_buf(),
        );
        fs::write(out.join("page.txt"), text).unwrap();
        let mut beats = 0;
        let taken = things.take("a", "page.txt", 100, &mut || beats += 1);
        let whole = Taken::Kept {
            digest: of(text),
            size: text.len() as u64,
            new: true,
        };
        assert_eq!(taken, Ok(whole));
        assert_eq!(beats, 1);
        // Read again where it stands, it is told that the reading goes on.
        let mut looked = 0;
        assert_eq!(things.look(&of(text), &mut || looked += 1), Kept::Whole);
        assert_eq!(looked, 1);
        assert_eq!(things.look(&of(text), &mut || {}), Kept::Whole);
        assert_eq!(
            fs::read_to_string(things.store().join(of(text))).unwrap(),
            text
        );
        assert!(fs::metadata(things.store().join(of(text)))
            .unwrap()
            .permissions()
            .readonly());
        // The actor's file is still its own until it is said to have been taken.
        assert!(out.join("page.txt").exists());
        things.taken("a", "page.txt");
        assert!(!out.join("page.txt").exists());
        // Read again, it is the thing that is there: not new, and nothing else is made.
        fs::write(out.join("again"), text).unwrap();
        let again = Taken::Kept {
            digest: of(text),
            size: text.len() as u64,
            new: false,
        };
        assert_eq!(kept(&things, "a", "again", 100), again);
        assert_eq!(names(things.store()), [of(text)]);
        // Exactly as large as it may be is taken; one byte more is not, and leaves nothing.
        fs::write(out.join("edge"), "12345").unwrap();
        assert_eq!(kept(&things, "a", "edge", 4), Taken::TooLarge);
        // A file that says it is too large is not read: nothing is told of any reading.
        let mut read = 0;
        fs::write(out.join("long"), vec![b'x'; AT_ONCE + 1]).unwrap();
        let taken = things.take("a", "long", AT_ONCE as u64, &mut || read += 1);
        assert_eq!((taken, read), (Ok(Taken::TooLarge), 0));
        fs::remove_file(out.join("long")).unwrap();
        assert!(matches!(
            kept(&things, "a", "edge", 5),
            Taken::Kept { size: 5, .. }
        ));
        fs::write(out.join("empty"), "").unwrap();
        assert!(matches!(
            kept(&things, "a", "empty", 0),
            Taken::Kept {
                size: 0,
                new: true,
                ..
            }
        ));
        assert_eq!(names(things.store()).len(), 3);
        // What was changed in the store is not what its name says, and is written anew.
        let path = things.store().join(of(text));
        release(&path).unwrap();
        fs::write(&path, "something else").unwrap();
        assert_eq!(things.look(&of(text), &mut || {}), Kept::Changed);
        assert!(matches!(
            kept(&things, "a", "again", 100),
            Taken::Kept { new: true, .. }
        ));
        assert_eq!(things.look(&of(text), &mut || {}), Kept::Whole);
        things.forget(&of(text));
        assert_eq!(things.look(&of(text), &mut || {}), Kept::Missing);
        things.forget("../../elsewhere");
        assert_eq!(things.look("no", &mut || {}), Kept::Missing);
    }

    #[test]
    fn only_a_file_of_its_own_under_one_name_is_taken_from_an_actor() {
        let dir = dir("names");
        let things = Things::open(&dir, &["a", "b"]).unwrap();
        let out = things.outbox("a").unwrap().to_path_buf();
        fs::write(dir.join("secret"), "not the actor's").unwrap();
        fs::write(things.outbox("b").unwrap().join("theirs"), "another's").unwrap();
        fs::create_dir(out.join("folder")).unwrap();
        fs::write(out.join("folder").join("inside"), "x").unwrap();
        for name in [
            "",
            ".",
            "..",
            "../secret",
            "../../../secret",
            "folder/inside",
            "folder\\inside",
            "a:b",
            "new\nline",
            "nul\0",
            &"x".repeat(256),
            dir.join("secret").to_str().unwrap(),
        ] {
            assert_eq!(kept(&things, "a", name, 100), Taken::BadName, "{name:?}");
        }
        for name in ["nothing", "folder", "theirs"] {
            assert_eq!(kept(&things, "a", name, 100), Taken::NotAFile, "{name:?}");
        }
        assert_eq!(kept(&things, "nobody", "theirs", 100), Taken::NotAFile);
        #[cfg(unix)]
        {
            // A link is not a file, wherever it leads: to what is not the actor's, or to its own.
            fs::write(out.join("own"), "the actor's").unwrap();
            std::os::unix::fs::symlink(dir.join("secret"), out.join("link")).unwrap();
            std::os::unix::fs::symlink(out.join("own"), out.join("to-own")).unwrap();
            std::os::unix::fs::symlink(out.join("nothing"), out.join("dangling")).unwrap();
            // Nor is a second name for a file, which could be a file that is not the actor's;
            // nor something that is not a file at all, and would make its reader wait.
            fs::hard_link(dir.join("secret"), out.join("second-name")).unwrap();
            let made = std::process::Command::new("mkfifo")
                .arg(out.join("pipe"))
                .status();
            assert!(made.is_ok_and(|status| status.success()));
            for name in ["link", "to-own", "dangling", "second-name", "pipe"] {
                assert_eq!(kept(&things, "a", name, 100), Taken::NotAFile, "{name:?}");
            }
            // A file's one name is what it is asked for once it is open.
            let own = fs::File::open(out.join("own")).unwrap().metadata().unwrap();
            let other = fs::File::open(dir.join("secret"))
                .unwrap()
                .metadata()
                .unwrap();
            assert!(one_name(&own) && !one_name(&other));
        }
        assert!(names(things.store()).is_empty());
        assert!(is_file_name(&"x".repeat(255)) && is_file_name("сторінка 1.png"));
        // Names that are a device, or that lose their end, on one of the systems.
        for name in [
            "CON", "con", "nul.txt", "COM1", "lpt9.png", "aux", "CONIN$", "a.", "a ", "a?", "a*b",
            "a|b", "<a>", "a\"b",
        ] {
            assert!(!is_file_name(name), "{name:?}");
        }
        for name in ["console", "com", "com10", "lpt", "nul1", "a.b", " a"] {
            assert!(is_file_name(name), "{name:?}");
        }
    }

    #[test]
    fn a_thing_is_put_where_an_actor_reads_it_whole_or_not_at_all() {
        let dir = dir("give");
        let things = Things::open(&dir, &["a", "b"]).unwrap();
        let text = "for the other";
        fs::write(things.outbox("a").unwrap().join("it"), text).unwrap();
        assert!(matches!(kept(&things, "a", "it", 100), Taken::Kept { .. }));
        let digest = of(text);
        let inbox = things.inbox("b").unwrap().to_path_buf();
        assert!(things.given("b", &digest).is_err());
        let mut beats = 0;
        things.give("b", &digest, &mut || beats += 1).unwrap();
        assert_eq!(beats, 1);
        things.given("b", &digest).unwrap();
        assert_eq!(fs::read_to_string(inbox.join(&digest)).unwrap(), text);
        assert_eq!(names(&inbox), std::slice::from_ref(&digest));
        let copy = fs::metadata(inbox.join(&digest)).unwrap();
        assert!(copy.permissions().readonly());
        // A copy of its own: what is done to it is not done to the store's file.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let kept = fs::metadata(things.store().join(&digest)).unwrap();
            assert_ne!(copy.ino(), kept.ino());
            assert_eq!((copy.nlink(), kept.nlink()), (1, 1));
        }
        // Given again, it is there, and nothing is copied; what stood there that was not it is replaced.
        things.give("b", &digest, &mut || beats += 1).unwrap();
        assert_eq!(beats, 1);
        release(&inbox.join(&digest)).unwrap();
        fs::write(inbox.join(&digest), "no").unwrap();
        things.give("b", &digest, &mut || {}).unwrap();
        assert_eq!(fs::read_to_string(inbox.join(&digest)).unwrap(), text);
        // Taken out of the one actor's directory, it is still in the store.
        things.drop_from("b", &digest);
        things.drop_from("b", "../../store");
        assert!(names(&inbox).is_empty());
        assert_eq!(things.look(&digest, &mut || {}), Kept::Whole);
        // Not handed to one who has no directory, nor when it is not in the store.
        assert!(things.give("nobody", &digest, &mut || {}).is_err());
        assert!(things.give("b", &of("never kept"), &mut || {}).is_err());
        assert!(things.give("b", "no", &mut || {}).is_err());
        assert!(things.given("nobody", &digest).is_err() && things.given("b", "no").is_err());
        // Nor when the store's file is no longer what its name says, though it be as long
        // and say it was changed when it was: it is read whole as it is handed over.
        let path = things.store().join(&digest);
        let was = fs::metadata(&path).unwrap().modified().unwrap();
        release(&path).unwrap();
        fs::write(&path, text.to_uppercase()).unwrap();
        let changed = fs::File::options().write(true).open(&path).unwrap();
        changed.set_modified(was).unwrap();
        drop(changed);
        assert!(things.give("b", &digest, &mut || {}).is_err());
        assert!(names(&inbox).is_empty());
        // Kept again, the changed file is not taken for the thing: it is written anew.
        fs::write(things.outbox("a").unwrap().join("it"), text).unwrap();
        assert!(matches!(
            kept(&things, "a", "it", 100),
            Taken::Kept { new: true, .. }
        ));
        things.give("b", &digest, &mut || {}).unwrap();
        assert_eq!(fs::read_to_string(inbox.join(&digest)).unwrap(), text);
        fs::remove_file(&path).unwrap();
        things.drop_from("b", &digest);
        assert!(things.give("b", &digest, &mut || {}).is_err());
    }

    #[test]
    fn a_new_run_finds_the_store_as_it_was_and_nobody_holding_anything() {
        let dir = dir("again");
        let things = Things::open(&dir, &["a", "b"]).unwrap();
        fs::write(things.outbox("a").unwrap().join("it"), "kept").unwrap();
        fs::write(things.outbox("a").unwrap().join("not yet"), "waiting").unwrap();
        assert!(matches!(kept(&things, "a", "it", 100), Taken::Kept { .. }));
        things.give("b", &of("kept"), &mut || {}).unwrap();
        // One run to a directory: while this one has it, another does not.
        let second = Things::open(&dir, &["a"]).unwrap_err();
        assert!(second.contains("in use by another run"), "{second}");
        drop(things);
        let things = Things::open(&dir, &["a", "b", "c"]).unwrap();
        assert!(names(things.inbox("b").unwrap()).is_empty());
        assert_eq!(names(things.outbox("a").unwrap()), ["it", "not yet"]);
        assert_eq!(things.look(&of("kept"), &mut || {}), Kept::Whole);
        assert!(things.inbox("c").is_some() && things.outbox("nobody").is_none());
        // Where a directory cannot be made, that is said; and an actor whose name is a device's has none.
        fs::write(dir.join("file"), "").unwrap();
        assert!(Things::open(dir.join("file"), &["a"]).is_err());
        assert!(Things::open(dir.join("other"), &["a", "nul"]).is_err());
        // A place that leads elsewhere is not used, and nothing where it leads is touched.
        #[cfg(unix)]
        {
            let (led, elsewhere) = (dir.join("led"), dir.join("elsewhere"));
            fs::create_dir_all(elsewhere.join("in")).unwrap();
            fs::write(elsewhere.join("in").join("precious"), "x").unwrap();
            fs::create_dir_all(led.join("box")).unwrap();
            std::os::unix::fs::symlink(&elsewhere, led.join("box").join("a")).unwrap();
            assert!(Things::open(&led, &["a"]).is_err());
            // And one that is reached through a link further up is told so.
            let through = dir.join("through");
            std::os::unix::fs::symlink(&elsewhere, &through).unwrap();
            fs::create_dir_all(through.join("root")).unwrap();
            let real = Things::open(through.join("root"), &["a"]).unwrap();
            assert!(real.store().starts_with(elsewhere.canonicalize().unwrap()));
            assert!(elsewhere.join("in").join("precious").exists());
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(things.store()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }
}
