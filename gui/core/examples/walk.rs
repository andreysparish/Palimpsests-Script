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

/// What a run holds, listed and answered by the program that makes runs: a message as a run
/// writes it, in a directory a run's description names, and the answer the window gives.
fn held(pscript: &Path, directory: &Path) {
    use pscript_gui_core::held::{self, Answer};
    let _ = std::fs::remove_dir_all(directory);
    let shown = directory.join("held");
    std::fs::create_dir_all(&shown).expect("a directory for what is held");
    std::fs::write(
        directory.join("run.json"),
        r#"{"journal":"journal.jsonl","watchdog":{"dir":"watch"},"held":"held","things":"things"}"#,
    )
    .expect("a description");
    // A file of text that waits, its bytes in the run's store under their digest, as the
    // kernel keeps them: shown whole, and so let through. "# Report\n" is what it says.
    let digest = "497b7725a00101d6cf82489ef502fb0918962b10aaa7279962ab5ec3edc62533";
    let store = directory.join("things").join("store");
    std::fs::create_dir_all(&store).expect("a store");
    std::fs::write(store.join(digest), "# Report\n").expect("a thing");
    let place = serde_json::to_string(&store.join(digest).to_string_lossy()).expect("a place");
    let waits = format!(
        r#"{{"hold":6,"file_out":"report.md","from":"writer","type":"text/markdown","size":9,"labels":[],"digest":"{digest}","thing":{place}}}"#
    );
    std::fs::write(shown.join("6-497b7725.json"), waits).expect("a held file of text");
    let message = format!(
        r#"{{"hold":3,"from":"writer","to":"reader","schema":"report/1","labels":["secret"],"digest":"ab12cd34{}","body":{{"text":"it says"}}}}"#,
        "0".repeat(56)
    );
    std::fs::write(shown.join("3-ab12cd34.json"), message).expect("a held message");
    // A file that waits to be written out whose bytes are not where it says, and a message
    // longer than is shown: not let through from the window, which has not shown them whole.
    let zeros = "0".repeat(56);
    let file = format!(
        r#"{{"hold":4,"file_out":"report.md","from":"writer","type":"text/markdown","size":20,"labels":[],"digest":"ab12cd34{zeros}","thing":"/run/things/ab12"}}"#
    );
    std::fs::write(shown.join("4-ab12cd34.json"), file).expect("a held file");
    let long = format!(
        r#"{{"hold":5,"from":"writer","to":"reader","schema":"report/1","labels":[],"digest":"ab12cd34{zeros}","body":{{"text":"{}"}}}}"#,
        "x".repeat(20_000)
    );
    std::fs::write(shown.join("5-ab12cd34.json"), long).expect("a long held message");
    let places = control::places(directory).expect("the places");
    let listed = held::listed(pscript, &places).expect("what is held");
    let one = &listed.held[0];
    println!(
        "held: {} listed in a place: {}, {} {} from {:?} to {:?}, says {:?}",
        listed.held.len(),
        listed.place,
        one.kind,
        one.name,
        one.from,
        one.to,
        one.shown.as_deref().map(|text| text.contains("it says"))
    );
    held::answer(pscript, &places, &one.name, Answer::Approve).expect("an answer");
    let answer = std::fs::read_to_string(shown.join("3-ab12cd34.approve")).expect("its file");
    println!("held answered as: {}", answer.trim_end());
    let none = held::answer(pscript, &places, "9-00000000", Answer::Reject).is_err();
    println!("held, one that is not there answered: {}", !none);
    let unseen: Vec<bool> = ["4-ab12cd34", "5-ab12cd34"]
        .iter()
        .map(|name| held::answer(pscript, &places, name, Answer::Approve).is_ok())
        .collect();
    let written =
        shown.join("4-ab12cd34.approve").exists() || shown.join("5-ab12cd34.approve").exists();
    println!("held, what is not shown whole let through: {unseen:?}, an answer written: {written}");
    let text = listed.held.iter().find(|thing| thing.name == "6-497b7725");
    println!(
        "held, a file of text in the run's store shown: {:?}, whole: {:?}",
        text.and_then(|thing| thing.shown.as_deref()),
        text.map(|thing| !thing.more)
    );
    held::answer(pscript, &places, "6-497b7725", Answer::Approve).expect("it let through");
    println!(
        "held, a file shown whole let through as: {}",
        std::fs::read_to_string(shown.join("6-497b7725.approve"))
            .expect("its file")
            .trim_end()
    );
    held::answer(pscript, &places, "4-ab12cd34", Answer::Reject).expect("a refusal");
    println!(
        "held, a file refused as: {}",
        std::fs::read_to_string(shown.join("4-ab12cd34.reject"))
            .expect("its file")
            .trim_end()
    );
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
    held(pscript, &PathBuf::from(format!("{}-held", args[2])));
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
    // What the run's policy lets, as the program that made it reads the one it carries; and
    // what was said of it before it was made is the same.
    let rules = pscript_gui_core::rules::described(pscript, &places).expect("the rules");
    let before = pscript_gui_core::rules::of_profile(
        pscript,
        &wanted.profile,
        wanted.files,
        wanted.remember,
        wanted.ask_out,
    )
    .expect("the profile's rules");
    println!(
        "rules said before the run was made are those it carries: {}",
        before == rules
    );
    // As the window asks where a session is made to ask before it writes out, and to remember
    // if its profile has one who can.
    if profile.asks_out {
        let remembers = profile.remembers.as_ref().map(|_| 6);
        let asked = pscript_gui_core::rules::of_profile(
            pscript,
            &wanted.profile,
            Some(200),
            remembers,
            true,
        )
        .expect("the profile's rules, asked to ask and to remember");
        println!(
            "rules of a run asked to ask before it writes out: remembers: {}, files held: {}",
            asked.boards.len() == usize::from(remembers.is_some()),
            !asked.files_out.is_empty() && asked.files_out.iter().all(|rule| rule.hold)
        );
    }
    println!(
        "rules: policy of {} hex, {} message rule(s), {} for files in, {} for files out, {} stop(s), first {:?} to {:?}",
        rules.digest.len(),
        rules.messages.len(),
        rules.files_in.len(),
        rules.files_out.len(),
        rules.stops.len(),
        rules.messages.first().map(|rule| rule.from.clone()),
        rules.messages.first().map(|rule| rule.to.clone()),
    );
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
