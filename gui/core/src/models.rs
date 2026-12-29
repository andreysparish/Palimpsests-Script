//! The models there are on this computer, as the window knows them: each is a
//! file a person pointed to, and what kind of model it is, read from the
//! file's own first lines and not from its name.
//!
//! Two forms are known. GGUF (what llama.cpp reads): a model that writes, a
//! model that makes numbers of text for a search, or the second file of a
//! model that takes pictures. And whisper.cpp's own form: a model that writes
//! down speech. Nothing of a model is run or loaded to find this out: the
//! start of the file is read, within bounds, and no more.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Failed;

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
    let bytes = about.len();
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
            })
        }
        _ => Err(unknown()),
    }
}

/// The catalog with this model in it once, by its file; the newest look at it kept.
pub fn with(mut catalog: Vec<Model>, model: Model) -> Vec<Model> {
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
        .filter_map(|model| look(&model.path).ok())
        .fold(Vec::new(), with)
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
}
