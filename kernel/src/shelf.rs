//! What a run keeps to be read, and the search of it by words.
//!
//! A run may name a directory (`knowledge`). In it, each collection the
//! policy has a rule for is a directory of that name, and the texts in it
//! are files ending in `.txt` or `.md`, in UTF-8. Nothing else in a
//! collection is read: a document of another kind is made a text before
//! it is put there. No actor is given the directory; an actor asks the
//! kernel, and this answers for the run (see `kernel/src/kernel/search.rs`).
//!
//! When a run begins the texts are read once, cut into passages and
//! indexed in memory; nothing is written, and a text changed while the
//! run goes on is not read again. A run does not begin with a collection
//! its policy names and the directory does not have.
//!
//! A passage is a few paragraphs of one text, about 1,200 characters and
//! never more than 1,600. It is named by the digest of the file it is from
//! (SHA-256 of the file's bytes) and the byte in the file it begins at, so
//! that what a journal says was shown can be found again in the file.
//!
//! The text of a passage is the file's from that byte on, with the ends
//! of lines made one kind (`\r\n` and `\r` are `\n`) and what is blank at
//! its end left off. A mark of byte order at a file's beginning is no part
//! of its first passage.
//!
//! The search is by words (BM25): a passage is the better for having the
//! question's words often, and rarer words count for more. Words are
//! compared without regard to capitals; a word of more than five letters
//! also counts, for less, towards words that begin with its first five,
//! which finds a word in another of its forms ("stopped" for "stopping",
//! "журналу" for "журнал"). It is not a search by meaning: a question in
//! other words than the text's finds nothing. Letters are compared as
//! they are written: a letter written as a letter and a mark after it is
//! not the same letter written as one.
//!
//! What it holds to, so that neither a document nor a question can take
//! the run's memory or its time: a file is at most 16 MiB; all the
//! collections of a run are at most 64 MiB of text in at most 20,000
//! files, with at most 2,000,000 different words and beginnings of words
//! between them; a run with more does not begin. Of a question's words
//! the 32 rarest are looked for. While a search goes on the run says that
//! it is alive, as it does while a long file is read. A link is not
//! followed, and a file that is not UTF-8, or whose name is not, is
//! passed over and said.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::policy::search::is_collection;

/// The most of one file that is read; and of all the collections of a run: how much text, how
/// many files, and how many different words and beginnings of words.
pub const FILE_AT_MOST: u64 = 16 << 20;
pub const TEXT_AT_MOST: u64 = 64 << 20;
pub const FILES_AT_MOST: usize = 20_000;
pub const WORDS_AT_MOST: usize = 2_000_000;
/// Of what is passed over in a collection, how many names are kept to be told of.
const PASSED_AT_MOST: usize = 1000;
/// How many of a question's words are looked for: the rarest.
const ASKED_AT_MOST: usize = 32;
/// After how many places looked at, where a word stands in a passage, the run says that it is alive.
const BEAT_EVERY: usize = 4096;
/// About how many characters a passage has, and the most it has.
const PASSAGE: usize = 1200;
const PASSAGE_AT_MOST: usize = 1600;
/// How many letters of a long word are kept for finding it in another form, and what such a finding counts for.
const STEM: usize = 5;
const STEM_COUNTS: f64 = 0.4;
/// The longest a word is taken to be.
const WORD_AT_MOST: usize = 64;
/// BM25's two numbers.
const K1: f64 = 1.2;
const B: f64 = 0.75;

struct Passage {
    /// Which document, by its place among the collection's.
    doc: usize,
    /// The byte of the file it begins at.
    at: u64,
    text: String,
    /// How many words it has.
    words: u32,
}

#[derive(Default)]
struct Collection {
    /// The digest of each document's file.
    docs: Vec<String>,
    /// The same, to be looked up in.
    known: BTreeSet<String>,
    passages: Vec<Passage>,
    /// For each word, and each beginning of a long word: the passages that have it, and how often.
    found: BTreeMap<String, Vec<(u32, u32)>>,
    words: u64,
}

/// The collections of a run, read and indexed.
#[derive(Default)]
pub struct Shelf {
    collections: BTreeMap<String, Collection>,
}

/// The words of a text, as they are compared: without capitals, letters and digits only. An
/// apostrophe within a word is passed over, however it is written: the word is one word.
pub fn words(text: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut word = String::new();
    let mut letters = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        // An apostrophe within a word is passed over; one of them is a letter to the system.
        let within = matches!(c, '\'' | '\u{2019}' | '\u{02bc}')
            && !word.is_empty()
            && chars.peek().is_some_and(|next| next.is_alphanumeric());
        if within {
            continue;
        }
        if c.is_alphanumeric() && c != '\u{02bc}' {
            if letters < WORD_AT_MOST {
                word.extend(c.to_lowercase());
                letters += 1;
            }
        } else if !word.is_empty() {
            all.push(std::mem::take(&mut word));
            letters = 0;
        }
    }
    if !word.is_empty() {
        all.push(word);
    }
    all
}

/// What a long word is also found under: its first letters, marked so that it is no word itself.
fn stem(word: &str) -> Option<String> {
    let mut letters = word.char_indices();
    let cut = letters.nth(STEM)?.0;
    Some(format!("\u{1}{}", &word[..cut]))
}

/// Cut a text into passages: where each begins, in bytes, and where it ends.
///
/// Paragraphs (parted by a line with nothing on it) are put together until
/// a passage is about as long as one is to be; a paragraph longer than a
/// passage may be is cut, at a space where there is one.
fn passages(text: &str) -> Vec<(usize, usize)> {
    // Where paragraphs begin and end.
    let mut paragraphs: Vec<(usize, usize)> = Vec::new();
    let (mut from, mut at) = (None, 0);
    for line in text.split_inclusive('\n') {
        if line.trim().is_empty() {
            if let Some(from) = from.take() {
                paragraphs.push((from, at));
            }
        } else if from.is_none() {
            from = Some(at);
        }
        at += line.len();
    }
    if let Some(from) = from {
        paragraphs.push((from, text.len()));
    }
    let count = |from: usize, to: usize| text[from..to].chars().count();
    let mut cut: Vec<(usize, usize)> = Vec::new();
    for (from, to) in paragraphs {
        // One too long for a passage is cut into as many as it takes.
        let mut from = from;
        while let Some((longer, _)) = text[from..to].char_indices().nth(PASSAGE_AT_MOST) {
            let whole = from + longer;
            let end = text[from..whole]
                .rfind(char::is_whitespace)
                .filter(|space| *space > 0)
                .map_or(whole, |space| from + space);
            cut.push((from, end));
            from = end + text[end..to].len() - text[end..to].trim_start().len();
        }
        if from >= to {
            continue;
        }
        match cut.last_mut() {
            // Put with the one before while the two are no longer than a passage is to be.
            Some(last) if count(last.0, to) <= PASSAGE => last.1 = to,
            _ => cut.push((from, to)),
        }
    }
    cut
}

impl Collection {
    /// Take a text in. `before` is how many bytes of its file stand before it (a mark of byte order).
    fn add(&mut self, digest: String, text: &str, before: usize) {
        if !self.known.insert(digest.clone()) {
            return; // the same text under another name is one document
        }
        let doc = self.docs.len();
        self.docs.push(digest);
        for (from, to) in passages(text) {
            // The ends of lines made one kind: a line that ends is a line that ends, however it is written.
            let shown = text[from..to]
                .trim_end()
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            let all = words(&shown);
            if all.is_empty() {
                continue;
            }
            let number = u32::try_from(self.passages.len()).unwrap_or(u32::MAX);
            let mut often: BTreeMap<String, u32> = BTreeMap::new();
            for word in &all {
                if let Some(stem) = stem(word) {
                    *often.entry(stem).or_default() += 1;
                }
                *often.entry(word.clone()).or_default() += 1;
            }
            for (word, times) in often {
                self.found.entry(word).or_default().push((number, times));
            }
            let words = u32::try_from(all.len()).unwrap_or(u32::MAX);
            self.words += u64::from(words);
            self.passages.push(Passage {
                doc,
                at: (before + from) as u64,
                text: shown,
                words,
            });
        }
    }

    /// The passages that answer a question best, at most so many. `beat` is called now and then
    /// while it goes on.
    fn search(&self, query: &str, most: usize, beat: &mut dyn FnMut()) -> Vec<&Passage> {
        let asked: BTreeSet<String> = words(query).into_iter().collect();
        // Of a question with many words, the rarest: they say most, and are the least work.
        let mut asked: Vec<(usize, String)> = asked
            .into_iter()
            .filter_map(|word| {
                let having = |key: Option<&String>| {
                    key.and_then(|key| self.found.get(key)).map_or(0, Vec::len)
                };
                let near = stem(&word);
                let all = having(Some(&word)) + having(near.as_ref());
                (all > 0).then_some((all, word))
            })
            .collect();
        asked.sort();
        asked.truncate(ASKED_AT_MOST);
        let mut looked = 0;
        let all = self.passages.len() as f64;
        let mean = (self.words as f64 / all.max(1.0)).max(1.0);
        let mut scores: BTreeMap<u32, f64> = BTreeMap::new();
        let mut count = |word: &str, counts: f64| {
            let Some(found) = self.found.get(word) else {
                return;
            };
            let having = found.len() as f64;
            let rare = (1.0 + (all - having + 0.5) / (having + 0.5)).ln();
            for (passage, times) in found {
                looked += 1;
                if looked % BEAT_EVERY == 0 {
                    beat();
                }
                let times = f64::from(*times);
                let long = f64::from(self.passages[*passage as usize].words) / mean;
                let often = times * (K1 + 1.0) / (times + K1 * (1.0 - B + B * long));
                *scores.entry(*passage).or_default() += counts * rare * often;
            }
        };
        for (_, word) in &asked {
            count(word, 1.0);
            if let Some(stem) = stem(word) {
                count(&stem, STEM_COUNTS);
            }
        }
        // And once more before what is left to do, which no question makes long.
        beat();
        let mut best: Vec<(u32, f64)> = scores.into_iter().collect();
        // The best first; of two as good, the one that comes first in its document, by the documents' digests.
        best.sort_by(|a, b| {
            let (pa, pb) = (&self.passages[a.0 as usize], &self.passages[b.0 as usize]);
            b.1.total_cmp(&a.1)
                .then_with(|| self.docs[pa.doc].cmp(&self.docs[pb.doc]))
                .then_with(|| pa.at.cmp(&pb.at))
        });
        best.into_iter()
            .take(most)
            .map(|(passage, _)| &self.passages[passage as usize])
            .collect()
    }
}

/// What a file holds, no more of it than a text may be long and one byte: `None` if what stands
/// under the name is not a file itself (a link, a directory, a pipe), then or by the time it is
/// opened.
fn whole(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let named = fs::symlink_metadata(path)?;
    if !named.is_file() {
        return Ok(None);
    }
    let file = fs::File::open(path)?;
    let opened = file.metadata()?;
    #[cfg(unix)]
    let same = {
        use std::os::unix::fs::MetadataExt;
        (named.dev(), named.ino()) == (opened.dev(), opened.ino())
    };
    #[cfg(not(unix))]
    let same = true;
    if !opened.is_file() || !same {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(FILE_AT_MOST + 1).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

impl Shelf {
    /// Read and index the collections of those names in a directory. Says, for each, what was read
    /// and what was passed over. Fails if one is not there or is more than a run keeps.
    pub fn open(
        dir: &Path,
        names: &BTreeSet<String>,
        say: &dyn Fn(String),
    ) -> Result<Self, String> {
        let mut shelf = Self::default();
        // Counted over all the collections: what a run keeps is one run's memory.
        let (mut read, mut texts, mut different) = (0u64, 0usize, 0usize);
        let over = |what: String| {
            format!(
                "what is kept to be read is more than a run keeps ({what}): a text is at most {} MiB; all the collections are at most {} MiB in at most {FILES_AT_MOST} texts, with at most {WORDS_AT_MOST} different words",
                FILE_AT_MOST >> 20,
                TEXT_AT_MOST >> 20
            )
        };
        for name in names {
            if !is_collection(name) {
                return Err(format!("{name:?} is not a collection's name"));
            }
            let place = dir.join(name);
            // The directory itself, not what a link by its name leads to.
            if !fs::symlink_metadata(&place).is_ok_and(|about| about.is_dir()) {
                return Err(format!(
                    "the policy lets the collection {name:?} be searched, and {} is no directory",
                    place.display()
                ));
            }
            let failed = |error: std::io::Error| format!("{}: {error}", place.display());
            let mut files: Vec<String> = Vec::new();
            // What is passed over: how many, and the names of no more than can be told of.
            let (mut passed, mut over_there): (Vec<String>, usize) = (Vec::new(), 0);
            let mut pass = |file: String| {
                over_there += 1;
                if passed.len() < PASSED_AT_MOST {
                    passed.push(file);
                }
            };
            for entry in fs::read_dir(&place).map_err(failed)? {
                let entry = entry.map_err(failed)?;
                // A name that is no text is not opened under another that looks like it.
                let (file, named) = match entry.file_name().into_string() {
                    Ok(file) => (file, true),
                    Err(odd) => (
                        format!("{} (a name not in UTF-8)", odd.to_string_lossy()),
                        false,
                    ),
                };
                if named && [".txt", ".md"].iter().any(|end| file.ends_with(end)) {
                    files.push(file);
                    // No more names are taken in than a run keeps texts.
                    if texts + files.len() > FILES_AT_MOST {
                        return Err(over(format!("more than {FILES_AT_MOST} texts by {name:?}")));
                    }
                } else {
                    pass(file);
                }
            }
            texts += files.len();
            let mut collection = Collection::default();
            for file in files {
                let Some(bytes) = whole(&place.join(&file))
                    .map_err(|error| format!("{}: {error}", place.join(&file).display()))?
                else {
                    pass(file);
                    continue;
                };
                read += bytes.len() as u64;
                if bytes.len() as u64 > FILE_AT_MOST || read > TEXT_AT_MOST {
                    return Err(over(format!("at {file} of {name:?}")));
                }
                let Ok(text) = std::str::from_utf8(&bytes) else {
                    pass(file);
                    continue;
                };
                let digest = Sha256::digest(&bytes)
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                // A mark of byte order is no letter of the text.
                let bare = text.strip_prefix('\u{feff}').unwrap_or(text);
                let known = collection.found.len();
                collection.add(digest, bare, text.len() - bare.len());
                different += collection.found.len() - known;
                if different > WORDS_AT_MOST {
                    return Err(over(format!(
                        "{different} different words at {file} of {name:?}"
                    )));
                }
            }
            say(format!(
                "knowledge: the collection {name:?} has {} text(s) in {} passage(s)",
                collection.docs.len(),
                collection.passages.len()
            ));
            if over_there > 0 {
                passed.sort();
                let some: Vec<&str> = passed.iter().take(5).map(String::as_str).collect();
                say(format!(
                    "knowledge: {over_there} thing(s) in {name:?} passed over, not being a file of text in UTF-8 that ends in .txt or .md: {some:?}{}",
                    if over_there > some.len() { " and others" } else { "" }
                ));
            }
            shelf.collections.insert(name.clone(), collection);
        }
        Ok(shelf)
    }

    /// The passages of a collection that answer a question best, as the kernel is told them: each
    /// the digest of its document, where in the document it begins, and its text.
    pub fn search(
        &self,
        collection: &str,
        query: &str,
        most: usize,
        beat: &mut dyn FnMut(),
    ) -> Result<Value, String> {
        let Some(collection) = self.collections.get(collection) else {
            return Err("the collection is not among what the run keeps".into());
        };
        let found: Vec<Value> = collection
            .search(query, most, beat)
            .into_iter()
            .map(|p| json!({"doc": collection.docs[p.doc], "at": p.at, "text": p.text}))
            .collect();
        Ok(json!(found))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf(texts: &[&str]) -> Collection {
        let mut collection = Collection::default();
        for (n, text) in texts.iter().enumerate() {
            collection.add(format!("{n:064x}"), text, 0);
        }
        collection
    }

    fn place(test: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pscript-shelf-unit-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("laws")).unwrap();
        dir
    }

    fn opened(dir: &Path, names: &[&str]) -> Result<(Shelf, String), String> {
        let said = std::cell::RefCell::new(String::new());
        let names = names.iter().map(|name| name.to_string()).collect();
        let shelf = Shelf::open(dir, &names, &|line| {
            said.borrow_mut().push_str(&(line + "\n"))
        })?;
        Ok((shelf, said.into_inner()))
    }

    #[test]
    fn a_collection_is_read_from_its_directory_and_held_to_what_a_run_keeps() {
        let dir = place("open");
        let laws = dir.join("laws");
        fs::write(laws.join("b.txt"), "beta words here").unwrap();
        fs::write(laws.join("a.md"), "alpha words here").unwrap();
        fs::write(laws.join("c.TXT"), "capitals in the ending").unwrap();
        fs::write(laws.join("d.txt.bak"), "another ending").unwrap();
        fs::write(laws.join("e.txt"), [0xff, 0xfe]).unwrap();
        fs::write(laws.join("f.txt"), "").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(laws.join("a.md"), laws.join("link.txt")).unwrap();
        let (shelf, said) = opened(&dir, &["laws"]).unwrap();
        assert!(
            said.contains("the collection \"laws\" has 3 text(s) in 2 passage(s)"),
            "{said}"
        );
        assert!(
            said.contains("[\"c.TXT\", \"d.txt.bak\", \"e.txt\""),
            "{said}"
        );
        #[cfg(unix)]
        assert!(
            said.contains("4 thing(s)") && said.contains("\"link.txt\""),
            "{said}"
        );
        // What is found says which file it is from, by the file's digest, whatever the file is called.
        let found = shelf.search("laws", "alpha", 8, &mut || {}).unwrap();
        let alpha: String = Sha256::digest(b"alpha words here")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            found,
            json!([{"doc": alpha, "at": 0, "text": "alpha words here"}])
        );
        assert_eq!(
            shelf
                .search("laws", "words", 1, &mut || {})
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(shelf.search("notes", "alpha", 8, &mut || {}).is_err());
        // A collection that is not there, is a file, or is not named as one is.
        for (names, why) in [
            (&["laws", "notes"][..], "\"notes\" be searched"),
            (&["a.md"][..], "is no directory"),
            (&["Laws"][..], "is not a collection's name"),
            (&["../laws"][..], "is not a collection's name"),
        ] {
            let failed = opened(&dir, names).err().unwrap();
            assert!(failed.contains(why), "{failed}");
        }
        assert!(opened(&laws, &["a.md"]).is_err());
        // More than a run keeps: a text too long, and too many texts.
        let over = vec![b'a'; FILE_AT_MOST as usize + 1];
        fs::write(laws.join("long.txt"), &over).unwrap();
        let failed = opened(&dir, &["laws"]).err().unwrap();
        assert!(
            failed.contains("is more than a run keeps") && failed.contains("long.txt"),
            "{failed}"
        );
        fs::write(laws.join("long.txt"), &over[..FILE_AT_MOST as usize]).unwrap();
        assert!(opened(&dir, &["laws"]).is_ok());
        for n in 0..4 {
            fs::write(
                laws.join(format!("long-{n}.txt")),
                &over[..FILE_AT_MOST as usize],
            )
            .unwrap();
        }
        let failed = opened(&dir, &["laws"]).err().unwrap();
        assert!(failed.contains("is more than a run keeps"), "{failed}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// What stands under a text's name and is no file of its own is passed over, and not waited for.
    #[cfg(unix)]
    #[test]
    fn only_a_file_itself_is_read() {
        use std::os::unix::ffi::OsStrExt;
        let dir = place("whole");
        let laws = dir.join("laws");
        fs::write(dir.join("outside.txt"), "outside words").unwrap();
        fs::write(laws.join("real.txt"), "real words").unwrap();
        std::os::unix::fs::symlink(dir.join("outside.txt"), laws.join("link.txt")).unwrap();
        fs::create_dir(laws.join("dir.txt")).unwrap();
        assert_eq!(
            whole(&laws.join("real.txt")).unwrap().as_deref(),
            Some(&b"real words"[..])
        );
        assert_eq!(whole(&laws.join("link.txt")).unwrap(), None);
        assert_eq!(whole(&laws.join("dir.txt")).unwrap(), None);
        assert!(whole(&laws.join("none.txt")).is_err());
        // A pipe is not opened: nothing would ever come of it.
        let pipe = laws.join("pipe.txt");
        if std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .is_ok_and(|done| done.success())
        {
            assert_eq!(whole(&pipe).unwrap(), None);
        }
        // A name that is no text is not opened under the name it looks like, which is another file's.
        let odd = std::ffi::OsStr::from_bytes(b"bad\xff.txt");
        if fs::write(laws.join(odd), "odd words").is_ok() {
            fs::write(laws.join("bad\u{fffd}.txt"), "plain words").unwrap();
            let (shelf, said) = opened(&dir, &["laws"]).unwrap();
            assert!(said.contains("(a name not in UTF-8)"), "{said}");
            let found = |query: &str| shelf.search("laws", query, 8, &mut || {}).unwrap();
            assert_eq!(found("odd"), json!([]));
            assert_eq!(found("plain").as_array().unwrap().len(), 1);
            assert_eq!(found("outside"), json!([]));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_a_run_keeps_has_no_more_different_words_than_a_run_keeps() {
        let dir = place("words");
        fs::create_dir_all(dir.join("notes")).unwrap();
        // Counted over all the collections: neither has too many, the two together have.
        let words = |from: usize, many: usize| {
            (from..from + many)
                .map(|n| format!("{n:x}\n"))
                .collect::<String>()
        };
        let half = WORDS_AT_MOST / 2 + 1000;
        fs::write(dir.join("laws").join("a.txt"), words(0, half)).unwrap();
        fs::write(dir.join("notes").join("b.txt"), words(half, half)).unwrap();
        assert!(opened(&dir, &["laws"]).is_ok() && opened(&dir, &["notes"]).is_ok());
        let failed = opened(&dir, &["laws", "notes"]).err().unwrap();
        assert!(
            failed.contains("different words at b.txt of \"notes\""),
            "{failed}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_a_run_keeps_has_no_more_texts_than_a_run_keeps() {
        let dir = place("many");
        // Counted over all the collections.
        fs::create_dir_all(dir.join("notes")).unwrap();
        for n in 0..FILES_AT_MOST / 2 + 1 {
            fs::write(dir.join("laws").join(format!("{n}.txt")), "").unwrap();
            fs::write(dir.join("notes").join(format!("{n}.txt")), "").unwrap();
        }
        assert!(opened(&dir, &["laws"]).is_ok() && opened(&dir, &["notes"]).is_ok());
        let failed = opened(&dir, &["laws", "notes"]).err().unwrap();
        assert!(
            failed.contains("(more than 20000 texts by \"notes\")"),
            "{failed}"
        );
        let _ = fs::remove_dir_all(dir.join("notes"));
        for n in FILES_AT_MOST / 2 + 1..=FILES_AT_MOST {
            fs::write(dir.join("laws").join(format!("{n}.txt")), "").unwrap();
        }
        let failed = opened(&dir, &["laws"]).err().unwrap();
        assert!(
            failed.contains("(more than 20000 texts by \"laws\")"),
            "{failed}"
        );
        fs::remove_file(dir.join("laws").join("0.txt")).unwrap();
        assert!(opened(&dir, &["laws"]).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn words_are_compared_without_capitals_and_marks() {
        assert_eq!(
            words("The Kernel's journal, 2026: «Журнал» м'ясо — re-run!"),
            [
                "the",
                "kernels",
                "journal",
                "2026",
                "журнал",
                "мясо",
                "re",
                "run"
            ]
        );
        assert_eq!(words("'quoted' it's' x'"), ["quoted", "its", "x"]);
        assert_eq!(words(" \n\t"), Vec::<String>::new());
        // A word is no longer than a word is taken to be.
        assert_eq!(words(&"a".repeat(200))[0].len(), WORD_AT_MOST);
        assert_eq!(words(&format!("{} second", "a".repeat(200)))[1], "second");
        // An apostrophe within a word, however it is written.
        assert_eq!(
            words("м\u{2019}ясо м\u{02bc}ясо м'ясо"),
            ["мясо", "мясо", "мясо"]
        );
        assert_eq!(words("x\u{02bc} y \u{02bc} \u{02bc}z"), ["x", "y", "z"]);
        assert_eq!(stem("журналу").as_deref(), Some("\u{1}журна"));
        assert_eq!(stem("stops"), None);
        assert_eq!(stem("stopped").as_deref(), Some("\u{1}stopp"));
    }

    #[test]
    fn a_passage_is_its_file_from_the_byte_it_names() {
        let dir = place("at");
        let long = "Довгий рядок слів. ".repeat(100); // one paragraph, longer than a passage may be
        let file = format!(
            "\u{feff}# Title\r\n\r\nFirst line\rsecond line.\r\n\r\n{long}\r\n\r\nLast words.\r\n"
        );
        fs::write(dir.join("laws").join("a.md"), &file).unwrap();
        let (shelf, _) = opened(&dir, &["laws"]).unwrap();
        let passages = &shelf.collections["laws"].passages;
        assert!(passages.len() >= 3, "{}", passages.len());
        // The mark of byte order is before the first passage, and no part of it.
        assert_eq!(passages[0].at, 3);
        assert!(passages[0]
            .text
            .starts_with("# Title\n\nFirst line\nsecond line."));
        let mut before = 0;
        for passage in passages {
            let from = &file.as_bytes()[passage.at as usize..];
            let same = String::from_utf8_lossy(from)
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            assert!(
                same.starts_with(&passage.text),
                "at {}: {:?}",
                passage.at,
                passage.text
            );
            assert!(!passage.text.contains('\r') && !passage.text.contains('\u{feff}'));
            assert!(passage.at >= before && (passage.at > 3 || before == 0));
            before = passage.at + 1;
        }
        // A line's end written the old way parts words as any does.
        let found = |query: &str| shelf.search("laws", query, 8, &mut || {}).unwrap();
        assert_eq!(found("second").as_array().unwrap().len(), 1);
        assert_eq!(found("linesecond"), json!([]));
        assert_eq!(found("title")[0]["at"], 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_better_passage_is_the_one_bm25_says() {
        let fill = |from: usize, many: usize| {
            (from..from + many)
                .map(|n| format!("w{n}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let order = |collection: &Collection, query: &str| -> Vec<usize> {
            collection
                .search(query, 8, &mut || {})
                .iter()
                .map(|p| p.doc)
                .collect()
        };
        // Having the word oftener counts, of two passages as long.
        let often = shelf(&[
            &format!("x {}", fill(0, 9)),
            &format!("x x {}", fill(100, 8)),
        ]);
        assert_eq!(order(&often, "x"), [1, 0]);
        // Of two that have it as often, the shorter.
        let short = shelf(&[
            &format!("x {}", fill(0, 30)),
            &format!("x {}", fill(100, 5)),
        ]);
        assert_eq!(order(&short, "x"), [1, 0]);
        // How long a passage is counts against how long they are on the whole: three times in forty
        // words is better than once in ten, where passages are twenty-five words long.
        let whole = shelf(&[
            &format!("x {}", fill(0, 9)),
            &format!("x x x {}", fill(100, 37)),
        ]);
        assert_eq!(order(&whole, "x"), [1, 0]);
        // A rarer word counts for more.
        let rare = shelf(&[
            "common a1",
            "rare a2",
            "common a3",
            "common a4",
            "common a5",
        ]);
        assert_eq!(order(&rare, "common rare")[0], 1);
        // A word asked twice is asked once.
        let twice = shelf(&["y b1", "x b2"]);
        assert_eq!(order(&twice, "x x x y"), [0, 1]);
        // The word itself is better than a word that only begins as it does: "stop" has no such beginning.
        let near = shelf(&["they stopped it", "they stop it"]);
        assert_eq!(order(&near, "stopping stop"), [1, 0]);
        // Of two as good in one document, the one that comes first in it.
        let part = format!("alpha {}", fill(0, 250));
        let parts = shelf(&[&format!("{part}\n\n{part}")]);
        let at: Vec<u64> = parts
            .search("alpha", 8, &mut || {})
            .iter()
            .map(|p| p.at)
            .collect();
        assert_eq!(at.len(), 2);
        assert!(at[0] == 0 && at[1] > at[0], "{at:?}");
        // What has no word in it is no passage.
        assert_eq!(shelf(&["!!! ???\n\n—"]).passages.len(), 0);
        // Of a question with more words than are looked for, the rarest are; and the run is told
        // that the search goes on.
        let many = shelf(&[&fill(0, 200), "w7 w8"]);
        assert_eq!(order(&many, "w7"), [1, 0]);
        assert_eq!(order(&many, &fill(0, 200)), [0]);
        let wide: Vec<String> = (0..9000)
            .map(|n| format!("x {}", fill(n * 10, 3)))
            .collect();
        let wide = shelf(&wide.iter().map(String::as_str).collect::<Vec<_>>());
        let mut beats = 0;
        assert_eq!(wide.search("x", 3, &mut || beats += 1).len(), 3);
        // Every 4,096 places looked at, and once at the end.
        assert_eq!(beats, 3);
        // The rarest are chosen by how rare they are, not by how they are spelt: a word found in one
        // passage is looked for though thirty-three commoner ones come before it in the alphabet;
        // and a word found nowhere takes no place among those looked for.
        let common: Vec<String> = (0..33).map(|n| format!("c{n:02}")).collect();
        let mut texts: Vec<String> = (0..4).map(|_| common.join(" ")).collect();
        texts.push("zz alone".into());
        let spelt = shelf(&texts.iter().map(String::as_str).collect::<Vec<_>>());
        assert!(order(&spelt, &format!("{} zz", common.join(" "))).contains(&4));
        let nowhere: Vec<String> = (0..40).map(|n| format!("a{n:02}")).collect();
        assert_eq!(order(&spelt, &format!("{} zz", nowhere.join(" "))), [4]);
    }

    #[test]
    fn a_text_is_cut_into_passages_that_say_where_they_begin() {
        let long = "word ".repeat(700); // 3,500 characters in one paragraph
        let text =
            format!("# Title\n\nFirst paragraph.\r\n\r\n  \nSecond, Україна.\n\n{long}\n\nLast.");
        let cut = passages(&text);
        // Short paragraphs go together; the long one is cut at spaces; none is longer than one may be.
        assert!(
            text[cut[0].0..cut[0].1].starts_with("# Title")
                && text[cut[0].0..cut[0].1].contains("Second")
        );
        assert!(cut.len() >= 4, "{cut:?}");
        // Cut at the last space there is room before, not the first.
        assert!(
            text[cut[1].0..cut[1].1].chars().count() > PASSAGE_AT_MOST - 10,
            "{cut:?}"
        );
        for (from, to) in &cut {
            assert!(text.is_char_boundary(*from) && text.is_char_boundary(*to));
            let passage = &text[*from..*to];
            assert!(passage.chars().count() <= PASSAGE_AT_MOST && !passage.trim().is_empty());
            assert!(!passage.starts_with(char::is_whitespace), "{passage:?}");
        }
        // Nothing is left out but what parts them, and nothing is there twice.
        let kept: String = cut.iter().map(|(from, to)| &text[*from..*to]).collect();
        let bare = |text: &str| text.split_whitespace().collect::<String>();
        assert_eq!(bare(&kept), bare(&text));
        // A text of letters with no space to cut at is cut all the same, between letters.
        let solid = "є".repeat(4000);
        let cut = passages(&solid);
        assert_eq!(cut.len(), 3);
        assert!(cut
            .iter()
            .all(|(from, to)| solid[*from..*to].chars().count() <= PASSAGE_AT_MOST));
        assert_eq!(passages(""), []);
        assert_eq!(passages("\n \n"), []);
    }

    #[test]
    fn the_passages_with_the_words_asked_for_come_first() {
        let filler = "Nothing of that here, only other matters of the day. ".repeat(30);
        let collection = shelf(&[
            &format!(
                "{filler}\n\nA full stop ends every actor. The watchdog makes a full stop sure."
            ),
            &format!("The journal is a chain of records.\n\n{filler}"),
            "Зупинка ядра: оператор зупиняє прогін вручну.",
            &filler,
        ]);
        let first = |query: &str| {
            collection
                .search(query, 8, &mut || {})
                .first()
                .map(|p| (p.doc, p.text.clone()))
        };
        assert!(first("full stop watchdog")
            .is_some_and(|(doc, text)| doc == 0 && text.contains("watchdog")));
        assert!(first("JOURNAL").is_some_and(|(doc, _)| doc == 1));
        // Another form of a word is found by its beginning; and so in Ukrainian.
        assert!(first("watchdogs").is_some_and(|(doc, _)| doc == 0));
        assert!(first("зупинки").is_some_and(|(doc, _)| doc == 2));
        assert!(first("журналу").is_none() && first("").is_none() && first("?!").is_none());
        // No more than was asked for, and none that has no word of the question.
        assert_eq!(collection.search("the", 2, &mut || {}).len(), 2);
        assert_eq!(collection.search("the", 0, &mut || {}).len(), 0);
        assert!(collection.search("zebra", 8, &mut || {}).is_empty());
        // The word itself counts for more than a word that only begins as it does.
        let two = shelf(&["They were stopping it.", "They stopped it."]);
        assert_eq!(
            two.search("stopped", 2, &mut || {})
                .iter()
                .map(|p| p.doc)
                .collect::<Vec<_>>(),
            [1, 0]
        );
        // Of two as good, the one whose document's digest comes first; and the same text twice is one document.
        let same = shelf(&["alpha beta", "alpha gamma", "alpha beta"]);
        assert_eq!(same.docs.len(), 3);
        let mut twice = Collection::default();
        twice.add("aa".into(), "alpha", 0);
        twice.add("aa".into(), "alpha", 0);
        assert_eq!((twice.docs.len(), twice.passages.len()), (1, 1));
        assert_eq!(
            same.search("alpha", 3, &mut || {})
                .iter()
                .map(|p| p.doc)
                .collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }
}
