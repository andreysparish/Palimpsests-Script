//! Tests of the PALA-1 journal: what it writes, and how it reads what is whole, torn or damaged.
use super::*;

// The first two records of the PALA-1 specification's test vectors (CC0):
// a GENESIS, then a BOOT that continues from it. Neither has TLV items or a body.
const SPEC_GENESIS_HASH: &str = "7fbd428355851ac808bfefba02149629116cb93c669adfa78f8d48edbc359f3a";
const SPEC_BOOT_HASH: &str = "554202850536182b2e95e2b5e62742bc17fedfa7a194edca3feecc4a3972f770";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A sound chain of headers: a GENESIS and then EVENTs, each with a body.
fn chain(events: u64) -> Vec<(Header, Vec<u8>)> {
    let mut out: Vec<(Header, Vec<u8>)> = Vec::new();
    let mut head = [0; 32];
    for seq in 0..=events {
        let body = if seq == 0 {
            Vec::new()
        } else {
            format!("body {seq}").into_bytes()
        };
        let kind = if seq == 0 { GENESIS } else { EVENT };
        let header = Header::new(kind, seq, [1; 16], head, seq * 10, &body);
        head = sha256(&header.encode());
        out.push((header, body));
    }
    out
}

/// Link each header to the one before, as a writer would after a change.
fn relink(records: &mut [(Header, Vec<u8>)]) {
    for i in 1..records.len() {
        records[i].0.prev_hash = sha256(&records[i - 1].0.encode());
    }
}

fn bytes_of(records: &[(Header, Vec<u8>)]) -> Vec<u8> {
    records
        .iter()
        .flat_map(|(header, body)| [header.encode(), body.clone()].concat())
        .collect()
}

fn read(records: &[(Header, Vec<u8>)]) -> Report {
    verify_chain(&bytes_of(records)).0
}

fn new_chain(seq: u64) -> Chain {
    Chain {
        boot_id: [1; 16],
        seq: Some(seq),
        count: 0,
        head: [0; 32],
        first: [0; 32],
        last_ns: 0,
        whole_len: 0,
        broken: false,
    }
}

#[test]
fn the_header_is_laid_out_as_the_format_says() {
    let mut header = Header::new(
        EVENT,
        0x0102_0304_0506_0708,
        [0xAA; 16],
        [0xBB; 32],
        9,
        b"body",
    );
    header.tlvs = [tlv(ORIGIN_ROLE, b"ab"), tlv(0x7777, b"")].concat();
    let bytes = header.encode();
    assert_eq!(bytes.len(), 156 + 6 + 4);
    assert_eq!(&bytes[..4], b"PALA");
    assert_eq!(
        (u16_at(&bytes, 4), u16_at(&bytes, 6), u16_at(&bytes, 8)),
        (1, 166, 0x0012)
    );
    assert_eq!(&bytes[10..12], &[0, 0]);
    assert_eq!(&bytes[12..20], &[8, 7, 6, 5, 4, 3, 2, 1]);
    assert_eq!(
        (&bytes[20..36], &bytes[36..68]),
        (&[0xAA; 16][..], &[0xBB; 32][..])
    );
    assert!(bytes[68..100].iter().all(|byte| *byte == 0));
    assert_eq!(
        (
            u64_at(&bytes, 100),
            u64_at(&bytes, 108),
            u32_at(&bytes, 116),
            u32_at(&bytes, 120)
        ),
        (9, 0, 0, 4)
    );
    assert_eq!(&bytes[124..156], &sha256(b"body"));
    assert_eq!(&bytes[156..], &[1, 0, 2, 0, b'a', b'b', 0x77, 0x77, 0, 0]);
    assert!(tlvs_fit(&bytes));
    // What this journal puts in every header.
    let ours = Header::new(GENESIS, 0, [1; 16], [0; 32], 0, b"").encode();
    assert_eq!(&ours[124..156], &[0; 32]);
    assert_eq!(&ours[156..160], &[1, 0, 13, 0]);
    assert_eq!(&ours[160..], b"script.kernel");
}

#[test]
fn records_hash_as_in_the_specifications_vectors() {
    let mut boot_id = [0; 16];
    boot_id[..3].copy_from_slice(&[0xb0, 0x07, 0x1d]);
    boot_id[15] = 1;
    let mut genesis = Header::new(GENESIS, 0, boot_id, [0; 32], 0, b"");
    genesis.tlvs.clear();
    let genesis_hash = sha256(&genesis.encode());
    assert_eq!(hex(&genesis_hash), SPEC_GENESIS_HASH);

    let mut boot = Header::new(BOOT, 1, boot_id, genesis_hash, 1_200_000, b"");
    boot.tlvs.clear();
    boot.time_trust = 1;
    assert_eq!(hex(&sha256(&boot.encode())), SPEC_BOOT_HASH);

    let report = read(&[(genesis, Vec::new()), (boot, Vec::new())]);
    assert!(report.chain_ok() && report.whole());
    assert_eq!(
        (report.count, report.next_seq, report.first_seq),
        (2, Some(2), Some(0))
    );
    assert_eq!(hex(&report.head.unwrap()), SPEC_BOOT_HASH);
}

#[test]
fn a_sound_chain_reads_clean() {
    let records = chain(3);
    let (report, found) = verify_chain(&bytes_of(&records));
    assert!(report.chain_ok() && report.whole());
    let expected = Report {
        count: 4,
        head: report.head,
        first_seq: Some(0),
        next_seq: Some(4),
        boot_ids: BTreeSet::from([[1; 16]]),
        whole_len: bytes_of(&records).len() as u64,
        first: Some(sha256(&records[0].0.encode())),
        // Three events that name no profile: they are not a kernel's.
        events: Events {
            unnamed: 3,
            ..Events::default()
        },
        ..Report::default()
    };
    assert_eq!(report, expected);
    assert_eq!(found[2].body, b"body 2");
    assert_eq!(
        (found[2].seq, found[2].monotonic_ns, found[2].record_type),
        (2, 20, EVENT)
    );
    assert_eq!(found[1].offset, records[0].0.encode().len() as u64);
}

#[test]
fn a_changed_header_breaks_the_link_and_a_missing_record_leaves_a_gap() {
    let mut records = chain(3);
    records[1].0.monotonic_ns += 1;
    let report = read(&records);
    assert_eq!(
        (
            report.breaks.as_slice(),
            report.gaps.len(),
            report.chain_ok()
        ),
        (&[2][..], 0, false)
    );

    // A record removed and the rest linked up again: the hashes chain, only the gap betrays it.
    let mut records = chain(3);
    records.remove(2);
    relink(&mut records);
    let report = read(&records);
    assert_eq!(
        (
            report.breaks.len(),
            report.gaps.as_slice(),
            report.chain_ok()
        ),
        (0, &[3][..], false)
    );
}

#[test]
fn nothing_follows_the_largest_sequence_number() {
    let mut records = chain(2);
    for (n, seq) in [u64::MAX - 1, u64::MAX, 0].into_iter().enumerate() {
        records[n].0.seq = seq;
    }
    relink(&mut records);
    let report = read(&records);
    assert_eq!(
        (report.gaps.as_slice(), report.breaks.len(), report.next_seq),
        (&[0][..], 0, Some(1))
    );
    let report = read(&records[..2]);
    assert_eq!(
        (report.gaps.len(), report.next_seq, report.first_seq),
        (0, None, Some(u64::MAX - 1))
    );
}

#[test]
fn the_first_record_must_be_a_genesis_and_no_other_may_be() {
    // Not a GENESIS first: one violation, at position 0, and the links around it are sound.
    let mut records = chain(2);
    records[0].0.record_type = EVENT;
    relink(&mut records);
    let report = read(&records);
    assert_eq!(
        report.violations,
        [(0, "the chain does not start with GENESIS")]
    );
    assert!(report.breaks.is_empty() && report.gaps.is_empty() && !report.chain_ok());

    let mut records = chain(2);
    records[0].0.prev_hash = [9; 32];
    relink(&mut records);
    assert_eq!(
        read(&records).violations,
        [(0, "GENESIS with a predecessor")]
    );

    let mut records = chain(2);
    records[2].0.record_type = GENESIS;
    let report = read(&records);
    assert_eq!(report.violations, [(2, "GENESIS after the first record")]);
    assert!(report.breaks.is_empty());
}

#[test]
fn each_defect_of_a_record_is_a_violation_and_not_a_break() {
    type Spoil = fn(&mut Header);
    let spoil: [(Spoil, &str); 6] = [
        (|h| h.time_trust = 4, "time_trust above 3"),
        (
            |h| h.wall_clock_ns = 5,
            "a wall-clock time with time_trust UNKNOWN",
        ),
        (
            |h| h.body_digest = [0; 32],
            "body_len and body_digest disagree on whether there is a body",
        ),
        (
            |h| h.key_id = 7,
            "an encrypted body too short for its nonce and tag",
        ),
        (|h| h.tlvs.push(0), "TLV items do not end at header_len"),
        (
            |h| h.tlvs = vec![1, 0, 9, 0, b'x'],
            "TLV items do not end at header_len",
        ),
    ];
    for (spoil, what) in spoil {
        let mut records = chain(2);
        spoil(&mut records[1].0);
        relink(&mut records);
        let report = read(&records);
        assert_eq!(report.violations, [(1, what)]);
        assert!(
            report.breaks.is_empty()
                && report.gaps.is_empty()
                && report.whole()
                && !report.chain_ok()
        );
    }
    // A digest where the header says there is no body.
    let mut records = chain(1);
    records[0].0.body_digest = [1; 32];
    relink(&mut records);
    assert_eq!(read(&records).violations.len(), 1);
    // A known time trust with a wall-clock time, and an encrypted body long enough, are no defects.
    let mut records = chain(1);
    records[1].0.time_trust = 3;
    records[1].0.wall_clock_ns = 5;
    records[1].0.key_id = 7;
    records[1].1 = vec![0; 28];
    records[1].0.body_len = 28;
    records[1].0.body_digest = sha256(&[0; 28]);
    assert!(read(&records).chain_ok());
}

#[test]
fn a_record_of_an_unknown_version_or_type_is_chained_and_not_judged() {
    for spoil in [(|h| h.format_version = 2) as fn(&mut Header), |h| {
        h.record_type = 0x0999
    }] {
        let mut records = chain(2);
        spoil(&mut records[1].0);
        records[1].0.time_trust = 9; // would be a violation in a record that could be read
        relink(&mut records);
        let report = read(&records);
        assert_eq!(report.uninterpretable, [1]);
        assert!(report.chain_ok() && report.whole() && report.count == 3);
    }
}

#[test]
fn a_body_that_is_not_the_headers_is_found() {
    let mut records = chain(2);
    records[1].1[0] ^= 1;
    let report = read(&records);
    assert_eq!(report.bad_bodies, [1]);
    assert!(report.chain_ok(), "the headers still chain");
}

#[test]
fn the_start_of_the_next_record_is_a_torn_tail() {
    let records = chain(3);
    let whole = bytes_of(&records[..3]);
    let last = [records[3].0.encode(), records[3].1.clone()].concat();
    for cut in [1, 3, 4, 5, 6, 19, 20, 67, 68, 155, 156, 157, last.len() - 1] {
        let (report, found) = verify_chain(&[&whole[..], &last[..cut]].concat());
        assert_eq!(
            (report.torn_at, report.damaged_at),
            (Some(whole.len() as u64), None),
            "cut at {cut}"
        );
        assert_eq!(
            (report.count, found.len(), report.whole_len),
            (3, 3, whole.len() as u64)
        );
        assert!(report.chain_ok() && !report.whole());
    }
    // The beginning of a first record in an empty file is one too.
    let genesis = records[0].0.encode();
    assert_eq!(verify_chain(&genesis[..100]).0.torn_at, Some(0));
}

#[test]
fn anything_else_that_is_not_a_record_is_damage() {
    let records = chain(4);
    let good = bytes_of(&records);
    let third = bytes_of(&records[..3]).len();
    let damaged = |bytes: &[u8], at: usize| {
        let (report, _) = verify_chain(bytes);
        assert_eq!((report.damaged_at, report.torn_at), (Some(at as u64), None));
        assert!(!report.chain_ok() && !report.whole());
    };
    // The magic of a record in the middle.
    let mut bytes = good.clone();
    bytes[third] ^= 1;
    damaged(&bytes, third);
    // A header length below the fixed header.
    let mut bytes = good.clone();
    bytes[third + 6..third + 8].copy_from_slice(&100_u16.to_le_bytes());
    damaged(&bytes, third);
    // A body length, or a header length, that swallows the records after it.
    let mut bytes = good.clone();
    bytes[third + 120..third + 124].copy_from_slice(&50_000_u32.to_le_bytes());
    damaged(&bytes, third);
    let mut bytes = good.clone();
    bytes[third + 6..third + 8].copy_from_slice(&9_000_u16.to_le_bytes());
    damaged(&bytes, third);
    // Bytes after the last record that are not the start of the next one.
    let mut zeros_then_more = vec![0; 200];
    zeros_then_more.push(7);
    for junk in [&b"x"[..], b"PALX", b"PALA\x00\x02", &zeros_then_more] {
        damaged(&[&good[..], junk].concat(), good.len());
    }
    // The start of a record with the wrong seq, or not linked to the head.
    let head = verify_chain(&good).0.head.unwrap();
    let wrong_seq = Header::new(EVENT, 6, [1; 16], head, 0, b"").encode();
    damaged(&[&good[..], &wrong_seq[..100]].concat(), good.len());
    let unlinked = Header::new(EVENT, 5, [1; 16], [3; 32], 0, b"").encode();
    damaged(&[&good[..], &unlinked[..100]].concat(), good.len());
    // The same when the whole fixed header is there and the rest is cut short.
    damaged(&[&good[..], &wrong_seq[..160]].concat(), good.len());
    damaged(&[&good[..], &unlinked[..160]].concat(), good.len());
    // And bytes that are no record at all.
    damaged(b"not a journal", 0);
}

#[test]
fn a_whole_last_record_with_a_damaged_length_is_damage_and_not_a_torn_tail() {
    // Cutting here would remove a record that was written and acted on.
    let records = chain(3);
    let good = bytes_of(&records);
    let last = bytes_of(&records[..3]).len();
    let empty_body = {
        let mut records = chain(2);
        let head = sha256(&records[2].0.encode());
        records.push((Header::new(BOOT, 3, [2; 16], head, 0, b""), Vec::new()));
        bytes_of(&records)
    };
    for (bytes, flips) in [
        (&good, &[(121, 1_u8), (123, 0x40), (7, 1), (7, 0x40)][..]),
        (&empty_body, &[(7, 1), (120, 1), (123, 0x40)][..]),
    ] {
        for &(at, flip) in flips {
            let mut bytes = bytes.clone();
            bytes[last + at] ^= flip;
            let (report, _) = verify_chain(&bytes);
            assert_eq!(
                (report.damaged_at, report.torn_at, report.count),
                (Some(last as u64), None, 3),
                "byte {at} changed by {flip}"
            );
        }
    }
    // The same record truly cut short, at every length, is a torn tail.
    for cut in last + 1..good.len() {
        let (report, _) = verify_chain(&good[..cut]);
        assert_eq!(
            (report.torn_at, report.damaged_at),
            (Some(last as u64), None),
            "cut at {cut}"
        );
    }
}

#[test]
fn room_for_a_record_whose_bytes_never_arrived_is_a_torn_tail() {
    let records = chain(3);
    let good = bytes_of(&records);
    let last = bytes_of(&records[..3]).len();
    // Zeros to the end, after the last whole record.
    for zeros in [1, 30, 156, 300, 20_000] {
        let (report, _) = verify_chain(&[&good[..], &vec![0; zeros]].concat());
        assert_eq!(
            (report.torn_at, report.damaged_at, report.count),
            (Some(good.len() as u64), None, 4)
        );
    }
    // A whole header, and zeros where its body should be.
    let body_at = last + records[3].0.encode().len();
    let mut bytes = good.clone();
    bytes[body_at..].fill(0);
    let (report, _) = verify_chain(&bytes);
    assert_eq!(
        (report.torn_at, report.damaged_at, report.count),
        (Some(last as u64), None, 3)
    );
    assert!(report.bad_bodies.is_empty() && report.chain_ok());
    // Not at the end of the file, that is a record whose body is wrong, and it stays.
    let mut records = chain(4);
    records[3].1.fill(0);
    let report = read(&records);
    assert_eq!(
        (report.torn_at, report.damaged_at, report.count),
        (None, None, 5)
    );
    assert_eq!(report.bad_bodies, [3]);
    // And a body that is wrong and not zeros is never a torn tail.
    let mut bytes = good.clone();
    bytes[body_at] ^= 1;
    let (report, _) = verify_chain(&bytes);
    assert_eq!((report.torn_at, report.bad_bodies), (None, vec![3]));
}

#[test]
fn a_last_record_that_arrived_in_part_with_zeros_for_the_rest_is_a_torn_tail() {
    let with_boot = {
        let mut records = chain(2);
        let head = sha256(&records[2].0.encode());
        records.push((Header::new(BOOT, 3, [2; 16], head, 0, b""), Vec::new()));
        records
    };
    for (records, has_body) in [(chain(3), true), (with_boot, false)] {
        let good = bytes_of(&records);
        let last = bytes_of(&records[..3]).len();
        for arrived in 1..good.len() - last {
            // A record with no body, all there but the end of its one item's
            // value, is a whole record by every rule of the format: it stays.
            if !has_body && arrived >= FIXED_HEADER_LEN + 3 {
                continue;
            }
            for padding in [0, 1, 3000] {
                let mut bytes = good.clone();
                bytes[last + arrived..].fill(0);
                bytes.extend(vec![0; padding]);
                let (report, _) = verify_chain(&bytes);
                assert_eq!(
                    (report.torn_at, report.damaged_at, report.count),
                    (Some(last as u64), None, 3),
                    "{arrived} bytes arrived, {padding} more zeros"
                );
                assert!(report.chain_ok() && report.bad_bodies.is_empty());
            }
        }
        // The same in the middle of a file is not a tail: nothing there is cut.
        let mut bytes = good.clone();
        bytes[last + 30..].fill(0);
        bytes.extend_from_slice(b"PALA");
        let (report, _) = verify_chain(&bytes);
        assert_ne!(report.torn_at, Some(last as u64));
        assert!(report.damaged_at.is_some() || !report.chain_ok());
    }
}

/// A journal of two written events, its bytes, and where the last record begins.
fn written(test: &str) -> (PalaJournal, PathBuf, Vec<u8>, usize) {
    let path = std::env::temp_dir().join(format!("pscript-pala-{}-{test}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut journal = PalaJournal::create(&path, [1; 16]).unwrap();
    let mut fields = Fields::new();
    fields.insert("actor".into(), "worker".into());
    fields.insert("labels".into(), serde_json::json!(["a", {"b": 1}]));
    journal.append(5, "message", fields.clone()).unwrap();
    let last = usize::try_from(std::fs::metadata(&path).unwrap().len()).unwrap();
    journal.append(6, "delivered", fields).unwrap();
    // Through the journal's own handle: where a lock keeps everyone else out, it is the only way in.
    let mut bytes = Vec::new();
    journal.disk.file.seek(SeekFrom::Start(0)).unwrap();
    journal.disk.file.read_to_end(&mut bytes).unwrap();
    (journal, path, bytes, last)
}

/// Every way of changing one bit of a record's lengths and one other bit of it.
fn twice_changed(good: &[u8], last: usize) -> impl Iterator<Item = (usize, Vec<u8>)> + '_ {
    let lengths = [6_usize, 7, 120, 121, 122, 123];
    let places = lengths
        .into_iter()
        .flat_map(|at| (0..8).map(move |bit| (at, bit)));
    places.flat_map(move |(at, bit)| {
        (0..good.len() - last).flat_map(move |other| {
            (0..8).map(move |other_bit| {
                let mut bytes = good.to_vec();
                bytes[last + at] ^= 1 << bit;
                bytes[last + other] ^= 1 << other_bit;
                (other, bytes)
            })
        })
    })
}

#[test]
fn a_written_header_has_the_length_the_torn_tail_rule_counts_on() {
    let (journal, path, bytes, last) = written("header-len");
    drop(journal);
    std::fs::remove_file(path).unwrap();
    let header_len = u16::from_le_bytes([bytes[last + 6], bytes[last + 7]]);
    assert_eq!(usize::from(header_len), WRITTEN_HEADER_LEN);
}

#[test]
fn a_whole_last_record_changed_in_a_length_and_in_its_header_is_never_a_torn_tail() {
    let (journal, path, good, last) = written("twice");
    drop(journal);
    std::fs::remove_file(path).unwrap();
    let (mut in_body, mut all) = (0, 0);
    for (other, bytes) in twice_changed(&good, last) {
        all += 1;
        if verify_chain(&bytes).0.torn_at.is_some() {
            // Read without knowing what was written, a length and the
            // body's own brackets changed together can still pass for a cut.
            assert!(other >= WRITTEN_HEADER_LEN, "byte {other} of the record");
            in_body += 1;
        }
    }
    assert!(in_body * 10 < all, "{in_body} of {all}");
}

#[test]
fn a_journal_never_takes_what_it_wrote_whole_for_a_torn_tail() {
    let (mut journal, path, good, last) = written("floor");
    let changed = twice_changed(&good, last)
        .map(|(_, bytes)| bytes)
        .find(|bytes| verify_chain(bytes).0.torn_at.is_some())
        .expect("a change that reads as a torn tail");
    journal.disk.file.seek(SeekFrom::Start(0)).unwrap();
    journal.disk.file.write_all(&changed).unwrap();
    let error = journal.reopen([2; 16]).unwrap_err();
    assert!(error.contains("damaged"), "{error}");
    let mut after = Vec::new();
    journal.disk.file.seek(SeekFrom::Start(0)).unwrap();
    journal.disk.file.read_to_end(&mut after).unwrap();
    assert_eq!(after, changed, "nothing was cut");
    drop(journal);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_table_is_whole_only_when_its_last_bracket_is_its_last_byte() {
    for whole in [r#"{}"#, r#"{"a":[1,{"b":"}"}],"c":"\\\""}"#] {
        assert!(whole_table(whole.as_bytes()), "{whole}");
    }
    for not in [
        r#"{"a":1"#,
        r#"{"a":"}"#,
        r#"{}x"#,
        r#"{"a":{}"#,
        "",
        "[]",
        r#"x{}"#,
    ] {
        assert!(!whole_table(not.as_bytes()), "{not}");
    }
}

#[test]
fn no_single_changed_bit_makes_a_whole_last_record_a_torn_tail() {
    let records = chain(3);
    let good = bytes_of(&records);
    let before_last = bytes_of(&records[..2]).len();
    for at in before_last..good.len() {
        for bit in 0..8 {
            let mut bytes = good.clone();
            bytes[at] ^= 1 << bit;
            let (report, _) = verify_chain(&bytes);
            assert_eq!(report.torn_at, None, "byte {at}, bit {bit}");
        }
    }
}

#[test]
fn a_journal_takes_its_own_file_up_again_after_a_failed_write() {
    let path = std::env::temp_dir().join(format!("pscript-pala-reopen-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut journal = PalaJournal::create(&path, [1; 16]).unwrap();
    journal.append(5, "x", Fields::new()).unwrap();
    // A write that failed part-way and could not be taken back.
    let part = Header::new(EVENT, 2, [1; 16], journal.head(), 6, b"{}").encode();
    journal.disk.file.write_all(&part[..90]).unwrap();
    journal.chain.broken = true;
    assert!(journal.append(7, "y", Fields::new()).is_err());
    // Nobody else can have the file, and the journal need not let go of it.
    assert!(PalaJournal::open(&path, [2; 16])
        .unwrap_err()
        .contains("in use"));
    let aside = journal
        .reopen([2; 16])
        .unwrap()
        .expect("the tail was set aside");
    assert_eq!(std::fs::read(&aside).unwrap(), &part[..90]);
    journal.append(8, "z", Fields::new()).unwrap();
    assert_eq!(journal.len(), 4);
    // Each opening needs an id of its own; refused, the journal stays failed.
    assert!(journal.reopen([2; 16]).unwrap_err().contains("boot id"));
    assert!(journal.append(9, "y", Fields::new()).is_err());
    // With nothing torn, it only begins a new opening.
    assert_eq!(journal.reopen([3; 16]).unwrap(), None);
    journal.append(9, "y", Fields::new()).unwrap();
    drop(journal);
    let report = verify_file(&path).unwrap();
    assert!(report.chain_ok() && report.whole());
    assert_eq!((report.count, report.boot_ids.len()), (6, 3));
    for file in [&path, &aside] {
        std::fs::remove_file(file).unwrap();
    }
}

struct Failing {
    written: Vec<u8>,
    fail: bool,
}

impl Store for Failing {
    fn put(&mut self, record: &[u8]) -> io::Result<()> {
        if self.fail {
            return Err(io::Error::other("disk full"));
        }
        self.written.extend_from_slice(record);
        Ok(())
    }
}

/// A store that keeps a head, and can fail to.
struct Headed {
    written: Vec<u8>,
    marks: Vec<Mark>,
    fail: bool,
}

impl Store for Headed {
    fn put(&mut self, record: &[u8]) -> io::Result<()> {
        self.written.extend_from_slice(record);
        Ok(())
    }

    fn note(&mut self, mark: &Mark) -> io::Result<()> {
        if self.fail {
            return Err(io::Error::other("no room"));
        }
        self.marks.push(*mark);
        Ok(())
    }

    fn take_back(&mut self, to: u64, _not_noted: &Mark) {
        self.written.truncate(usize::try_from(to).unwrap());
    }
}

#[test]
fn a_record_whose_head_could_not_be_noted_is_taken_back() {
    let mut store = Headed {
        written: Vec::new(),
        marks: Vec::new(),
        fail: false,
    };
    let mut chain = new_chain(0);
    chain.write(&mut store, GENESIS, 0, &[]).unwrap();
    chain
        .event(&mut store, 5, "x", Fields::new(), None)
        .unwrap();
    // The head follows each record: how many, how long, the last and the first.
    let first = sha256(&store.written[..WRITTEN_HEADER_LEN]);
    assert_eq!(
        store.marks,
        [
            Mark {
                count: 1,
                whole_len: WRITTEN_HEADER_LEN as u64,
                head: first,
                first,
            },
            Mark {
                count: 2,
                whole_len: store.written.len() as u64,
                head: chain.head,
                first,
            },
        ]
    );
    let (head, len) = (chain.head, store.written.len());
    store.fail = true;
    let error = chain
        .event(&mut store, 6, "y", Fields::new(), None)
        .unwrap_err();
    assert!(
        error.contains("cannot write the head file: no room"),
        "{error}"
    );
    // Nobody was told of the record, and it is not there.
    assert_eq!(store.written.len(), len);
    assert_eq!(
        (chain.head, chain.count, chain.whole_len),
        (head, 2, len as u64)
    );
    store.fail = false;
    assert!(chain
        .event(&mut store, 7, "z", Fields::new(), None)
        .unwrap_err()
        .contains("failed earlier"));
    assert_eq!(store.marks.len(), 2);
}

/// On disk: the record is taken back only when that leaves the head file
/// true, so the head file is never ahead of the journal.
#[test]
fn a_record_is_taken_back_only_if_the_head_file_still_holds_the_mark_before() {
    let dir = std::env::temp_dir().join(format!("pscript-pala-{}-taken", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (path, head) = (dir.join("journal"), dir.join("head"));
    let mut journal = PalaJournal::create_with_head(&path, &head, [1; 16]).unwrap();
    journal.append(1, "note", Fields::new()).unwrap();
    let before = journal.chain.whole_len;
    let next = Mark {
        count: 3,
        whole_len: before + 7,
        head: [9; 32],
        first: journal.chain.first,
    };

    // The mark never reached the head file: the record goes, and the head file is as it was.
    journal.disk.put(b"records").unwrap();
    journal.disk.take_back(before, &next);
    assert_eq!(journal.disk.file.metadata().unwrap().len(), before);
    let held = journal.head_held().unwrap().unwrap();
    assert_eq!((held.mark.count, held.other_spoilt), (2, false));

    // The mark reached the head file though its write was said to fail: the record stays.
    journal.disk.put(b"records").unwrap();
    journal.disk.note(&next).unwrap();
    journal.disk.take_back(before, &next);
    assert_eq!(journal.disk.file.metadata().unwrap().len(), before + 7);
    assert_eq!(journal.head_held().unwrap().unwrap().mark, next);
    drop(journal);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn after_a_failed_write_nothing_more_is_written_until_the_file_is_opened_again() {
    let mut store = Failing {
        written: Vec::new(),
        fail: false,
    };
    let mut chain = new_chain(0);
    chain.write(&mut store, GENESIS, 0, &[]).unwrap();
    chain
        .event(&mut store, 5, "x", Fields::new(), None)
        .unwrap();
    let (head, len) = (chain.head, store.written.len());
    store.fail = true;
    assert!(chain
        .event(&mut store, 6, "y", Fields::new(), None)
        .unwrap_err()
        .contains("disk full"));
    store.fail = false;
    assert!(chain
        .event(&mut store, 7, "z", Fields::new(), None)
        .unwrap_err()
        .contains("failed earlier"));
    assert_eq!(
        (chain.head, chain.seq, chain.count, store.written.len()),
        (head, Some(2), 2, len)
    );
    assert!(verify_chain(&store.written).0.chain_ok());
}

#[test]
fn an_event_is_written_as_canonical_json_with_the_clock_it_was_given() {
    let mut store = Failing {
        written: Vec::new(),
        fail: false,
    };
    let mut chain = new_chain(0);
    chain.write(&mut store, GENESIS, 0, &[]).unwrap();
    let fields = json!({"b": 1, "a": "ю"}).as_object().unwrap().clone();
    chain.event(&mut store, 7, "message", fields, None).unwrap();
    chain
        .event(&mut store, 4, "late", Fields::new(), None)
        .unwrap();
    chain
        .event(&mut store, -1, "before zero", Fields::new(), None)
        .unwrap();
    let (report, records) = verify_chain(&store.written);
    assert!(report.chain_ok() && report.bad_bodies.is_empty());
    assert_eq!(
        records[1].body,
        r#"{"fields":{"a":"ю","b":1},"kind":"message"}"#.as_bytes()
    );
    assert_eq!(
        records[2].body,
        br#"{"clock_ns":4,"fields":{},"kind":"late"}"#
    );
    assert_eq!(
        records[3].body,
        br#"{"clock_ns":-1,"fields":{},"kind":"before zero"}"#
    );
    assert_eq!(
        records
            .iter()
            .map(|record| record.monotonic_ns)
            .collect::<Vec<_>>(),
        [0, 7, 7, 7]
    );
    assert_eq!(event_of(&records[1]).unwrap().0, "message");
    assert!(event_of(&records[0]).is_none());
}

#[test]
fn the_last_sequence_number_is_the_last() {
    let mut store = Failing {
        written: Vec::new(),
        fail: false,
    };
    let mut chain = new_chain(u64::MAX);
    chain.write(&mut store, EVENT, 0, &[]).unwrap();
    let len = store.written.len();
    assert!(chain
        .event(&mut store, 1, "x", Fields::new(), None)
        .unwrap_err()
        .contains("last sequence number"));
    assert_eq!((store.written.len(), chain.seq), (len, None));
}

#[test]
fn a_chain_that_does_not_start_at_zero_was_not_written_here() {
    let mut records = chain(2);
    for (n, record) in records.iter_mut().enumerate() {
        record.0.seq = 5 + n as u64;
    }
    relink(&mut records);
    assert!(read(&records).chain_ok());
    let path = std::env::temp_dir().join(format!("pscript-{}-from-five.pala", std::process::id()));
    std::fs::write(&path, bytes_of(&records)).unwrap();
    assert!(PalaJournal::open(&path, [2; 16])
        .unwrap_err()
        .contains("does not start at seq 0"));
    std::fs::remove_file(&path).unwrap();
}
