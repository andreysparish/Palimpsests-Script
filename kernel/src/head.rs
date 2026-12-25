//! The head of a journal, kept in a file of its own.
//!
//! A journal file is a chain with nothing outside it: read alone, it cannot
//! show that records were cut off its end between two of them, or that it
//! was replaced by another whole chain. The head file is the small thing
//! outside it: after every record the journal writes there how many records
//! it holds, how long they are, and the hash of the last one.
//!
//! What a reader holding both can tell, as long as the head file is as the
//! journal left it:
//!
//! - a journal that ends before its head file says has lost its tail;
//! - a journal whose record at that place has another hash, or whose first
//!   record is another, is not the journal the head file belongs to;
//! - what lies below the length in the head file was written whole, so it is
//!   not taken for a record cut short by a crash.
//!
//! What it cannot tell without a key: someone who can write both files can
//! make them agree. A head file kept with a key (see `key`) carries, in
//! every mark, what only the key makes of it; a mark made without the key
//! is refused, by whoever continues the journal and by whoever checks it
//! with the key. A journal is kept with a key from its first record, or
//! from when it is given a head file, or not at all, and a head file whose
//! marks are the key's is not continued without it.
//!
//! The key makes marks, and a record is the journal's only once its mark
//! is made. So with a key, a record that lies after the newest mark is not
//! taken for the journal's last (see `pala`), and a place that holds
//! nothing is not taken for one that was emptied: where a place is to hold
//! no mark, the key's holder writes there that it is void: for which
//! mark, and after which one, by that one's hashes, so that what was
//! written into one journal's head file says nothing in another's.
//! With a key a head file is begun once the journal's first record
//! is there, so there is no mark for no records, which would be the same
//! in every journal's head file. The mark in the other place counts as
//! the one before only if it is: any other whole mark there, the key's
//! own or not, was put there.
//!
//! A file is taken for one holder by a lock, tried for half a second
//! before it is said to be in use (see `taken`).
//!
//! What it cannot tell either way: both files put back together to an
//! earlier state of theirs agree, and nothing outside the machine witnesses
//! the head file. It is worth the more the further from the journal it is
//! kept: on another disk, or where the journal's writer alone can write.
//!
//! It is this project's own file, not a part of the PALA-1 format.
//!
//! The file has two places of 160 bytes, the second 4096 bytes after the
//! first, so that they do not share a block of the disk. A mark for `count`
//! records goes to place `count % 2`: the mark before it is in the other
//! place and is not touched by the write. A place holds:
//!
//! ```text
//! 0    8  "PSHEAD", 0, 2
//! 8    8  count, little-endian: how many records
//! 16   8  whole_len, little-endian: how many bytes they are
//! 24  32  head: the hash of the last record's header; zeros for no records
//! 56  32  first: the hash of the first record's header; zeros for no records
//! 88   8  which key made the mark; zeros for a mark made without one
//! 96  32  HMAC-SHA-256 of bytes 0..96 under that key; zeros without one
//! 128 32  SHA-256 of bytes 0..128
//! ```
//!
//! The last of these says the place was written whole, to anyone; the one
//! before it says who wrote it, to a holder of the key.
//!
//! The journal is written first and the head file after it, each to disk.
//! So after a loss of power the head file holds the journal's last record
//! or the one before it. A journal found one record ahead is what that
//! leaves. Without a key, whoever opens it brings the head file up before
//! writing anything else, so it is never left further behind than one.
//! With a key that record is set aside first, and the head file is never
//! behind at all when a journal goes on.
//!
//! A place that holds neither the mark before the newest one nor zeros was
//! spoilt while it was written, or afterwards; with a key, zeros count as
//! that too, and a place its holder says is void does not. The mark in the other place is then the newest
//! there is, and it is one record old. That is as it should be when the
//! journal is one record ahead of it. When the journal ends exactly where
//! that older mark says, the spoilt place may have held the mark of a last
//! record that has since been cut off: this cannot be told from here, so
//! such a journal is not continued, and nothing is cut from it.
//!
//! The head file is locked while a journal holds it, as the journal is.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::key::Key;

const MAGIC: &[u8; 8] = b"PSHEAD\x00\x02";
/// What begins a place that the key's holder emptied.
const VOID: &[u8; 8] = b"PSVOID\x00\x02";
const PLACE: usize = 160;
/// What the key's part of a mark is made of.
const SEALED: usize = 96;
/// What the check at the end of a mark is made of.
const CHECKED: usize = 128;
/// Where the second place begins.
const SECOND: usize = 4096;
/// How long a head file is.
pub const LEN: usize = SECOND + PLACE;

/// Where a journal stands: what its head file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mark {
    /// How many records the journal holds.
    pub count: u64,
    /// How many bytes those records are.
    pub whole_len: u64,
    /// The hash of the last record's header; zeros for no records.
    pub head: [u8; 32],
    /// The hash of the first record's header; zeros for no records.
    pub first: [u8; 32],
}

/// What a head file's marks say of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyed {
    /// They were made without one.
    No,
    /// They say a key made them, and no key was given to check that with.
    Unchecked,
    /// The key that was given made them.
    Checked,
}

/// What a head file was found to hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    /// The newest whole mark.
    pub mark: Mark,
    /// The other place holds neither a mark nor zeros: a newer mark may have
    /// been there.
    pub other_spoilt: bool,
    /// Whether a key made the marks, and whether that was checked.
    pub keyed: Keyed,
}

impl Mark {
    fn encode(&self, key: Option<&Key>) -> [u8; PLACE] {
        let mut place = [0; PLACE];
        place[..8].copy_from_slice(MAGIC);
        place[8..16].copy_from_slice(&self.count.to_le_bytes());
        place[16..24].copy_from_slice(&self.whole_len.to_le_bytes());
        place[24..56].copy_from_slice(&self.head);
        place[56..88].copy_from_slice(&self.first);
        if let Some(key) = key {
            place[88..SEALED].copy_from_slice(&key.id());
            let made = key.mac(&place[..SEALED]);
            place[SEALED..CHECKED].copy_from_slice(&made);
        }
        let check = Sha256::digest(&place[..CHECKED]);
        place[CHECKED..].copy_from_slice(&check);
        place
    }

    /// The mark in a place, if the place holds one whole. Whole says
    /// nothing of who wrote it: see `sealed`.
    fn decode(place: &[u8]) -> Option<Mark> {
        if place.len() != PLACE || &place[..8] != MAGIC {
            return None;
        }
        if Sha256::digest(&place[..CHECKED])[..] != place[CHECKED..] {
            return None;
        }
        // A mark made without a key carries nothing where the key's part is.
        if place[88..SEALED] == [0; 8] && place[SEALED..CHECKED] != [0; 32] {
            return None;
        }
        let number = |at: usize| {
            let mut bytes = [0; 8];
            bytes.copy_from_slice(&place[at..at + 8]);
            u64::from_le_bytes(bytes)
        };
        let mut mark = Mark {
            count: number(8),
            whole_len: number(16),
            ..Mark::default()
        };
        mark.head.copy_from_slice(&place[24..56]);
        mark.first.copy_from_slice(&place[56..88]);
        Some(mark)
    }
}

/// What the holder of a key writes into the place the mark after this one
/// was to go to, when no mark is to be there: as a mark is laid out, for
/// the count after this mark's, with this mark's hashes and no length. So
/// it says nothing beside any other mark, of this journal or another.
/// `None` after the last mark there can be.
fn void(after: &Mark, key: &Key) -> Option<[u8; PLACE]> {
    let mut place = [0; PLACE];
    place[..8].copy_from_slice(VOID);
    place[8..16].copy_from_slice(&after.count.checked_add(1)?.to_le_bytes());
    place[24..56].copy_from_slice(&after.head);
    place[56..88].copy_from_slice(&after.first);
    place[88..SEALED].copy_from_slice(&key.id());
    let made = key.mac(&place[..SEALED]);
    place[SEALED..CHECKED].copy_from_slice(&made);
    let check = Sha256::digest(&place[..CHECKED]);
    place[CHECKED..].copy_from_slice(&check);
    Some(place)
}

/// Whether a place says, whole, that it was emptied after this mark. Who
/// said so is asked of the key, as of a mark: see `sealed`.
fn voided_after(place: &[u8], after: &Mark) -> bool {
    is_void(place)
        && after
            .count
            .checked_add(1)
            .is_some_and(|count| place[8..16] == count.to_le_bytes())
        && place[16..24] == [0; 8]
        && place[24..56] == after.head
        && place[56..88] == after.first
}

/// Whether a place says, whole, that it was emptied by a key's holder.
fn is_void(place: &[u8]) -> bool {
    place.len() == PLACE
        && &place[..8] == VOID
        && Sha256::digest(&place[..CHECKED])[..] == place[CHECKED..]
        && place[88..SEALED] != [0; 8]
}

/// Where the place for marks of this count begins.
fn place_of(count: u64) -> usize {
    if count & 1 == 0 {
        0
    } else {
        SECOND
    }
}

/// What the whole marks of a head file say of a key, checked with the key
/// if one is given. Every whole mark is asked, the older one too, and a
/// place that says it was emptied: a head file holds the marks of one writer.
///
/// `to_write` is for whoever goes on writing marks: without the key, that
/// would leave marks the key did not make beside ones it did.
fn sealed(
    places: [&[u8]; 2],
    whole: [bool; 2],
    key: Option<&Key>,
    to_write: bool,
) -> Result<Keyed, String> {
    let ids: Vec<&[u8]> = (0..2)
        .filter(|&index| whole[index])
        .map(|index| &places[index][88..SEALED])
        .collect();
    let with_key = ids.iter().filter(|id| **id != [0; 8]).count();
    if with_key != 0 && with_key != ids.len() {
        return Err("holds a mark made with a key and a mark made without one".into());
    }
    match (key, with_key != 0) {
        (None, false) => Ok(Keyed::No),
        (None, true) if to_write => Err(
            "its marks were made with a key: the journal is continued only with that key".into(),
        ),
        (None, true) if ids.iter().any(|id| *id != ids[0]) => {
            Err("holds marks made with two keys".into())
        }
        (None, true) => Ok(Keyed::Unchecked),
        (Some(_), false) => Err(
            "its marks were made without a key, and a key is named: the journal was begun without one, or its head file was written by someone who does not have the key".into(),
        ),
        (Some(key), true) => {
            for index in (0..2).filter(|&index| whole[index]) {
                let place = places[index];
                if place[88..SEALED] != key.id() {
                    return Err(format!(
                        "its marks were made with another key than the one named ({})",
                        key.id_text()
                    ));
                }
                if !key.made(&place[..SEALED], &place[SEALED..CHECKED]) {
                    return Err(
                        "holds a mark that the key did not make: it was written by someone who does not have the key".into(),
                    );
                }
            }
            Ok(Keyed::Checked)
        }
    }
}

/// The newest whole mark in what a head file holds.
fn newest(bytes: &[u8], key: Option<&Key>, to_write: bool) -> Result<Held, String> {
    const NOT: &str = "not a head file";
    if bytes.len() != LEN || bytes[PLACE..SECOND].iter().any(|&byte| byte != 0) {
        return Err(NOT.into());
    }
    let places = [&bytes[..PLACE], &bytes[SECOND..]];
    // A mark lies in the place its count names; anywhere else it was put there.
    let marks = [0, 1].map(|index| {
        Mark::decode(places[index]).filter(|mark| place_of(mark.count) == place_of(index as u64))
    });
    let (index, mark) = match marks {
        [Some(one), Some(other)] if one.count > other.count => (0, one),
        [_, Some(other)] => (1, other),
        [Some(one), None] => (0, one),
        [None, None] => return Err(NOT.into()),
    };
    let other = 1 - index;
    let voids = [0, 1].map(|index| is_void(places[index]));
    let whole = [0, 1].map(|index| marks[index].is_some() || voids[index]);
    let keyed = sealed(places, whole, key, to_write)?;
    // With a key there is no mark for no records: it would be the same in
    // every journal's head file, and a head file is begun once its
    // journal's first record is there.
    if keyed != Keyed::No && mark.count == 0 {
        return Err("holds a key's mark for no records, which no journal's head file has".into());
    }
    let emptied = if voids[other] {
        // By the key's holder, for the mark that would have followed this one.
        voided_after(places[other], &mark)
    } else {
        // Never written, or emptied where no key says who empties.
        places[other].iter().all(|&byte| byte == 0) && keyed == Keyed::No
    };
    // The mark in the other place is the one a writer left there only if it
    // is the mark before this one, of the same journal. Any other whole
    // mark was put there, whoever made it: a writer's marks follow one
    // another.
    let before = marks[other].is_some_and(|older| {
        older.count.checked_add(1) == Some(mark.count)
            && older.whole_len <= mark.whole_len
            && (older.count == 0 || older.first == mark.first)
    });
    Ok(Held {
        mark,
        other_spoilt: !before && !emptied,
        keyed,
    })
}

/// Read what is at a path as a head file's bytes, if it is a plain file.
fn bytes_of(path: &Path, file: &mut File) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(0))
        .and_then(|_| (&*file).take(LEN as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("{}: cannot read: {error}", path.display()))?;
    Ok(bytes)
}

/// Refuse what is not a plain file before it is opened: opening some other
/// things waits, and a link may lead anywhere.
fn plain(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.is_file() => Ok(()),
        Ok(_) => Err(format!("{}: not a file", path.display())),
        Err(error) => Err(format!("{}: cannot open: {error}", path.display())),
    }
}

/// Give a finished file its name, only if nothing has that name: of two
/// makers at once, one is refused. A second name for the file is that; where
/// a file can have only one name, the file is moved, which is not.
fn publish(made: &Path, path: &Path) -> io::Result<()> {
    match std::fs::hard_link(made, path) {
        Ok(()) => std::fs::remove_file(made),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),
        Err(_) if !is_there(path) => std::fs::rename(made, path),
        Err(error) => Err(error),
    }
}

/// A head file held open for writing.
#[derive(Debug)]
pub struct HeadFile {
    path: PathBuf,
    file: File,
    /// The key its marks are made with, if the journal is kept with one.
    key: Option<Key>,
}

impl HeadFile {
    /// Make the head file of a journal: it must not be there yet.
    ///
    /// It is written whole under another name beside it and then given its
    /// name, so a crash on the way leaves no head file, or a whole one.
    pub fn create(path: impl AsRef<Path>, mark: &Mark, key: Option<&Key>) -> Result<Self, String> {
        let path = path.as_ref().to_path_buf();
        if is_there(&path) {
            return Err(format!(
                "{}: cannot create: it is there already",
                path.display()
            ));
        }
        let mut being_made = path.as_os_str().to_owned();
        being_made.push(".being-made");
        let being_made = PathBuf::from(being_made);
        let fail = |what: &str, error: io::Error| format!("{}: {what}: {error}", path.display());
        if key.is_some() && mark.count == 0 {
            return Err(format!(
                "{}: cannot create: with a key a head file is begun once its journal's first record is there",
                path.display()
            ));
        }
        let mut bytes = vec![0; LEN];
        let at = place_of(mark.count);
        bytes[at..at + PLACE].copy_from_slice(&mark.encode(key));
        // With a key, the other place of a head file begun with records
        // there says that it is void: nothing was ever there.
        if let Some(place) = key.and_then(|key| void(mark, key)) {
            let at = place_of(mark.count + 1);
            bytes[at..at + PLACE].copy_from_slice(&place);
        }
        // What an earlier try left, or what was put there to be written
        // through: removed, never opened. The file is then made, and only if
        // nothing is there by that name, a link included.
        let _ = std::fs::remove_file(&being_made);
        let written = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&being_made)
            .and_then(|mut file| file.write_all(&bytes).and_then(|()| file.sync_all()))
            .and_then(|()| publish(&being_made, &path))
            .and_then(|()| sync_folder_of(&path));
        if let Err(error) = written {
            let _ = std::fs::remove_file(&being_made);
            return Err(fail("cannot create", error));
        }
        Self::open(&path, key).map(|(head, _)| head)
    }

    /// Take up a head file that is there, and give what it holds. Its marks
    /// are the key's, if a key is given, and made without one if not.
    pub fn open(path: impl AsRef<Path>, key: Option<&Key>) -> Result<(Self, Held), String> {
        let path = path.as_ref().to_path_buf();
        plain(&path)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|error| format!("{}: cannot open: {error}", path.display()))?;
        if !taken(&file) {
            return Err(format!("{}: in use by another journal", path.display()));
        }
        let key = key.cloned();
        let mut head = HeadFile { path, file, key };
        let held = head.held()?;
        Ok((head, held))
    }

    /// What the file holds now.
    pub fn held(&mut self) -> Result<Held, String> {
        let bytes = bytes_of(&self.path, &mut self.file)?;
        newest(&bytes, self.key.as_ref(), true)
            .map_err(|why| format!("{}: {why}", self.path.display()))
    }

    /// Write where the journal stands now, to disk.
    pub fn put(&mut self, mark: &Mark) -> io::Result<()> {
        self.file
            .seek(SeekFrom::Start(place_of(mark.count) as u64))?;
        self.file.write_all(&mark.encode(self.key.as_ref()))?;
        self.file.sync_data()
    }

    /// Empty the place the mark after this one goes to: a write there
    /// failed, and what it left is not to be taken for a mark that was
    /// lost. With a key, the place is made to say so, since a place that
    /// holds nothing could have been emptied by anyone.
    pub fn clear(&mut self, after: &Mark) -> io::Result<()> {
        let none = || io::Error::other("no mark comes after the last there can be");
        let count = after.count.checked_add(1).ok_or_else(none)?;
        let place = match &self.key {
            Some(key) => void(after, key).ok_or_else(none)?,
            None => [0; PLACE],
        };
        self.file.seek(SeekFrom::Start(place_of(count) as u64))?;
        self.file.write_all(&place)?;
        self.file.sync_data()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Read what a head file holds, without taking it up. With a key, its
/// marks are checked to be the key's. Without one, marks that say a key
/// made them are read all the same, and `Held` says they were not checked.
pub fn read(path: impl AsRef<Path>, key: Option<&Key>) -> Result<Held, String> {
    let path = path.as_ref();
    plain(path)?;
    let mut file =
        File::open(path).map_err(|error| format!("{}: cannot open: {error}", path.display()))?;
    let bytes = bytes_of(path, &mut file)?;
    newest(&bytes, key, false).map_err(|why| format!("{}: {why}", path.display()))
}

/// Take a file for one holder alone, if nobody else has it.
///
/// A file that was only just let go of may still be held for a moment: a
/// process being started carries every open file of the program that
/// starts it, and its lock with it, until its own program begins. So this
/// is tried for half a second before it is given up. Someone who holds
/// the file holds it for longer than that.
pub(crate) fn taken(file: &File) -> bool {
    for _ in 0..50 {
        if file.try_lock().is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    file.try_lock().is_ok()
}

/// Whether anything is at this path.
pub fn is_there(path: impl AsRef<Path>) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Make a new entry in a folder survive a loss of power, where the system
/// has a way to ask for that.
pub(crate) fn sync_folder_of(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        let folder = match path.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder,
            _ => Path::new("."),
        };
        File::open(folder)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(count: u64) -> Mark {
        Mark {
            count,
            whole_len: count * 200,
            head: [count as u8; 32],
            first: [7; 32],
        }
    }

    fn whole(mark: Mark) -> Option<Held> {
        Some(Held {
            mark,
            other_spoilt: false,
            keyed: Keyed::No,
        })
    }

    /// What a head file's bytes hold, read as its writer reads them.
    fn newest(bytes: &[u8]) -> Option<Held> {
        super::newest(bytes, None, true).ok()
    }

    fn read(path: &Path) -> Result<Held, String> {
        super::read(path, None)
    }

    fn key(byte: u8) -> Key {
        let mut secret = [byte; crate::key::LEN];
        secret[0] = 1;
        Key::new(secret).unwrap()
    }

    fn fresh(test: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("pscript-head-{}-{test}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    /// The bytes of a head file after these marks were put, in order.
    fn after(test: &str, marks: &[u64]) -> Vec<u8> {
        let path = fresh(test);
        let mut head = HeadFile::create(&path, &mark(marks[0]), None).unwrap();
        for &count in &marks[1..] {
            head.put(&mark(count)).unwrap();
        }
        let bytes = bytes_of(&path, &mut head.file).unwrap();
        drop(head);
        std::fs::remove_file(&path).unwrap();
        bytes
    }

    #[test]
    fn a_mark_is_read_back_as_it_was_written() {
        let path = fresh("back");
        let mut head = HeadFile::create(&path, &mark(0), None).unwrap();
        assert_eq!(head.held().ok(), whole(mark(0)));
        for count in 1..6 {
            head.put(&mark(count)).unwrap();
            assert_eq!(head.held().ok(), whole(mark(count)));
        }
        drop(head);
        assert_eq!(read(&path).ok(), whole(mark(5)));
        let (_, held) = HeadFile::open(&path, None).unwrap();
        assert_eq!(held.mark, mark(5));
        assert_eq!(std::fs::metadata(&path).unwrap().len(), LEN as u64);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_head_file_is_made_once_and_held_by_one() {
        let path = fresh("once");
        let head = HeadFile::create(&path, &mark(0), None).unwrap();
        let error = HeadFile::open(&path, None).unwrap_err();
        assert!(error.contains("in use by another journal"), "{error}");
        drop(head);
        let error = HeadFile::create(&path, &mark(0), None).unwrap_err();
        assert!(error.contains("it is there already"), "{error}");
        std::fs::remove_file(&path).unwrap();
        // What a crash while one was being made left is not in the way.
        let mut left = path.as_os_str().to_owned();
        left.push(".being-made");
        std::fs::write(&left, b"half").unwrap();
        drop(HeadFile::create(&path, &mark(3), None).unwrap());
        assert_eq!(read(&path).ok(), whole(mark(3)));
        assert!(!is_there(&left));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_mark_spoilt_gives_the_one_before_and_says_so() {
        let good = after("spoilt", &[4, 5]);
        assert_eq!(newest(&good), whole(mark(5)));
        // Every single changed bit of the newer mark gives the older one, never a third,
        // and is told from a place that was never written.
        for at in SECOND..LEN {
            for bit in 0..8 {
                let mut bytes = good.clone();
                bytes[at] ^= 1 << bit;
                let held = newest(&bytes).unwrap();
                assert_eq!(
                    (held.mark, held.other_spoilt),
                    (mark(4), true),
                    "byte {at} bit {bit}"
                );
            }
        }
        // The older one spoilt is said too, though the newest is whole.
        let mut bytes = good.clone();
        bytes[30] ^= 1;
        assert_eq!(
            newest(&bytes),
            Some(Held {
                mark: mark(5),
                other_spoilt: true,
                keyed: Keyed::No,
            })
        );
        // With both spoilt there is none.
        bytes[SECOND + 30] ^= 1;
        assert_eq!(newest(&bytes), None);
        // A place emptied on purpose is not a spoilt one.
        let path = fresh("cleared");
        let mut head = HeadFile::create(&path, &mark(4), None).unwrap();
        head.put(&mark(5)).unwrap();
        head.clear(&mark(4)).unwrap();
        assert_eq!(head.held().ok(), whole(mark(4)));
        drop(head);
        std::fs::remove_file(&path).unwrap();
    }

    /// What lies where in a mark, with a key and without.
    #[test]
    fn a_mark_carries_what_the_key_makes_of_it_and_a_check_of_the_whole() {
        let ours = key(9);
        for with in [None, Some(&ours)] {
            let place = mark(5).encode(with);
            assert_eq!(&place[..8], b"PSHEAD\x00\x02");
            assert_eq!(place[8..16], 5_u64.to_le_bytes());
            assert_eq!(place[16..24], 1000_u64.to_le_bytes());
            assert_eq!(
                (&place[24..56], &place[56..88]),
                (&[5; 32][..], &[7; 32][..])
            );
            match with {
                Some(key) => {
                    assert_eq!(place[88..96], key.id());
                    assert_eq!(place[96..128], key.mac(&place[..96]));
                }
                None => assert_eq!(place[88..128], [0; 40]),
            }
            assert_eq!(place[128..], Sha256::digest(&place[..128])[..]);
            assert_eq!(Mark::decode(&place), Some(mark(5)));
        }
        assert_ne!(
            mark(5).encode(Some(&ours))[96..128],
            mark(5).encode(Some(&key(8)))[96..128]
        );
        assert_ne!(
            mark(5).encode(Some(&ours))[96..128],
            mark(6).encode(Some(&ours))[96..128]
        );
    }

    /// A mark of the key's spoilt while it was written is a spoilt place, as without a key.
    #[test]
    fn a_keyed_mark_spoilt_gives_the_one_before() {
        let ours = key(9);
        let path = fresh("keyed-spoilt");
        let mut head = HeadFile::create(&path, &mark(4), Some(&ours)).unwrap();
        head.put(&mark(5)).unwrap();
        let good = bytes_of(&path, &mut head.file).unwrap();
        let checked = |mark, other_spoilt| Held {
            mark,
            other_spoilt,
            keyed: Keyed::Checked,
        };
        assert_eq!(head.held(), Ok(checked(mark(5), false)));
        for at in (SECOND..LEN).step_by(7) {
            let mut bytes = good.clone();
            bytes[at] ^= 0x10;
            for to_write in [false, true] {
                let held = super::newest(&bytes, Some(&ours), to_write);
                assert_eq!(held, Ok(checked(mark(4), true)), "byte {at}");
            }
        }
        // Emptied on purpose by the key's holder: the place says so, and for which mark.
        head.clear(&mark(4)).unwrap();
        assert_eq!(head.held(), Ok(checked(mark(4), false)));
        let cleared = bytes_of(&path, &mut head.file).unwrap();
        assert_eq!(&cleared[SECOND..SECOND + 8], b"PSVOID\x00\x02");
        assert!(voided_after(&cleared[SECOND..], &mark(4)));
        assert_eq!(cleared[SECOND..], void(&mark(4), &ours).unwrap());
        // A place that holds nothing, or says it was emptied after another
        // mark, or by another key, is not one the key's holder emptied here.
        let mut zeros = cleared.clone();
        zeros[SECOND..].fill(0);
        assert_eq!(
            super::newest(&zeros, Some(&ours), true),
            Ok(checked(mark(4), true))
        );
        assert_eq!(
            super::newest(&zeros, None, false).map(|held| held.other_spoilt),
            Ok(true)
        );
        let mut of_another = mark(4);
        of_another.head = [9; 32];
        let mut begun_otherwise = mark(4);
        begun_otherwise.first = [9; 32];
        // After a mark of another count, with this one's hashes.
        let counted_otherwise = Mark {
            count: 6,
            ..mark(4)
        };
        for after in [
            mark(2),
            mark(6),
            mark(3),
            of_another,
            begun_otherwise,
            counted_otherwise,
        ] {
            let mut other = cleared.clone();
            other[SECOND..].copy_from_slice(&void(&after, &ours).unwrap());
            assert_eq!(
                super::newest(&other, Some(&ours), true),
                Ok(checked(mark(4), true))
            );
        }
        let mut theirs = cleared.clone();
        theirs[SECOND..].copy_from_slice(&void(&mark(4), &key(8)).unwrap());
        assert!(super::newest(&theirs, Some(&ours), true)
            .unwrap_err()
            .contains("another key"));
        let mut changed = cleared.clone();
        changed[SECOND + 30] ^= 1; // another hash, with what the key made of this one
        let check = Sha256::digest(&changed[SECOND..SECOND + CHECKED]);
        changed[SECOND + CHECKED..].copy_from_slice(&check);
        assert!(super::newest(&changed, Some(&ours), true)
            .unwrap_err()
            .contains("did not make"));
        // Nothing comes after the last mark there can be.
        let last = Mark {
            count: u64::MAX,
            ..mark(4)
        };
        assert_eq!(void(&last, &ours), None);
        assert!(head.clear(&last).is_err());
        // A whole mark of the key that is not the one before the newest was put there.
        let mut far = mark(2);
        far.first = mark(5).first;
        let mut begun_otherwise = mark(4);
        begun_otherwise.first = [9; 32];
        let mut longer = mark(4);
        longer.whole_len = mark(5).whole_len + 1;
        for (older, spoilt) in [
            (mark(4), false),
            (far, true),
            (begun_otherwise, true),
            (longer, true),
        ] {
            let mut bytes = good.clone();
            bytes[..PLACE].copy_from_slice(&older.encode(Some(&ours)));
            let held = super::newest(&bytes, Some(&ours), true).unwrap();
            assert_eq!(
                (held.mark, held.other_spoilt),
                (mark(5), spoilt),
                "{older:?}"
            );
            // And so it is without a key.
            bytes[..PLACE].copy_from_slice(&older.encode(None));
            bytes[SECOND..].copy_from_slice(&mark(5).encode(None));
            let held = super::newest(&bytes, None, true).unwrap();
            assert_eq!(
                (held.mark, held.other_spoilt),
                (mark(5), spoilt),
                "{older:?}"
            );
        }
        // The key's mark for no records is in no head file.
        let mut none = good.clone();
        none[..PLACE].copy_from_slice(&mark(0).encode(Some(&ours)));
        none[SECOND..].fill(0);
        let error = super::newest(&none, Some(&ours), false).unwrap_err();
        assert!(error.contains("mark for no records"), "{error}");
        // A head file begun with records there says its other place is void.
        let error = HeadFile::create(fresh("keyed-none"), &mark(0), Some(&ours)).unwrap_err();
        assert!(
            error.contains("once its journal's first record is there"),
            "{error}"
        );
        for (count, void_there) in [(1, true), (2, true), (5, true)] {
            let begun = fresh("keyed-begun");
            let mut head = HeadFile::create(&begun, &mark(count), Some(&ours)).unwrap();
            let bytes = bytes_of(&begun, &mut head.file).unwrap();
            let other = place_of(count + 1);
            assert_eq!(
                voided_after(&bytes[other..other + PLACE], &mark(count)),
                void_there
            );
            assert_eq!(bytes[other..other + PLACE] == [0; PLACE], !void_there);
            assert_eq!(head.held(), Ok(checked(mark(count), false)));
            // Emptied, the other place is not taken for one never written, but for no records.
            let mut emptied = bytes.clone();
            emptied[other..other + PLACE].fill(0);
            let held = super::newest(&emptied, Some(&ours), true).unwrap();
            assert_eq!(held.other_spoilt, void_there, "{count}");
            drop(head);
            std::fs::remove_file(&begun).unwrap();
        }
        head.put(&mark(5)).unwrap();
        assert_eq!(bytes_of(&path, &mut head.file).unwrap(), good);
        drop(head);
        // The same bytes read by others: unchecked without the key, refused to a writer without it.
        assert_eq!(
            super::newest(&good, None, false).unwrap().keyed,
            Keyed::Unchecked
        );
        assert!(super::newest(&good, None, true).is_err());
        assert!(super::newest(&good, Some(&key(8)), false).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn what_is_not_a_head_file_is_refused() {
        let path = fresh("not");
        let good = after("not-good", &[4, 5]);
        let mut longer = good.clone();
        longer.push(0);
        let mut between = good.clone();
        between[PLACE + 1] = 1;
        for bytes in [
            &b""[..],
            &vec![0; LEN][..],
            &good[..LEN - 1],
            &longer[..],
            &between[..],
            b"PSHEAD",
        ] {
            std::fs::write(&path, bytes).unwrap();
            let error = read(&path).unwrap_err();
            assert!(error.contains("not a head file"), "{error}");
            assert!(HeadFile::open(&path, None).is_err());
        }
        std::fs::remove_file(&path).unwrap();
        assert!(read(&path).unwrap_err().contains("cannot open"));
        assert!(!is_there(&path));
        // A folder is not opened as one.
        std::fs::create_dir(&path).unwrap();
        assert!(read(&path).unwrap_err().contains("not a file"));
        assert!(HeadFile::open(&path, None)
            .unwrap_err()
            .contains("not a file"));
        std::fs::remove_dir(&path).unwrap();
    }

    /// Something that would make a reader wait is not opened at all.
    #[cfg(unix)]
    #[test]
    fn a_link_at_the_path_is_not_followed() {
        let path = fresh("link");
        std::os::unix::fs::symlink("/dev/zero", &path).unwrap();
        assert!(read(&path).unwrap_err().contains("not a file"));
        assert!(HeadFile::open(&path, None)
            .unwrap_err()
            .contains("not a file"));
        assert!(HeadFile::create(&path, &mark(0), None)
            .unwrap_err()
            .contains("it is there already"));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_mark_moved_to_the_other_place_is_not_taken() {
        let good = after("moved", &[4, 5]);
        let mut swapped = good.clone();
        swapped[..PLACE].copy_from_slice(&good[SECOND..]);
        swapped[SECOND..].copy_from_slice(&good[..PLACE]);
        assert_eq!(newest(&swapped), None);
    }
}
