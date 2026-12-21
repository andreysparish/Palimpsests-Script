//! A journal that writes PALA-1 records to a file.
//!
//! PALA-1 is the audit wire format of the Palimpsests project: records laid
//! back to back, each with a fixed 156-byte header, linked by the SHA-256 of
//! the header before. This module writes that format and checks it as far as
//! a holder of the file alone can (the format's "header-only chain
//! verification", and the bodies against their digests).
//!
//! What a file written here is:
//!
//! - one chain, starting at `seq` 0: a `GENESIS` record, then one `EVENT`
//!   record per kernel event, and a `BOOT` record each time the file is
//!   opened again;
//! - bodies in clear text (`key_id` 0): the canonical JSON of the event,
//!   `{"fields": {...}, "kind": "..."}`;
//! - assurance tier A, time trust `UNKNOWN`: no wall-clock time is claimed.
//!   `monotonic_ns` is the kernel's clock. Within one opening it never steps
//!   back in the file: if the kernel's clock does, or reads below zero, the
//!   record carries the last time written and its body says what the clock
//!   read (`"clock_ns"`). The opening record itself carries 0.
//!
//! What it is not, yet: bodies are not encrypted, the head is not written to
//! an anchor, and nothing is witnessed. So the file shows a change to what
//! it holds, and does not show a tail cut off between records or a file
//! replaced by a fresh one.
//!
//! `append` returns only after the record is on disk. After any failed
//! write the journal refuses further appends until the file is opened
//! again: the file may hold part of a record, and only reading it back
//! settles where the chain stands. One journal holds the file at a time;
//! the file is locked while it is open.

use std::collections::BTreeSet;
use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::journal::{Fields, Journal};

pub const MAGIC: &[u8; 4] = b"PALA";
pub const FORMAT_VERSION: u16 = 1;
pub const FIXED_HEADER_LEN: usize = 156;

pub const GENESIS: u16 = 0x0001;
pub const BOOT: u16 = 0x0002;
pub const EVENT: u16 = 0x0012;
const KNOWN_TYPES: [u16; 12] = [
    0x0001, 0x0002, 0x0010, 0x0011, 0x0012, 0x0020, 0x0021, 0x0030, 0x0040, 0x0050, 0x0051, 0x0060,
];

/// TLV: the role of the component that wrote the record.
pub const ORIGIN_ROLE: u16 = 0x0001;
/// The role this kernel writes under.
pub const ROLE: &str = "script.kernel";

pub type Hash = [u8; 32];
pub type BootId = [u8; 16];

fn sha256(bytes: &[u8]) -> Hash {
    Sha256::digest(bytes).into()
}

/// The fields of a record's header that a writer chooses.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Header {
    format_version: u16,
    record_type: u16,
    assurance_tier: u8,
    time_trust: u8,
    seq: u64,
    boot_id: BootId,
    prev_hash: Hash,
    monotonic_ns: u64,
    wall_clock_ns: i64,
    key_id: u32,
    body_len: u32,
    body_digest: Hash,
    /// The TLV items as they are written.
    tlvs: Vec<u8>,
}

fn tlv(kind: u16, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + value.len());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&(value.len() as u16).to_le_bytes());
    out.extend_from_slice(value);
    out
}

impl Header {
    /// A header for a record of this journal with this body, in clear text.
    /// The body's length is the caller's to keep within 32 bits.
    fn new(
        record_type: u16,
        seq: u64,
        boot_id: BootId,
        prev_hash: Hash,
        monotonic_ns: u64,
        body: &[u8],
    ) -> Self {
        Header {
            format_version: FORMAT_VERSION,
            record_type,
            assurance_tier: 0,
            time_trust: 0,
            seq,
            boot_id,
            prev_hash,
            monotonic_ns,
            wall_clock_ns: 0,
            key_id: 0,
            body_len: body.len() as u32,
            body_digest: if body.is_empty() {
                [0; 32]
            } else {
                sha256(body)
            },
            tlvs: tlv(ORIGIN_ROLE, ROLE.as_bytes()),
        }
    }

    /// The header as it is written: 156 bytes, then the TLV items.
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(FIXED_HEADER_LEN + self.tlvs.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.format_version.to_le_bytes());
        out.extend_from_slice(&((FIXED_HEADER_LEN + self.tlvs.len()) as u16).to_le_bytes());
        out.extend_from_slice(&self.record_type.to_le_bytes());
        out.push(self.assurance_tier);
        out.push(self.time_trust);
        out.extend_from_slice(&self.seq.to_le_bytes());
        out.extend_from_slice(&self.boot_id);
        out.extend_from_slice(&self.prev_hash);
        out.extend_from_slice(&[0; 32]); // span_id and parent_span_id: not span-scoped
        out.extend_from_slice(&self.monotonic_ns.to_le_bytes());
        out.extend_from_slice(&self.wall_clock_ns.to_le_bytes());
        out.extend_from_slice(&self.key_id.to_le_bytes());
        out.extend_from_slice(&self.body_len.to_le_bytes());
        out.extend_from_slice(&self.body_digest);
        out.extend_from_slice(&self.tlvs);
        out
    }
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    let mut raw = [0; 8];
    raw.copy_from_slice(&bytes[at..at + 8]);
    u64::from_le_bytes(raw)
}

/// One record as found in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub offset: u64,
    pub record_type: u16,
    pub seq: u64,
    pub monotonic_ns: u64,
    pub header: Vec<u8>,
    pub body: Vec<u8>,
}

/// What reading a file found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    /// How many whole records were read.
    pub count: u64,
    /// `seq` of each record whose `prev_hash` is not the hash of the one before.
    pub breaks: Vec<u64>,
    /// `seq` of each record that does not follow the one before by exactly one.
    pub gaps: Vec<u64>,
    /// Defective records, by `seq`, with what is wrong; position 0 for a chain that does not start with `GENESIS`.
    pub violations: Vec<(u64, &'static str)>,
    /// `seq` of records of a version or type this reader does not know. Not a break.
    pub uninterpretable: Vec<u64>,
    /// `seq` of records whose body is not the one the header was written for.
    pub bad_bodies: Vec<u64>,
    /// The hash of the last whole record's header.
    pub head: Option<Hash>,
    /// The `seq` of the first record.
    pub first_seq: Option<u64>,
    /// The `seq` the next record must carry; `None` for an empty file, or when the last one is the largest there is.
    pub next_seq: Option<u64>,
    /// Every `boot_id` in the file.
    pub boot_ids: BTreeSet<BootId>,
    /// Where the file ends in the beginning of one more record: what a crash during a write leaves.
    pub torn_at: Option<u64>,
    /// Where the file stops being records for any other reason. Whole records may lie beyond.
    pub damaged_at: Option<u64>,
    /// How many bytes, from the start, are whole records.
    pub whole_len: u64,
}

impl Report {
    /// Internally consistent as far as it could be read, and nothing more: a
    /// tail cut off between records leaves a file for which this is true.
    pub fn chain_ok(&self) -> bool {
        self.breaks.is_empty()
            && self.gaps.is_empty()
            && self.violations.is_empty()
            && self.damaged_at.is_none()
    }

    /// The whole file was read as records, with nothing after the last one.
    pub fn whole(&self) -> bool {
        self.torn_at.is_none() && self.damaged_at.is_none()
    }
}

fn tlvs_fit(header: &[u8]) -> bool {
    let mut at = FIXED_HEADER_LEN;
    while at < header.len() {
        if at + 4 > header.len() {
            return false;
        }
        at += 4 + usize::from(u16_at(header, at + 2));
    }
    at == header.len()
}

/// Read until the buffer is full or the input ends; gives how much was read.
fn fill(reader: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    let mut have = 0;
    while have < buffer.len() {
        match reader.read(&mut buffer[have..]) {
            Ok(0) => break,
            Ok(n) => have += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(have)
}

/// Looks, in bytes fed to it piece by piece, for the start of the record
/// that would follow a given one: the magic, the version, and that `seq`.
struct NextHeader {
    seq: [u8; 8],
    carry: Vec<u8>,
    found: bool,
}

impl NextHeader {
    const WINDOW: usize = 20;

    fn after(seq: u64) -> Self {
        NextHeader {
            seq: seq.wrapping_add(1).to_le_bytes(),
            carry: Vec::new(),
            found: false,
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        if self.found {
            return;
        }
        self.carry.extend_from_slice(bytes);
        let start = [MAGIC[0], MAGIC[1], MAGIC[2], MAGIC[3], 1, 0];
        self.found = self
            .carry
            .windows(Self::WINDOW)
            .any(|window| window[..6] == start && window[12..20] == self.seq);
        let keep = self.carry.len().min(Self::WINDOW - 1);
        self.carry.drain(..self.carry.len() - keep);
    }
}

/// Whether bytes could be the start of the one record that would come next:
/// what a crash during its write would leave.
fn could_be_next(present: &[u8], expected_seq: Option<u64>, head: Hash) -> bool {
    let n = present.len().min(FIXED_HEADER_LEN);
    present[..n.min(4)] == MAGIC[..n.min(4)]
        && (n < 6 || u16_at(present, 4) == FORMAT_VERSION)
        && (n < 20 || Some(u64_at(present, 12)) == expected_seq)
        && (n < 68 || present[36..68] == head)
}

/// How much of one record is held so that it can be looked at a second
/// time. A record that ends early and is longer than this is damage.
const HELD: usize = 16 << 20;

/// Whether what follows a fixed header is a whole record after all, under a
/// header length other than the one the header gives: its items end
/// somewhere, and what comes after them is the body the header was written
/// for. That is a record with a damaged length, not one cut short.
fn whole_under_another_length(rest: &[u8], digest: &[u8]) -> bool {
    let mut at = 0;
    for _ in 0..64 {
        if at + 4 > rest.len() {
            break;
        }
        at += 4 + usize::from(u16_at(rest, at + 2));
        if at > rest.len() {
            break;
        }
        let body = &rest[at..];
        let whole = if digest == [0; 32] {
            body.is_empty()
        } else {
            sha256(body).as_slice() == digest
        };
        if whole {
            return true;
        }
    }
    false
}

/// The length of every header this journal writes.
const WRITTEN_HEADER_LEN: usize = FIXED_HEADER_LEN + 4 + ROLE.len();

/// Whether bytes are one whole JSON table by their brackets: they begin with
/// `{`, and the bracket that closes it is the last byte. The start of a
/// table cut short is never that.
fn whole_table(bytes: &[u8]) -> bool {
    if bytes.first() != Some(&b'{') {
        return false;
    }
    let (mut depth, mut in_text, mut escaped) = (0_u32, false, false);
    for (at, &byte) in bytes.iter().enumerate() {
        if in_text {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_text = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_text = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at + 1 == bytes.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// Whether nothing but zero bytes is left in the input.
fn only_zeros_left(reader: &mut impl Read) -> io::Result<bool> {
    let mut chunk = [0; 8192];
    loop {
        let got = fill(reader, &mut chunk)?;
        if chunk[..got].iter().any(|&byte| byte != 0) {
            return Ok(false);
        }
        if got < chunk.len() {
            return Ok(true);
        }
    }
}

/// Read records from the start of an input and check them.
///
/// Bodies are read through, checked against their digests, and kept only if
/// `keep` is given. Nothing but the last record's state is held otherwise,
/// so a file of any size can be read.
fn scan(reader: &mut impl Read, mut keep: Option<&mut Vec<Record>>) -> io::Result<Report> {
    let mut report = Report::default();
    let mut prev: Option<Hash> = None;
    let mut at: u64 = 0;
    // A byte read to see whether the input had ended, when it had not.
    let mut ahead: Option<u8> = None;
    loop {
        let mut fixed = [0; FIXED_HEADER_LEN];
        let mut have = 0;
        if let Some(byte) = ahead.take() {
            fixed[0] = byte;
            have = 1;
        }
        have += fill(reader, &mut fixed[have..])?;
        if have == 0 {
            break;
        }
        if fixed[..have].iter().all(|&byte| byte == 0) {
            // Room the file was given for a record whose bytes never arrived
            // is zeros to the end. Zeros with anything after them are damage.
            if only_zeros_left(reader)? {
                report.torn_at = Some(at);
            } else {
                report.damaged_at = Some(at);
            }
            break;
        }
        let expected_seq = if report.count == 0 {
            Some(0)
        } else {
            report.next_seq
        };
        let head = prev.unwrap_or([0; 32]);
        let plausible = could_be_next(&fixed[..have], expected_seq, head);
        // A record whose bytes arrived only in part can have zeros where the
        // rest should be. What is judged then is the part before the zeros.
        let real = have - fixed[..have].iter().rev().take_while(|&&b| b == 0).count();
        let loosely = could_be_next(&fixed[..real], expected_seq, head);
        if have < FIXED_HEADER_LEN {
            if loosely {
                report.torn_at = Some(at);
            } else {
                report.damaged_at = Some(at);
            }
            break;
        }
        let header_len = usize::from(u16_at(&fixed, 6));
        if &fixed[..4] != MAGIC || header_len < FIXED_HEADER_LEN {
            // Not a header — unless it is the start of one, and zeros from there to the end.
            if loosely && real < FIXED_HEADER_LEN && only_zeros_left(reader)? {
                report.torn_at = Some(at);
            } else {
                report.damaged_at = Some(at);
            }
            break;
        }
        let body_len = u64::from(u32_at(&fixed, 120));
        let seq = u64_at(&fixed, 12);

        // The rest of the record. If the input ends inside it, this is a torn
        // tail only if nothing in what follows looks like the record after it:
        // a damaged length in the middle of a file would swallow whole records.
        let mut next = NextHeader::after(seq);
        let mut header = fixed.to_vec();
        header.resize(header_len, 0);
        let got = fill(reader, &mut header[FIXED_HEADER_LEN..])?;
        let mut short = got < header_len - FIXED_HEADER_LEN;
        next.feed(&header[FIXED_HEADER_LEN..]);
        // What follows the fixed header, held in case the record ends early.
        let mut held = header[FIXED_HEADER_LEN..FIXED_HEADER_LEN + got].to_vec();
        // The last byte of the record that was read: zero only where bytes never arrived.
        let mut last = held.last().copied().unwrap_or(fixed[FIXED_HEADER_LEN - 1]);
        let mut hasher = Sha256::new();
        let mut body = Vec::new();
        let mut left = body_len;
        let mut chunk = [0; 8192];
        while !short && left > 0 {
            let want = left.min(chunk.len() as u64) as usize;
            let got = fill(reader, &mut chunk[..want])?;
            hasher.update(&chunk[..got]);
            next.feed(&chunk[..got]);
            last = chunk[..got].last().copied().unwrap_or(last);
            if held.len() <= HELD {
                held.extend_from_slice(&chunk[..got]);
            }
            if keep.is_some() {
                body.extend_from_slice(&chunk[..got]);
            }
            left -= got as u64;
            short = got < want;
        }
        let digest = &fixed[124..156];
        if short {
            // Cut short by a crash, the record is the start of the next one
            // and nothing else: no later record follows in what is there, its
            // header agrees with itself — or ends in zeros that stand for
            // bytes that never arrived — and what is there is not a whole
            // record whose length was damaged, with or without such zeros.
            let arrived = held.len() - held.iter().rev().take_while(|&&b| b == 0).count();
            // What this journal writes has a header of one length and a body
            // that is one JSON table: a record whose body is already a whole
            // table was not cut short.
            let items = WRITTEN_HEADER_LEN - FIXED_HEADER_LEN;
            let ours = !(arrived > items && whole_table(&held[items..arrived]));
            let torn = (plausible || (loosely && last == 0))
                && ours
                && !next.found
                && held.len() <= HELD
                && ((body_len == 0) == (digest == [0; 32]) || last == 0)
                && !whole_under_another_length(&held[..arrived], digest);
            if torn {
                report.torn_at = Some(at);
            } else {
                report.damaged_at = Some(at);
            }
            break;
        }
        drop(held);
        let body_digest = hasher.finalize();
        let bad_body = body_len > 0 && digest != body_digest.as_slice();
        let mut damage_follows = false;
        if loosely && last == 0 && (!plausible || bad_body || !tlvs_fit(&header)) {
            // A record of the right length that is not sound and ends in
            // zeros: if only zeros follow to the end of the input, the rest of
            // it never arrived, and it is a record cut short. No record this
            // journal writes ends in a zero byte.
            let mut skipped = 0_u64;
            let mut one = [0; 1];
            let follows = loop {
                if fill(reader, &mut one)? == 0 {
                    break None;
                }
                if one[0] != 0 {
                    break Some(one[0]);
                }
                skipped += 1;
            };
            match follows {
                None => {
                    report.torn_at = Some(at);
                    break;
                }
                // Another record follows at once: this one stands, with what is wrong in it.
                Some(byte) if skipped == 0 => ahead = Some(byte),
                // Zeros, then something: that is damage after this record.
                Some(_) => damage_follows = true,
            }
        }

        let record_type = u16_at(&header, 8);
        let prev_hash = &header[36..68];
        if report.count == 0 {
            report.first_seq = Some(seq);
            if record_type != GENESIS {
                report
                    .violations
                    .push((0, "the chain does not start with GENESIS"));
            } else if prev_hash != [0; 32] {
                report.violations.push((seq, "GENESIS with a predecessor"));
            }
        } else {
            if record_type == GENESIS {
                report
                    .violations
                    .push((seq, "GENESIS after the first record"));
            }
            if prev.is_some_and(|prev| prev_hash != prev) {
                report.breaks.push(seq);
            }
            // After the largest `seq` there is no next one: whatever follows is a gap.
            if report.next_seq != Some(seq) {
                report.gaps.push(seq);
            }
        }
        report.next_seq = seq.checked_add(1);
        if u16_at(&header, 4) != FORMAT_VERSION || !KNOWN_TYPES.contains(&record_type) {
            report.uninterpretable.push(seq);
        } else {
            let (time_trust, wall_clock, key_id) =
                (header[11], u64_at(&header, 108), u32_at(&header, 116));
            if time_trust > 3 {
                report.violations.push((seq, "time_trust above 3"));
            }
            if time_trust == 0 && wall_clock != 0 {
                report
                    .violations
                    .push((seq, "a wall-clock time with time_trust UNKNOWN"));
            }
            if (body_len == 0) != (digest == [0; 32]) {
                report.violations.push((
                    seq,
                    "body_len and body_digest disagree on whether there is a body",
                ));
            }
            if key_id != 0 && body_len > 0 && body_len < 28 {
                report
                    .violations
                    .push((seq, "an encrypted body too short for its nonce and tag"));
            }
            if !tlvs_fit(&header) {
                report
                    .violations
                    .push((seq, "TLV items do not end at header_len"));
            }
        }
        if bad_body {
            report.bad_bodies.push(seq);
        }
        let mut boot_id = [0; 16];
        boot_id.copy_from_slice(&header[20..36]);
        report.boot_ids.insert(boot_id);
        prev = Some(sha256(&header));
        report.count += 1;
        if let Some(records) = keep.as_deref_mut() {
            let monotonic_ns = u64_at(&header, 100);
            records.push(Record {
                offset: at,
                record_type,
                seq,
                monotonic_ns,
                header,
                body,
            });
        }
        at += header_len as u64 + body_len;
        if damage_follows {
            report.damaged_at = Some(at);
            break;
        }
    }
    report.head = prev;
    report.whole_len = at;
    Ok(report)
}

/// Check the records in these bytes, and give them.
pub fn verify_chain(bytes: &[u8]) -> (Report, Vec<Record>) {
    let mut records = Vec::new();
    let mut input = bytes;
    // Reading from memory does not fail.
    let report = scan(&mut input, Some(&mut records)).unwrap_or_default();
    (report, records)
}

/// Check a file of any size without holding it in memory.
pub fn verify_file(path: impl AsRef<Path>) -> Result<Report, String> {
    let path = path.as_ref();
    let fail = |error: io::Error| format!("{}: cannot read: {error}", path.display());
    let file = File::open(path).map_err(fail)?;
    if !file.metadata().map_err(fail)?.is_file() {
        return Err(format!("{}: not a file", path.display()));
    }
    scan(&mut BufReader::new(file), None).map_err(fail)
}

/// The event a record of this journal holds: its kind and fields.
pub fn event_of(record: &Record) -> Option<(String, Fields)> {
    if record.record_type != EVENT {
        return None;
    }
    let Value::Object(mut body) = serde_json::from_slice(&record.body).ok()? else {
        return None;
    };
    match (body.remove("kind"), body.remove("fields")) {
        (Some(Value::String(kind)), Some(Value::Object(fields))) => Some((kind, fields)),
        _ => None,
    }
}

/// Where records go. A file in use; something that fails on purpose in tests.
trait Store {
    /// Put one whole record down so that it survives a loss of power, or say why not.
    fn put(&mut self, record: &[u8]) -> io::Result<()>;
}

impl Store for File {
    fn put(&mut self, record: &[u8]) -> io::Result<()> {
        // One write at the end, then to disk, before anyone is told the record exists.
        let before = self.seek(SeekFrom::End(0))?;
        let put = self.write_all(record).and_then(|()| self.sync_data());
        if put.is_err() {
            // Whatever part of it reached the file was never reported as
            // written. It is taken back if that can be done; if not, the
            // next opening finds it.
            let _ = self.set_len(before).and_then(|()| self.sync_data());
        }
        put
    }
}

/// Make a new entry in a folder survive a loss of power.
fn sync_folder_of(path: &Path) -> io::Result<()> {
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

/// Take the file for this journal alone, or say that someone else has it.
fn lock(file: &File, path: &Path) -> Result<(), String> {
    file.try_lock()
        .map_err(|_| format!("{}: in use by another journal", path.display()))
}

/// The state of a chain being written.
#[derive(Debug)]
struct Chain {
    boot_id: BootId,
    /// The `seq` of the next record; `None` once the largest has been used.
    seq: Option<u64>,
    count: u64,
    head: Hash,
    /// The last time written, so that time in the file never steps back within an opening.
    last_ns: u64,
    /// How many bytes of the file are records known to be whole.
    whole_len: u64,
    broken: bool,
}

impl Chain {
    fn write(
        &mut self,
        store: &mut impl Store,
        record_type: u16,
        monotonic_ns: u64,
        body: &[u8],
    ) -> Result<(), String> {
        if self.broken {
            return Err("the journal failed earlier; open the file again".into());
        }
        let Some(seq) = self.seq else {
            return Err("the chain has used its last sequence number".into());
        };
        if u32::try_from(body.len()).is_err() {
            return Err("the record's body is too large".into());
        }
        let header = Header::new(
            record_type,
            seq,
            self.boot_id,
            self.head,
            monotonic_ns,
            body,
        )
        .encode();
        let mut record = Vec::with_capacity(header.len() + body.len());
        record.extend_from_slice(&header);
        record.extend_from_slice(body);
        if let Err(error) = store.put(&record) {
            self.broken = true;
            return Err(format!("cannot write: {error}"));
        }
        self.head = sha256(&header);
        self.seq = seq.checked_add(1);
        self.count += 1;
        self.last_ns = monotonic_ns;
        self.whole_len += record.len() as u64;
        Ok(())
    }

    fn event(
        &mut self,
        store: &mut impl Store,
        ts_ns: i64,
        kind: &str,
        fields: Fields,
    ) -> Result<(), String> {
        // Time in the file does not step back within an opening. When the
        // caller's clock does, the record says what the clock read.
        let monotonic_ns = u64::try_from(ts_ns).unwrap_or(0).max(self.last_ns);
        let mut event = json!({"kind": kind, "fields": fields});
        if i128::from(monotonic_ns) != i128::from(ts_ns) {
            event["clock_ns"] = json!(ts_ns);
        }
        let body = serde_json::to_vec(&event).map_err(|error| error.to_string())?;
        self.write(store, EVENT, monotonic_ns, &body)
    }
}

/// A journal that appends PALA-1 records to one file, which it holds locked.
#[derive(Debug)]
pub struct PalaJournal {
    path: PathBuf,
    file: File,
    chain: Chain,
}

impl PalaJournal {
    /// Begin a new journal. The file must not exist, or be empty — as a
    /// crash while one was being made leaves it; it gets a `GENESIS` record.
    ///
    /// `boot_id` must be unique to this opening and not all zero; the caller
    /// draws it from the system's random source.
    pub fn create(path: impl AsRef<Path>, boot_id: BootId) -> Result<Self, String> {
        let path = path.as_ref().to_path_buf();
        if boot_id == [0; 16] {
            return Err("a boot id of all zeros is not an id".into());
        }
        let fail = |what: &str, error: io::Error| format!("{}: {what}: {error}", path.display());
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|error| fail("cannot create", error))?;
        lock(&file, &path)?;
        let there = file
            .metadata()
            .map_err(|error| fail("cannot read", error))?;
        if !there.is_file() || there.len() != 0 {
            return Err(format!(
                "{}: cannot create: there is something in it already",
                path.display()
            ));
        }
        let chain = Chain {
            boot_id,
            seq: Some(0),
            count: 0,
            head: [0; 32],
            last_ns: 0,
            whole_len: 0,
            broken: false,
        };
        let mut journal = PalaJournal { path, file, chain };
        journal.chain.write(&mut journal.file, GENESIS, 0, &[])?;
        // The record is on disk; now make sure the file's name is too.
        sync_folder_of(&journal.path).map_err(|error| {
            format!(
                "{}: cannot make the new file durable: {error}",
                journal.path.display()
            )
        })?;
        Ok(journal)
    }

    /// Continue an existing journal. It is read and checked first, and gets a
    /// `BOOT` record that continues its chain.
    ///
    /// Refused, and left exactly as it is: a file that is missing or empty, in
    /// use, damaged, ending in part of a record, whose chain is not sound or
    /// does not start at `seq` 0, or that already holds this `boot_id`.
    /// Nothing is appended to a history that cannot be trusted.
    /// `set_aside_torn_tail` deals with a record cut short by a crash.
    pub fn open(path: impl AsRef<Path>, boot_id: BootId) -> Result<Self, String> {
        let path = path.as_ref().to_path_buf();
        let fail = |what: &str, error: io::Error| format!("{}: {what}: {error}", path.display());
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|error| fail("cannot open", error))?;
        if !file
            .metadata()
            .map_err(|error| fail("cannot read", error))?
            .is_file()
        {
            return Err(format!("{}: not a file", path.display()));
        }
        lock(&file, &path)?;
        let (report, _) = settle(&mut file, &path, false, 0)?;
        let chain = continued(&report, boot_id, &path)?;
        let mut journal = PalaJournal { path, file, chain };
        journal.chain.write(&mut journal.file, BOOT, 0, &[])?;
        Ok(journal)
    }

    /// Take the file up again after a write to it failed, without letting go
    /// of it: what the failed write left at the end is set aside as a torn
    /// tail, the whole file is read and checked as `open` does, and a `BOOT`
    /// record with a new `boot_id` continues the chain.
    ///
    /// Gives where a torn tail was set aside to, if there was one. On an
    /// error the journal stays failed and the file is as it was, except that
    /// a torn tail may have been set aside.
    pub fn reopen(&mut self, boot_id: BootId) -> Result<Option<PathBuf>, String> {
        self.chain.broken = true; // until the file has been read again, nothing is written
                                  // Everything up to here was written whole by this journal: only what
                                  // lies after it can be what a failed write left.
        let (report, aside) = settle(&mut self.file, &self.path, true, self.chain.whole_len)?;
        let mut chain = continued(&report, boot_id, &self.path)?;
        let written = chain.write(&mut self.file, BOOT, 0, &[]);
        self.chain = chain;
        written
            .map(|()| aside)
            .map_err(|why| format!("{}: {why}", self.path.display()))
    }

    /// The hash of the last record written: the head of the chain.
    pub fn head(&self) -> Hash {
        self.chain.head
    }

    /// How many records the chain holds.
    pub fn len(&self) -> u64 {
        self.chain.count
    }

    pub fn is_empty(&self) -> bool {
        self.chain.count == 0
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Journal for PalaJournal {
    fn append(&mut self, ts_ns: i64, kind: &str, fields: Fields) -> Result<(), String> {
        self.chain
            .event(&mut self.file, ts_ns, kind, fields)
            .map_err(|why| format!("{}: {why}", self.path.display()))
    }
}

/// Read a journal's file from its start and say what is in it. A file that
/// is damaged is refused. One that ends in part of a record is refused too,
/// unless `cut` is given: then that part is set aside and the file read again.
///
/// `known` is how much of the file is known to be whole records: a tail that
/// begins before that is not a tail, and nothing is cut.
fn settle(
    file: &mut File,
    path: &Path,
    cut: bool,
    known: u64,
) -> Result<(Report, Option<PathBuf>), String> {
    let fail = |what: &str, error: io::Error| format!("{}: {what}: {error}", path.display());
    let read = |file: &mut File| {
        file.seek(SeekFrom::Start(0))
            .and_then(|_| scan(&mut BufReader::new(&*file), None))
            .map_err(|error| fail("cannot read", error))
    };
    let report = read(file)?;
    if let Some(at) = report.damaged_at {
        return Err(format!(
            "{}: damaged at byte {at}: what is there is not a record, nor the start of the next one; nothing was changed",
            path.display()
        ));
    }
    let Some(at) = report.torn_at else {
        return Ok((report, None));
    };
    if at < known {
        return Err(format!(
            "{}: damaged at byte {at}: records written whole end at byte {known}; nothing was changed",
            path.display()
        ));
    }
    if !cut {
        return Err(format!(
            "{}: ends in part of a record at byte {at}; set the torn tail aside before opening",
            path.display()
        ));
    }
    let aside = cut_tail(file, path, at)?;
    let report = read(file)?;
    if report.damaged_at.is_some() || report.torn_at.is_some() {
        return Err(format!(
            "{}: still does not end in a whole record",
            path.display()
        ));
    }
    Ok((report, Some(aside)))
}

/// The chain a new opening continues, if what was read can be continued.
fn continued(report: &Report, boot_id: BootId, path: &Path) -> Result<Chain, String> {
    let refuse = |why: String| Err(format!("{}: {why}", path.display()));
    if !report.chain_ok() {
        return refuse(format!(
            "the chain is not sound ({} breaks, {} gaps, {} violations); not appending to it",
            report.breaks.len(),
            report.gaps.len(),
            report.violations.len()
        ));
    }
    if let Some(seq) = report.bad_bodies.first() {
        return refuse(format!(
            "the body of record {seq} is not the one its header was written for"
        ));
    }
    let Some(head) = report.head else {
        return refuse("empty: a journal begins with `create`".into());
    };
    if report.first_seq != Some(0) {
        return refuse(
            "the chain does not start at seq 0; it was not written by this journal".into(),
        );
    }
    if boot_id == [0; 16] || report.boot_ids.contains(&boot_id) {
        return refuse(
            "the boot id is all zeros or already in the file; each opening needs its own".into(),
        );
    }
    Ok(Chain {
        boot_id,
        seq: report.next_seq,
        count: report.count,
        head,
        last_ns: 0,
        whole_len: report.whole_len,
        broken: false,
    })
}

/// Copy what is in the file from `at` on to a file beside it, then cut it off.
fn cut_tail(file: &mut File, path: &Path, at: u64) -> Result<PathBuf, String> {
    let fail = |what: &str, error: io::Error| format!("{}: {what}: {error}", path.display());
    let mut tail = Vec::new();
    file.seek(SeekFrom::Start(at))
        .and_then(|_| file.read_to_end(&mut tail))
        .map_err(|error| fail("cannot read", error))?;

    // Keep the tail beside the journal. An earlier, interrupted run may have
    // left the same bytes there already; anything else there is not touched.
    let mut number = 0;
    let aside = loop {
        let mut name = path.as_os_str().to_owned();
        name.push(if number == 0 {
            format!(".torn-at-{at}")
        } else {
            format!(".torn-at-{at}.{number}")
        });
        let aside = PathBuf::from(name);
        let bad = |what: &str, error: io::Error| format!("{}: {what}: {error}", aside.display());
        match OpenOptions::new().write(true).create_new(true).open(&aside) {
            Ok(mut copy) => {
                copy.write_all(&tail)
                    .and_then(|()| copy.sync_all())
                    .map_err(|error| bad("cannot write", error))?;
                break aside;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if std::fs::read(&aside).map_err(|error| bad("cannot read", error))? == tail {
                    // The run that left it may not have got it to disk.
                    OpenOptions::new()
                        .write(true)
                        .open(&aside)
                        .and_then(|copy| copy.sync_all())
                        .map_err(|error| bad("cannot make durable", error))?;
                    break aside;
                }
                number += 1;
            }
            Err(error) => return Err(bad("cannot create", error)),
        }
    };
    sync_folder_of(&aside)
        .map_err(|error| format!("{}: cannot make durable: {error}", aside.display()))?;
    // Only now, with the copy safe, is the journal cut.
    file.set_len(at)
        .and_then(|()| file.sync_all())
        .map_err(|error| fail("cannot cut", error))?;
    Ok(aside)
}

/// Deal with a record cut short by a crash: copy the bytes after the last
/// whole record to a file beside the journal, then cut them off the journal.
///
/// Only what a crash during the write of the next record would leave counts
/// as a torn tail: the beginning of that record, or room for it that holds
/// only zeros. Such a record was never reported as written, so nothing
/// acted on it, and what is removed is kept beside the journal all the same.
/// A file damaged in any other way is refused and left as it is: cutting
/// there could remove records that were written and acted on.
///
/// Gives the path the bytes were set aside to, or `None` if the file ends in
/// a whole record and nothing was done. Safe to run again after a crash
/// part-way through.
pub fn set_aside_torn_tail(path: impl AsRef<Path>) -> Result<Option<PathBuf>, String> {
    let path = path.as_ref();
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|error| format!("{}: cannot open: {error}", path.display()))?;
    lock(&file, path)?;
    settle(&mut file, path, true, 0).map(|(_, aside)| aside)
}

#[cfg(test)]
mod tests;
