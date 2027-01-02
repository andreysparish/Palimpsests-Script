//! Making a run: which profiles there are, and a run from one of them.
//!
//! Both are the Python package's doing (`pscript profiles`, `pscript
//! init`); the window asks for them and reads the answer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::models::{reading_within, refreshed, Model};
use crate::{ran, shown, Failed};

/// Which kinds of model a profile's actors can be given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Models {
    pub language: bool,
    pub vision: bool,
    pub speech: bool,
}

/// A profile, as the window offers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub about: String,
    pub then: String,
    pub actors: Vec<String>,
    pub takes_files: bool,
    pub models: Models,
    /// Which kind of model each actor is given, by its name: `language`, `vision` or `speech`.
    #[serde(default)]
    pub kinds: BTreeMap<String, String>,
    /// Whether a text file is among the files it takes.
    #[serde(default)]
    pub takes_text: bool,
    /// The actor that can be given again what was said before, in a run made to remember.
    #[serde(default)]
    pub remembers: Option<String>,
    /// Whether a run of it can be made to ask a person before a file is written out.
    #[serde(default)]
    pub asks_out: bool,
}

#[derive(Deserialize)]
struct Listed {
    profiles: Vec<Profile>,
}

/// What `pscript profiles` printed, read.
pub fn read_profiles(printed: &str) -> Result<Vec<Profile>, Failed> {
    serde_json::from_str::<Listed>(printed)
        .map(|listed| listed.profiles)
        .map_err(|error| {
            Failed::new(
                "profiles",
                format!("what pscript printed is not a list of profiles: {error}"),
            )
        })
}

/// Run a program to its end and take what it printed: `Failed` with what it
/// said on standard error if it could not be run or ended with a failure.
pub(crate) fn printed(
    what: &'static str,
    command: &mut Command,
    within: Duration,
) -> Result<String, Failed> {
    // What Python prints is read as UTF-8 here, whatever the system's own way of writing is.
    let out = ran(what, command.env("PYTHONUTF8", "1"), within)?;
    if !out.well {
        let said = shown(&out.err, 1200);
        let said = if said.is_empty() {
            "the program failed, and did not say why".to_string()
        } else {
            said
        };
        return Err(Failed::new(what, said));
    }
    Ok(out.out)
}

/// The profiles there are.
pub fn profiles(pscript: &Path) -> Result<Vec<Profile>, Failed> {
    read_profiles(&printed(
        "profiles",
        Command::new(pscript).arg("profiles"),
        Duration::from_secs(30),
    )?)
}

/// A place for a new run of a profile under a directory: `<profile>-1`, or the
/// first after it that is not there yet.
pub fn suggest(under: &Path, profile: &str) -> PathBuf {
    (1..10_000u32)
        .map(|n| under.join(format!("{profile}-{n}")))
        .find(|place| !place.exists())
        .unwrap_or_else(|| under.join(format!("{profile}-new")))
}

/// What a run is to be made from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wanted {
    /// Where: a directory that is not there yet, or is empty.
    pub directory: PathBuf,
    pub profile: String,
    /// A model that writes, for the actors that write. None: the toy model.
    pub model: Option<PathBuf>,
    /// A model that takes pictures and the file that goes with it: both or neither.
    pub vision_model: Option<PathBuf>,
    pub mmproj: Option<PathBuf>,
    /// A model that writes down speech.
    pub speech_model: Option<PathBuf>,
    /// How many tokens a model holds at once. None: what `pscript init` takes unless told.
    pub n_ctx: Option<u32>,
    /// A model of its own for an actor that writes, by the actor's name, in place of `model`.
    #[serde(default)]
    pub models_for: BTreeMap<String, PathBuf>,
    /// How many files the run takes in, one after another. None: one.
    #[serde(default)]
    pub files: Option<u32>,
    /// How many exchanges of what was said before the answering actor is given again. None:
    /// each file is answered by itself.
    #[serde(default)]
    pub remember: Option<u32>,
    /// Whether every file an actor would write out waits for a person to let it through.
    #[serde(default)]
    pub ask_out: bool,
}

impl Wanted {
    /// The models' files this run is made from, each once.
    pub fn files_named(&self) -> Vec<&PathBuf> {
        let mut named: Vec<&PathBuf> = [
            &self.model,
            &self.vision_model,
            &self.mmproj,
            &self.speech_model,
        ]
        .into_iter()
        .flatten()
        .chain(self.models_for.values())
        .collect();
        named.sort();
        named.dedup();
        named
    }
}

/// The models this run is made from, as the catalog has them and as their files are now.
pub fn as_now(wanted: &Wanted, catalog: &[Model]) -> Vec<Model> {
    let named: Vec<Model> = wanted
        .files_named()
        .into_iter()
        .filter_map(|file| catalog.iter().find(|model| &model.path == file))
        .cloned()
        .collect();
    refreshed(&named)
}

/// How many bytes the program reads whole as it makes this run: the models that are not
/// known by their SHA-256. A run is waited for as long as that takes.
pub fn unread(wanted: &Wanted, catalog: &[Model]) -> u64 {
    wanted
        .files_named()
        .into_iter()
        .filter_map(|file| catalog.iter().find(|model| &model.path == file))
        .filter(|model| model.reckoned.is_none())
        .map(|model| model.bytes)
        .sum()
}

/// The arguments `pscript` is given to make this run. Of each of its models that the
/// catalog knows by its SHA-256 it is told so, and does not read that file whole again.
pub fn arguments(
    wanted: &Wanted,
    pscript_run: &Path,
    catalog: &[Model],
) -> Result<Vec<std::ffi::OsString>, Failed> {
    if wanted.profile.is_empty() || wanted.profile.starts_with('-') {
        return Err(Failed::new("make", "no profile is named"));
    }
    if wanted.directory.as_os_str().is_empty() || !wanted.directory.is_absolute() {
        return Err(Failed::new(
            "make",
            "where the run is made is named in full, from the root",
        ));
    }
    if wanted.vision_model.is_some() != wanted.mmproj.is_some() {
        return Err(Failed::new(
            "make",
            "a model that takes pictures is two files: name both",
        ));
    }
    let mut args: Vec<std::ffi::OsString> =
        vec!["init".into(), "--profile".into(), (&wanted.profile).into()];
    let files = [
        ("--model", &wanted.model),
        ("--vision-model", &wanted.vision_model),
        ("--mmproj", &wanted.mmproj),
        ("--speech-model", &wanted.speech_model),
    ];
    for (flag, file) in files {
        if let Some(file) = file {
            if !file.is_absolute() {
                return Err(Failed::new(
                    "make",
                    "a model is named by its file, in full, from the root",
                ));
            }
            args.push(flag.into());
            args.push(file.into());
        }
    }
    for (actor, file) in &wanted.models_for {
        // An actor's name as a manifest writes it: nothing that could be read as anything else.
        let plain = !actor.is_empty()
            && actor.len() <= 64
            && actor
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && !actor.starts_with('-');
        if !plain {
            return Err(Failed::new("make", "that is not an actor's name"));
        }
        if !file.is_absolute() {
            return Err(Failed::new(
                "make",
                "a model is named by its file, in full, from the root",
            ));
        }
        let mut given = std::ffi::OsString::from(format!("{actor}="));
        given.push(file);
        args.push("--model-for".into());
        args.push(given);
    }
    for file in wanted.files_named() {
        let known = catalog
            .iter()
            .find(|model| &model.path == file)
            .and_then(|model| model.reckoned.as_ref());
        if let Some(reckoned) = known {
            let mut given = std::ffi::OsString::from(format!("{}=", reckoned.known));
            given.push(file);
            args.push("--model-digest".into());
            args.push(given);
        }
    }
    if let Some(files) = wanted.files {
        if !(1..=1000).contains(&files) {
            return Err(Failed::new("make", "a run takes from 1 to 1000 files"));
        }
        args.push("--files".into());
        args.push(files.to_string().into());
    }
    if let Some(remember) = wanted.remember {
        if !(1..=64).contains(&remember) {
            return Err(Failed::new(
                "make",
                "a run remembers from 1 to 64 exchanges",
            ));
        }
        if wanted.files.is_none_or(|files| files < 2) {
            return Err(Failed::new(
                "make",
                "a run that takes one file has nothing said before it to remember",
            ));
        }
        args.push("--remember".into());
        args.push(remember.to_string().into());
    }
    if wanted.ask_out {
        if wanted.files.is_none_or(|files| files < 2) {
            return Err(Failed::new(
                "make",
                "a run ends when it has answered the last file it takes, whether or not a file still waits for a person: it is made to ask before it writes out only if it takes several",
            ));
        }
        args.push("--ask-before-out".into());
    }
    if let Some(n_ctx) = wanted.n_ctx {
        if !(256..=10_000_000).contains(&n_ctx) {
            return Err(Failed::new(
                "make",
                "how much a model holds at once is from 256 to 10,000,000 tokens",
            ));
        }
        args.push("--n-ctx".into());
        args.push(n_ctx.to_string().into());
    }
    args.push("--program".into());
    args.push(pscript_run.into());
    // Last, and after `--`: a directory whose name begins with a dash is a directory.
    args.push("--".into());
    args.push((&wanted.directory).into());
    Ok(args)
}

/// Make the run. What `pscript init` said when it had.
pub fn make(
    pscript: &Path,
    pscript_run: &Path,
    wanted: &Wanted,
    catalog: &[Model],
) -> Result<String, Failed> {
    // The files are looked at as they are now: of one that was written since it was read
    // whole, nothing is said to the program, which then reads it itself.
    let catalog = as_now(wanted, catalog);
    let args = arguments(wanted, pscript_run, &catalog)?;
    printed(
        "make",
        Command::new(pscript).args(args),
        reading_within(unread(wanted, &catalog)),
    )
    .map(|said| shown(&said, 4000))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted() -> Wanted {
        Wanted {
            directory: root("runs/desk"),
            profile: "sound".into(),
            ..Wanted::default()
        }
    }

    /// A path from the root, on whichever system this is.
    fn root(rest: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:\\{}", rest.replace('/', "\\")))
        } else {
            PathBuf::from(format!("/{rest}"))
        }
    }

    fn told(wanted: &Wanted) -> Vec<String> {
        let args = arguments(wanted, &root("bin/pscript-run"), &[]).unwrap();
        args.into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_profiles_are_read_as_they_are_printed() {
        let printed = r#"{"profiles": [{"about": "an ear", "actors": ["ear", "writer"],
            "models": {"language": true, "speech": true, "vision": false},
            "name": "sound", "takes_files": true, "then": "put one recording in"}]}"#;
        let profiles = read_profiles(printed).unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "sound");
        assert_eq!(
            profiles[0].models,
            Models {
                language: true,
                vision: false,
                speech: true
            }
        );
        assert!(profiles[0].takes_files);
        assert_eq!(read_profiles("made /tmp/x").unwrap_err().what, "profiles");
        assert_eq!(
            read_profiles(r#"{"profiles": [{"name": "x"}]}"#)
                .unwrap_err()
                .what,
            "profiles"
        );
    }

    #[test]
    fn a_run_is_asked_for_by_its_profile_its_place_and_the_models_named() {
        let run = root("bin/pscript-run").to_string_lossy().into_owned();
        let desk = root("runs/desk").to_string_lossy().into_owned();
        assert_eq!(
            told(&wanted()),
            ["init", "--profile", "sound", "--program", &run, "--", &desk]
        );
        let all = Wanted {
            model: Some(root("m/w.gguf")),
            vision_model: Some(root("m/v.gguf")),
            mmproj: Some(root("m/p.gguf")),
            speech_model: Some(root("m/s.bin")),
            n_ctx: Some(8192),
            ..wanted()
        };
        let said = told(&all);
        let at = |flag: &str| {
            said.iter()
                .position(|arg| arg == flag)
                .map(|i| said[i + 1].clone())
        };
        assert_eq!(
            at("--model"),
            Some(root("m/w.gguf").to_string_lossy().into_owned())
        );
        assert_eq!(
            at("--vision-model"),
            Some(root("m/v.gguf").to_string_lossy().into_owned())
        );
        assert_eq!(
            at("--mmproj"),
            Some(root("m/p.gguf").to_string_lossy().into_owned())
        );
        assert_eq!(
            at("--speech-model"),
            Some(root("m/s.bin").to_string_lossy().into_owned())
        );
        assert_eq!(at("--n-ctx"), Some("8192".into()));
        assert_eq!(said[said.len() - 2..], ["--".to_string(), desk]);
    }

    #[test]
    fn what_cannot_be_asked_for_is_not_asked_for() {
        let run = root("bin/pscript-run");
        let refused = |wanted: Wanted| arguments(&wanted, &run, &[]).unwrap_err().why;
        // A model of its own for an actor: its name, `=`, and the file, as one argument.
        let own = Wanted {
            models_for: [
                ("checker".to_string(), root("m/a=b.gguf")),
                ("author".to_string(), root("m/c.gguf")),
            ]
            .into(),
            ..wanted()
        };
        let said = told(&own);
        let given: Vec<_> = said
            .iter()
            .enumerate()
            .filter(|(_, arg)| *arg == "--model-for")
            .map(|(i, _)| said[i + 1].clone())
            .collect();
        assert_eq!(
            given,
            [
                format!("author={}", root("m/c.gguf").display()),
                format!("checker={}", root("m/a=b.gguf").display())
            ]
        );
        for name in ["", "-x", "a=b", "a b", "a/b", &"x".repeat(65)] {
            let wrong = Wanted {
                models_for: [(name.to_string(), root("m/c.gguf"))].into(),
                ..wanted()
            };
            assert!(refused(wrong).contains("not an actor's name"), "{name}");
        }
        let near = Wanted {
            models_for: [("checker".to_string(), PathBuf::from("c.gguf"))].into(),
            ..wanted()
        };
        assert!(refused(near).contains("in full"));
        // How many files it takes, said only when it is said.
        assert!(!told(&wanted()).iter().any(|arg| arg == "--files"));
        let many = told(&Wanted {
            files: Some(100),
            ..wanted()
        });
        let at = many.iter().position(|arg| arg == "--files").unwrap();
        assert_eq!(many[at + 1], "100");
        for files in [0, 1001] {
            assert!(refused(Wanted {
                files: Some(files),
                ..wanted()
            })
            .contains("from 1 to 1000"));
        }
        assert!(refused(Wanted {
            profile: String::new(),
            ..wanted()
        })
        .contains("no profile"));
        assert!(refused(Wanted {
            profile: "--start".into(),
            ..wanted()
        })
        .contains("no profile"));
        assert!(refused(Wanted {
            directory: PathBuf::from("desk"),
            ..wanted()
        })
        .contains("in full"));
        assert!(refused(Wanted {
            directory: PathBuf::new(),
            ..wanted()
        })
        .contains("in full"));
        assert!(refused(Wanted {
            vision_model: Some(root("v.gguf")),
            ..wanted()
        })
        .contains("two files"));
        assert!(refused(Wanted {
            mmproj: Some(root("p.gguf")),
            ..wanted()
        })
        .contains("two files"));
        assert!(refused(Wanted {
            model: Some(PathBuf::from("w.gguf")),
            ..wanted()
        })
        .contains("by its file"));
        assert!(refused(Wanted {
            n_ctx: Some(255),
            ..wanted()
        })
        .contains("256"));
        assert!(refused(Wanted {
            n_ctx: Some(10_000_001),
            ..wanted()
        })
        .contains("256"));
        assert!(arguments(
            &Wanted {
                n_ctx: Some(256),
                ..wanted()
            },
            &run,
            &[]
        )
        .is_ok());
    }

    #[test]
    fn a_place_is_suggested_that_is_not_there_yet() {
        let under =
            std::env::temp_dir().join(format!("pscript-gui-suggest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&under);
        assert_eq!(suggest(&under, "sound"), under.join("sound-1"));
        std::fs::create_dir_all(under.join("sound-1")).unwrap();
        std::fs::write(under.join("sound-2"), b"").unwrap();
        assert_eq!(suggest(&under, "sound"), under.join("sound-3"));
        assert_eq!(suggest(&under, "pair"), under.join("pair-1"));
    }

    #[test]
    fn a_program_that_cannot_be_run_is_said_to_be_so() {
        assert_eq!(
            profiles(Path::new("/nowhere/pscript")).unwrap_err().what,
            "profiles"
        );
        let failed = make(
            Path::new("/nowhere/pscript"),
            Path::new("/nowhere/run"),
            &wanted(),
            &[],
        )
        .unwrap_err();
        assert_eq!(failed.what, "make");
        assert!(failed.why.contains("could not be run"));
    }

    #[test]
    fn of_a_model_the_catalog_knows_by_its_sha256_the_program_is_told_and_of_no_other() {
        use crate::models::{Kind, Reckoned};
        let model = |name: &str, known: Option<&str>| Model {
            path: root(name),
            name: name.into(),
            kind: Kind::Language,
            bytes: 16 << 20,
            architecture: None,
            context: None,
            written: "7".into(),
            reckoned: known.map(|known| Reckoned {
                sha256: "ab".repeat(32),
                known: known.into(),
                bytes: 16 << 20,
                written: "7".into(),
            }),
        };
        let catalog = [
            model("m/writes.gguf", Some("aa:1:2")),
            model("m/sees.gguf", None),
            model("m/second.gguf", Some("bb:3:4")),
            model("m/hears.bin", Some("cc:5:6")),
            model("m/unused.gguf", Some("dd:7:8")),
        ];
        let wanted = Wanted {
            model: Some(root("m/writes.gguf")),
            vision_model: Some(root("m/sees.gguf")),
            mmproj: Some(root("m/second.gguf")),
            speech_model: Some(root("m/hears.bin")),
            // The same file for an actor of its own: said once.
            models_for: [
                ("checker".to_string(), root("m/writes.gguf")),
                ("other".to_string(), root("m/not-in-the-catalog.gguf")),
            ]
            .into(),
            ..wanted()
        };
        let args: Vec<String> = arguments(&wanted, &root("bin/pscript-run"), &catalog)
            .unwrap()
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let mut said: Vec<&str> = args
            .iter()
            .zip(args.iter().skip(1))
            .filter(|(flag, _)| *flag == "--model-digest")
            .map(|(_, value)| value.as_str())
            .collect();
        said.sort();
        let of = |known: &str, name: &str| format!("{known}={}", root(name).display());
        assert_eq!(
            said,
            [
                of("aa:1:2", "m/writes.gguf"),
                of("bb:3:4", "m/second.gguf"),
                of("cc:5:6", "m/hears.bin"),
            ]
        );
        assert_eq!(wanted.files_named().len(), 5);
        // What is not known yet is read as the run is made, and is waited for: each file once.
        assert_eq!(unread(&wanted, &catalog), 16 << 20);
        assert_eq!(unread(&wanted, &[]), 0);
        // Files that are not there are not models as they are now.
        assert!(as_now(&wanted, &catalog).is_empty());
        // With nothing known, nothing is said.
        assert!(!told(&wanted).contains(&"--model-digest".to_string()));
    }

    #[test]
    fn of_a_file_written_since_it_was_read_whole_nothing_is_said_and_it_is_waited_for() {
        use crate::models::{look, reckoned_in, Reckoned};
        let dir = std::env::temp_dir().join(format!("pscript-gui-make-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("as-now.gguf");
        let start = [&b"GGUF"[..], &3u32.to_le_bytes(), &[0u8; 16]].concat();
        std::fs::write(&file, &start).unwrap();
        let model = look(&file).unwrap();
        let sha = "ab".repeat(32);
        let found = Reckoned {
            known: format!("{sha}:{}:5", model.bytes),
            sha256: sha,
            bytes: model.bytes,
            written: model.written.clone(),
        };
        let catalog = reckoned_in(vec![model.clone()], &model.path, found);
        let wanted = Wanted {
            model: Some(model.path.clone()),
            ..wanted()
        };
        let digests = |catalog: &[Model]| {
            arguments(&wanted, &root("bin/pscript-run"), catalog)
                .unwrap()
                .iter()
                .filter(|arg| *arg == "--model-digest")
                .count()
        };
        let now = as_now(&wanted, &catalog);
        assert_eq!((digests(&now), unread(&wanted, &now)), (1, 0));
        // Written again, and longer: the catalog still has what was found, the file does not bear it out.
        std::fs::write(&file, [&start[..], &[0u8; 100]].concat()).unwrap();
        assert_eq!(digests(&catalog), 1);
        let now = as_now(&wanted, &catalog);
        assert_eq!(
            (digests(&now), unread(&wanted, &now)),
            (0, model.bytes + 100)
        );
    }

    #[test]
    fn a_run_is_made_to_remember_only_if_it_takes_several_files() {
        let many = Wanted {
            profile: "documents".into(),
            files: Some(200),
            remember: Some(6),
            ..wanted()
        };
        let said = told(&many);
        let at = said.iter().position(|arg| arg == "--remember").unwrap();
        assert_eq!(said[at + 1], "6");
        assert!(!told(&Wanted {
            remember: None,
            ..many.clone()
        })
        .contains(&"--remember".to_string()));
        let run = root("bin/pscript-run");
        let asked = |files, remember| {
            arguments(
                &Wanted {
                    files,
                    remember: Some(remember),
                    ..many.clone()
                },
                &run,
                &[],
            )
        };
        for (files, remember, why) in [
            (None, 6, "nothing said before it"),
            (Some(1), 6, "nothing said before it"),
            (Some(200), 0, "from 1 to 64"),
            (Some(200), 65, "from 1 to 64"),
        ] {
            let refused = asked(files, remember).unwrap_err().why;
            assert!(refused.contains(why), "{files:?} {remember}: {refused}");
        }
        for (files, remember) in [(Some(2), 1), (Some(1000), 64)] {
            assert!(asked(files, remember).is_ok(), "{files:?} {remember}");
        }
        // What an earlier page asks for says nothing of remembering, and is taken.
        let old = r#"{"directory":"/r","profile":"documents","model":null,"vision_model":null,
            "mmproj":null,"speech_model":null,"n_ctx":null}"#;
        assert_eq!(serde_json::from_str::<Wanted>(old).unwrap().remember, None);
        // And a profile listed by an earlier pscript is one that cannot be made to remember.
        let listed = r#"{"profiles":[{"name":"p","about":"","then":"","actors":["a"],"takes_files":true,
            "models":{"language":true,"vision":false,"speech":false}}]}"#;
        assert_eq!(read_profiles(listed).unwrap()[0].remembers, None);
        let listed = listed.replace(
            r#""takes_files":true,"#,
            r#""takes_files":true,"remembers":"a","#,
        );
        assert_eq!(
            read_profiles(&listed).unwrap()[0].remembers.as_deref(),
            Some("a")
        );
    }

    #[test]
    fn a_run_is_made_to_ask_before_it_writes_out_only_if_it_takes_several_files() {
        let many = Wanted {
            profile: "documents".into(),
            files: Some(200),
            ask_out: true,
            ..wanted()
        };
        assert!(told(&many).contains(&"--ask-before-out".to_string()));
        assert!(!told(&Wanted {
            ask_out: false,
            ..many.clone()
        })
        .contains(&"--ask-before-out".to_string()));
        let run = root("bin/pscript-run");
        for files in [None, Some(1)] {
            let refused = arguments(
                &Wanted {
                    files,
                    ..many.clone()
                },
                &run,
                &[],
            )
            .unwrap_err()
            .why;
            assert!(
                refused.contains("whether or not a file still waits"),
                "{refused}"
            );
        }
        // What an earlier page asks for, and what an earlier pscript lists, say nothing of it.
        let old = r#"{"directory":"/r","profile":"documents","model":null,"vision_model":null,
            "mmproj":null,"speech_model":null,"n_ctx":null}"#;
        assert!(!serde_json::from_str::<Wanted>(old).unwrap().ask_out);
        let listed = r#"{"profiles":[{"name":"p","about":"","then":"","actors":["a"],"takes_files":true,
            "models":{"language":true,"vision":false,"speech":false}}]}"#;
        assert!(!read_profiles(listed).unwrap()[0].asks_out);
    }
}
