//! A journal that keeps a head file: what the two together show that the
//! journal alone does not, and what a crash at each step leaves.

use std::fs;
use std::path::{Path, PathBuf};

use pscript_kernel::head::{self, HeadFile, Mark, LEN};
use pscript_kernel::journal::{Fields, Journal};
use pscript_kernel::pala::{
    give_head, set_aside_torn_tail_with_head, verify_chain, verify_file, verify_file_with_head,
    Agreement, PalaJournal,
};

/// Where the two places of a head file begin, and how long one is.
const PLACES: [usize; 2] = [0, 4096];
const PLACE: usize = 160;

/// A fresh directory with the paths of a journal and its head file in it.
fn place(test: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("pscript-headed-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    (dir.join("journal.pala"), dir.join("journal.pala.head"))
}

fn fields(text: &str) -> Fields {
    let mut fields = Fields::new();
    fields.insert("text".into(), text.into());
    fields
}

/// A journal of `events` events with its head file, closed.
fn written(test: &str, events: usize) -> (PathBuf, PathBuf) {
    written_as(test, events, 1)
}

fn written_as(test: &str, events: usize, boot: u8) -> (PathBuf, PathBuf) {
    let (path, head) = place(test);
    let mut journal = PalaJournal::create_with_head(&path, &head, [boot; 16]).unwrap();
    for n in 0..events {
        journal
            .append(n as i64, "note", fields(&format!("event {n}")))
            .unwrap();
    }
    (path, head)
}

/// Where each record of a file ends.
fn ends(path: &Path) -> Vec<usize> {
    let (_, records) = verify_chain(&fs::read(path).unwrap());
    records
        .iter()
        .map(|record| record.offset as usize + record.header.len() + record.body.len())
        .collect()
}

fn refused(path: &Path, head: &Path, boot: u8) -> String {
    PalaJournal::open_with_head(path, head, [boot; 16]).unwrap_err()
}

fn mark_of(head: &Path) -> Mark {
    head::read(head, None).unwrap().mark
}

/// Put the head file back to an earlier state: as if what was written since never reached the disk.
fn put_back(head: &Path, earlier: &[u8]) {
    fs::write(head, earlier).unwrap();
}

#[test]
fn the_head_file_follows_every_record() {
    let (path, head) = place("follows");
    let mut journal = PalaJournal::create_with_head(&path, &head, [1; 16]).unwrap();
    assert_eq!(journal.head_path(), Some(head.as_path()));
    for n in 0..5 {
        let held = journal.head_held().unwrap().unwrap();
        assert!(!held.other_spoilt);
        assert_eq!(held.mark.count, journal.len());
        assert_eq!(held.mark.head, journal.head());
        assert_eq!(held.mark.whole_len, fs::metadata(&path).unwrap().len());
        journal.append(n, "note", fields("x")).unwrap();
    }
    drop(journal);
    assert_eq!(fs::metadata(&head).unwrap().len(), LEN as u64);
    let (report, agreed) = verify_file_with_head(&path, &head).unwrap();
    assert_eq!(report.count, 6);
    assert_eq!(agreed, Ok(Agreement::Same));
    // Opened again, it goes on, and so does the head file.
    let mut journal = PalaJournal::open_with_head(&path, &head, [2; 16]).unwrap();
    journal.append(9, "note", fields("y")).unwrap();
    drop(journal);
    assert_eq!(mark_of(&head).count, 8);
    assert_eq!(
        mark_of(&head).first,
        verify_file(&path).unwrap().first.unwrap()
    );
}

#[test]
fn a_tail_cut_off_between_records_is_seen() {
    let (path, head) = written("cut", 4);
    let whole = fs::read(&path).unwrap();
    let ends = ends(&path);
    // Read alone, every one of these is a sound journal.
    for &end in &ends[..ends.len() - 1] {
        fs::write(&path, &whole[..end]).unwrap();
        let alone = verify_file(&path).unwrap();
        assert!(alone.chain_ok() && alone.whole());
        let (_, agreed) = verify_file_with_head(&path, &head).unwrap();
        assert!(agreed.unwrap_err().contains("a tail was cut off"));
        let error = refused(&path, &head, 2);
        assert!(error.contains("a tail was cut off"), "{error}");
        assert!(error.contains("nothing was changed"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), &whole[..end], "not appended to");
    }
    // An empty file where the journal was is not a new journal.
    fs::write(&path, b"").unwrap();
    let error = PalaJournal::create_with_head(&path, &head, [2; 16]).unwrap_err();
    assert!(
        error.contains("the journal was removed or replaced"),
        "{error}"
    );
    assert_eq!(fs::read(&path).unwrap(), b"");
}

#[test]
fn another_journal_in_its_place_is_seen() {
    let (path, head) = written("replaced", 3);
    let (other, other_head) = written_as("replaced-by", 3, 9);
    // The same number of records, of the same lengths: only the hashes differ.
    assert_eq!(
        fs::metadata(&path).unwrap().len(),
        fs::metadata(&other).unwrap().len()
    );
    assert!(fs::read(&path).unwrap() != fs::read(&other).unwrap());
    fs::copy(&other, &path).unwrap();
    let error = refused(&path, &head, 2);
    assert!(error.contains("this is not that journal"), "{error}");
    // With its own head file it is itself.
    PalaJournal::open_with_head(&path, &other_head, [2; 16]).unwrap();
}

/// The last record and the first are each checked for themselves.
#[test]
fn a_journal_that_differs_only_at_its_end_or_only_at_its_beginning_is_seen() {
    // The same beginning, another last record of the same length.
    let (path, head) = written("last", 2);
    let (other, _) = place("last-other");
    fs::copy(&path, &other).unwrap();
    for (file, text) in [(&path, "this"), (&other, "that")] {
        let mut journal = if file == &path {
            PalaJournal::open_with_head(file, &head, [2; 16]).unwrap()
        } else {
            PalaJournal::open(file, [2; 16]).unwrap()
        };
        journal.append(5, "note", fields(text)).unwrap();
    }
    assert_eq!(
        verify_file(&path).unwrap().first,
        verify_file(&other).unwrap().first
    );
    fs::copy(&other, &path).unwrap();
    let error = refused(&path, &head, 3);
    assert!(
        error.contains("is not the record its head file holds"),
        "{error}"
    );

    // The same last record, and a head file that holds another beginning.
    let (path, head) = written("first", 2);
    let mut mark = mark_of(&head);
    mark.first[0] ^= 1;
    fs::remove_file(&head).unwrap();
    drop(HeadFile::create(&head, &mark, None).unwrap());
    let error = refused(&path, &head, 2);
    assert!(error.contains("its first record is not the one"), "{error}");
}

#[test]
fn one_record_more_than_the_head_file_knows_is_what_a_crash_leaves() {
    let (path, head) = written("behind", 3);
    let before = fs::read(&head).unwrap();
    // One record is written; power is lost before the head file is.
    drop(PalaJournal::open_with_head(&path, &head, [2; 16]).unwrap());
    put_back(&head, &before);
    assert_eq!(mark_of(&head).count, 4);
    assert_eq!(verify_file(&path).unwrap().count, 5);
    let (_, agreed) = verify_file_with_head(&path, &head).unwrap();
    assert_eq!(agreed, Ok(Agreement::OneAhead));

    // The next opening brings the head file up before it writes anything,
    // so power lost again, at its own first write, leaves one behind once more.
    drop(PalaJournal::open_with_head(&path, &head, [3; 16]).unwrap());
    assert_eq!(mark_of(&head).count, 6);
    let after_both = fs::read(&head).unwrap();
    let mut after_catching_up = after_both.clone();
    // The opening's own mark, for record 6, went to the place for even counts.
    after_catching_up[PLACES[0]..PLACES[0] + PLACE]
        .copy_from_slice(&before[PLACES[0]..PLACES[0] + PLACE]);
    put_back(&head, &after_catching_up);
    assert_eq!(
        mark_of(&head).count,
        5,
        "the head file was brought up first"
    );
    let journal = PalaJournal::open_with_head(&path, &head, [4; 16]).unwrap();
    assert_eq!(journal.len(), 7);
    drop(journal);

    // Two behind is not what a crash leaves.
    let (path, head) = written("two-behind", 1);
    let before = fs::read(&head).unwrap();
    let mut journal = PalaJournal::open_with_head(&path, &head, [2; 16]).unwrap();
    journal.append(1, "note", fields("x")).unwrap();
    drop(journal);
    assert_eq!(verify_file(&path).unwrap().count, mark_of(&head).count);
    put_back(&head, &before);
    assert_eq!(verify_file(&path).unwrap().count, mark_of(&head).count + 2);
    let error = refused(&path, &head, 4);
    assert!(
        error.contains("holds 2 records its head file does not know of"),
        "{error}"
    );
}

/// A mark spoilt while it was written is told from one that was never there,
/// and what cannot be told is not passed.
#[test]
fn a_spoilt_place_is_taken_only_with_the_record_it_was_for() {
    let (path, head) = written("spoilt", 3);
    let whole = fs::read(&path).unwrap();
    let good = fs::read(&head).unwrap();
    let newest = PLACES[(mark_of(&head).count % 2) as usize];
    let mut spoilt = good.clone();
    spoilt[newest + 40] ^= 1;

    // The record is there, its mark was torn: power was lost while the mark was written.
    put_back(&head, &spoilt);
    let (_, agreed) = verify_file_with_head(&path, &head).unwrap();
    assert_eq!(agreed, Ok(Agreement::OneAhead));
    drop(PalaJournal::open_with_head(&path, &head, [2; 16]).unwrap());
    assert!(
        !head::read(&head, None).unwrap().other_spoilt,
        "the opening made it whole"
    );

    // The mark is spoilt and the record it was for is gone: nobody can say it was never there.
    fs::write(&path, &whole).unwrap();
    put_back(&head, &spoilt);
    let ends = ends(&path);
    fs::write(&path, &whole[..ends[ends.len() - 2]]).unwrap();
    let (_, agreed) = verify_file_with_head(&path, &head).unwrap();
    assert!(agreed
        .unwrap_err()
        .contains("a last record may have been cut off"));
    let error = refused(&path, &head, 3);
    assert!(
        error.contains("a last record may have been cut off"),
        "{error}"
    );
    // Nor is anything cut from such a journal: a record with its last byte gone to zero stays.
    let mut zeroed = whole[..ends[ends.len() - 2]].to_vec();
    *zeroed.last_mut().unwrap() = 0;
    fs::write(&path, &zeroed).unwrap();
    assert!(set_aside_torn_tail_with_head(&path, &head).is_err());
    assert_eq!(fs::read(&path).unwrap(), zeroed);
}

#[test]
fn a_journal_made_with_a_head_file_is_not_opened_without_it() {
    let (path, head) = written("missing", 2);
    fs::remove_file(&head).unwrap();
    let error = refused(&path, &head, 2);
    assert!(error.contains("cannot open"), "{error}");
    fs::write(&head, b"something else").unwrap();
    let error = refused(&path, &head, 2);
    assert!(error.contains("not a head file"), "{error}");
    assert_eq!(verify_file(&path).unwrap().count, 3, "not appended to");
}

/// Taking the file up again after a failed write goes by the head file too.
#[test]
fn reopening_holds_to_the_head_file() {
    let (path, head) = place("reopen");
    let mut journal = PalaJournal::create_with_head(&path, &head, [1; 16]).unwrap();
    journal.append(1, "note", fields("x")).unwrap();
    journal.reopen([2; 16]).unwrap();
    assert_eq!(journal.len(), 3);
    assert_eq!(journal.head_held().unwrap().unwrap().mark.count, 3);
    drop(journal);
    // A journal whose tail was cut under it is not taken up again.
    let (path, head) = written("reopen-cut", 3);
    let whole = fs::read(&path).unwrap();
    let ends = ends(&path);
    let mut journal = PalaJournal::open_with_head(&path, &head, [2; 16]).unwrap();
    let cut_to = ends[ends.len() - 2] as u64;
    // Through another handle where a lock allows it; the point is what reopening then says.
    if fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .and_then(|file| file.set_len(cut_to))
        .is_ok()
    {
        let error = journal.reopen([3; 16]).unwrap_err();
        assert!(error.contains("a tail was cut off"), "{error}");
        assert_eq!(fs::metadata(&path).unwrap().len(), cut_to);
        assert!(journal.append(2, "note", fields("y")).is_err());
    }
    drop(journal);
    drop(whole);
}

#[test]
fn a_crash_while_a_journal_is_made_can_be_followed_by_making_it() {
    // The head file was made, the journal was not begun.
    let (path, head) = place("making");
    drop(HeadFile::create(&head, &Mark::default(), None).unwrap());
    drop(PalaJournal::create_with_head(&path, &head, [1; 16]).unwrap());
    assert_eq!(mark_of(&head).count, 1);
    // The first record was written, the head file not yet told.
    let (path, head) = place("making-2");
    drop(PalaJournal::create(&path, [1; 16]).unwrap());
    drop(HeadFile::create(&head, &Mark::default(), None).unwrap());
    let journal = PalaJournal::open_with_head(&path, &head, [2; 16]).unwrap();
    assert_eq!(journal.len(), 2);
    drop(journal);
    assert_eq!(mark_of(&head).count, 2);
    // The head file was being written under its other name: that is not in the way.
    let (path, head) = place("making-3");
    let mut being_made = head.clone().into_os_string();
    being_made.push(".being-made");
    fs::write(&being_made, b"").unwrap();
    drop(PalaJournal::create_with_head(&path, &head, [1; 16]).unwrap());
    assert_eq!(mark_of(&head).count, 1);
    // A head file for no records does not stand for a journal that has more than its first.
    let (path, head) = written("making-4", 1);
    fs::remove_file(&head).unwrap();
    drop(HeadFile::create(&head, &Mark::default(), None).unwrap());
    let error = refused(&path, &head, 2);
    assert!(
        error.contains("holds 2 records its head file does not know of"),
        "{error}"
    );
}

#[test]
fn what_the_head_file_names_is_never_set_aside_as_a_torn_tail() {
    let (path, head) = written("floor", 3);
    let whole = fs::read(&path).unwrap();
    let ends = ends(&path);
    let last = ends[ends.len() - 2];
    // The last record with its last byte gone to zero, as bad storage can leave it:
    // read alone, that is a record cut short, and would be cut off.
    let mut zeroed = whole.clone();
    *zeroed.last_mut().unwrap() = 0;
    fs::write(&path, &zeroed).unwrap();
    assert_eq!(verify_file(&path).unwrap().torn_at, Some(last as u64));
    let (report, agreed) = verify_file_with_head(&path, &head).unwrap();
    assert!(
        !report.whole() && agreed.is_err(),
        "not whole, and not what the head file says"
    );
    let error = set_aside_torn_tail_with_head(&path, &head).unwrap_err();
    assert!(error.contains("nothing was changed"), "{error}");
    assert_eq!(fs::read(&path).unwrap(), zeroed);
    // What comes after it is a tail like any other.
    let mut longer = whole.clone();
    longer.extend_from_slice(&[0; 40]);
    fs::write(&path, &longer).unwrap();
    let aside = set_aside_torn_tail_with_head(&path, &head)
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(&aside).unwrap(), [0; 40]);
    assert_eq!(fs::read(&path).unwrap(), whole);
    PalaJournal::open_with_head(&path, &head, [2; 16]).unwrap();
}

#[test]
fn a_journal_without_a_head_file_can_be_given_one() {
    let (path, head) = place("given");
    let mut journal = PalaJournal::create(&path, [1; 16]).unwrap();
    journal.append(1, "note", fields("x")).unwrap();
    assert_eq!(journal.head_path(), None);
    assert!(journal.head_held().is_none());
    // Not while it is in use.
    assert!(give_head(&path, &head).unwrap_err().contains("in use"));
    drop(journal);
    let mark = give_head(&path, &head).unwrap();
    assert_eq!(mark.count, 2);
    assert_eq!(mark_of(&head), mark);
    // Not twice.
    assert!(give_head(&path, &head)
        .unwrap_err()
        .contains("it is there already"));
    PalaJournal::open_with_head(&path, &head, [2; 16]).unwrap();
    // Not to a journal that does not end in a whole record.
    let (path, head) = place("given-torn");
    drop(PalaJournal::create(&path, [1; 16]).unwrap());
    let good = fs::read(&path).unwrap();
    let mut bytes = good.clone();
    bytes.extend_from_slice(&[0; 9]);
    fs::write(&path, bytes).unwrap();
    assert!(give_head(&path, &head)
        .unwrap_err()
        .contains("ends in part of a record"));
    // Nor to one whose chain is not sound.
    fs::write(&path, &good).unwrap();
    let mut journal = PalaJournal::open(&path, [2; 16]).unwrap();
    journal.append(1, "note", fields("x")).unwrap();
    drop(journal);
    let mut bytes = fs::read(&path).unwrap();
    bytes[40] ^= 1;
    fs::write(&path, bytes).unwrap();
    let error = give_head(&path, &head).unwrap_err();
    assert!(error.contains("the chain is not sound"), "{error}");
    assert!(!head::is_there(&head));
}

/// Two journals are not kept by one head file.
#[test]
fn a_head_file_belongs_to_one_journal_at_a_time() {
    let (path, head) = place("shared");
    let (other, _) = place("shared-other");
    let journal = PalaJournal::create_with_head(&path, &head, [1; 16]).unwrap();
    let error = PalaJournal::create_with_head(&other, &head, [2; 16]).unwrap_err();
    assert!(error.contains("in use by another journal"), "{error}");
    drop(journal);
    let error = PalaJournal::create_with_head(&other, &head, [2; 16]).unwrap_err();
    assert!(
        error.contains("the journal was removed or replaced"),
        "{error}"
    );
}

/// The file a head file is first written as is made, never opened: what lies
/// under that name, or what the name leads to, is not written through.
#[cfg(unix)]
#[test]
fn making_a_head_file_does_not_write_through_what_lies_in_its_way() {
    let (path, head) = place("in-the-way");
    let mut journal = PalaJournal::create(&path, [1; 16]).unwrap();
    journal.append(1, "note", fields("x")).unwrap();
    drop(journal);
    let other = head.with_file_name("other");
    fs::write(&other, "not to be written over").unwrap();
    let mut being_made = head.as_os_str().to_owned();
    being_made.push(".being-made");
    std::os::unix::fs::symlink(&other, &being_made).unwrap();
    let mark = give_head(&path, &head).unwrap();
    assert_eq!(mark_of(&head), mark);
    assert_eq!(fs::read(&other).unwrap(), b"not to be written over");
    assert!(fs::symlink_metadata(&head).unwrap().is_file());
    assert!(fs::symlink_metadata(&being_made).is_err());
    // Nor is a head file made over one that is there, however it came to be.
    assert!(HeadFile::create(&head, &mark, None)
        .unwrap_err()
        .contains("there already"));
}

/// A journal's path that is not a file is refused before it is opened: a
/// pipe that nothing writes to would be waited on for ever.
#[cfg(unix)]
#[test]
fn what_is_not_a_file_is_not_waited_on() {
    let (path, head) = place("pipe");
    let made = std::process::Command::new("mkfifo").arg(&path).status();
    if !made.is_ok_and(|status| status.success()) {
        return; // nothing here to make one with
    }
    assert!(verify_file(&path).unwrap_err().contains("not a file"));
    let mut journal =
        PalaJournal::create_with_head(head.with_file_name("j"), &head, [1; 16]).unwrap();
    journal.append(1, "note", fields("x")).unwrap();
    drop(journal);
    assert!(verify_file_with_head(&path, &head)
        .unwrap_err()
        .contains("not a file"));
}
