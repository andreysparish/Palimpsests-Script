//! The models' files of a run: named in its description, held to what the
//! description says of them before the run begins, and then named on the
//! record.
//!
//! A run's description may say, of each actor, which models' files it works
//! from (`models`): for each the file, its SHA-256, its length, and when it
//! was last written (in nanoseconds since 1970), as whoever made the run
//! found them; and where it was fetched from, if that was written down.
//!
//! Before any actor is started each file is held to that. By default
//! (`"check_models": "size-and-date"`) it is found to be as long and as old
//! as the description says: a file that was written since is not the one
//! whose SHA-256 was reckoned, and the run does not begin. That is quick,
//! and it is not proof: whoever can write the file can give it its old
//! length and date back. With `"check_models": "sha256"` the file is read
//! whole and its SHA-256 reckoned, which takes as long as reading it does,
//! at every beginning.
//!
//! The record then says, of each, the actor, the file's name, its SHA-256,
//! its length and which of the two was done (`model_named`). What it names
//! is what the description names. That the actor's program reads that file
//! and no other is the description's to arrange, and a confined actor's to
//! be held to by what it is given to read.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::kernel::{MODEL_CHECKS, MODEL_FROM_AT_MOST, MODEL_NAME_AT_MOST};
use crate::model::is_digest;

/// How many models' files one actor may be said to work from.
pub const MODELS_AT_MOST: usize = 16;
/// How much of a file is read at once when its SHA-256 is reckoned.
const AT_ONCE: usize = 1 << 20;

/// A model's file, as a run's description says it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFile {
    pub actor: String,
    pub file: PathBuf,
    /// What the file is called: the last part of its path.
    pub name: String,
    pub sha256: String,
    pub bytes: u64,
    pub modified_ns: u64,
    pub from: Option<String>,
}

/// How a model's file is held to its SHA-256 as a run begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Check {
    #[default]
    SizeAndDate,
    Sha256,
}

impl Check {
    /// As a description says it; `None` for what is neither.
    pub fn read(said: Option<&Value>) -> Option<Check> {
        match said {
            None => Some(Check::default()),
            Some(Value::String(said)) if said == MODEL_CHECKS[0] => Some(Check::SizeAndDate),
            Some(Value::String(said)) if said == MODEL_CHECKS[1] => Some(Check::Sha256),
            Some(_) => None,
        }
    }

    /// As the record says it.
    pub fn name(self) -> &'static str {
        match self {
            Check::SizeAndDate => MODEL_CHECKS[0],
            Check::Sha256 => MODEL_CHECKS[1],
        }
    }
}

fn count(table: &serde_json::Map<String, Value>, key: &str) -> Option<u64> {
    // A whole number from zero up, and no larger than the record can hold.
    table
        .get(key)
        .and_then(Value::as_u64)
        .filter(|&count| count <= i64::MAX as u64)
}

/// The models' files an actor's description names. `what` says whose they are, for a refusal;
/// a path that is not absolute is from `base`.
pub fn read(
    what: &str,
    actor: &str,
    base: &Path,
    said: Option<&Value>,
) -> Result<Vec<ModelFile>, String> {
    let Some(said) = said else {
        return Ok(Vec::new());
    };
    let list = said
        .as_array()
        .filter(|list| list.len() <= MODELS_AT_MOST)
        .ok_or_else(|| {
            format!("{what}: \"models\" is a list of at most {MODELS_AT_MOST} models' files")
        })?;
    let mut models = Vec::new();
    for one in list {
        let wrong = || {
            format!(
                "{what}: a model's file is said by \"file\", \"sha256\" (64 of 0-9 and a-f), \"bytes\" and \
                 \"modified_ns\" (whole numbers), and may say \"from\""
            )
        };
        let table = one.as_object().ok_or_else(wrong)?;
        let known = ["file", "sha256", "bytes", "modified_ns", "from"];
        if table.keys().any(|key| !known.contains(&key.as_str())) {
            return Err(wrong());
        }
        let file = table
            .get("file")
            .and_then(Value::as_str)
            .filter(|file| !file.is_empty() && !file.contains('\0'))
            .ok_or_else(wrong)?;
        let file = if Path::new(file).is_absolute() {
            PathBuf::from(file)
        } else {
            base.join(file)
        };
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| (1..=MODEL_NAME_AT_MOST).contains(&name.chars().count()))
            .ok_or_else(wrong)?;
        let sha256 = table
            .get("sha256")
            .and_then(Value::as_str)
            .filter(|sha256| is_digest(sha256))
            .ok_or_else(wrong)?;
        let from = match table.get("from") {
            None | Some(Value::Null) => None,
            Some(Value::String(from))
                if (1..=MODEL_FROM_AT_MOST).contains(&from.chars().count()) =>
            {
                Some(from.clone())
            }
            Some(_) => return Err(wrong()),
        };
        models.push(ModelFile {
            actor: actor.to_string(),
            file,
            name,
            sha256: sha256.to_string(),
            bytes: count(table, "bytes").ok_or_else(wrong)?,
            modified_ns: count(table, "modified_ns").ok_or_else(wrong)?,
            from,
        });
    }
    Ok(models)
}

/// The SHA-256 of a file, read whole. `alive` is called between the pieces: reading a file of
/// many gigabytes takes a while.
pub fn sha256_of(file: &Path, mut alive: impl FnMut()) -> std::io::Result<String> {
    let mut from = fs::File::open(file)?;
    let mut digest = Sha256::new();
    let mut piece = vec![0u8; AT_ONCE];
    loop {
        let read = from.read(&mut piece)?;
        if read == 0 {
            break;
        }
        digest.update(&piece[..read]);
        alive();
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Hold a model's file to what the run's description says of it. What is said when it is not
/// that file tells what to do about it.
pub fn check(model: &ModelFile, how: Check, alive: impl FnMut()) -> Result<(), String> {
    let shown = model.file.display();
    let not = |why: String| {
        format!(
            "the model's file {shown} of the actor {:?} {why}: if the file was meant to change, the run is to be made again; if not, look at the file first",
            model.actor
        )
    };
    let about =
        fs::metadata(&model.file).map_err(|error| not(format!("cannot be looked at ({error})")))?;
    if !about.is_file() {
        return Err(not("is not a file".into()));
    }
    if about.len() != model.bytes {
        return Err(not(format!(
            "is {} bytes long, and was {} when its SHA-256 was reckoned",
            about.len(),
            model.bytes
        )));
    }
    match how {
        Check::SizeAndDate => {
            let written = about
                .modified()
                .ok()
                .and_then(|written| written.duration_since(UNIX_EPOCH).ok())
                .map(|since| since.as_nanos());
            if written != Some(u128::from(model.modified_ns)) {
                return Err(not(
                    "was written since its SHA-256 was reckoned (its date is another)".into(),
                ));
            }
        }
        Check::Sha256 => {
            let is = sha256_of(&model.file, alive)
                .map_err(|error| not(format!("cannot be read ({error})")))?;
            if is != model.sha256 {
                return Err(not(format!(
                    "has the SHA-256 {is}, and the run was made for {}",
                    model.sha256
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir(test: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("pscript-weights-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    /// A file with something in it, and what a description would say of it.
    fn model(dir: &Path, name: &str, bytes: &[u8]) -> ModelFile {
        let file = dir.join(name);
        fs::write(&file, bytes).unwrap();
        let about = fs::metadata(&file).unwrap();
        let written = about
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap();
        ModelFile {
            actor: "reader".into(),
            file: file.clone(),
            name: name.into(),
            sha256: sha256_of(&file, || {}).unwrap(),
            bytes: about.len(),
            modified_ns: written.as_nanos() as u64,
            from: None,
        }
    }

    /// What is said of a file that was written again: as it is now.
    #[cfg(unix)]
    fn said_again(model: &ModelFile) -> ModelFile {
        let about = fs::metadata(&model.file).unwrap();
        let written = about
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap();
        ModelFile {
            sha256: sha256_of(&model.file, || {}).unwrap(),
            bytes: about.len(),
            modified_ns: written.as_nanos() as u64,
            ..model.clone()
        }
    }

    #[test]
    fn a_description_says_its_models_files_whole_or_is_refused() {
        let base = Path::new("/runs/one");
        let sha = "5f".repeat(32);
        assert_eq!(read("the actor \"a\"", "a", base, None), Ok(Vec::new()));
        assert_eq!(read("x", "a", base, Some(&json!([]))), Ok(Vec::new()));
        let said = json!([
            {"file": "models/toy.gguf", "sha256": sha, "bytes": 7, "modified_ns": 1_767_000_000_000_000_000u64},
            {"file": "/abs/tiny.bin", "sha256": sha, "bytes": 0, "modified_ns": 0, "from": "https://h.example/tiny.bin"},
            {"file": "/abs/other.gguf", "sha256": sha, "bytes": 1, "modified_ns": 1, "from": null},
        ]);
        let models = read("x", "reader", base, Some(&said)).unwrap();
        assert_eq!(models.len(), 3);
        assert_eq!(models[0].file, base.join("models/toy.gguf"));
        assert_eq!(
            (models[0].name.as_str(), models[0].actor.as_str()),
            ("toy.gguf", "reader")
        );
        assert_eq!(
            (models[0].bytes, models[0].modified_ns),
            (7, 1_767_000_000_000_000_000)
        );
        assert_eq!(models[0].from, None);
        assert_eq!(models[1].file, Path::new("/abs/tiny.bin"));
        assert_eq!(
            models[1].from.as_deref(),
            Some("https://h.example/tiny.bin")
        );
        assert_eq!(models[2].from, None);
        let good = json!({"file": "m.gguf", "sha256": sha, "bytes": 7, "modified_ns": 1});
        let with = |key: &str, value: Value| {
            let mut one = good.clone();
            one[key] = value;
            json!([one])
        };
        let without = |key: &str| {
            let mut one = good.clone();
            one.as_object_mut().unwrap().remove(key);
            json!([one])
        };
        let many: Vec<Value> = (0..MODELS_AT_MOST + 1).map(|_| good.clone()).collect();
        for wrong in [
            json!("m.gguf"),
            json!({"file": "m.gguf"}),
            json!(["m.gguf"]),
            json!(many),
            without("file"),
            without("sha256"),
            without("bytes"),
            without("modified_ns"),
            with("file", json!("")),
            with("file", json!("a\0b")),
            with("file", json!(7)),
            with("file", json!("/")),
            with("file", json!(format!("/m/{}.gguf", "n".repeat(255)))),
            with("sha256", json!("5F".repeat(32))),
            with("sha256", json!("5f".repeat(31))),
            with("sha256", json!(7)),
            with("bytes", json!(-1)),
            with("bytes", json!(1.0)),
            with("bytes", json!("7")),
            with("bytes", json!(u64::MAX)),
            with("modified_ns", json!(-1)),
            with("modified_ns", json!(1.5)),
            with("modified_ns", json!(null)),
            with("from", json!("")),
            with("from", json!("h".repeat(MODEL_FROM_AT_MOST + 1))),
            with("from", json!(7)),
            with("more", json!(1)),
        ] {
            let refused = read("the actor \"a\"", "a", base, Some(&wrong));
            assert!(
                refused
                    .as_ref()
                    .is_err_and(|why| why.starts_with("the actor \"a\": ")),
                "{wrong}: {refused:?}"
            );
        }
        let most: Vec<Value> = (0..MODELS_AT_MOST).map(|_| good.clone()).collect();
        assert_eq!(
            read("x", "a", base, Some(&json!(most))).unwrap().len(),
            MODELS_AT_MOST
        );
        let longest = with("file", json!(format!("/m/{}.gguf", "n".repeat(250))));
        assert_eq!(
            read("x", "a", base, Some(&longest)).unwrap()[0]
                .name
                .chars()
                .count(),
            255
        );
        let far = with("from", json!("h".repeat(MODEL_FROM_AT_MOST)));
        assert!(read("x", "a", base, Some(&far)).is_ok());
    }

    #[test]
    fn how_models_are_checked_is_one_of_two_and_the_quick_one_unless_said() {
        assert_eq!(Check::read(None), Some(Check::SizeAndDate));
        assert_eq!(
            Check::read(Some(&json!("size-and-date"))),
            Some(Check::SizeAndDate)
        );
        assert_eq!(Check::read(Some(&json!("sha256"))), Some(Check::Sha256));
        for wrong in [
            json!("SHA256"),
            json!(""),
            json!(true),
            json!(null),
            json!(["sha256"]),
        ] {
            assert_eq!(Check::read(Some(&wrong)), None, "{wrong}");
        }
        assert_eq!(
            (Check::SizeAndDate.name(), Check::Sha256.name()),
            ("size-and-date", "sha256")
        );
        assert!(MODEL_CHECKS.contains(&Check::SizeAndDate.name()));
        assert!(MODEL_CHECKS.contains(&Check::Sha256.name()));
    }

    #[test]
    fn the_sha256_of_a_file_is_reckoned_over_all_of_it() {
        let dir = dir("sha");
        let file = dir.join("abc");
        fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sha256_of(&file, || {}).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        fs::write(&file, b"").unwrap();
        assert_eq!(
            sha256_of(&file, || {}).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        // Longer than is read at once: all of it, and it is said to be alive between the pieces.
        let long = vec![b'a'; AT_ONCE * 2 + 5];
        fs::write(&file, &long).unwrap();
        let mut alive = 0;
        let whole: String = Sha256::digest(&long)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(sha256_of(&file, || alive += 1).unwrap(), whole);
        assert!(alive >= 3, "{alive}");
        assert!(sha256_of(&dir.join("none"), || {}).is_err());
    }

    #[test]
    fn a_file_as_long_and_as_old_as_was_said_is_taken_for_the_one_and_no_other_is() {
        let dir = dir("date");
        let model = model(&dir, "toy.gguf", b"GGUF and the rest");
        assert_eq!(check(&model, Check::SizeAndDate, || {}), Ok(()));
        assert_eq!(check(&model, Check::Sha256, || {}), Ok(()));
        // Another length.
        let longer = ModelFile {
            bytes: model.bytes + 1,
            ..model.clone()
        };
        for how in [Check::SizeAndDate, Check::Sha256] {
            let why = check(&longer, how, || {}).unwrap_err();
            assert!(
                why.contains("bytes long") && why.contains("made again"),
                "{why}"
            );
            assert!(
                why.contains("\"reader\"") && why.contains("toy.gguf"),
                "{why}"
            );
        }
        // Another date, by a single nanosecond either way: not the file that was reckoned.
        for other in [model.modified_ns + 1, model.modified_ns - 1, 0] {
            let dated = ModelFile {
                modified_ns: other,
                ..model.clone()
            };
            let why = check(&dated, Check::SizeAndDate, || {}).unwrap_err();
            assert!(why.contains("written since"), "{why}");
            // Read whole, it is the file whatever its date says.
            assert_eq!(check(&dated, Check::Sha256, || {}), Ok(()));
        }
        // Other bytes of the same length, with the old date given back: the quick check takes
        // it, and the whole one does not.
        fs::write(&model.file, b"GGUF and the rust").unwrap();
        fs::File::options()
            .write(true)
            .open(&model.file)
            .unwrap()
            .set_modified(UNIX_EPOCH + std::time::Duration::from_nanos(model.modified_ns))
            .unwrap();
        assert_eq!(check(&model, Check::SizeAndDate, || {}), Ok(()));
        let why = check(&model, Check::Sha256, || {}).unwrap_err();
        assert!(
            why.contains("has the SHA-256") && why.contains(&model.sha256),
            "{why}"
        );
        // A link to the file is the file it leads to: models are often kept behind links.
        #[cfg(unix)]
        {
            fs::write(&model.file, b"GGUF and the rest").unwrap();
            let linked = ModelFile {
                file: dir.join("link.gguf"),
                ..super::tests::said_again(&model)
            };
            std::os::unix::fs::symlink(&model.file, &linked.file).unwrap();
            assert_eq!(check(&linked, Check::SizeAndDate, || {}), Ok(()));
            assert_eq!(check(&linked, Check::Sha256, || {}), Ok(()));
        }
        // Not there, and not a file.
        let gone = ModelFile {
            file: dir.join("none.gguf"),
            ..model.clone()
        };
        let aside = ModelFile {
            file: dir.clone(),
            ..model.clone()
        };
        for how in [Check::SizeAndDate, Check::Sha256] {
            assert!(check(&gone, how, || {})
                .unwrap_err()
                .contains("cannot be looked at"));
            assert!(check(&aside, how, || {})
                .unwrap_err()
                .contains("is not a file"));
        }
    }
}
