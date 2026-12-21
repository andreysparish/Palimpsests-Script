//! The kernel writing its journal as PALA-1 records, and what a reader of
//! the file can then tell.

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use pscript_kernel::pala::{
    event_of, set_aside_torn_tail, verify_chain, verify_file, PalaJournal, BOOT, EVENT, GENESIS,
};
use pscript_kernel::{parse_manifest, parse_policy, Error, Journal, Kernel, Message};
use serde_json::json;

/// A path of its own for each test, in the system's temporary folder, with nothing there.
fn fresh(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-{}-{name}.pala", std::process::id()));
    let _ = fs::remove_file(&path);
    path
}

fn kernel(journal: PalaJournal, now: &Rc<Cell<i64>>) -> Kernel<PalaJournal> {
    let policy = parse_policy(&json!({
        "version": 1,
        "schema": {"task/1": {"text": "str"}},
        "allow": {"message": [{"from": "a", "to": "b", "schema": "task/1"}]},
    }))
    .unwrap();
    let actors = [
        json!({"actor": {"id": "a", "class": "deliberative"}, "ports": {"out": {"t": "task/1"}}}),
        json!({"actor": {"id": "b", "class": "reactive"}, "ports": {"in": {"t": "task/1"}}}),
    ];
    let manifests = actors
        .iter()
        .map(|actor| parse_manifest(actor).unwrap())
        .collect();
    let clock = Rc::clone(now);
    Kernel::new(policy, manifests, journal, Box::new(move || clock.get())).unwrap()
}

fn task() -> Message {
    Message {
        sender: "a".into(),
        to: "b".into(),
        schema: "task/1".into(),
        body: json!({"text": "ю"}).as_object().unwrap().clone(),
        labels: Default::default(),
    }
}

/// A journal with a few events in it, closed again; gives the bytes of the file.
fn written(path: &PathBuf, events: i64) -> Vec<u8> {
    let mut journal = PalaJournal::create(path, [1; 16]).unwrap();
    for n in 0..events {
        journal
            .append(n, "x", json!({"n": n}).as_object().unwrap().clone())
            .unwrap();
    }
    drop(journal);
    fs::read(path).unwrap()
}

#[test]
fn a_run_is_one_sound_chain_that_holds_every_event() {
    let path = fresh("run");
    let now = Rc::new(Cell::new(5));
    let mut kernel = kernel(PalaJournal::create(&path, [1; 16]).unwrap(), &now);
    kernel.start().unwrap();
    now.set(9);
    kernel.send(task()).unwrap();
    kernel.recv("b").unwrap();
    assert!(matches!(kernel.recv("nobody"), Err(Error::Denied { .. })));
    let head = kernel.journal().head();
    assert_eq!(
        (kernel.journal().len(), kernel.journal().is_empty()),
        (7, false)
    );
    assert_eq!(kernel.journal().path(), path);
    drop(kernel);

    let (report, records) = verify_chain(&fs::read(&path).unwrap());
    assert!(report.chain_ok() && report.whole(), "{report:?}");
    assert_eq!((report.count, report.head), (7, Some(head)));
    assert!(report.uninterpretable.is_empty() && report.bad_bodies.is_empty());
    assert_eq!(verify_file(&path).unwrap(), report);
    assert_eq!(records[0].record_type, GENESIS);
    assert!(records[1..]
        .iter()
        .all(|record| record.record_type == EVENT));
    let kinds: Vec<String> = records
        .iter()
        .filter_map(|record| event_of(record).map(|event| event.0))
        .collect();
    assert_eq!(
        kinds,
        [
            "policy_loaded",
            "actor_started",
            "actor_started",
            "message",
            "delivered",
            "denied"
        ]
    );
    let (_, sent) = event_of(&records[4]).unwrap();
    assert_eq!(
        (&sent["from"], &sent["to"], &sent["rule"]),
        (&json!("a"), &json!("b"), &json!(0))
    );
    assert_eq!(
        records
            .iter()
            .map(|record| record.monotonic_ns)
            .collect::<Vec<_>>(),
        [0, 5, 5, 5, 9, 9, 9]
    );
    fs::remove_file(&path).unwrap();
}

#[test]
fn opening_the_file_again_continues_the_same_chain() {
    let path = fresh("reopen");
    let mut first = PalaJournal::create(&path, [1; 16]).unwrap();
    first.append(3, "x", Default::default()).unwrap();
    let head = first.head();
    drop(first);
    let mut second = PalaJournal::open(&path, [2; 16]).unwrap();
    assert_eq!(second.len(), 3);
    second.append(7, "y", Default::default()).unwrap();
    drop(second);

    let (report, records) = verify_chain(&fs::read(&path).unwrap());
    assert!(report.chain_ok() && report.whole(), "{report:?}");
    let types: Vec<u16> = records.iter().map(|record| record.record_type).collect();
    assert_eq!(types, [GENESIS, EVENT, BOOT, EVENT]);
    // The BOOT record's link is the head the first opening left.
    assert_eq!(&records[2].header[36..68], &head);
    assert_eq!(
        (&records[1].header[20..36], &records[2].header[20..36]),
        (&[1; 16][..], &[2; 16][..])
    );
    assert_eq!(report.boot_ids.len(), 2);
    fs::remove_file(&path).unwrap();
}

#[test]
fn one_journal_holds_the_file_at_a_time() {
    let path = fresh("lock");
    let mut first = PalaJournal::create(&path, [1; 16]).unwrap();
    assert!(PalaJournal::open(&path, [2; 16])
        .unwrap_err()
        .contains("in use"));
    assert!(set_aside_torn_tail(&path).unwrap_err().contains("in use"));
    assert!(PalaJournal::create(&path, [2; 16])
        .unwrap_err()
        .contains("in use"));
    first.append(1, "x", Default::default()).unwrap();
    drop(first);
    assert_eq!(PalaJournal::open(&path, [2; 16]).unwrap().len(), 3);
    fs::remove_file(&path).unwrap();
}

#[test]
fn a_journal_that_is_gone_or_never_began_is_not_started_afresh() {
    let path = fresh("missing");
    assert!(PalaJournal::open(&path, [1; 16])
        .unwrap_err()
        .contains("cannot open"));
    assert!(!path.exists(), "a refused open creates nothing");
    fs::write(&path, b"").unwrap();
    assert!(PalaJournal::open(&path, [1; 16])
        .unwrap_err()
        .contains("empty"));
    assert!(PalaJournal::open(std::env::temp_dir(), [1; 16]).is_err());
    assert!(verify_file(std::env::temp_dir()).is_err());
    fs::remove_file(&path).unwrap();
}

#[test]
fn each_opening_needs_a_boot_id_of_its_own() {
    let path = fresh("bootid");
    assert!(PalaJournal::create(&path, [0; 16])
        .unwrap_err()
        .contains("all zeros"));
    assert!(!path.exists());
    let before = written(&path, 1);
    assert!(PalaJournal::open(&path, [1; 16])
        .unwrap_err()
        .contains("boot id"));
    assert!(PalaJournal::open(&path, [0; 16])
        .unwrap_err()
        .contains("boot id"));
    assert_eq!(fs::read(&path).unwrap(), before);
    drop(PalaJournal::open(&path, [2; 16]).unwrap());
    assert!(PalaJournal::open(&path, [2; 16])
        .unwrap_err()
        .contains("boot id"));
    assert!(PalaJournal::open(&path, [1; 16])
        .unwrap_err()
        .contains("boot id"));
    fs::remove_file(&path).unwrap();
}

#[test]
fn a_changed_file_is_seen_and_is_not_appended_to() {
    let path = fresh("tamper");
    let good = written(&path, 4);
    let (_, records) = verify_chain(&good);
    let (second, third) = (records[2].offset as usize, records[3].offset as usize);
    let refused = |bytes: &[u8], why: &str| {
        fs::write(&path, bytes).unwrap();
        let error = PalaJournal::open(&path, [2; 16]).unwrap_err();
        assert!(error.contains(why), "{error}");
        assert_eq!(
            fs::read(&path).unwrap(),
            bytes,
            "a refused file is left as it was"
        );
    };

    // A header byte changed: the next record no longer links to it.
    let mut changed = good.clone();
    changed[second + 100] ^= 1;
    assert_eq!(verify_chain(&changed).0.breaks, [3]);
    refused(&changed, "not sound");

    // A record removed: a break and a gap at the one that followed it.
    let removed = [&good[..second], &good[third..]].concat();
    let (report, _) = verify_chain(&removed);
    assert_eq!(
        (report.breaks.as_slice(), report.gaps.as_slice()),
        (&[3][..], &[3][..])
    );
    refused(&removed, "not sound");

    // A body byte changed: the headers still chain, the body no longer matches.
    let mut body = good.clone();
    body[third - 1] ^= 1;
    let (report, _) = verify_chain(&body);
    assert!(report.chain_ok());
    assert_eq!(report.bad_bodies, [2]);
    refused(&body, "body of record 2");

    // A chain that does not start at 0 was not written here.
    refused(&good[second..], "not sound");

    // The tail cut off between records: nothing in the file shows it. That is what an anchor is for.
    let (report, _) = verify_chain(&good[..third]);
    assert!(report.chain_ok() && report.whole() && report.count == 3);
    fs::remove_file(&path).unwrap();
}

#[test]
fn a_record_cut_short_is_set_aside_and_never_dropped_silently() {
    let path = fresh("torn");
    let whole = written(&path, 1);
    assert_eq!(set_aside_torn_tail(&path).unwrap(), None);

    // What a crash during the next write leaves: the beginning of that record.
    let mut journal = PalaJournal::open(&path, [2; 16]).unwrap();
    journal.append(1, "x", Default::default()).unwrap();
    drop(journal);
    let longer = fs::read(&path).unwrap();
    let boot_end = verify_chain(&longer).1[3].offset as usize;
    let torn = longer[..boot_end + 90].to_vec();
    assert!(boot_end > whole.len());
    fs::write(&path, &torn).unwrap();
    assert_eq!(verify_file(&path).unwrap().torn_at, Some(boot_end as u64));
    assert!(PalaJournal::open(&path, [3; 16])
        .unwrap_err()
        .contains("torn tail"));
    assert_eq!(
        fs::read(&path).unwrap(),
        torn,
        "a refused file is left as it was"
    );

    let aside = set_aside_torn_tail(&path).unwrap().unwrap();
    assert_eq!(fs::read(&aside).unwrap(), &torn[boot_end..]);
    assert_eq!(fs::read(&path).unwrap(), &torn[..boot_end]);

    // Run again after a crash between the copy and the cut: the copy that is there is used.
    fs::write(&path, &torn).unwrap();
    assert_eq!(set_aside_torn_tail(&path).unwrap().unwrap(), aside);
    assert_eq!(fs::read(&path).unwrap(), &torn[..boot_end]);
    // A different tail at the same place gets a file of its own; the first is not touched.
    fs::write(&path, &torn[..boot_end + 50]).unwrap();
    let other = set_aside_torn_tail(&path).unwrap().unwrap();
    assert_ne!(other, aside);
    assert_eq!(fs::read(&other).unwrap().len(), 50);
    assert_eq!(fs::read(&aside).unwrap().len(), 90);

    let journal = PalaJournal::open(&path, [3; 16]).unwrap();
    assert_eq!(journal.len(), 4);
    drop(journal);
    for file in [&path, &aside, &other] {
        fs::remove_file(file).unwrap();
    }
}

#[test]
fn damage_in_the_middle_is_not_a_torn_tail_and_nothing_is_cut() {
    let path = fresh("damage");
    let good = written(&path, 10);
    let third = verify_chain(&good).1[3].offset as usize;
    for (at, flip) in [(third, 1_u8), (third + 121, 0x40), (third + 7, 0x40)] {
        let mut bytes = good.clone();
        bytes[at] ^= flip;
        fs::write(&path, &bytes).unwrap();
        let report = verify_file(&path).unwrap();
        assert_eq!(
            (report.damaged_at, report.torn_at, report.count),
            (Some(third as u64), None, 3)
        );
        assert!(!report.chain_ok());
        assert!(set_aside_torn_tail(&path)
            .unwrap_err()
            .contains("nothing was changed"));
        assert!(PalaJournal::open(&path, [2; 16])
            .unwrap_err()
            .contains("damaged"));
        assert_eq!(fs::read(&path).unwrap(), bytes, "nothing was changed");
    }
    fs::write(&path, b"not a journal").unwrap();
    assert!(PalaJournal::open(&path, [1; 16])
        .unwrap_err()
        .contains("damaged at byte 0"));
    fs::remove_file(&path).unwrap();
}

#[test]
fn a_file_left_by_a_crash_while_a_journal_was_being_made_can_be_begun_again() {
    let path = fresh("crashed-create");
    let genesis = written(&path, 0);
    fs::remove_file(&path).unwrap();
    for part in [0, 50, 160] {
        fs::write(&path, &genesis[..part]).unwrap();
        assert!(PalaJournal::open(&path, [2; 16]).is_err());
        if part > 0 {
            assert!(PalaJournal::create(&path, [2; 16])
                .unwrap_err()
                .contains("there is something in it already"));
            let aside = set_aside_torn_tail(&path).unwrap().unwrap();
            assert_eq!(fs::read(&aside).unwrap(), &genesis[..part]);
            fs::remove_file(aside).unwrap();
        }
        drop(PalaJournal::create(&path, [2; 16]).unwrap());
        let report = verify_file(&path).unwrap();
        assert!(report.chain_ok() && report.whole());
        assert_eq!(report.count, 1);
        // A journal that is there is never begun again.
        let before = fs::read(&path).unwrap();
        assert!(PalaJournal::create(&path, [3; 16]).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::remove_file(&path).unwrap();
    }
}

#[test]
fn a_copy_of_the_tail_left_by_an_earlier_run_is_used_again() {
    let path = fresh("again");
    let good = written(&path, 2);
    let torn = [&good[..], &b"PALA\x01"[..]].concat();
    fs::write(&path, &torn).unwrap();
    let mut name = path.clone().into_os_string();
    name.push(format!(".torn-at-{}", good.len()));
    fs::write(&name, b"PALA\x01").unwrap();
    let aside = set_aside_torn_tail(&path).unwrap().unwrap();
    assert_eq!(aside.as_os_str(), name);
    assert_eq!(fs::read(&path).unwrap(), good);
    for file in [&path, &aside] {
        fs::remove_file(file).unwrap();
    }
}
