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
//! What it cannot tell: someone who can write both files can make them
//! agree, and both put back together to an earlier state agree too. The
//! head file is not signed and nothing outside the machine witnesses it;
//! closing that needs a key or a witness. It is worth the more the further
//! from the journal it is kept: on another disk, or where the journal's
//! writer alone can write.
//!
//! It is this project's own file, not a part of the PALA-1 format.
//!
//! The file has two places of 128 bytes, the second 4096 bytes after the
//! first, so that they do not share a block of the disk. A mark for `count`
//! records goes to place `count % 2`: the mark before it is in the other
//! place and is not touched by the write. A place holds:
//!
//! ```text
//! 0    8  "PSHEAD", 0, 1
//! 8    8  count, little-endian: how many records
//! 16   8  whole_len, little-endian: how many bytes they are
//! 24  32  head: the hash of the last record's header; zeros for no records
//! 56  32  first: the hash of the first record's header; zeros for no records
//! 88  32  SHA-256 of bytes 0..88
//! 120  8  zeros
//! ```
//!
//! The journal is written first and the head file after it, each to disk.
//! So after a loss of power the head file holds the journal's last record
//! or the one before it. A journal found one record ahead is what that
//! leaves, and whoever opens it brings the head file up before writing
//! anything else, so it is never left further behind than one.
//!
//! A place that holds neither a mark nor zeros was spoilt while it was
//! written, or afterwards. The mark in the other place is then the newest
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

const MAGIC: &[u8; 8] = b"PSHEAD\x00\x01";
const PLACE: usize = 128;
const CHECKED: usize = 88;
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

/// What a head file was found to hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    /// The newest whole mark.
    pub mark: Mark,
    /// The other place holds neither a mark nor zeros: a newer mark may have
    /// been there.
    pub other_spoilt: bool,
}

impl Mark {
    fn encode(&self) -> [u8; PLACE] {
        let mut place = [0; PLACE];
        place[..8].copy_from_slice(MAGIC);
        place[8..16].copy_from_slice(&self.count.to_le_bytes());
        place[16..24].copy_from_slice(&self.whole_len.to_le_bytes());
        place[24..56].copy_from_slice(&self.head);
        place[56..88].copy_from_slice(&self.first);
        let check = Sha256::digest(&place[..CHECKED]);
        place[CHECKED..CHECKED + 32].copy_from_slice(&check);
        place
    }

    /// The mark in a place, if the place holds one whole.
    fn decode(place: &[u8]) -> Option<Mark> {
        if place.len() != PLACE || &place[..8] != MAGIC || place[CHECKED + 32..] != [0; 8] {
            return None;
        }
        if Sha256::digest(&place[..CHECKED])[..] != place[CHECKED..CHECKED + 32] {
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

/// Where the place for marks of this count begins.
fn place_of(count: u64) -> usize {
    if count & 1 == 0 {
        0
    } else {
        SECOND
    }
}

/// The newest whole mark in what a head file holds.
fn newest(bytes: &[u8]) -> Option<Held> {
    if bytes.len() != LEN || bytes[PLACE..SECOND].iter().any(|&byte| byte != 0) {
        return None;
    }
    let places = [&bytes[..PLACE], &bytes[SECOND..]];
    // A mark lies in the place its count names; anywhere else it was put there.
    let marks = [0, 1].map(|index| {
        Mark::decode(places[index]).filter(|mark| place_of(mark.count) == place_of(index as u64))
    });
    let empty = |index: usize| places[index].iter().all(|&byte| byte == 0);
    let held = |index: usize, mark: Mark| Held {
        mark,
        other_spoilt: marks[1 - index].is_none() && !empty(1 - index),
    };
    match marks {
        [Some(one), Some(other)] if one.count > other.count => Some(held(0, one)),
        [_, Some(other)] => Some(held(1, other)),
        [Some(one), None] => Some(held(0, one)),
        [None, None] => None,
    }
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
}

impl HeadFile {
    /// Make the head file of a journal: it must not be there yet.
    ///
    /// It is written whole under another name beside it and then given its
    /// name, so a crash on the way leaves no head file, or a whole one.
    pub fn create(path: impl AsRef<Path>, mark: &Mark) -> Result<Self, String> {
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
        let mut bytes = vec![0; LEN];
        let at = place_of(mark.count);
        bytes[at..at + PLACE].copy_from_slice(&mark.encode());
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
        Self::open(&path).map(|(head, _)| head)
    }

    /// Take up a head file that is there, and give what it holds.
    pub fn open(path: impl AsRef<Path>) -> Result<(Self, Held), String> {
        let path = path.as_ref().to_path_buf();
        plain(&path)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|error| format!("{}: cannot open: {error}", path.display()))?;
        file.try_lock()
            .map_err(|_| format!("{}: in use by another journal", path.display()))?;
        let mut head = HeadFile { path, file };
        let held = head.held()?;
        Ok((head, held))
    }

    /// What the file holds now.
    pub fn held(&mut self) -> Result<Held, String> {
        let bytes = bytes_of(&self.path, &mut self.file)?;
        newest(&bytes).ok_or_else(|| format!("{}: not a head file", self.path.display()))
    }

    /// Write where the journal stands now, to disk.
    pub fn put(&mut self, mark: &Mark) -> io::Result<()> {
        self.file
            .seek(SeekFrom::Start(place_of(mark.count) as u64))?;
        self.file.write_all(&mark.encode())?;
        self.file.sync_data()
    }

    /// Empty the place a mark for this count goes to: a write there failed,
    /// and what it left is not to be taken for a mark that was lost.
    pub fn clear(&mut self, count: u64) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(place_of(count) as u64))?;
        self.file.write_all(&[0; PLACE])?;
        self.file.sync_data()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Read what a head file holds, without taking it up.
pub fn read(path: impl AsRef<Path>) -> Result<Held, String> {
    let path = path.as_ref();
    plain(path)?;
    let mut file =
        File::open(path).map_err(|error| format!("{}: cannot open: {error}", path.display()))?;
    let bytes = bytes_of(path, &mut file)?;
    newest(&bytes).ok_or_else(|| format!("{}: not a head file", path.display()))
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
        })
    }

    fn fresh(test: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("pscript-head-{}-{test}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    /// The bytes of a head file after these marks were put, in order.
    fn after(test: &str, marks: &[u64]) -> Vec<u8> {
        let path = fresh(test);
        let mut head = HeadFile::create(&path, &mark(marks[0])).unwrap();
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
        let mut head = HeadFile::create(&path, &mark(0)).unwrap();
        assert_eq!(head.held().ok(), whole(mark(0)));
        for count in 1..6 {
            head.put(&mark(count)).unwrap();
            assert_eq!(head.held().ok(), whole(mark(count)));
        }
        drop(head);
        assert_eq!(read(&path).ok(), whole(mark(5)));
        let (_, held) = HeadFile::open(&path).unwrap();
        assert_eq!(held.mark, mark(5));
        assert_eq!(std::fs::metadata(&path).unwrap().len(), LEN as u64);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_head_file_is_made_once_and_held_by_one() {
        let path = fresh("once");
        let head = HeadFile::create(&path, &mark(0)).unwrap();
        let error = HeadFile::open(&path).unwrap_err();
        assert!(error.contains("in use by another journal"), "{error}");
        drop(head);
        let error = HeadFile::create(&path, &mark(0)).unwrap_err();
        assert!(error.contains("it is there already"), "{error}");
        std::fs::remove_file(&path).unwrap();
        // What a crash while one was being made left is not in the way.
        let mut left = path.as_os_str().to_owned();
        left.push(".being-made");
        std::fs::write(&left, b"half").unwrap();
        drop(HeadFile::create(&path, &mark(3)).unwrap());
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
                other_spoilt: true
            })
        );
        // With both spoilt there is none.
        bytes[SECOND + 30] ^= 1;
        assert_eq!(newest(&bytes), None);
        // A place emptied on purpose is not a spoilt one.
        let path = fresh("cleared");
        let mut head = HeadFile::create(&path, &mark(4)).unwrap();
        head.put(&mark(5)).unwrap();
        head.clear(5).unwrap();
        assert_eq!(head.held().ok(), whole(mark(4)));
        drop(head);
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
            assert!(HeadFile::open(&path).is_err());
        }
        std::fs::remove_file(&path).unwrap();
        assert!(read(&path).unwrap_err().contains("cannot open"));
        assert!(!is_there(&path));
        // A folder is not opened as one.
        std::fs::create_dir(&path).unwrap();
        assert!(read(&path).unwrap_err().contains("not a file"));
        assert!(HeadFile::open(&path).unwrap_err().contains("not a file"));
        std::fs::remove_dir(&path).unwrap();
    }

    /// Something that would make a reader wait is not opened at all.
    #[cfg(unix)]
    #[test]
    fn a_link_at_the_path_is_not_followed() {
        let path = fresh("link");
        std::os::unix::fs::symlink("/dev/zero", &path).unwrap();
        assert!(read(&path).unwrap_err().contains("not a file"));
        assert!(HeadFile::open(&path).unwrap_err().contains("not a file"));
        assert!(HeadFile::create(&path, &mark(0))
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
