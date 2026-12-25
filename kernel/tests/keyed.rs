//! A journal whose head file is kept with a key: what someone who can write
//! both files and cannot read the key can no longer do, and what they still can.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use pscript_kernel::head::{self, Keyed, LEN};
use pscript_kernel::journal::{Fields, Journal};
use pscript_kernel::key::Key;
use pscript_kernel::pala::{
    give_keyed_head, set_aside_torn_tail_with_keyed_head, verify_file_with_keyed_head, Agreement,
    PalaJournal,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

/// Where the two places of a head file begin, and what lies where in one.
const PLACES: [usize; 2] = [0, 4096];
const PLACE: usize = 160;
const SEALED: usize = 96;
const CHECKED: usize = 128;

fn dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pscript-keyed-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn key(byte: u8) -> Key {
    let mut secret = [byte; 32];
    secret[0] = 1;
    Key::new(secret).unwrap()
}

fn fields(text: &str) -> Fields {
    let mut fields = Fields::new();
    fields.insert("text".into(), text.into());
    fields
}

/// A journal of `events` events and its head file, closed. Two made with
/// the same events hold the same records, whatever key each is kept with.
fn written(test: &str, events: usize, key: Option<&Key>) -> (PathBuf, PathBuf) {
    let texts: Vec<String> = (0..events).map(|n| format!("event {n}")).collect();
    written_of(test, &texts, key)
}

/// The same, of events that say these texts.
fn written_of(test: &str, texts: &[String], key: Option<&Key>) -> (PathBuf, PathBuf) {
    let dir = dir(test);
    let (path, head) = (dir.join("journal.pala"), dir.join("journal.pala.head"));
    let mut journal = PalaJournal::create_with_keyed_head(&path, &head, key, [1; 16]).unwrap();
    for (n, text) in texts.iter().enumerate() {
        journal.append(n as i64, "note", fields(text)).unwrap();
    }
    (path, head)
}

/// Empty a place of a head file, as anyone who can write the file can.
fn emptied(head: &Path, at: usize) {
    let mut bytes = fs::read(head).unwrap();
    bytes[at..at + PLACE].fill(0);
    fs::write(head, bytes).unwrap();
}

fn checked(path: &Path, head: &Path, key: Option<&Key>) -> Result<Keyed, String> {
    verify_file_with_keyed_head(path, head, key).and_then(|(report, agreed, keyed)| {
        assert!(report.chain_ok() && report.whole());
        agreed.map(|_| keyed)
    })
}

fn opened(path: &Path, head: &Path, key: Option<&Key>, boot: u8) -> Result<PalaJournal, String> {
    PalaJournal::open_with_keyed_head(path, head, key, [boot; 16])
}

/// Make the end of a place say that the place was written whole: what
/// anyone can do, with or without a key.
fn close(place: &mut [u8]) {
    let check = Sha256::digest(&place[..CHECKED]);
    place[CHECKED..].copy_from_slice(&check);
}

#[test]
fn marks_are_the_keys_and_are_checked_with_it() {
    let (ours, other) = (key(9), key(8));
    let (path, head) = written("the-keys", 4, Some(&ours));
    assert_eq!(fs::metadata(&head).unwrap().len(), LEN as u64);
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));
    // Without the key they are read, and said not to have been checked.
    assert_eq!(checked(&path, &head, None), Ok(Keyed::Unchecked));
    assert_eq!(head::read(&head, None).unwrap().keyed, Keyed::Unchecked);
    let error = checked(&path, &head, Some(&other)).unwrap_err();
    assert!(error.contains("made with another key"), "{error}");
    assert!(error.contains(&other.id_text()), "{error}");
    // Nor is the journal continued without it, or with another.
    let before = (fs::read(&path).unwrap(), fs::read(&head).unwrap());
    let error = opened(&path, &head, None, 2).unwrap_err();
    assert!(error.contains("continued only with that key"), "{error}");
    let error = opened(&path, &head, Some(&other), 2).unwrap_err();
    assert!(error.contains("made with another key"), "{error}");
    let error = PalaJournal::open_with_head(&path, &head, [2; 16]).unwrap_err();
    assert!(error.contains("continued only with that key"), "{error}");
    assert_eq!((fs::read(&path).unwrap(), fs::read(&head).unwrap()), before);
    // With it, it goes on, and every mark after is the key's too.
    let mut journal = opened(&path, &head, Some(&ours), 2).unwrap();
    for n in 0..3 {
        journal.append(n, "note", fields("more")).unwrap();
        assert_eq!(journal.head_held().unwrap().unwrap().keyed, Keyed::Checked);
    }
    drop(journal);
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));
    // A journal kept without a key is as it was: no key is asked for.
    let (path, head) = written("the-keys-none", 4, None);
    assert_eq!(checked(&path, &head, None), Ok(Keyed::No));
    drop(opened(&path, &head, None, 2).unwrap());
}

#[test]
fn a_journal_is_kept_with_a_key_from_its_first_record_or_not_at_all() {
    let ours = key(9);
    let (path, head) = written("from-first", 3, None);
    let before = (fs::read(&path).unwrap(), fs::read(&head).unwrap());
    for refused in [
        opened(&path, &head, Some(&ours), 2).unwrap_err(),
        checked(&path, &head, Some(&ours)).unwrap_err(),
        set_aside_torn_tail_with_keyed_head(&path, &head, Some(&ours)).unwrap_err(),
    ] {
        assert!(
            refused.contains("made without a key, and a key is named"),
            "{refused}"
        );
    }
    assert_eq!((fs::read(&path).unwrap(), fs::read(&head).unwrap()), before);
    // With a key there is no head file for no records: it is begun once
    // the first record is there, and says that nothing was in its other place.
    let made = dir("from-first-made");
    let (path, head) = (made.join("journal.pala"), made.join("journal.pala.head"));
    let error = head::HeadFile::create(&head, &head::Mark::default(), Some(&ours)).unwrap_err();
    assert!(
        error.contains("once its journal's first record is there"),
        "{error}"
    );
    assert!(!head.exists());
    drop(PalaJournal::create_with_keyed_head(&path, &head, Some(&ours), [1; 16]).unwrap());
    let held = head::read(&head, Some(&ours)).unwrap();
    assert_eq!(
        (held.mark.count, held.other_spoilt, held.keyed),
        (1, false, Keyed::Checked)
    );
    assert_eq!(&fs::read(&head).unwrap()[..8], b"PSVOID\x00\x02");
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));
    // A head file there beside an empty journal is a journal that was removed.
    fs::write(&path, b"").unwrap();
    let error =
        PalaJournal::create_with_keyed_head(&path, &head, Some(&ours), [2; 16]).unwrap_err();
    assert!(
        error.contains("the journal was removed or replaced"),
        "{error}"
    );
    // Power lost after the first record and before the head file: the journal is given one.
    fs::remove_file(&head).unwrap();
    fs::remove_file(&path).unwrap();
    drop(PalaJournal::create(&path, [1; 16]).unwrap());
    assert!(PalaJournal::create_with_keyed_head(&path, &head, Some(&ours), [2; 16]).is_err());
    assert_eq!(give_keyed_head(&path, &head, Some(&ours)).unwrap().count, 1);
    drop(opened(&path, &head, Some(&ours), 2).unwrap());
    // A head file made without a key for no records is as it was, and is not a key's.
    let plain = dir("from-first-plain");
    let (path, head) = (plain.join("journal.pala"), plain.join("journal.pala.head"));
    drop(head::HeadFile::create(&head, &head::Mark::default(), None).unwrap());
    assert!(PalaJournal::create_with_keyed_head(&path, &head, Some(&ours), [1; 16]).is_err());
    drop(PalaJournal::create_with_keyed_head(&path, &head, None, [1; 16]).unwrap());
    // A journal begun without a head file can be given one that is kept with a key.
    let dir = dir("from-first-given");
    let (path, head) = (dir.join("journal.pala"), dir.join("journal.pala.head"));
    let mut journal = PalaJournal::create(&path, [1; 16]).unwrap();
    journal.append(1, "note", fields("one")).unwrap();
    drop(journal);
    assert_eq!(give_keyed_head(&path, &head, Some(&ours)).unwrap().count, 2);
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));
    // Its other place says that nothing was ever there: emptied, that would not be said.
    let given = fs::read(&head).unwrap();
    assert!(!head::read(&head, Some(&ours)).unwrap().other_spoilt);
    emptied(&head, PLACES[1]);
    let error = checked(&path, &head, Some(&ours)).unwrap_err();
    assert!(
        error.contains("a last record may have been cut off"),
        "{error}"
    );
    fs::write(&head, &given).unwrap();
    drop(opened(&path, &head, Some(&ours), 2).unwrap());
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));
}

/// Someone who can write both files and does not have the key.
#[test]
fn what_is_written_without_the_key_is_refused() {
    let ours = key(9);
    let refused = |path: &Path, head: &Path, why: &str| {
        let before = (fs::read(path).unwrap(), fs::read(head).unwrap());
        for error in [
            checked(path, head, Some(&ours)).unwrap_err(),
            opened(path, head, Some(&ours), 2).unwrap_err(),
            set_aside_torn_tail_with_keyed_head(path, head, Some(&ours)).unwrap_err(),
        ] {
            assert!(error.contains(why), "{error}");
        }
        assert_eq!((fs::read(path).unwrap(), fs::read(head).unwrap()), before);
    };

    // Another journal, with a head file that agrees with it, put in place of both.
    let (path, head) = written("forged-whole", 5, Some(&ours));
    let (other_path, other_head) = written("forged-whole-other", 2, None);
    fs::copy(&other_path, &path).unwrap();
    fs::copy(&other_head, &head).unwrap();
    assert_eq!(checked(&path, &head, None), Ok(Keyed::No));
    refused(&path, &head, "made without a key, and a key is named");

    // The same, written by someone with a key of their own.
    let (other_path, other_head) = written("forged-whole-theirs", 2, Some(&key(8)));
    fs::copy(&other_path, &path).unwrap();
    fs::copy(&other_head, &head).unwrap();
    refused(&path, &head, "made with another key");

    // The journal cut short, and marks made for it that carry what the key
    // made of other marks: all that someone who has read the head file has.
    let (path, head) = written("forged-cut", 5, Some(&ours));
    let (short_path, short_head) = written("forged-cut-short", 3, None);
    let genuine = fs::read(&head).unwrap();
    let short = fs::read(&short_head).unwrap();
    let mut forged = short.clone();
    for at in PLACES {
        let place = &mut forged[at..at + PLACE];
        // Its own count, length and hashes; the key's id; a mark's own key part.
        place[88..CHECKED].copy_from_slice(&genuine[at + 88..at + CHECKED]);
        close(place);
    }
    fs::copy(&short_path, &path).unwrap();
    fs::write(&head, &forged).unwrap();
    // Read without the key, that passes: the marks are whole, and say a key made them.
    assert_eq!(checked(&path, &head, None), Ok(Keyed::Unchecked));
    refused(&path, &head, "the key did not make");

    // One mark of the two is enough, the older one too.
    for (at, others) in [(PLACES[0], PLACES[1]), (PLACES[1], PLACES[0])] {
        let (path, head) = written("forged-one", 5, Some(&ours));
        let mut bytes = fs::read(&head).unwrap();
        let (own_part, other_part) = (at + SEALED..at + CHECKED, others + SEALED..others + CHECKED);
        let from_other = bytes[other_part].to_vec();
        bytes[own_part].copy_from_slice(&from_other);
        close(&mut bytes[at..at + PLACE]);
        fs::write(&head, &bytes).unwrap();
        refused(&path, &head, "the key did not make");
    }

    // Every bit of what the key made, and of what it made it of, counts.
    let (path, head) = written("forged-bit", 5, Some(&ours));
    let good = fs::read(&head).unwrap();
    let newest = PLACES[1]; // the mark for six records: five events and the first one
    for at in 8..CHECKED {
        let mut bytes = good.clone();
        bytes[newest + at] ^= 1;
        close(&mut bytes[newest..newest + PLACE]);
        fs::write(&head, &bytes).unwrap();
        let error = checked(&path, &head, Some(&ours)).unwrap_err();
        let why = match at {
            // A count of the other kind is a mark in the wrong place: no mark at all.
            8 => "spoilt",
            88..SEALED => "made with another key",
            _ => "the key did not make",
        };
        assert!(error.contains(why), "byte {at}: {error}");
        assert!(opened(&path, &head, Some(&ours), 2).is_err(), "byte {at}");
    }
    fs::write(&head, &good).unwrap();

    // A mark made with a key beside one made without: no writer leaves that.
    let (path, head) = written("forged-mixed", 5, Some(&ours));
    let (_, twin_head) = written("forged-mixed-twin", 5, None);
    let twin = fs::read(&twin_head).unwrap();
    for at in PLACES {
        let mut bytes = fs::read(&head).unwrap();
        bytes[at..at + PLACE].copy_from_slice(&twin[at..at + PLACE]);
        fs::write(&head, &bytes).unwrap();
        for with in [None, Some(&ours)] {
            let error = checked(&path, &head, with).unwrap_err();
            assert!(
                error.contains("a mark made with a key and a mark made without one"),
                "{error}"
            );
            assert!(opened(&path, &head, with, 2).is_err());
        }
        fs::write(&head, &good).unwrap();
    }
    // Marks of two keys, read without either.
    let (_, theirs_head) = written("forged-mixed-theirs", 5, Some(&key(8)));
    let theirs = fs::read(&theirs_head).unwrap();
    let mut bytes = good.clone();
    bytes[..PLACE].copy_from_slice(&theirs[..PLACE]);
    fs::write(&head, &bytes).unwrap();
    let error = checked(&path, &head, None).unwrap_err();
    assert!(error.contains("marks made with two keys"), "{error}");

    // What stands where the key's part is, in a mark that says no key made it, is no mark.
    let (path, head) = written("forged-part", 5, None);
    let mut bytes = fs::read(&head).unwrap();
    bytes[PLACES[1] + SEALED] = 1;
    close(&mut bytes[PLACES[1]..PLACES[1] + PLACE]);
    fs::write(&head, &bytes).unwrap();
    assert!(head::read(&head, None).unwrap().other_spoilt);
    assert!(opened(&path, &head, None, 2).is_err());
}

/// What a key does not close: this is said where the key is described.
#[test]
fn both_files_put_back_to_an_earlier_state_still_agree() {
    let ours = key(9);
    let (path, head) = written("put-back", 3, Some(&ours));
    let earlier = (fs::read(&path).unwrap(), fs::read(&head).unwrap());
    let mut journal = opened(&path, &head, Some(&ours), 2).unwrap();
    journal.append(9, "note", fields("later")).unwrap();
    drop(journal);
    fs::write(&path, &earlier.0).unwrap();
    fs::write(&head, &earlier.1).unwrap();
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));
    // The head file alone put back is seen as before: the journal holds more than one record more.
    let (path, head) = written("put-back-head", 3, Some(&ours));
    let earlier = fs::read(&head).unwrap();
    let mut journal = opened(&path, &head, Some(&ours), 2).unwrap();
    journal.append(9, "note", fields("later")).unwrap();
    drop(journal);
    fs::write(&head, &earlier).unwrap();
    assert!(checked(&path, &head, Some(&ours)).is_err());
}

#[test]
fn what_a_crash_leaves_is_taken_up_with_the_key() {
    let ours = key(9);
    // Power lost between a record and its mark: the record was never said
    // to be written, and with a key it is not the journal's. It is set
    // aside, and the journal goes on from the last record the key marked.
    let (path, head) = written("crash-ahead", 3, Some(&ours));
    let (journal_before, head_before) = (fs::read(&path).unwrap(), fs::read(&head).unwrap());
    drop(opened(&path, &head, Some(&ours), 2).unwrap());
    // The opening wrote one record: the head file from before it is one behind.
    let with_one_more = fs::read(&path).unwrap();
    fs::write(&head, &head_before).unwrap();
    let (_, agreed, keyed) = verify_file_with_keyed_head(&path, &head, Some(&ours)).unwrap();
    assert_eq!((agreed, keyed), (Ok(Agreement::OneAhead), Keyed::Checked));
    let error = opened(&path, &head, Some(&ours), 3).unwrap_err();
    assert!(
        error.contains("after the last that its head file's key marked"),
        "{error}"
    );
    assert!(error.contains("set the torn tail aside"), "{error}");
    assert_eq!(fs::read(&path).unwrap(), with_one_more);
    let aside = set_aside_torn_tail_with_keyed_head(&path, &head, Some(&ours))
        .unwrap()
        .unwrap();
    assert_eq!(
        fs::read(aside).unwrap(),
        &with_one_more[journal_before.len()..]
    );
    assert_eq!(fs::read(&path).unwrap(), journal_before);
    assert_eq!(fs::read(&head).unwrap(), head_before);
    drop(opened(&path, &head, Some(&ours), 3).unwrap());
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));
    assert_eq!(head::read(&head, Some(&ours)).unwrap().mark.count, 5);

    // Power lost while the mark was being written: its place is spoilt. The
    // place is made to say it is void, the record set aside, and the journal goes on.
    let (path, head) = written("crash-spoilt", 3, Some(&ours));
    let journal_before = fs::read(&path).unwrap();
    drop(opened(&path, &head, Some(&ours), 2).unwrap());
    let mut bytes = fs::read(&head).unwrap();
    let newest = PLACES[1]; // the mark for five records
    bytes[newest + 40] ^= 1;
    fs::write(&head, &bytes).unwrap();
    assert!(head::read(&head, Some(&ours)).unwrap().other_spoilt);
    assert!(opened(&path, &head, Some(&ours), 3).is_err());
    assert!(
        set_aside_torn_tail_with_keyed_head(&path, &head, Some(&ours))
            .unwrap()
            .is_some()
    );
    assert_eq!(fs::read(&path).unwrap(), journal_before);
    let held = head::read(&head, Some(&ours)).unwrap();
    assert_eq!((held.mark.count, held.other_spoilt), (4, false));
    // Done again, it finds nothing to do.
    assert_eq!(
        set_aside_torn_tail_with_keyed_head(&path, &head, Some(&ours)),
        Ok(None)
    );
    drop(opened(&path, &head, Some(&ours), 3).unwrap());
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));

    // A torn tail is set aside by the key's marks, and not by marks nobody checked.
    let (path, head) = written("crash-torn", 3, Some(&ours));
    let whole = fs::read(&path).unwrap();
    let mut torn = whole.clone();
    torn.extend_from_slice(&[0; 40]);
    fs::write(&path, &torn).unwrap();
    let error = set_aside_torn_tail_with_keyed_head(&path, &head, None).unwrap_err();
    assert!(error.contains("set aside only with that key"), "{error}");
    assert_eq!(fs::read(&path).unwrap(), torn);
    let aside = set_aside_torn_tail_with_keyed_head(&path, &head, Some(&ours)).unwrap();
    assert_eq!(fs::read(aside.unwrap()).unwrap(), [0; 40]);
    assert_eq!(fs::read(&path).unwrap(), whole);
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));
}

/// The key makes marks, not records: so the record after the newest mark
/// is one that anyone who can write the journal could have put there.
#[test]
fn a_record_the_key_never_marked_is_not_the_journals() {
    let ours = key(9);
    let texts =
        |last: &str| -> Vec<String> { ["event 0", "event 1", last].map(String::from).to_vec() };
    let unmarked = |path: &Path, head: &Path| {
        let before = (fs::read(path).unwrap(), fs::read(head).unwrap());
        let (_, agreed, _) = verify_file_with_keyed_head(path, head, Some(&ours)).unwrap();
        assert_eq!(agreed, Ok(Agreement::OneAhead));
        let error = opened(path, head, Some(&ours), 2).unwrap_err();
        assert!(
            error.contains("after the last that its head file's key marked"),
            "{error}"
        );
        assert_eq!((fs::read(path).unwrap(), fs::read(head).unwrap()), before);
    };

    // One record added after the last, chained to it as a record of the journal's would be.
    let (path, head) = written_of("unmarked-added", &texts("event 2")[..2], Some(&ours));
    let genuine = fs::read(&path).unwrap();
    let (longer, _) = written_of("unmarked-added-twin", &texts("forged"), None);
    fs::copy(&longer, &path).unwrap();
    unmarked(&path, &head);
    let aside = set_aside_torn_tail_with_keyed_head(&path, &head, Some(&ours))
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), genuine);
    assert_eq!(
        fs::read(aside).unwrap(),
        &fs::read(&longer).unwrap()[genuine.len()..]
    );
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));

    // The last record changed for another, and the mark that was made for it emptied.
    let (path, head) = written_of("unmarked-changed", &texts("event 2"), Some(&ours));
    let (other, _) = written_of("unmarked-changed-twin", &texts("forged"), None);
    let genuine = fs::read(&path).unwrap();
    let forged = fs::read(&other).unwrap();
    let kept = genuine
        .iter()
        .zip(&forged)
        .take_while(|(a, b)| a == b)
        .count();
    assert!(kept > 400 && forged != genuine);
    fs::write(&path, &forged).unwrap();
    // With the genuine mark left, the journal is simply not what it says.
    assert!(checked(&path, &head, Some(&ours)).is_err());
    emptied(&head, PLACES[0]); // the mark for four records
    assert!(head::read(&head, Some(&ours)).unwrap().other_spoilt);
    unmarked(&path, &head);
    assert!(
        set_aside_torn_tail_with_keyed_head(&path, &head, Some(&ours))
            .unwrap()
            .is_some()
    );
    // What is left is what the key marked: the record that was changed is not in it.
    let left = fs::read(&path).unwrap();
    assert_eq!(left, &genuine[..left.len()]);
    assert_eq!(checked(&path, &head, Some(&ours)), Ok(Keyed::Checked));
    assert_eq!(head::read(&head, Some(&ours)).unwrap().mark.count, 3);

    // The last record cut off, and its mark emptied: a place that holds
    // nothing is not one that the key's holder emptied.
    let (path, head) = written_of("unmarked-cut", &texts("event 2"), Some(&ours));
    let shorter =
        fs::read(written_of("unmarked-cut-twin", &texts("event 2")[..2], None).0).unwrap();
    fs::write(&path, &shorter).unwrap();
    emptied(&head, PLACES[0]);
    let before = (fs::read(&path).unwrap(), fs::read(&head).unwrap());
    for error in [
        checked(&path, &head, Some(&ours)).unwrap_err(),
        opened(&path, &head, Some(&ours), 2).unwrap_err(),
        set_aside_torn_tail_with_keyed_head(&path, &head, Some(&ours)).unwrap_err(),
    ] {
        assert!(
            error.contains("a last record may have been cut off"),
            "{error}"
        );
    }
    assert_eq!((fs::read(&path).unwrap(), fs::read(&head).unwrap()), before);
    // The same of a journal of two records: the place beside the mark for
    // one record held marks before, and is not one that was never written.
    let one = vec!["event 0".to_string()];
    let (path, head) = written_of("unmarked-cut-two", &one, Some(&ours));
    let first_only = fs::read(written_of("unmarked-cut-two-twin", &[], None).0).unwrap();
    fs::write(&path, &first_only).unwrap();
    emptied(&head, PLACES[0]);
    for error in [
        checked(&path, &head, Some(&ours)).unwrap_err(),
        opened(&path, &head, Some(&ours), 2).unwrap_err(),
    ] {
        assert!(
            error.contains("a last record may have been cut off"),
            "{error}"
        );
    }
    // A place that another journal of the same key was told is void says nothing here.
    let elsewhere = dir("unmarked-void");
    let (given, given_head) = (
        elsewhere.join("journal.pala"),
        elsewhere.join("journal.pala.head"),
    );
    let mut journal = PalaJournal::create(&given, [3; 16]).unwrap();
    for n in 0..4 {
        journal.append(n, "note", fields("elsewhere")).unwrap();
    }
    drop(journal);
    assert_eq!(
        give_keyed_head(&given, &given_head, Some(&ours))
            .unwrap()
            .count,
        5
    );
    let void = fs::read(&given_head).unwrap()[..PLACE].to_vec();
    assert_eq!(&void[..8], b"PSVOID\x00\x02");
    let five: Vec<String> = (0..5).map(|n| format!("event {n}")).collect();
    let (path, head) = written_of("unmarked-void-here", &five, Some(&ours));
    fs::write(
        &path,
        fs::read(written_of("unmarked-void-twin", &five[..4], None).0).unwrap(),
    )
    .unwrap();
    let mut bytes = fs::read(&head).unwrap();
    bytes[..PLACE].copy_from_slice(&void); // over the mark for six records
    fs::write(&head, &bytes).unwrap();
    let error = checked(&path, &head, Some(&ours)).unwrap_err();
    assert!(
        error.contains("a last record may have been cut off"),
        "{error}"
    );
    assert!(opened(&path, &head, Some(&ours), 2).is_err());

    // Without a key, an emptied place is what a failed write leaves, as it was.
    let (path, head) = written_of("unmarked-cut-plain", &texts("event 2"), None);
    fs::write(&path, &shorter).unwrap();
    emptied(&head, PLACES[0]);
    assert_eq!(checked(&path, &head, None), Ok(Keyed::No));

    // A whole mark of the key that is not the one before the newest is not
    // one a writer left: of another journal, or of this one long ago.
    let long: Vec<String> = (0..6).map(|n| format!("event {n}")).collect();
    // (The mark before the one before is this journal's head file as it once was: both put back.)
    for (records, taken_from) in [(7, 3), (7, 1), (6, 2), (5, 1)] {
        // A journal of `records` records, and a mark for `taken_from` of another journal or of this one.
        for own in [false, true] {
            let (path, head) = written_of("unmarked-old", &long[..records - 1], Some(&ours));
            let other: Vec<String> = (0..taken_from - 1).map(|n| format!("other {n}")).collect();
            let from = if own {
                &long[..taken_from - 1]
            } else {
                &other[..]
            };
            let (_, old_head) = written_of("unmarked-old-from", from, Some(&ours));
            let at = PLACES[records % 2]; // where the newest mark is, and where a mark of that kind goes
            assert_eq!(taken_from % 2, records % 2);
            let old = fs::read(&old_head).unwrap()[at..at + PLACE].to_vec();
            assert_eq!(&old[..8], b"PSHEAD\x00\x02");
            let mut bytes = fs::read(&head).unwrap();
            bytes[at..at + PLACE].copy_from_slice(&old);
            fs::write(&head, &bytes).unwrap();
            // With the last record there, it is one no mark stands for, beside a place that was spoilt.
            assert!(
                head::read(&head, Some(&ours)).unwrap().other_spoilt,
                "{records} {taken_from} {own}"
            );
            unmarked(&path, &head);
            // With the last record cut off, that cannot be told from a journal that never had it.
            let shorter = written_of("unmarked-old-twin", &long[..records - 2], None).0;
            fs::write(&path, fs::read(shorter).unwrap()).unwrap();
            let error = checked(&path, &head, Some(&ours)).unwrap_err();
            assert!(
                error.contains("a last record may have been cut off"),
                "{records} {taken_from} {own}: {error}"
            );
            assert!(opened(&path, &head, Some(&ours), 2).is_err());
        }
    }
}

// The run's program.

fn actor(dir: &Path, id: &str, ports: Value, steps: Value) -> Value {
    let steps_file = dir.join(format!("{id}.steps.json"));
    fs::write(&steps_file, steps.to_string()).unwrap();
    json!({
        "manifest": {"actor": {"id": id, "class": "deliberative"}, "ports": ports},
        "program": STUB,
        "args": [steps_file, dir.join(format!("{id}.answers.json"))],
    })
}

/// A run of one message, changed as asked.
fn described(dir: &Path, change: impl Fn(&mut Value)) -> PathBuf {
    let send = json!([{"op": "send", "to": "worker", "schema": "task/1", "body": {"text": "go"}}]);
    let take = json!([{"stub": "sleep", "ms": 300}]);
    let mut run = json!({
        "policy": {
            "version": 1,
            "schema": {"task/1": {"text": "str"}},
            "allow": {"message": [{"from": "planner", "to": "worker", "schema": "task/1"}]},
        },
        "actors": [
            actor(dir, "planner", json!({"out": {"tasks": "task/1"}}), send),
            actor(dir, "worker", json!({"in": {"tasks": "task/1"}}), take),
        ],
        "journal": "journal.pala",
        "journal_key": "keys/journal.key",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
        "confine": "none",
    });
    change(&mut run);
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    file
}

fn pscript_run(args: &[&str]) -> (i32, String) {
    let Output { status, stdout, .. } = Command::new(RUN).args(args).output().unwrap();
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
}

/// How long the first record is that begins at this place of a journal.
fn ends_of_first_record_after(journal: &Path, at: usize) -> usize {
    let (_, records) = pscript_kernel::pala::verify_chain(&fs::read(journal).unwrap());
    let record = records
        .iter()
        .find(|record| record.offset as usize == at)
        .unwrap();
    record.header.len() + record.body.len()
}

/// Write a key file as its owner alone may read it.
fn key_file(path: &Path, byte: u8) -> Key {
    let mut secret = [byte; 32];
    secret[0] = 1;
    let text: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text + "\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    Key::read(path).unwrap()
}

#[test]
fn a_run_keeps_its_journal_with_the_key_it_names() {
    let dir = dir("run");
    let file = described(&dir, |_| ());
    let file = file.to_str().unwrap();
    let (journal, key_path) = (
        dir.join("journal.pala"),
        dir.join("keys").join("journal.key"),
    );
    let (journal_text, key_text) = (journal.to_str().unwrap(), key_path.to_str().unwrap());

    // The key is not there: nothing is begun, and no journal is made.
    let (code, said) = pscript_run(&[file]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("cannot read the key"), "{said}");
    assert!(!journal.exists());

    let ours = key_file(&key_path, 9);
    let (code, said) = pscript_run(&[file]);
    assert_eq!(code, 0, "{said}");
    let marked = format!("its head file marked with key {}", ours.id_text());
    assert!(said.contains(&marked), "{said}");
    // The run is not confined here, and says what that means for the key.
    assert!(
        said.contains("which the actors' processes can read: they are not confined"),
        "{said}"
    );
    // Nothing that is said holds the key.
    assert!(
        !said.contains(&fs::read_to_string(&key_path).unwrap()[..16]),
        "{said}"
    );

    // Read back: with the key, without it when that is asked for, and not otherwise.
    let (code, said) = pscript_run(&["--key", key_text, "--verify", journal_text]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("its marks are the key's"), "{said}");
    let (code, said) = pscript_run(&["--verify", journal_text]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("were not checked with it") && said.contains("--no-key"),
        "{said}"
    );
    let (code, said) = pscript_run(&["--no-key", "--verify", journal_text]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("were not checked with it") && !said.contains("--no-key"),
        "{said}"
    );
    let other = dir.join("keys").join("other.key");
    key_file(&other, 8);
    let (code, said) = pscript_run(&["--key", other.to_str().unwrap(), "--verify", journal_text]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("made with another key"), "{said}");
    let (code, said) = pscript_run(&["--key", "nowhere.key", "--verify", journal_text]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("cannot read the key"), "{said}");
    let (code, said) = pscript_run(&["--no-key", "--set-aside", journal_text]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("set aside only with that key"), "{said}");
    let (code, said) = pscript_run(&["--key", key_text, "--set-aside", journal_text]);
    assert_eq!(code, 0, "{said}");
    // A record after the last the key marked: said, not passed, and set aside with the key.
    let whole = fs::read(&journal).unwrap();
    let head_file = dir.join("journal.pala.head");
    let marked = fs::read(&head_file).unwrap();
    let (code, said) = pscript_run(&[file]);
    assert_eq!(code, 0, "{said}");
    fs::write(&head_file, &marked).unwrap();
    let end = whole.len() + ends_of_first_record_after(&journal, whole.len());
    fs::write(&journal, &fs::read(&journal).unwrap()[..end]).unwrap();
    let (code, said) = pscript_run(&["--key", key_text, "--verify", journal_text]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("NOT what its key marked"), "{said}");
    let (code, said) = pscript_run(&["--no-key", "--verify", journal_text]);
    assert_eq!(code, 1, "{said}");
    let (code, said) = pscript_run(&[file]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("pscript-run --key <the run's key file> --set-aside"),
        "{said}"
    );
    let (code, said) = pscript_run(&["--key", key_text, "--set-aside", journal_text]);
    assert_eq!(code, 0, "{said}");
    // It is not called a torn tail: a whole record went.
    assert!(
        said.contains("a WHOLE record that the key never marked is now in"),
        "{said}"
    );
    assert!(
        !said.contains("torn tail") && !said.contains("was no mark"),
        "{said}"
    );
    assert_eq!(fs::read(&journal).unwrap(), whole);

    // The same run again goes on with the key; without it, or with another, it does not begin.
    let (code, said) = pscript_run(&[file]);
    assert_eq!(code, 0, "{said}");
    let before = fs::read(&journal).unwrap();
    for change in [None, Some("keys/other.key")] {
        let file = described(&dir, |run| match change {
            Some(key) => run["journal_key"] = json!(key),
            None => drop(run.as_object_mut().unwrap().remove("journal_key")),
        });
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{said}");
        assert!(
            said.contains("continued only with that key") || said.contains("another key"),
            "{said}"
        );
        assert!(!said.contains("actor_started"), "{said}");
        assert_eq!(fs::read(&journal).unwrap(), before);
    }

    // A journal kept without a key says so, and is read back with nothing asked.
    let plain = dir.join("plain");
    fs::create_dir_all(&plain).unwrap();
    let file = described(&plain, |run| {
        drop(run.as_object_mut().unwrap().remove("journal_key"))
    });
    let (code, said) = pscript_run(&[file.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("its head file marked without a key"),
        "{said}"
    );
    let journal = plain.join("journal.pala");
    let (code, said) = pscript_run(&["--verify", journal.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("made without a key"), "{said}");
    let (code, said) = pscript_run(&["--key", key_text, "--verify", journal.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("made without a key, and a key is named"),
        "{said}"
    );

    // A key is named only where a head file is read.
    for words in [
        vec!["--key", key_text, "--verify", journal_text, "--no-head"],
        vec!["--no-key", "--set-aside", journal_text, "--no-head"],
        vec!["--no-key", "--give-head", journal_text],
        vec!["--key", key_text, file.to_str().unwrap()],
        vec!["--no-key", "--kept", journal_text],
        vec!["--key", "--verify", journal_text],
        vec!["--verify", journal_text, "--key", key_text],
    ] {
        assert_eq!(pscript_run(&words).0, 2, "{words:?}");
    }
}

#[test]
fn the_key_is_given_to_no_actor_and_is_kept_apart() {
    let dir = dir("apart");
    key_file(&dir.join("keys").join("journal.key"), 9);
    key_file(&dir.join("watch").join("in.key"), 9);
    key_file(&dir.join("journal.pala.bodies").join("in.key"), 9);
    for (list, path) in [
        ("reads", "keys/journal.key"),
        ("writes", "keys/journal.key"),
        ("reads", "keys"),
        ("writes", "."),
    ] {
        let file = described(&dir, |run| run["actors"][1][list] = json!([path]));
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{list} {path}: {said}");
        assert!(
            said.contains("is given to an actor, and") && !said.contains("actor_started"),
            "{list} {path}: {said}"
        );
    }
    let file = described(&dir, |run| {
        run["actors"][1]["reads"] = json!(["keys/journal.key"])
    });
    let (_, said) = pscript_run(&[file.to_str().unwrap()]);
    assert!(said.contains("the journal's key lies there"), "{said}");
    for (key, why) in [
        ("journal.pala", "is the journal or its head file"),
        ("journal.pala.head", "is the journal or its head file"),
        ("watch/in.key", "lies in the watchdog's directory"),
        ("journal.pala.bodies/in.key", "the journal's key lies in it"),
    ] {
        let file = described(&dir, |run| run["journal_key"] = json!(key));
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{key}: {said}");
        assert!(said.contains(why), "{key}: {said}");
        assert!(!dir.join("journal.pala").exists(), "{key}");
    }
    // A key that others than its owner can read is not taken.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let key = dir.join("keys").join("journal.key");
        fs::set_permissions(&key, fs::Permissions::from_mode(0o644)).unwrap();
        let file = described(&dir, |_| ());
        let (code, said) = pscript_run(&[file.to_str().unwrap()]);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("kept to its owner"), "{said}");
        assert!(!dir.join("journal.pala").exists());
    }
}
