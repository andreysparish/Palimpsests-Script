//! Finding by meaning: the program that says where a text lies among
//! other texts, what it says kept beside the collections, and how what
//! is near a question is put together with what has its words.
//!
//! A search by words finds a question's words and nothing else: a
//! question in other words than the text's finds nothing. A run may be
//! given an embedder: a program of the user's own, which the run starts
//! as it starts a converter, confined, with no network, held to limits
//! and to a time, and which for each text it is given writes a row of
//! numbers (a vector). Texts that say alike get rows that lie alike. The
//! run has no model in it and fetches none: which model answers is the
//! user's to say, by the program they name.
//!
//! ```text
//! <program> [<argument> …] passage|query <texts> <vectors>
//! ```
//!
//! `<texts>` is a file in UTF-8 with one text on each line, written as a
//! JSON string. `<vectors>` is the file the program makes: for each text
//! in its order, as many numbers as the run says the embedder gives
//! (`dims`), each four bytes, a float with the low byte first, and
//! nothing else. `passage` or `query` says which the texts are: some
//! models are asked differently for the two. The program ends with 0.
//! One that fails, takes too long, or writes a file that is not exactly
//! so long, or a number that is no number, or a row of nothing but
//! zeros, has not answered.
//!
//! When a run begins, every passage of its collections is given to the
//! embedder, some hundreds at a time, whatever documents they are of. What it answers is kept in the
//! directory the run names (`index`), a file for each document, named by
//! the document's digest, under the embedder's name and how many numbers
//! it gives: a document that was answered for before is not asked about
//! again; nor is one asked about by another program, or the same one
//! started with other words, taken for this one's (a model changed
//! under the same file's name is not seen: its answers are removed by
//! hand). The files are made from the collections and can be removed;
//! they are kept from the actors as the collections are, and the
//! directory is one run's at a time. A run does not begin with an
//! embedder that does not answer.
//!
//! When an actor asks, its question goes to the embedder too (the actor
//! is not served meanwhile, nor any other). The passages nearest the
//! question and those that have its words are put together by their
//! places in the two orders (reciprocal rank fusion): a passage high in
//! both comes first, and one that only one of them finds is found. A
//! passage counts as near a question only if it is more alike it than
//! the run says (`at_least`, from 0 to 1; 0 if it says nothing): how
//! alike texts with nothing in common are differs from model to model,
//! and with too low a number every question finds something. If
//! the embedder does not answer for a question, the search is by words
//! alone, and the run says so; after three questions one after another
//! that it did not answer for, it is not asked again in that run.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::broker::Spawn;

/// The name the watchdog knows an embedder's process by: no actor has it.
pub const EMBEDDING: &str = "@embed";
/// How long an embedder is given for one lot of texts unless the run says otherwise, and the
/// bounds of what it can say.
const WAIT: Duration = Duration::from_secs(120);
const WAITS: std::ops::RangeInclusive<u64> = 100..=3_600_000;
/// How many numbers an embedder may give for a text.
pub const DIMS_AT_MOST: u64 = 4096;
/// How many texts are given to it at once.
pub const AT_ONCE: usize = 256;
/// How many bytes of numbers a run keeps for all its collections.
pub const KEPT_AT_MOST: u64 = 1 << 30;
/// How many files and directories an earlier run's embedder may have left, to be cleared away.
const LEFT_AT_MOST: u64 = 1_000_000;
/// What a file of kept answers begins with.
const MAGIC: &[u8; 4] = b"PSV1";
/// The number that is added to a passage's place in an order before it is turned over (RRF).
const FUSE: f64 = 60.0;

/// Which the texts are that an embedder is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Passage,
    Query,
}

/// What starts a program for the run and waits for it: the code it ended with, or `None` if it
/// had to be ended.
pub type Runs<'a> = &'a mut dyn FnMut(&Spawn, Duration) -> Result<Option<i32>, String>;

/// The program that says where texts lie, as a run names it.
#[derive(Debug, Clone, PartialEq)]
pub struct Embedder {
    /// What its answers are kept under: the model's name, as the user calls it.
    pub name: String,
    /// How many numbers it gives for a text.
    pub dims: usize,
    program: PathBuf,
    args: Vec<OsString>,
    wait: Duration,
    reads: Vec<PathBuf>,
    limits: pscript_confine::Limits,
    confined: bool,
    /// Where its answers are kept, and where it is given its texts.
    pub index: PathBuf,
    /// How alike a question a passage is at the least, to count as near it.
    pub at_least: f64,
}

/// A name answers are kept under: a directory's name on every system.
fn is_name(name: &str) -> bool {
    crate::policy::search::is_collection(name)
}

impl Embedder {
    /// Read `"embedder"` of a run's description: a table with `name`, `dims`, `program` and
    /// `index`, and if wanted `args`, `wait_ms`, `reads` and `limits`. `program` finds a program
    /// by its name as an actor's is found, and `placed` a path.
    pub fn read(
        given: &Value,
        confined: bool,
        program: &dyn Fn(&str) -> Result<PathBuf, String>,
        placed: &dyn Fn(&str) -> PathBuf,
    ) -> Result<Embedder, String> {
        let what = "the embedder";
        let keys = [
            "name", "dims", "program", "index", "args", "wait_ms", "reads", "limits", "at_least",
        ];
        let table = given
            .as_object()
            .filter(|table| table.keys().all(|key| keys.contains(&key.as_str())))
            .ok_or_else(|| {
                format!("{what} must be a table of name, dims, program, index, args, wait_ms, reads, limits and at_least")
            })?;
        let text = |key: &str| {
            table
                .get(key)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty() && !text.contains('\0'))
                .ok_or_else(|| format!("{what} needs {key:?}, as text"))
        };
        let texts = |key: &str| -> Result<Vec<&str>, String> {
            match table.get(key) {
                None => Ok(Vec::new()),
                Some(list) => list
                    .as_array()
                    .and_then(|list| list.iter().map(Value::as_str).collect())
                    .filter(|list: &Vec<&str>| list.iter().all(|text| !text.contains('\0')))
                    .ok_or_else(|| format!("{what}: {key:?} must be a list of texts")),
            }
        };
        let name = text("name")?;
        if !is_name(name) {
            return Err(format!(
                "{what}: \"name\" is what its answers are kept under: 1 to 64 of a-z, 0-9 and . _ -, as a collection's name is"
            ));
        }
        let dims = table
            .get("dims")
            .and_then(Value::as_u64)
            .filter(|dims| (1..=DIMS_AT_MOST).contains(dims))
            .ok_or_else(|| {
                format!(
                    "{what}: \"dims\" is how many numbers it gives for a text: 1 to {DIMS_AT_MOST}"
                )
            })?;
        let wait = match table.get("wait_ms") {
            None => WAIT,
            Some(wait) => wait
                .as_u64()
                .filter(|wait| WAITS.contains(wait))
                .map(Duration::from_millis)
                .ok_or_else(|| {
                    format!(
                        "{what}: \"wait_ms\" must be a whole number from {} to {}",
                        WAITS.start(),
                        WAITS.end()
                    )
                })?,
        };
        let reads = texts("reads")?
            .into_iter()
            .map(|path| {
                if path.is_empty() {
                    return Err(format!(
                        "{what}: \"reads\" names places, and this names none"
                    ));
                }
                let path = placed(path);
                path.canonicalize()
                    .map_err(|_| format!("{what}: \"reads\": {} is not there", path.display()))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let at_least = match table.get("at_least") {
            None => 0.0,
            Some(number) => number
                .as_f64()
                .filter(|number| (0.0..=1.0).contains(number))
                .ok_or_else(|| format!("{what}: \"at_least\" is a number from 0 to 1"))?,
        };
        // The most it writes at once: a row for each text.
        let makes = (AT_ONCE as u64) * dims * 4;
        Ok(Embedder {
            name: name.to_string(),
            dims: dims as usize,
            program: program(text("program")?).map_err(|why| format!("{what}: {why}"))?,
            args: texts("args")?.into_iter().map(OsString::from).collect(),
            wait,
            reads,
            // Held to limits whatever the run says: it is given what actors ask.
            limits: crate::limits::read(
                what,
                table.get("limits"),
                crate::limits::of_a_converter(wait, makes),
            )?,
            confined,
            index: placed(text("index")?),
            at_least,
        })
    }

    pub fn program(&self) -> &PathBuf {
        &self.program
    }

    pub fn reads(&self) -> impl Iterator<Item = &PathBuf> {
        self.reads.iter()
    }

    pub fn limits(&self) -> (String, pscript_confine::Limits) {
        ("the embedder".to_string(), self.limits)
    }

    /// What is said of it where a run says what it does.
    pub fn told(&self) -> String {
        format!(
            "embedder: {} ({} numbers a text), its answers kept in {}; {}",
            self.name,
            self.dims,
            self.index.display(),
            match (self.confined, self.reads.len()) {
                (false, _) => "NOT confined".to_string(),
                (true, 0) => "confined to the texts it is given and the file it writes".to_string(),
                (true, _) => format!(
                    "confined to the texts it is given, the file it writes, and to read {}",
                    self.reads
                        .iter()
                        .map(|path| path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        )
    }

    /// Where the answers for the documents are kept: under its name, how many numbers it gives,
    /// and a mark of the program and the words it is started with, so that what another model
    /// said under the same name is not taken for this one's.
    fn kept(&self) -> PathBuf {
        let mut how = Sha256::new();
        // The program by where it really is: the same one named another way is the same one.
        let program = self.program.canonicalize();
        let program = program.as_ref().unwrap_or(&self.program);
        how.update(program.as_os_str().as_encoded_bytes());
        for arg in &self.args {
            how.update([0]);
            how.update(arg.as_encoded_bytes());
        }
        let how = crate::canon::hex(&how.finalize()[..4]);
        self.index
            .join(format!("{}-{}-{how}", self.name, self.dims))
    }

    /// Before the first asking of a run: the place its answers are kept in is taken for this run
    /// alone, and what an earlier run's embedder left in its places of work is cleared away. A
    /// run does not begin where another run is at work, or over what cannot be cleared. What is
    /// given back is held for as long as the run goes on.
    pub fn begin(&self, beat: &mut dyn FnMut()) -> Result<fs::File, String> {
        let failed = |why: &dyn std::fmt::Display| {
            format!(
                "where the embedder's answers are kept, {}: {why}",
                self.index.display()
            )
        };
        fs::create_dir_all(&self.index).map_err(|error| failed(&error))?;
        let lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.index.join("lock"))
            .map_err(|error| failed(&error))?;
        if lock.try_lock().is_err() {
            return Err(failed(&"in use by another run"));
        }
        let work = self.index.join("work");
        if crate::store::cleared(&work, LEFT_AT_MOST, beat) {
            return Ok(lock);
        }
        Err(format!(
            "what an embedder left in {} could not be cleared away: it is removed by hand",
            work.display()
        ))
    }

    /// Have the program answer for these texts: a row for each, made of length one. `beat` is
    /// called while files are read, written and cleared.
    pub fn embed(
        &self,
        texts: &[&str],
        kind: Kind,
        run: Runs,
        beat: &mut dyn FnMut(),
    ) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        // A place for this one asking, made for it and cleared after it; named as it really is,
        // which is how a process is confined to it.
        let index = crate::place::really(&self.index);
        let place = index.join("work").join(crate::store::once());
        let (reads, writes) = (place.join("in"), place.join("out"));
        let made = fs::create_dir_all(&reads).and_then(|()| fs::create_dir_all(&writes));
        let answered = made
            .map_err(|error| format!("its place could not be made ({error})"))
            .and_then(|()| self.embed_at(texts, kind, run, (&reads, &writes), beat));
        if !crate::store::cleared(&place, 10_000, beat) {
            return Err(format!(
                "what it left could not all be cleared away: {}",
                place.display()
            ));
        }
        answered
    }

    fn embed_at(
        &self,
        texts: &[&str],
        kind: Kind,
        run: Runs,
        (reads, writes): (&Path, &Path),
        beat: &mut dyn FnMut(),
    ) -> Result<Vec<Vec<f32>>, String> {
        let (from, to) = (reads.join("texts"), writes.join("vectors"));
        let mut lines = String::new();
        for text in texts {
            lines.push_str(&line(text));
            lines.push('\n');
        }
        fs::File::create_new(&from)
            .and_then(|mut file| file.write_all(lines.as_bytes()))
            .map_err(|error| format!("its texts could not be written ({error})"))?;
        let mut args = self.args.clone();
        args.push(OsString::from(match kind {
            Kind::Passage => "passage",
            Kind::Query => "query",
        }));
        args.extend([from.into_os_string(), to.clone().into_os_string()]);
        let mut may_read = vec![reads.to_path_buf()];
        may_read.extend(self.reads.iter().cloned());
        let spawn = Spawn {
            actor: EMBEDDING.into(),
            program: self.program.clone(),
            args,
            env: Vec::new(),
            dir: Some(writes.to_path_buf()),
            confine: self.confined.then(|| pscript_confine::Spec {
                reads: may_read,
                writes: vec![writes.to_path_buf()],
                apart: EMBEDDING.into(),
            }),
            limits: self.limits,
        };
        match run(&spawn, self.wait)? {
            Some(0) => {}
            // What the launcher ends with when it is the launcher that failed.
            Some(124) => return Err("it could not be confined or limited".into()),
            Some(125 | 126) => return Err("it could not be started".into()),
            Some(code) => return Err(format!("it failed (it ended with {code})")),
            None => return Err("it took too long".into()),
        }
        let want = texts.len() * self.dims * 4;
        match read_rows(&to, 0, texts.len(), self.dims, beat) {
            Read::Rows(_, rows) => Ok(rows),
            Read::NotSoLong => Err(format!(
                "it did not write {want} bytes of numbers, {} for each of {} text(s)",
                self.dims * 4,
                texts.len()
            )),
            Read::NoNumbers => {
                Err("it wrote what is no number, or nothing but zeros for a text".to_string())
            }
        }
    }

    /// The rows kept for a document, if they are kept and are for these passages: as many, each
    /// beginning where a passage begins.
    pub(crate) fn kept_for(
        &self,
        digest: &str,
        ats: &[u64],
        beat: &mut dyn FnMut(),
    ) -> Option<Vec<Vec<f32>>> {
        let file = self.kept().join(format!("{digest}.vec"));
        let Read::Rows(head, rows) =
            read_rows(&file, 12 + ats.len() * 8, ats.len(), self.dims, beat)
        else {
            return None;
        };
        let number =
            |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let same = head[..4] == MAGIC[..]
            && number(4) as usize == self.dims
            && number(8) as usize == ats.len()
            && ats
                .iter()
                .enumerate()
                .all(|(n, at)| head[12 + n * 8..20 + n * 8] == at.to_le_bytes());
        same.then_some(rows)
    }

    /// Keep the rows answered for a document. One that cannot be kept is asked about again by the
    /// next run, and that is all.
    pub(crate) fn keep(
        &self,
        digest: &str,
        ats: &[u64],
        rows: &[Vec<f32>],
        beat: &mut dyn FnMut(),
    ) -> std::io::Result<()> {
        let dir = self.kept();
        fs::create_dir_all(&dir)?;
        let mut head = Vec::with_capacity(12 + ats.len() * 8);
        head.extend_from_slice(MAGIC);
        head.extend_from_slice(&(self.dims as u32).to_le_bytes());
        head.extend_from_slice(&(ats.len() as u32).to_le_bytes());
        for at in ats {
            head.extend_from_slice(&at.to_le_bytes());
        }
        // Written whole under a name of its own and then given its name: never half a file. A
        // long one is written a part at a time, the run saying that it is alive between.
        let new = dir.join(format!("{digest}.{}.new", crate::store::once()));
        let mut write = || -> std::io::Result<()> {
            let mut file = fs::File::create_new(&new)?;
            file.write_all(&head)?;
            for some in rows.chunks(rows_at_once(self.dims)) {
                let bytes: Vec<u8> = (some.iter().flatten())
                    .flat_map(|number| number.to_le_bytes())
                    .collect();
                file.write_all(&bytes)?;
                // Put on the disk a part at a time, so that no one putting is long.
                if rows.len() > rows_at_once(self.dims) {
                    file.sync_data()?;
                }
                beat();
            }
            file.sync_all()?;
            fs::rename(&new, dir.join(format!("{digest}.vec")))
        };
        let written = write();
        if written.is_err() {
            let _ = fs::remove_file(&new);
        }
        written
    }
}

/// A text as a line of the file an embedder is given: a JSON string, with nothing in it that
/// any reader takes for the end of a line.
fn line(text: &str) -> String {
    Value::from(text)
        .to_string()
        .replace('\u{85}', "\\u0085")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// How many rows are read or written at once: about a mebibyte of them, and one at the least.
fn rows_at_once(dims: usize) -> usize {
    ((1 << 20) / (dims * 4)).max(1)
}

/// What reading a file of rows came to.
enum Read {
    /// What stands before the rows, and the rows, each made of length one.
    Rows(Vec<u8>, Vec<Vec<f32>>),
    /// It is not a file itself, or not exactly as long as so many rows are.
    NotSoLong,
    /// One of its numbers is no number, or a row is nothing but zeros.
    NoNumbers,
}

/// Read a file that holds `head` bytes and then so many rows: only a file itself, not a link,
/// the one that was looked at, and exactly so long. It is read a part at a time, and `beat` is
/// called between.
fn read_rows(path: &Path, head: usize, count: usize, dims: usize, beat: &mut dyn FnMut()) -> Read {
    use std::io::Read as _;
    let want = (head + count * dims * 4) as u64;
    let opened = || -> Option<fs::File> {
        let named = fs::symlink_metadata(path).ok()?;
        if !named.is_file() || named.len() != want {
            return None;
        }
        let file = fs::File::open(path).ok()?;
        let opened = file.metadata().ok()?;
        #[cfg(unix)]
        let same = {
            use std::os::unix::fs::MetadataExt;
            (named.dev(), named.ino()) == (opened.dev(), opened.ino())
        };
        #[cfg(not(unix))]
        let same = true;
        (opened.is_file() && opened.len() == want && same).then_some(file)
    };
    let Some(mut file) = opened() else {
        return Read::NotSoLong;
    };
    let mut before = vec![0; head];
    if file.read_exact(&mut before).is_err() {
        return Read::NotSoLong;
    }
    let mut rows = Vec::with_capacity(count);
    let mut bytes = vec![0; rows_at_once(dims) * dims * 4];
    while rows.len() < count {
        let some = (count - rows.len()).min(rows_at_once(dims));
        let part = &mut bytes[..some * dims * 4];
        if file.read_exact(part).is_err() {
            return Read::NotSoLong;
        }
        for row in part.chunks_exact(dims * 4) {
            let (fours, _) = row.as_chunks::<4>();
            let row = fours.iter().map(|four| f32::from_le_bytes(*four));
            match unit(row.collect()) {
                Some(row) => rows.push(row),
                None => return Read::NoNumbers,
            }
        }
        beat();
    }
    // Nothing after the last row: it did not grow while it was read.
    match file.read(&mut [0]) {
        Ok(0) => Read::Rows(before, rows),
        _ => Read::NotSoLong,
    }
}

/// A row made of length one, so that how alike two are is the sum of their numbers multiplied.
fn unit(row: Vec<f32>) -> Option<Vec<f32>> {
    let long = row
        .iter()
        .map(|x| f64::from(*x).powi(2))
        .sum::<f64>()
        .sqrt();
    if !long.is_finite() || long <= 0.0 || row.iter().any(|x| !x.is_finite()) {
        return None;
    }
    Some(row.iter().map(|x| (f64::from(*x) / long) as f32).collect())
}

/// How alike two rows of length one are: 1 for the same, 0 for nothing in common.
pub fn alike(one: &[f32], other: &[f32]) -> f64 {
    one.iter()
        .zip(other)
        .map(|(a, b)| f64::from(*a) * f64::from(*b))
        .sum()
}

/// Two orders made one. Each is of the same things, named by numbers, the best first; a thing is
/// the better for standing high in either, and best for standing high in both. Gives each thing
/// with how good it is, by their numbers: which of two as good comes first is the caller's to say.
pub fn fused(orders: [&[u32]; 2]) -> Vec<(u32, f64)> {
    let mut scores: std::collections::BTreeMap<u32, f64> = Default::default();
    for order in orders {
        for (place, thing) in order.iter().enumerate() {
            *scores.entry(*thing).or_default() += 1.0 / (FUSE + place as f64 + 1.0);
        }
    }
    scores.into_iter().collect()
}

/// For tests here and of the search: an embedder with no program, and what stands in for one.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// An embedder that keeps its answers in `index` and gives so many numbers.
    pub(crate) fn embedder(index: &Path, dims: usize) -> Embedder {
        Embedder {
            name: "test".into(),
            dims,
            program: PathBuf::from("no-such-program"),
            args: vec!["--model".into(), "m".into()],
            wait: Duration::from_secs(1),
            reads: Vec::new(),
            limits: Default::default(),
            confined: false,
            index: index.to_path_buf(),
            at_least: 0.0,
        }
    }

    /// What stands in for the program: for each text a row whose first number is how many
    /// letters the text has and whose second is 1. It writes down what it was started with.
    pub(crate) fn answers(
        dims: usize,
        started: &mut Vec<(String, Vec<String>)>,
    ) -> impl FnMut(&Spawn, Duration) -> Result<Option<i32>, String> + '_ {
        move |spawn: &Spawn, _| {
            let words: Vec<String> = (spawn.args.iter())
                .map(|word| word.to_string_lossy().into_owned())
                .collect();
            let [.., kind, texts, vectors] = words.as_slice() else {
                return Err("started with too few words".into());
            };
            let texts: Vec<String> = (fs::read_to_string(texts).unwrap().lines())
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            let mut bytes = Vec::new();
            for text in &texts {
                let mut row = vec![0f32; dims];
                row[0] = text.chars().count() as f32;
                row[1] = 1.0;
                bytes.extend(row.iter().flat_map(|x| x.to_le_bytes()));
            }
            fs::write(vectors, bytes).unwrap();
            started.push((kind.clone(), texts));
            Ok(Some(0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_program_is_given_its_texts_in_a_place_made_for_the_asking_and_cleared_after() {
        let dir = place("asked");
        let embedder = testing::embedder(&dir, 2);
        let mut started = Vec::new();
        let mut seen = Vec::new();
        let mut run = |spawn: &Spawn, wait: Duration| {
            seen.push(spawn.clone());
            testing::answers(2, &mut started)(spawn, wait)
        };
        let rows = embedder
            .embed(&["abc", "a\nb"], Kind::Query, &mut run, &mut || ())
            .unwrap();
        // Rows of length one: (3, 1) and (3, 1) made so.
        assert_eq!(rows.len(), 2);
        assert!((f64::from(rows[0][0]) - 3.0 / 10f64.sqrt()).abs() < 1e-6);
        assert_eq!(rows[0], rows[1]);
        assert_eq!(
            started,
            [(
                "query".to_string(),
                vec!["abc".to_string(), "a\nb".to_string()]
            )]
        );
        // Started with its own words, then which the texts are, then the two files; in the place
        // it writes, with nothing else to read or write; and the place is gone.
        let spawn = &seen[0];
        assert_eq!(spawn.actor, EMBEDDING);
        assert_eq!(spawn.args.len(), 5);
        assert_eq!(
            (&spawn.args[0], &spawn.args[2]),
            (&OsString::from("--model"), &OsString::from("query"))
        );
        let (texts, vectors) = (PathBuf::from(&spawn.args[3]), PathBuf::from(&spawn.args[4]));
        assert_eq!(texts.file_name().unwrap(), "texts");
        assert_eq!(vectors.parent(), spawn.dir.as_deref());
        assert_ne!(texts.parent(), vectors.parent());
        let work = crate::place::really(&dir).join("work");
        assert!(texts.starts_with(&work) && vectors.starts_with(&work));
        assert!(spawn.confine.is_none() && spawn.env.is_empty());
        assert_eq!(fs::read_dir(dir.join("work")).unwrap().count(), 0);
        // Confined: to read the place of its texts and what the run lets it, to write its own place.
        let mut confined = testing::embedder(&dir, 2);
        confined.confined = true;
        confined.reads = vec![PathBuf::from("/models")];
        let mut seen = Vec::new();
        let mut run = |spawn: &Spawn, _: Duration| {
            seen.push(spawn.clone());
            Ok(Some(3))
        };
        let failed = confined.embed(&["x"], Kind::Passage, &mut run, &mut || ());
        assert_eq!(failed, Err("it failed (it ended with 3)".to_string()));
        let spec = seen[0].confine.as_ref().unwrap();
        let texts = PathBuf::from(&seen[0].args[3]);
        assert_eq!(seen[0].args[2], "passage");
        assert_eq!(
            spec.reads,
            [
                texts.parent().unwrap().to_path_buf(),
                PathBuf::from("/models")
            ]
        );
        assert_eq!(spec.writes, [seen[0].dir.clone().unwrap()]);
        assert_eq!(spec.apart, EMBEDDING);
        // How it ended says what is said of it; and no texts are no asking.
        for (ended, why) in [
            (Ok(Some(124)), "it could not be confined or limited"),
            (Ok(Some(125)), "it could not be started"),
            (Ok(Some(126)), "it could not be started"),
            (Ok(None), "it took too long"),
            (Err("no launcher".to_string()), "no launcher"),
            (
                Ok(Some(0)),
                "it did not write 8 bytes of numbers, 8 for each of 1 text(s)",
            ),
        ] {
            let mut run = |_: &Spawn, _: Duration| ended.clone();
            let failed = embedder.embed(&["x"], Kind::Passage, &mut run, &mut || ());
            assert_eq!(failed, Err(why.to_string()));
        }
        let mut never = |_: &Spawn, _: Duration| -> Result<Option<i32>, String> {
            panic!("started for no texts")
        };
        assert_eq!(
            embedder.embed(&[], Kind::Passage, &mut never, &mut || ()),
            Ok(vec![])
        );
        assert_eq!(fs::read_dir(dir.join("work")).unwrap().count(), 0);
        // What an earlier run left is cleared as a run begins; nothing there is nothing to clear.
        fs::create_dir_all(dir.join("work").join("old").join("out")).unwrap();
        fs::write(dir.join("work").join("old").join("out").join("left"), "x").unwrap();
        let held = embedder.begin(&mut || ()).unwrap();
        assert!(!dir.join("work").exists());
        // The place is this run's alone while what was given back is held, and another's after.
        let other = embedder.begin(&mut || ()).unwrap_err();
        assert!(other.ends_with(": in use by another run"), "{other}");
        drop(held);
        assert!(embedder.begin(&mut || ()).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_was_answered_for_a_document_is_kept_for_those_passages_of_that_embedder() {
        let dir = place("kept");
        let embedder = testing::embedder(&dir, 2);
        let rows = vec![vec![0.6f32, 0.8], vec![1.0, 0.0]];
        let (digest, ats) = ("ab".repeat(32), [0u64, 700]);
        assert_eq!(embedder.kept_for(&digest, &ats, &mut || ()), None);
        embedder.keep(&digest, &ats, &rows, &mut || ()).unwrap();
        assert_eq!(
            embedder.kept_for(&digest, &ats, &mut || ()),
            Some(rows.clone())
        );
        // Under its name, how many numbers it gives, and a mark of how it is started; one file.
        let under: Vec<PathBuf> = (fs::read_dir(&dir).unwrap())
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(under.len(), 1);
        let name = under[0].file_name().unwrap().to_str().unwrap().to_string();
        assert!(
            name.starts_with("test-2-") && name.len() == "test-2-".len() + 8,
            "{name}"
        );
        let file = under[0].join(format!("{digest}.vec"));
        assert_eq!(fs::read_dir(&under[0]).unwrap().count(), 1);
        let whole = fs::read(&file).unwrap();
        assert_eq!(whole.len(), 12 + 2 * 8 + 2 * 2 * 4);
        assert_eq!(
            whole[..12],
            [b'P', b'S', b'V', b'1', 2, 0, 0, 0, 2, 0, 0, 0]
        );
        // Not for other passages: more, fewer, or beginning elsewhere; nor another document.
        assert_eq!(embedder.kept_for(&digest, &[0, 700, 900], &mut || ()), None);
        assert_eq!(embedder.kept_for(&digest, &[0], &mut || ()), None);
        assert_eq!(embedder.kept_for(&digest, &[0, 701], &mut || ()), None);
        assert_eq!(embedder.kept_for(&digest, &[1, 700], &mut || ()), None);
        assert_eq!(embedder.kept_for(&"cd".repeat(32), &ats, &mut || ()), None);
        // Not a file that begins otherwise, or says other numbers of itself, though it is as long.
        for (at, byte) in [(0, b'Q'), (4, 3), (8, 1), (12, 1), (20, 1)] {
            let mut other = whole.clone();
            other[at] = byte;
            fs::write(&file, &other).unwrap();
            assert_eq!(
                embedder.kept_for(&digest, &ats, &mut || ()),
                None,
                "byte {at}"
            );
        }
        // A file as long for another shape: one passage of four numbers has the length of two of two
        // less a place; and rows that are no numbers are not kept ones.
        let mut zeros = whole.clone();
        zeros[28..36].fill(0);
        fs::write(&file, &zeros).unwrap();
        assert_eq!(embedder.kept_for(&digest, &ats, &mut || ()), None);
        fs::write(&file, &whole).unwrap();
        assert_eq!(
            embedder.kept_for(&digest, &ats, &mut || ()),
            Some(rows.clone())
        );
        // Another embedder's answers are kept apart: other numbers, another name, other words.
        let mut other = testing::embedder(&dir, 2);
        other.args = vec!["--model".into(), "n".into()];
        assert_eq!(other.kept_for(&digest, &ats, &mut || ()), None);
        other.args = vec!["--modelm".into()];
        assert_ne!(other.kept(), embedder.kept());
        let mut other = testing::embedder(&dir, 2);
        other.program = PathBuf::from("another-program");
        assert_ne!(other.kept(), embedder.kept());
        other = testing::embedder(&dir, 2);
        other.name = "other".into();
        assert_ne!(other.kept(), embedder.kept());
        assert_ne!(testing::embedder(&dir, 4).kept(), embedder.kept());
        assert_eq!(testing::embedder(&dir, 2).kept(), embedder.kept());
        // The same program named another way is the same one.
        fs::create_dir_all(dir.join("bin").join("more")).unwrap();
        fs::write(dir.join("bin").join("embed"), "").unwrap();
        let (mut one, mut same) = (testing::embedder(&dir, 2), testing::embedder(&dir, 2));
        one.program = dir.join("bin").join("embed");
        same.program = dir.join("bin").join("more").join("..").join("embed");
        assert_eq!(one.kept(), same.kept());
        assert_ne!(one.kept(), embedder.kept());
        // Many rows are written a part at a time, with the run saying that it is alive between.
        let many = vec![vec![1.0f32, 0.0]; rows_at_once(2) + 1];
        let ats: Vec<u64> = (0..many.len() as u64).collect();
        let mut beats = 0;
        embedder
            .keep(&"ef".repeat(32), &ats, &many, &mut || beats += 1)
            .unwrap();
        assert_eq!(beats, 2);
        assert_eq!(
            embedder
                .kept_for(&"ef".repeat(32), &ats, &mut || ())
                .unwrap()
                .len(),
            many.len()
        );
        // Nothing is left beside what is kept.
        assert_eq!(fs::read_dir(&under[0]).unwrap().count(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_embedder_is_read_as_it_is_described() {
        let read = |given: Value| {
            let program = |name: &str| Ok(PathBuf::from("/bin").join(name));
            let placed = |path: &str| PathBuf::from("/run").join(path);
            Embedder::read(&given, true, &program, &placed)
        };
        let least = json!({"name": "m", "dims": 1, "program": "embed", "index": "index"});
        let read_least = read(least.clone()).unwrap();
        assert_eq!(
            (
                read_least.name.as_str(),
                read_least.dims,
                read_least.at_least
            ),
            ("m", 1, 0.0)
        );
        assert_eq!(read_least.program, PathBuf::from("/bin/embed"));
        assert_eq!(read_least.index, PathBuf::from("/run/index"));
        assert_eq!(read_least.wait, WAIT);
        assert!(read_least.confined && read_least.args.is_empty() && read_least.reads.is_empty());
        let with = |key: &str, value: Value| {
            let mut given = least.clone();
            given[key] = value;
            read(given)
        };
        // The most and the least of each number are taken, and one more or less is not.
        assert_eq!(with("dims", json!(4096)).unwrap().dims, 4096);
        assert!(with("dims", json!(4097)).is_err() && with("dims", json!(0)).is_err());
        assert!(with("dims", json!(1.5)).is_err() && with("dims", json!(-1)).is_err());
        assert_eq!(
            with("wait_ms", json!(100)).unwrap().wait,
            Duration::from_millis(100)
        );
        assert_eq!(
            with("wait_ms", json!(3_600_000)).unwrap().wait,
            Duration::from_secs(3600)
        );
        assert!(with("wait_ms", json!(99)).is_err() && with("wait_ms", json!(3_600_001)).is_err());
        assert_eq!(with("at_least", json!(1)).unwrap().at_least, 1.0);
        assert_eq!(with("at_least", json!(0.25)).unwrap().at_least, 0.25);
        assert!(with("at_least", json!(1.01)).is_err() && with("at_least", json!(-0.01)).is_err());
        assert_eq!(with("args", json!(["-a", "b"])).unwrap().args, ["-a", "b"]);
        assert!(with("args", json!(["a\u{0}"])).is_err() && with("args", json!([1])).is_err());
        assert!(with("name", json!("a b")).is_err() && with("name", json!("A")).is_err());
        assert!(with("other", json!(1)).is_err() && read(json!("embed")).is_err());
        // Held to limits though the run names none: as a converter is, for the rows it writes at once.
        let limits = with("dims", json!(4096)).unwrap().limits;
        assert_eq!(
            limits,
            crate::limits::read(
                "x",
                None,
                crate::limits::of_a_converter(WAIT, 256 * 4096 * 4)
            )
            .unwrap()
        );
        // On a system that can hold a process to so much memory, it is held to it.
        assert_eq!(
            limits.memory.is_some(),
            pscript_confine::limits::available().memory
        );
    }

    fn place(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pscript-embed-unit-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn bytes(numbers: &[f32]) -> Vec<u8> {
        numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    #[test]
    fn rows_are_made_of_length_one_and_what_is_no_number_is_no_row() {
        let dir = place("rows");
        let file = dir.join("vectors");
        let mut beats = 0;
        let mut read = |numbers: &[f32], head: usize, count: usize| {
            fs::write(&file, bytes(numbers)).unwrap();
            read_rows(&file, head, count, 2, &mut || beats += 1)
        };
        let Read::Rows(head, rows) = read(&[3.0, 4.0, 0.0, -2.0], 0, 2) else {
            panic!("two rows");
        };
        assert!(head.is_empty());
        assert_eq!(rows, vec![vec![0.6, 0.8], vec![0.0, -1.0]]);
        assert!((alike(&rows[0], &rows[0]) - 1.0).abs() < 1e-6);
        assert!((alike(&rows[0], &rows[1]) + 0.8).abs() < 1e-6);
        // What stands before the rows is given as it is.
        let Read::Rows(head, rows) = read(&[7.0, 3.0, 4.0], 4, 1) else {
            panic!("a row after a head");
        };
        assert_eq!((head, rows), (bytes(&[7.0]), vec![vec![0.6, 0.8]]));
        for wrong in [
            [0.0, 0.0],
            [f32::NAN, 1.0],
            [f32::INFINITY, 1.0],
            [1.0, f32::NEG_INFINITY],
        ] {
            assert!(matches!(read(&wrong, 0, 1), Read::NoNumbers), "{wrong:?}");
        }
        // The largest numbers there are make a row still.
        assert!(matches!(read(&[f32::MAX, f32::MAX], 0, 1), Read::Rows(..)));
        // Not exactly so long: a row too few, one too many, a number left over, nothing, no rows.
        assert!(matches!(read(&[1.0, 0.0], 0, 2), Read::NotSoLong));
        assert!(matches!(read(&[1.0, 0.0, 0.0, 1.0], 0, 1), Read::NotSoLong));
        assert!(matches!(read(&[1.0, 0.0, 1.0], 0, 1), Read::NotSoLong));
        assert!(matches!(read(&[], 0, 1), Read::NotSoLong));
        assert!(matches!(read(&[], 0, 0), Read::Rows(..)));
        assert!(beats > 0);
        // Not a file itself: nothing there, a directory, and a link to a file that is as long.
        let _ = fs::remove_file(&file);
        assert!(matches!(
            read_rows(&file, 0, 1, 2, &mut || ()),
            Read::NotSoLong
        ));
        fs::create_dir(&file).unwrap();
        assert!(matches!(
            read_rows(&file, 0, 1, 2, &mut || ()),
            Read::NotSoLong
        ));
        #[cfg(unix)]
        {
            fs::write(dir.join("real"), bytes(&[1.0, 0.0])).unwrap();
            let link = dir.join("link");
            std::os::unix::fs::symlink(dir.join("real"), &link).unwrap();
            assert!(matches!(
                read_rows(&link, 0, 1, 2, &mut || ()),
                Read::NotSoLong
            ));
            assert!(matches!(
                read_rows(&dir.join("real"), 0, 1, 2, &mut || ()),
                Read::Rows(..)
            ));
        }
        // Many rows are read a part at a time, and it is said between that the run is alive.
        let many = rows_at_once(2) * 2 + 1;
        fs::write(dir.join("many"), bytes(&vec![1.0; many * 2])).unwrap();
        let mut beats = 0;
        let read = read_rows(&dir.join("many"), 0, many, 2, &mut || beats += 1);
        assert!(matches!(read, Read::Rows(_, rows) if rows.len() == many));
        assert_eq!(beats, 3);
        assert_eq!(
            (rows_at_once(2), rows_at_once(4096), rows_at_once(1 << 20)),
            (131_072, 64, 1)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clearing_many_empty_directories_says_that_the_run_is_alive() {
        let dir = place("cleared");
        for n in 0..600 {
            fs::create_dir_all(dir.join("work").join(format!("{n}"))).unwrap();
        }
        let mut beats = 0;
        assert!(crate::store::cleared(
            &dir.join("work"),
            LEFT_AT_MOST,
            &mut || beats += 1
        ));
        // 600 names read, and 1,201 directories looked into or removed: said every 256 of each.
        assert_eq!(beats, 2 + 4);
        assert!(!dir.join("work").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_text_is_one_line_whatever_it_holds() {
        assert_eq!(line("a\nb\r\"c\\"), r#""a\nb\r\"c\\""#);
        assert_eq!(
            line("x\u{85}y\u{2028}z\u{2029}\0"),
            r#""x\u0085y\u2028z\u2029\u0000""#
        );
        let read: String = serde_json::from_str(&line("x\u{85}y\u{2028}z\u{2029}")).unwrap();
        assert_eq!(read, "x\u{85}y\u{2028}z\u{2029}");
        assert!(!line("Журнал\u{2028}").contains('\u{2028}'));
    }

    #[test]
    fn what_stands_high_in_both_orders_is_the_best() {
        let best = |orders: [&[u32]; 2]| {
            let mut all = fused(orders);
            all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            all.into_iter().map(|(thing, _)| thing).collect::<Vec<_>>()
        };
        // 7 is second in both; 1 and 2 are first in one and absent from the other.
        assert_eq!(best([&[1, 7, 3], &[2, 7]]), [7, 1, 2, 3]);
        assert_eq!(best([&[5, 6], &[]]), [5, 6]);
        assert_eq!(best([&[], &[]]), Vec::<u32>::new());
        // First in one and second in the other, both ways: as good as each other.
        let both = fused([&[9, 4], &[4, 9]]);
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].1, both[1].1);
        // By their numbers, each with how good it is: first in one order is better than second.
        let one = fused([&[8, 3], &[]]);
        assert_eq!((one[0].0, one[1].0), (3, 8));
        assert!(one[1].1 > one[0].1);
    }
}
