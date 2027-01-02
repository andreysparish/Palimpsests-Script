//! The models there are on this computer, as the window knows them: each is a
//! file a person pointed to, and what kind of model it is, read from the
//! file's own first lines and not from its name.
//!
//! Two forms are known. GGUF (what llama.cpp reads): a model that writes, a
//! model that makes numbers of text for a search, or the second file of a
//! model that takes pictures. And whisper.cpp's own form: a model that writes
//! down speech. Nothing of a model is run or loaded to find this out: the
//! start of the file is read, within bounds, and no more.
//!
//! What a file is by its SHA-256 is found apart from that, by the program
//! that packs runs (`pscript model-digest`), which reads the file whole: once
//! for each file, for as long as the file stays as long and as old as it was.
//! It is kept in the words that program takes back when a run is made, so
//! that making a run does not read the file again.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{ran, shown, Failed};

/// What a model is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// It writes. With a projector beside it, it also takes pictures.
    Language,
    /// The second file of a model that takes pictures: what makes a picture into what the model reads.
    Projector,
    /// It writes down speech.
    Speech,
    /// It makes numbers of a text, for a search by what texts mean.
    Embedder,
}

/// What a model's file was found to be when it was read whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reckoned {
    pub sha256: String,
    /// As the program that packs runs takes it back: `SHA256:BYTES:MODIFIED_NS`, in its
    /// own reading of when the file was written.
    pub known: String,
    /// How long the file was then, and when it was last written as this program reads it:
    /// while both stand, the file is taken to be the one that was read.
    pub bytes: u64,
    pub written: String,
}

/// A model, as the catalog keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    /// Its file, as it truly is.
    pub path: PathBuf,
    /// What it calls itself, or its file's name.
    pub name: String,
    pub kind: Kind,
    /// How large its file is.
    pub bytes: u64,
    /// What it is built as (`llama`, `gemma3`, `clip`, `whisper`), if it says.
    pub architecture: Option<String>,
    /// How many tokens it holds at once, if it says.
    pub context: Option<u64>,
    /// When its file was last written, in nanoseconds, as this program reads it.
    #[serde(default)]
    pub written: String,
    /// What its file is by its SHA-256, once that was found and while the file stands as it did.
    #[serde(default)]
    pub reckoned: Option<Reckoned>,
}

impl Reckoned {
    /// It is what the program says of a file, and no more: a SHA-256, and `known` made of
    /// that SHA-256, the length, and a date. So it is whether it was just printed or was
    /// read back from where the catalog is kept, which a hand may have written.
    fn whole(&self) -> bool {
        let hex = |text: &str| text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let mut parts = self.known.split(':');
        self.sha256.len() == 64
            && hex(&self.sha256)
            && parts.next() == Some(self.sha256.as_str())
            && parts.next() == Some(self.bytes.to_string().as_str())
            && parts.next().is_some_and(|when| {
                (1..=19).contains(&when.len()) && when.bytes().all(|b| b.is_ascii_digit())
            })
            && parts.next().is_none()
    }
}

impl Model {
    /// What was found of this file is still of this file: it is as long and as old.
    fn stands(&self, reckoned: &Reckoned) -> bool {
        reckoned.whole()
            && reckoned.bytes == self.bytes
            && !self.written.is_empty()
            && reckoned.written == self.written
    }
}

/// When a file was last written, in nanoseconds, as text; nothing if that cannot be told.
fn written(about: &std::fs::Metadata) -> String {
    about
        .modified()
        .ok()
        .and_then(|when| when.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or_else(String::new, |since| since.as_nanos().to_string())
}

/// No more of a file's start is read than this, whatever it says of its own length.
const READ_AT_MOST: u64 = 32 << 20;
/// No more entries of a file's description are read than this.
const ENTRIES_AT_MOST: u64 = 100_000;
/// A text in a file's description that is longer than this is not kept, only passed over.
const TEXT_AT_MOST: u64 = 1 << 16;

struct Start<R: Read> {
    from: R,
}

impl<R: Read> Start<R> {
    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        let mut read = [0u8; N];
        self.from.read_exact(&mut read).ok()?;
        Some(read)
    }

    fn u32(&mut self) -> Option<u32> {
        self.bytes().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.bytes().map(u64::from_le_bytes)
    }

    fn skip(&mut self, count: u64) -> Option<()> {
        let passed =
            std::io::copy(&mut self.from.by_ref().take(count), &mut std::io::sink()).ok()?;
        (passed == count).then_some(())
    }

    /// A text: kept if it is short and is text, passed over otherwise.
    fn text(&mut self) -> Option<Option<String>> {
        let length = self.u64()?;
        if length > TEXT_AT_MOST {
            self.skip(length)?;
            return Some(None);
        }
        let mut read = vec![0u8; usize::try_from(length).ok()?];
        self.from.read_exact(&mut read).ok()?;
        Some(String::from_utf8(read).ok())
    }

    /// How many bytes a value of this kind takes, if every such value takes the same.
    fn width(kind: u32) -> Option<u64> {
        match kind {
            0 | 1 | 7 => Some(1),
            2 | 3 => Some(2),
            4..=6 => Some(4),
            10..=12 => Some(8),
            _ => None,
        }
    }

    /// A value: what it is if it is a text or a whole number, nothing if it is anything else.
    fn value(&mut self, kind: u32, depth: u8) -> Option<Value> {
        match kind {
            8 => Some(self.text()?.map_or(Value::Other, Value::Text)),
            4 => Some(Value::Number(u64::from(self.u32()?))),
            10 => Some(Value::Number(self.u64()?)),
            9 => {
                let (of, count) = (self.u32()?, self.u64()?);
                match Self::width(of) {
                    Some(width) => self.skip(count.checked_mul(width)?)?,
                    None if depth < 2 => {
                        for _ in 0..count {
                            self.value(of, depth + 1)?;
                        }
                    }
                    None => return None,
                }
                Some(Value::Other)
            }
            _ => {
                self.skip(Self::width(kind)?)?;
                Some(Value::Other)
            }
        }
    }
}

enum Value {
    Text(String),
    Number(u64),
    Other,
}

/// What a GGUF file says of itself, as far as it was read.
#[derive(Default)]
struct Said {
    architecture: Option<String>,
    name: Option<String>,
    kind: Option<String>,
    context: Option<u64>,
    pools: bool,
}

/// Read a GGUF file's description, after its first four bytes. What cannot be read to its
/// end (it is cut short, or longer than is read) is told as far as it was read.
fn gguf<R: Read>(start: &mut Start<R>) -> Option<Said> {
    // The second version and later count in 64 bits; the first is not met any more.
    let version = start.u32()?;
    if !(2..=3).contains(&version) {
        return None;
    }
    let (_tensors, entries) = (start.u64()?, start.u64()?);
    let mut said = Said::default();
    for _ in 0..entries.min(ENTRIES_AT_MOST) {
        // A name that is too long or is not text is passed over with what it names: what
        // comes after it is still read.
        let Some(key) = start.text() else { break };
        let Some(kind) = start.u32() else { break };
        let Some(value) = start.value(kind, 0) else {
            break;
        };
        match (key.as_deref().unwrap_or(""), value) {
            ("general.architecture", Value::Text(text)) => said.architecture = Some(text),
            ("general.name", Value::Text(text)) => said.name = Some(text),
            ("general.type", Value::Text(text)) => said.kind = Some(text),
            (key, Value::Number(number)) if key.ends_with(".context_length") => {
                said.context = Some(number)
            }
            (key, Value::Number(_)) if key.ends_with(".pooling_type") => said.pools = true,
            _ => {}
        }
    }
    Some(said)
}

/// What is shown of a name a file gives itself: one line of it, and not a long one.
fn named(said: Option<String>, file: &Path) -> String {
    // One line, and nothing in it that turns the line round or cannot be seen.
    let seen = |c: &char| !matches!(*c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
    let own = said
        .map(|name| name.chars().filter(seen).collect::<String>())
        .map(|name| crate::shown(&name.split_whitespace().collect::<Vec<_>>().join(" "), 120))
        .filter(|name| !name.is_empty());
    own.unwrap_or_else(|| {
        file.file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
    })
}

/// Look at a file and say what model it is. Nothing of it is run.
pub fn look(file: &Path) -> Result<Model, Failed> {
    let fail = |why: String| Failed::new("models", why);
    let path = crate::truly(file).map_err(|error| fail(format!("{}: {error}", file.display())))?;
    // Asked before it is opened: what is not a file (a pipe, a device) could keep the opening waiting.
    let before =
        std::fs::metadata(&path).map_err(|error| fail(format!("{}: {error}", path.display())))?;
    if !before.is_file() {
        return Err(fail(format!("{}: that is not a file", path.display())));
    }
    let opened = File::open(&path).map_err(|error| fail(format!("{}: {error}", path.display())))?;
    let about = opened.metadata().map_err(|error| fail(error.to_string()))?;
    if !about.is_file() {
        return Err(fail(format!("{}: that is not a file", path.display())));
    }
    let mut start = Start {
        from: BufReader::new(opened).take(READ_AT_MOST),
    };
    let unknown = || {
        fail(format!(
            "{}: not a model in a form known here (GGUF, or whisper.cpp's)",
            path.display()
        ))
    };
    let (bytes, written) = (about.len(), written(&about));
    match &start.bytes::<4>().ok_or_else(unknown)? {
        b"GGUF" => {
            let said = gguf(&mut start).ok_or_else(unknown)?;
            let architecture = said.architecture.map(|text| crate::shown(&text, 60));
            // What is put beside a model to change it is not a model, and is not taken for one.
            if matches!(said.kind.as_deref(), Some("adapter")) {
                return Err(fail(format!(
                    "{}: an adapter for a model, not a model: it is not taken into the catalog",
                    path.display()
                )));
            }
            let projector = matches!(
                said.kind.as_deref(),
                Some("mmproj" | "projector" | "clip-vision")
            ) || architecture.as_deref() == Some("clip");
            let embedder =
                said.pools || matches!(said.kind.as_deref(), Some("embedding" | "reranker"));
            let kind = match (projector, embedder) {
                (true, _) => Kind::Projector,
                (false, true) => Kind::Embedder,
                (false, false) => Kind::Language,
            };
            Ok(Model {
                name: named(said.name, &path),
                path,
                kind,
                bytes,
                architecture,
                context: said.context,
                written,
                reckoned: None,
            })
        }
        // whisper.cpp's own form: the word `ggml` as a number, lowest byte first. Other, older
        // models begin with the same word: this one goes on with eleven numbers, of which the
        // second is how much sound it takes at once (1,500) and the tenth how it hears it
        // (80 or 128 bands).
        b"lmgg" => {
            let mut numbers = [0u32; 11];
            for number in &mut numbers {
                *number = start.u32().ok_or_else(unknown)?;
            }
            if numbers[1] != 1500 || !matches!(numbers[9], 80 | 128) {
                return Err(unknown());
            }
            Ok(Model {
                name: named(None, &path),
                path,
                kind: Kind::Speech,
                bytes,
                architecture: Some("whisper".to_string()),
                context: None,
                written,
                reckoned: None,
            })
        }
        _ => Err(unknown()),
    }
}

/// The catalog with this model in it once, by its file; the newest look at it kept. What
/// its file was found to be is kept with it for as long as the file stands as it did.
pub fn with(mut catalog: Vec<Model>, mut model: Model) -> Vec<Model> {
    let was = catalog
        .iter()
        .find(|other| other.path == model.path)
        .and_then(|other| other.reckoned.clone());
    let kept = model
        .reckoned
        .take()
        .or(was)
        .filter(|reckoned| model.stands(reckoned));
    model.reckoned = kept;
    catalog.retain(|other| other.path != model.path);
    catalog.push(model);
    catalog.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    catalog
}

/// The catalog without the model in this file.
pub fn without(mut catalog: Vec<Model>, file: &Path) -> Vec<Model> {
    catalog.retain(|other| other.path != file);
    catalog
}

/// The catalog as it stands now: a model whose file is gone, or is no longer a model, is
/// left out; one whose file changed is told as it is now.
pub fn refreshed(catalog: &[Model]) -> Vec<Model> {
    catalog
        .iter()
        .filter_map(|model| {
            let mut now = look(&model.path).ok()?;
            // What was found of the file is kept while it stands as it did.
            now.reckoned = model.reckoned.clone().filter(|was| now.stands(was));
            Some(now)
        })
        .fold(Vec::new(), with)
}

/// The models whose files are not yet known by their SHA-256, the smallest first.
pub fn unreckoned(catalog: &[Model]) -> Vec<PathBuf> {
    let mut left: Vec<&Model> = catalog
        .iter()
        .filter(|model| model.reckoned.is_none())
        .collect();
    left.sort_by_key(|model| model.bytes);
    left.into_iter().map(|model| model.path.clone()).collect()
}

/// The catalog after its files were looked at again (`now`, of the catalog as it `was`),
/// with what happened to it `meanwhile`: a model added meanwhile is kept, one taken out
/// meanwhile stays out, and what was found of a file meanwhile is kept if it still stands.
pub fn merged(now: Vec<Model>, was: &[Model], meanwhile: Vec<Model>) -> Vec<Model> {
    let now: Vec<Model> = now
        .into_iter()
        .filter(|model| meanwhile.iter().any(|one| one.path == model.path))
        .collect();
    meanwhile.into_iter().fold(now, |now, model| {
        if !was.iter().any(|one| one.path == model.path) {
            return with(now, model);
        }
        match model.reckoned {
            Some(reckoned) => reckoned_in(now, &model.path, reckoned),
            None => now,
        }
    })
}

/// What the program printed of a file, read: nothing if it is not that.
fn said(printed: &str) -> Option<(String, u64, String)> {
    #[derive(Deserialize)]
    struct Line {
        sha256: String,
        bytes: u64,
        known: String,
    }
    let mut lines = printed.lines().filter(|line| !line.trim().is_empty());
    let line: Line = serde_json::from_str(lines.next()?).ok()?;
    let found = Reckoned {
        sha256: line.sha256,
        known: line.known,
        bytes: line.bytes,
        written: String::new(),
    };
    // `known` is handed back to the program as an argument: it is what it says it is, and no more.
    (lines.next().is_none() && found.whole()).then_some((found.sha256, found.bytes, found.known))
}

/// How long the reading of a file whole is waited for: a slow disk reads a file of this
/// length in less.
pub fn reading_within(bytes: u64) -> Duration {
    Duration::from_secs(120 + bytes / (8 << 20))
}

/// Have a model's file read whole, by the program that packs runs, and say what it is.
/// The model is the catalog's look at the file: what is found is of that look, and is
/// nothing if the file was written meanwhile.
pub fn reckon(pscript: &Path, model: &Model) -> Result<Reckoned, Failed> {
    let fail = |why: String| Failed::new("models", why);
    let out = ran(
        "models",
        Command::new(pscript)
            .arg("model-digest")
            .arg(&model.path)
            .env("PYTHONUTF8", "1"),
        reading_within(model.bytes),
    )?;
    if !out.well {
        let why = shown(&out.err, 600);
        return Err(fail(if why.is_empty() {
            "the program failed, and did not say why".to_string()
        } else {
            why
        }));
    }
    let (sha256, bytes, known) = said(&out.out)
        .ok_or_else(|| fail("what pscript printed is not what a model's file is".to_string()))?;
    let reckoned = Reckoned {
        sha256,
        known,
        bytes,
        written: model.written.clone(),
    };
    // Looked at again after the reading: written since the catalog looked, it is not that file.
    let now = look(&model.path)?;
    if !model.stands(&reckoned) || !now.stands(&reckoned) {
        return Err(fail(format!(
            "{}: the file was written while it was read",
            model.path.display()
        )));
    }
    Ok(reckoned)
}

/// The catalog with what a model's file was found to be, if the model is still in it and
/// its file still stands as it did.
pub fn reckoned_in(mut catalog: Vec<Model>, file: &Path, reckoned: Reckoned) -> Vec<Model> {
    for model in catalog.iter_mut().filter(|model| model.path == file) {
        if model.stands(&reckoned) {
            model.reckoned = Some(reckoned.clone());
        }
    }
    catalog
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(of: &str) -> Vec<u8> {
        [&(of.len() as u64).to_le_bytes()[..], of.as_bytes()].concat()
    }

    fn entry(key: &str, kind: u32, value: &[u8]) -> Vec<u8> {
        [&text(key)[..], &kind.to_le_bytes(), value].concat()
    }

    fn file(name: &str, entries: &[Vec<u8>]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pscript-gui-models-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut bytes = b"GGUF".to_vec();
        bytes.extend(3u32.to_le_bytes());
        bytes.extend(7u64.to_le_bytes());
        bytes.extend((entries.len() as u64).to_le_bytes());
        for one in entries {
            bytes.extend(one);
        }
        // What would be the model itself.
        bytes.extend([0u8; 64]);
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn strings(of: &[&str]) -> Vec<u8> {
        let mut bytes = 8u32.to_le_bytes().to_vec();
        bytes.extend((of.len() as u64).to_le_bytes());
        for one in of {
            bytes.extend(text(one));
        }
        bytes
    }

    #[test]
    fn a_model_is_known_by_what_its_file_says_and_not_by_its_name() {
        let writes = file(
            "speech-model.bin",
            &[
                entry("general.architecture", 8, &text("gemma3")),
                entry("general.name", 8, &text("Gemma 3 4B It")),
                entry("general.file_type", 4, &15u32.to_le_bytes()),
                entry("gemma3.context_length", 4, &131_072u32.to_le_bytes()),
                // Kinds of value that are passed over: a list of texts, a list of numbers, a number with a point.
                entry("tokenizer.ggml.tokens", 9, &strings(&["a", "b", ""])),
                entry(
                    "tokenizer.ggml.scores",
                    9,
                    &[&6u32.to_le_bytes()[..], &2u64.to_le_bytes(), &[0u8; 8]].concat(),
                ),
                entry("general.quantization_version", 6, &[0u8; 4]),
                entry("llama.vocab_only", 7, &[1]),
                // A name that comes after them is still read.
                entry("general.type", 8, &text("model")),
            ],
        );
        let model = look(&writes).unwrap();
        assert_eq!(model.kind, Kind::Language);
        assert_eq!(
            (model.name.as_str(), model.architecture.as_deref()),
            ("Gemma 3 4B It", Some("gemma3"))
        );
        assert_eq!(
            (model.context, model.bytes),
            (Some(131_072), std::fs::metadata(&writes).unwrap().len())
        );
        assert_eq!(model.path, crate::truly(&writes).unwrap());

        let second = file(
            "looks-like-a-model.gguf",
            &[entry("general.architecture", 8, &text("clip"))],
        );
        assert_eq!(look(&second).unwrap().kind, Kind::Projector);
        assert_eq!(look(&second).unwrap().name, "looks-like-a-model");
        let typed = file(
            "typed.gguf",
            &[
                entry("general.type", 8, &text("mmproj")),
                entry("general.architecture", 8, &text("gemma3")),
            ],
        );
        assert_eq!(look(&typed).unwrap().kind, Kind::Projector);
        let numbers = file(
            "numbers.gguf",
            &[
                entry("general.architecture", 8, &text("bert")),
                entry("bert.pooling_type", 4, &1u32.to_le_bytes()),
            ],
        );
        assert_eq!(look(&numbers).unwrap().kind, Kind::Embedder);
        // A 64-bit count of what it holds is read as well as a 32-bit one.
        let long = file(
            "long.gguf",
            &[entry("llama.context_length", 10, &8192u64.to_le_bytes())],
        );
        assert_eq!(look(&long).unwrap().context, Some(8192));

        let dir = writes.parent().unwrap();
        let hears = dir.join("a-language-model.gguf");
        let heard = |ctx: u32, mels: u32| {
            let numbers = [51865, ctx, 384, 6, 4, 448, 384, 6, 4, mels, 1];
            [
                &b"lmgg"[..],
                &numbers
                    .iter()
                    .flat_map(|n: &u32| n.to_le_bytes())
                    .collect::<Vec<_>>(),
            ]
            .concat()
        };
        std::fs::write(&hears, heard(1500, 80)).unwrap();
        let model = look(&hears).unwrap();
        assert_eq!(
            (model.kind, model.name.as_str()),
            (Kind::Speech, "a-language-model")
        );
        assert_eq!(model.architecture.as_deref(), Some("whisper"));
        // An older model of another kind begins with the same word, and is not taken for one that hears.
        for other in [
            heard(2048, 80),
            heard(1500, 64),
            b"lmgg\x01\x00\x00\x00rest".to_vec(),
        ] {
            std::fs::write(&hears, other).unwrap();
            assert!(look(&hears)
                .unwrap_err()
                .why
                .contains("not a model in a form known here"));
        }
        std::fs::write(&hears, heard(1500, 128)).unwrap();
        assert_eq!(look(&hears).unwrap().kind, Kind::Speech);
        // What is put beside a model to change it is not a model.
        let beside = file(
            "adapter.gguf",
            &[entry("general.type", 8, &text("adapter"))],
        );
        assert!(look(&beside).unwrap_err().why.contains("an adapter"));
        let older = file(
            "older.gguf",
            &[entry("general.type", 8, &text("clip-vision"))],
        );
        assert_eq!(look(&older).unwrap().kind, Kind::Projector);
        // A name too long to keep, or one that is not text, is passed over: what follows it is read.
        let long_key = [
            &(70_000u64).to_le_bytes()[..],
            &vec![b'k'; 70_000],
            &4u32.to_le_bytes(),
            &1u32.to_le_bytes(),
        ]
        .concat();
        let odd_key = [
            &2u64.to_le_bytes()[..],
            &[0xff, 0xfe],
            &4u32.to_le_bytes(),
            &1u32.to_le_bytes(),
        ]
        .concat();
        let hidden = file(
            "hidden.gguf",
            &[long_key, odd_key, entry("general.type", 8, &text("mmproj"))],
        );
        assert_eq!(look(&hidden).unwrap().kind, Kind::Projector);
        // Only a number says that a model makes numbers of text.
        let said = file("said.gguf", &[entry("x.pooling_type", 8, &text("mean"))]);
        assert_eq!(look(&said).unwrap().kind, Kind::Language);
        // A name that would turn its line round is shown without what turns it.
        let turned = file(
            "turned.gguf",
            &[entry("general.name", 8, &text("safe\u{202e}fugg.exe"))],
        );
        assert_eq!(look(&turned).unwrap().name, "safefugg.exe");
        // What is not a file is not opened: a pipe would keep the opening waiting.
        #[cfg(unix)]
        {
            let pipe = dir.join("pipe.gguf");
            let made = std::process::Command::new("mkfifo").arg(&pipe).status();
            if made.is_ok_and(|status| status.success()) {
                assert!(look(&pipe).unwrap_err().why.contains("not a file"));
            }
        }
    }

    #[test]
    fn what_is_not_a_model_is_not_taken_for_one_and_what_is_cut_short_is_told_as_far_as_it_goes() {
        let dir = file("x.gguf", &[]).parent().unwrap().to_path_buf();
        for (name, bytes) in [
            ("empty", &b""[..]),
            ("short", b"GG"),
            ("text.gguf", b"not a model at all"),
            ("old.gguf", b"GGUF\x01\x00\x00\x00\x00\x00\x00\x00"),
            ("new.gguf", b"GGUF\x09\x00\x00\x00\x00\x00\x00\x00"),
            ("no-counts.gguf", b"GGUF\x03\x00\x00\x00\x01"),
        ] {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            assert!(
                look(&path)
                    .unwrap_err()
                    .why
                    .contains("not a model in a form known here"),
                "{name}"
            );
        }
        assert!(look(&dir).is_err());
        assert!(look(&dir.join("nothing-there")).is_err());

        // Cut short in the middle of its description: what was read before that is told.
        let whole = file(
            "whole.gguf",
            &[
                entry("general.name", 8, &text("Whole")),
                entry("general.architecture", 8, &text("llama")),
            ],
        );
        let bytes = std::fs::read(&whole).unwrap();
        let cut = dir.join("cut.gguf");
        std::fs::write(&cut, &bytes[..bytes.len() - 64 - 9]).unwrap();
        let model = look(&cut).unwrap();
        assert_eq!((model.name.as_str(), model.architecture), ("Whole", None));
        // A count of entries, or a length, that is a lie does not make it read without end or take memory.
        let mut lie = b"GGUF".to_vec();
        lie.extend(3u32.to_le_bytes());
        lie.extend(0u64.to_le_bytes());
        lie.extend(u64::MAX.to_le_bytes());
        lie.extend(entry("general.name", 8, &u64::MAX.to_le_bytes()));
        let lying = dir.join("lie.gguf");
        std::fs::write(&lying, lie).unwrap();
        assert_eq!(look(&lying).unwrap().name, "lie");
        let mut list = b"GGUF".to_vec();
        list.extend(3u32.to_le_bytes());
        list.extend(0u64.to_le_bytes());
        list.extend(1u64.to_le_bytes());
        list.extend(entry(
            "a",
            9,
            &[&4u32.to_le_bytes()[..], &u64::MAX.to_le_bytes()].concat(),
        ));
        std::fs::write(&lying, list).unwrap();
        assert_eq!(look(&lying).unwrap().kind, Kind::Language);
        // A name that is not one line, or is very long, is shown as one short line.
        let odd = file(
            "odd.gguf",
            &[entry(
                "general.name",
                8,
                &text(&format!("a\nb{}", "x".repeat(300))),
            )],
        );
        let name = look(&odd).unwrap().name;
        assert!(
            name.starts_with("a b") && name.chars().count() <= 121,
            "{name}"
        );
    }

    #[test]
    fn the_catalog_holds_each_file_once_and_forgets_what_is_gone() {
        let a = look(&file(
            "b-file.gguf",
            &[entry("general.name", 8, &text("beta"))],
        ))
        .unwrap();
        let b = look(&file(
            "a-file.gguf",
            &[entry("general.name", 8, &text("Alpha"))],
        ))
        .unwrap();
        let catalog = with(with(with(Vec::new(), a.clone()), b.clone()), a.clone());
        assert_eq!(
            catalog
                .iter()
                .map(|model| model.name.as_str())
                .collect::<Vec<_>>(),
            ["Alpha", "beta"]
        );
        assert_eq!(without(catalog.clone(), &b.path), std::slice::from_ref(&a));
        assert_eq!(without(catalog.clone(), Path::new("/nowhere")), catalog);
        // One whose file is gone is left out; one whose file changed is told as it is now.
        std::fs::remove_file(&b.path).unwrap();
        let numbers = [51865u32, 1500, 384, 6, 4, 448, 384, 6, 4, 80, 1];
        let hears = [
            &b"lmgg"[..],
            &numbers
                .iter()
                .flat_map(|n| n.to_le_bytes())
                .collect::<Vec<_>>(),
        ]
        .concat();
        std::fs::write(&a.path, hears).unwrap();
        let now = refreshed(&catalog);
        assert_eq!(now.len(), 1);
        assert_eq!((now[0].kind, now[0].path.clone()), (Kind::Speech, a.path));
        // As it is kept and told to the page.
        let told = serde_json::to_value(&now[0]).unwrap();
        assert_eq!(told["kind"], "speech");
        assert_eq!(serde_json::from_value::<Model>(told).unwrap(), now[0]);
    }

    fn found(model: &Model, sha: &str) -> Reckoned {
        Reckoned {
            sha256: sha.repeat(32),
            known: format!("{}:{}:17", sha.repeat(32), model.bytes),
            bytes: model.bytes,
            written: model.written.clone(),
        }
    }

    #[test]
    fn what_a_file_was_found_to_be_is_kept_while_the_file_stands_as_it_did() {
        let small = look(&file("kept-small.gguf", &[])).unwrap();
        let large = look(&file(
            "kept-large.gguf",
            &[entry("general.name", 8, &text("Large"))],
        ))
        .unwrap();
        assert!(!small.written.is_empty() && small.reckoned.is_none());
        let catalog = with(with(Vec::new(), large.clone()), small.clone());
        // The smallest is read first: it is soonest done.
        assert_eq!(
            unreckoned(&catalog),
            [small.path.clone(), large.path.clone()]
        );
        let catalog = reckoned_in(catalog, &small.path, found(&small, "ab"));
        assert_eq!(unreckoned(&catalog), std::slice::from_ref(&large.path));
        // Looked at again, the file as it was: what was found of it stays, here and when told.
        let again = refreshed(&catalog);
        assert_eq!(again, catalog);
        let kept = again.iter().find(|model| model.path == small.path).unwrap();
        assert_eq!(kept.reckoned, Some(found(&small, "ab")));
        let told = serde_json::to_value(kept).unwrap();
        assert_eq!(told["reckoned"]["sha256"], "ab".repeat(32));
        assert_eq!(serde_json::from_value::<Model>(told).unwrap(), *kept);
        // A catalog kept before any of this is read as one with nothing found yet.
        let old = r#"{"path":"/m","name":"m","kind":"language","bytes":1,"architecture":null,"context":null}"#;
        let old: Model = serde_json::from_str(old).unwrap();
        assert!(old.reckoned.is_none() && old.written.is_empty());
        assert!(!old.stands(&found(&old, "ab")));
        // What was found of another length, or of another date, is not of this file.
        let other = Reckoned {
            bytes: large.bytes + 1,
            ..found(&large, "cd")
        };
        assert_eq!(
            unreckoned(&reckoned_in(catalog.clone(), &large.path, other)),
            std::slice::from_ref(&large.path)
        );
        let other = Reckoned {
            written: "1".into(),
            ..found(&large, "cd")
        };
        assert_eq!(
            unreckoned(&reckoned_in(catalog.clone(), &large.path, other)),
            std::slice::from_ref(&large.path)
        );
        // Nor what is not what the program says of a file: a catalog is kept in a file, and
        // a hand may have written there.
        for known in [
            "junk",
            "--force",
            &format!("{}:{}:1=/etc/passwd", "cd".repeat(32), large.bytes),
        ] {
            let other = Reckoned {
                known: known.to_string(),
                ..found(&large, "cd")
            };
            assert_eq!(
                unreckoned(&reckoned_in(catalog.clone(), &large.path, other.clone())),
                std::slice::from_ref(&large.path)
            );
            let kept = Model {
                reckoned: Some(other),
                ..large.clone()
            };
            assert_eq!(unreckoned(&refreshed(&[kept])).len(), 1);
        }
        let other = Reckoned {
            sha256: "ef".repeat(32),
            ..found(&large, "cd")
        };
        assert!(!large.stands(&other));
        // Added again, the file as it was: what was found of it stays.
        let again = with(catalog.clone(), look(&small.path).unwrap());
        assert_eq!(again, catalog);
        // Looked at again while things went on: what was added meanwhile is kept, what was
        // taken out stays out, and what was found meanwhile is kept.
        let was = vec![small.clone(), large.clone()];
        let added = look(&file("kept-added.gguf", &[])).unwrap();
        let meanwhile = reckoned_in(
            with(without(was.clone(), &small.path), added.clone()),
            &large.path,
            found(&large, "cd"),
        );
        let now = merged(refreshed(&was), &was, meanwhile);
        let paths: Vec<&PathBuf> = now.iter().map(|model| &model.path).collect();
        assert!(paths.contains(&&added.path) && !paths.contains(&&small.path));
        assert_eq!(unreckoned(&now), std::slice::from_ref(&added.path));
        // Nor is it kept for a model that is not in the catalog.
        let gone = reckoned_in(catalog.clone(), Path::new("/nowhere"), found(&large, "cd"));
        assert_eq!(gone, catalog);
        // The file written again, as long as it was: what was found is let go.
        let opened = File::options().write(true).open(&small.path).unwrap();
        let later =
            std::fs::metadata(&small.path).unwrap().modified().unwrap() + Duration::from_secs(5);
        opened.set_modified(later).unwrap();
        drop(opened);
        let now = refreshed(&catalog);
        assert_eq!(unreckoned(&now).len(), 2);
        // And longer than it was.
        let catalog = reckoned_in(now, &large.path, found(&large, "cd"));
        assert_eq!(unreckoned(&catalog), std::slice::from_ref(&small.path));
        let mut bytes = std::fs::read(&large.path).unwrap();
        bytes.push(0);
        std::fs::write(&large.path, bytes).unwrap();
        assert_eq!(unreckoned(&refreshed(&catalog)).len(), 2);
    }

    #[test]
    fn what_the_program_printed_of_a_file_is_what_it_says_it_is_or_nothing() {
        let sha = "0f".repeat(32);
        let line = |sha: &str, bytes: &str, known: &str| {
            format!(r#"{{"bytes": {bytes}, "file": "/m", "known": "{known}", "sha256": "{sha}"}}"#)
        };
        let known = format!("{sha}:12:1798662646610944167");
        assert_eq!(
            said(&format!("\n{}\n\n", line(&sha, "12", &known))),
            Some((sha.clone(), 12, known.clone()))
        );
        let upper = sha.to_uppercase();
        for amiss in [
            String::new(),
            "made /tmp/x".to_string(),
            // Two lines, where one file was asked of.
            format!("{0}\n{0}", line(&sha, "12", &known)),
            line(&sha[1..], "12", &known[1..]),
            line(&upper, "12", &format!("{upper}:12:1")),
            line(&sha, "13", &known),
            line(&sha, "-12", &known),
            line(&sha, "12", &format!("{sha}:12")),
            line(&sha, "12", &format!("{sha}:12:")),
            line(&sha, "12", &format!("{sha}:12:1:1")),
            line(&sha, "12", &format!("{sha}:12:1=/etc/passwd")),
            line(&sha, "12", &format!("{sha}:12:{}", "1".repeat(20))),
            line(&sha, "12", &format!("{}:12:1", "1".repeat(64))),
        ] {
            assert_eq!(said(&amiss), None, "{amiss}");
        }
        assert_eq!(reading_within(0), Duration::from_secs(120));
        assert_eq!(reading_within(8 << 30), Duration::from_secs(120 + 1024));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_is_read_whole_by_the_program_and_is_nothing_if_it_was_written_meanwhile() {
        use std::os::unix::fs::PermissionsExt;
        let model = look(&file("read-whole.gguf", &[])).unwrap();
        let dir = model.path.parent().unwrap().to_path_buf();
        let sha = "5a".repeat(32);
        let program = |name: &str, script: String| {
            let program = dir.join(name);
            std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            program
        };
        // A program written a moment ago can be "busy" while another test starts one of its own.
        let reckon = |program: &Path, model: &Model| {
            for _ in 0..100 {
                match reckon(program, model) {
                    Err(failed) if failed.why.contains("busy") => {
                        std::thread::sleep(Duration::from_millis(20))
                    }
                    other => return other,
                }
            }
            reckon(program, model)
        };
        let says = |bytes: u64| {
            format!(
                r#"echo '{{"bytes": {bytes}, "file": "x", "known": "{sha}:{bytes}:42", "sha256": "{sha}"}}'"#
            )
        };
        let asked = dir.join("asked");
        let well = program(
            "says-well",
            format!(
                "for arg in \"$@\"; do echo \"$arg\" >> '{}'; done\n{}",
                asked.display(),
                says(model.bytes)
            ),
        );
        let reckoned = reckon(&well, &model).unwrap();
        assert_eq!(
            reckoned,
            Reckoned {
                sha256: sha.clone(),
                known: format!("{sha}:{}:42", model.bytes),
                bytes: model.bytes,
                written: model.written.clone(),
            }
        );
        assert_eq!(
            std::fs::read_to_string(&asked).unwrap(),
            format!("model-digest\n{}\n", model.path.display())
        );
        // It says another length than the catalog saw: not this file.
        let other = program("says-other", says(model.bytes + 1));
        assert!(reckon(&other, &model)
            .unwrap_err()
            .why
            .contains("written while it was read"));
        // It fails, and says why; or says what is not what a file is.
        let fails = program("fails", "echo 'no such file' >&2; exit 2".into());
        assert_eq!(reckon(&fails, &model).unwrap_err().why, "no such file");
        let silent = program("silent", "exit 2".into());
        assert!(reckon(&silent, &model)
            .unwrap_err()
            .why
            .contains("did not say why"));
        let babbles = program("babbles", "echo made".into());
        assert!(reckon(&babbles, &model)
            .unwrap_err()
            .why
            .contains("not what a model's file is"));
        // The file is written while it is read: what was found is of no file there is.
        let writes = program(
            "writes",
            format!(
                "touch -t 200101010000 '{}'\n{}",
                model.path.display(),
                says(model.bytes)
            ),
        );
        assert!(reckon(&writes, &model)
            .unwrap_err()
            .why
            .contains("written while it was read"));
        // And the catalog's look at it was of the file before: nothing is found for it either.
        let stale = Model {
            written: "1".into(),
            ..look(&model.path).unwrap()
        };
        assert!(reckon(&well, &stale).is_err());
    }
}
