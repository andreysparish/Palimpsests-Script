//! Everything the window does, done once without a window: for trying the
//! core against the real programs.
//!
//!     cargo run --example walk -- <pscript> <pscript-run> <directory> <profile> [<file to put in> [<model's file>]]
//!
//! It makes a run from the profile, puts the file in, begins the run,
//! prints what the run tells, and checks the journal it left. It ends
//! with 0 if the run ended with 0 and the journal held.
//!
//! Given a model's file, it first does what the catalog does with one: has
//! it read whole, once, and then makes a run of it (in `<directory>-named`,
//! which is not begun) and sees that the file was not read whole again and
//! that the run names it by what was found: it stops there if either is not so.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pscript_gui_core::line::Line;
use pscript_gui_core::run::Told;
use pscript_gui_core::{control, files, make, models, run, tools};

/// What the catalog does with a model's file, and a run made of it.
fn named(pscript: &Path, pscript_run: &Path, directory: &Path, file: &Path) {
    let model = models::look(file).expect("a model's file");
    let reckoned = models::reckon(pscript, &model).expect("the file read whole");
    println!("reckoned: {} as {:?}", reckoned.sha256, model.kind);
    let catalog = models::reckoned_in(vec![model.clone()], &model.path, reckoned.clone());
    assert!(models::unreckoned(&catalog).is_empty());
    let wanted = make::Wanted {
        directory: directory.to_path_buf(),
        profile: "pair".into(),
        model: Some(model.path.clone()),
        ..Default::default()
    };
    let args = make::arguments(&wanted, pscript_run, &catalog).expect("the arguments");
    let made = std::process::Command::new(pscript)
        .args(args)
        .env("PYTHONUTF8", "1")
        .output()
        .expect("pscript run");
    let aside = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{aside}");
    let spared = !aside.contains("SHA-256");
    println!("made of a known model without reading it whole: {spared}");
    assert!(spared, "{aside}");
    let run = std::fs::read_to_string(directory.join("run.json")).expect("the run");
    let run: serde_json::Value = serde_json::from_str(&run).expect("the run as JSON");
    let names: Vec<&str> = run["actors"]
        .as_array()
        .expect("the actors")
        .iter()
        .filter_map(|actor| actor["models"][0]["sha256"].as_str())
        .collect();
    let as_reckoned = !names.is_empty() && names.iter().all(|sha| *sha == reckoned.sha256);
    println!(
        "names: {} actor(s), as reckoned: {as_reckoned}",
        names.len()
    );
    assert!(as_reckoned, "{names:?}");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 || args.len() > 6 {
        eprintln!(
            "usage: walk <pscript> <pscript-run> <directory> <profile> [<file to put in> [<model's file>]]"
        );
        std::process::exit(2);
    }
    let (pscript, pscript_run, directory) = (
        Path::new(&args[0]),
        Path::new(&args[1]),
        PathBuf::from(&args[2]),
    );
    let found = tools::probe(Some(pscript), Some(pscript_run), None, &[]);
    println!("tools: {found:?}");
    if let Some(model) = args.get(5) {
        let beside = PathBuf::from(format!("{}-named", args[2]));
        named(pscript, pscript_run, &beside, Path::new(model));
    }
    let profiles = make::profiles(pscript).expect("the profiles");
    let profile = profiles
        .iter()
        .find(|profile| profile.name == args[3])
        .expect("a profile of that name");
    println!(
        "profile: {} takes files: {} models: {:?}",
        profile.name, profile.takes_files, profile.models
    );
    let wanted = make::Wanted {
        directory: directory.clone(),
        profile: profile.name.clone(),
        ..Default::default()
    };
    println!(
        "made: {}",
        make::make(pscript, pscript_run, &wanted, &[])
            .expect("the run made")
            .lines()
            .count()
    );
    let places = control::places(&directory).expect("the run's places");
    println!(
        "actors: {:?}; held: {:?}",
        places.actors,
        control::held(&places)
    );
    if let (Some(file), Some(files_in)) = (args.get(4), &places.files_in) {
        println!(
            "put in: {}",
            files::put_in(files_in, Path::new(file)).expect("the file put in")
        );
    }
    let ended = Arc::new(Mutex::new(None));
    let keep = ended.clone();
    let going = run::begin(pscript_run, &directory, move |told| match told {
        Told::Line {
            line: Line::Event { kind, .. },
        } => println!("  event {kind}"),
        Told::Line {
            line: Line::Said { text },
        } => println!("  said {}", text.chars().take(70).collect::<String>()),
        Told::Line {
            line: Line::Complaint { text },
        } => println!("  complaint {text}"),
        Told::Ended { ended } => *keep.lock().unwrap() = ended.code,
    })
    .expect("the run begun");
    going.wait();
    let code = *ended.lock().unwrap();
    println!("ended with {code:?}; held: {:?}", control::held(&places));
    if let Some(files_out) = &places.files_out {
        for file in files::list(files_out).expect("the files written out") {
            let text = files::read_text(files_out, &file.name).expect("a text");
            println!(
                "out: {} ({} bytes): {}",
                file.name,
                file.size,
                text.text.chars().take(60).collect::<String>()
            );
        }
    }
    let said =
        run::verify(pscript_run, &places.journal, places.key.as_deref()).expect("the journal held");
    println!("journal: {}", said.lines().last().unwrap_or(""));
    std::process::exit(if code == Some(0) { 0 } else { 1 });
}
