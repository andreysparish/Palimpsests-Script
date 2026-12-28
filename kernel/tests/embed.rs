//! A run with an embedder finds by meaning what a question's words do not
//! find, keeps what the embedder said, and does not begin with one that
//! does not answer.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");
const EMBEDDER: &str = env!("CARGO_BIN_EXE_pscript-stub-embedder");

fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-embed-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    if cfg!(windows) {
        path
    } else {
        path.canonicalize().unwrap()
    }
}

const ROAD: &str = "An automobile must halt at the barrier.\n";
const BOAT: &str = "A vessel keeps to the right of the channel.\n";
const WATCH: &str = "The watchdog makes a full stop sure.\n";

/// The texts of the laws, in a directory beside the runs that read them.
fn laws(dir: &Path) {
    let laws = dir.join("knowledge").join("laws");
    fs::create_dir_all(&laws).unwrap();
    fs::write(laws.join("road.txt"), ROAD).unwrap();
    fs::write(laws.join("boat.txt"), BOAT).unwrap();
    fs::write(laws.join("watch.txt"), WATCH).unwrap();
}

fn search(query: &str) -> Value {
    json!({"op": "search", "collection": "laws", "query": query})
}

/// A run in `dir/<name>` of one analyst who asks these questions, with this embedder (`more` is
/// put over what an embedder of the tests is described by).
fn described(dir: &Path, name: &str, asks: &[&str], more: Option<Value>) -> (PathBuf, Value) {
    let base = dir.join(name);
    let own = base.join("analyst-own");
    fs::create_dir_all(&own).unwrap();
    let steps: Vec<Value> = asks.iter().map(|ask| search(ask)).collect();
    fs::write(own.join("steps.json"), json!(steps).to_string()).unwrap();
    let mut run = json!({
        "policy": {
            "version": 1,
            "allow": {"search": [{"actor": "analyst", "collection": "laws", "max_passages": 2}]},
        },
        "actors": [{
            "manifest": {"actor": {"id": "analyst", "class": "deliberative"}},
            "program": STUB,
            "args": ["analyst-own/steps.json", "analyst-own/answers.json"],
            "writes": ["analyst-own"],
        }],
        "journal": "journal.pala",
        "knowledge": dir.join("knowledge").to_str().unwrap(),
        "confine": "none",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
    });
    if let Some(more) = more {
        let log = dir.join("asked.log");
        let mut embedder = json!({
            "name": "words",
            "dims": 64,
            "program": EMBEDDER,
            "args": ["--same", "car=automobile", "--same", "stop=halt", "--log", log.to_str().unwrap()],
            "index": dir.join("index").to_str().unwrap(),
        });
        for (key, value) in more.as_object().unwrap() {
            embedder[key] = value.clone();
        }
        run["embedder"] = embedder;
    }
    (base, run)
}

/// Run it to its end; what it said, and what it ended with.
fn run(base: &Path, run: &Value) -> (String, Option<i32>) {
    let file = base.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    let done = Command::new(RUN).arg(&file).output().unwrap();
    (String::from_utf8(done.stdout).unwrap(), done.status.code())
}

/// What the analyst was answered: for each question, the texts of the passages, in their order.
fn found(base: &Path) -> Vec<Vec<String>> {
    let file = base.join("analyst-own").join("answers.json");
    let answers: Vec<Value> = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    answers
        .iter()
        .map(|answer| {
            assert_eq!(answer["r"], "ok", "{answer}");
            let passages = answer["v"]["passages"].as_array().unwrap();
            let text = |p: &Value| p["text"].as_str().unwrap().to_string();
            passages.iter().map(text).collect()
        })
        .collect()
}

/// The directory an embedder's answers are kept in: under its name, how many numbers it gives,
/// and a mark of how it is started.
fn kept_under(dir: &Path, begins: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir.join("index")) else {
        return Vec::new();
    };
    let named = |path: &PathBuf| {
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        name.starts_with(begins) && name.len() == begins.len() + 8
    };
    (entries.map(|entry| entry.unwrap().path()))
        .filter(named)
        .collect()
}

fn asked(dir: &Path) -> Vec<String> {
    let log = fs::read_to_string(dir.join("asked.log")).unwrap_or_default();
    log.lines().map(str::to_string).collect()
}

const ASKS: [&str; 4] = ["car stop", "watchdog", "zebra", "the channel of a vessel"];

#[test]
fn a_question_in_other_words_finds_the_text_and_what_the_embedder_said_is_kept() {
    let dir = dir("finds");
    laws(&dir);
    // By words alone, a car that stops finds no automobile that halts.
    let (base, plain) = described(&dir, "words", &ASKS, None);
    let (said, code) = run(&base, &plain);
    assert_eq!(code, Some(0), "{said}");
    let by_words = found(&base);
    assert_eq!(by_words[0], [WATCH.trim_end()], "the word `stop` alone");
    assert_eq!(by_words[2], Vec::<String>::new());
    assert!(!said.contains("embedder"), "{said}");

    let (base, with) = described(&dir, "meaning", &ASKS, Some(json!({})));
    let (said, code) = run(&base, &with);
    assert_eq!(code, Some(0), "{said}");
    let by_meaning = found(&base);
    // The text that says it in other words is found; the one that has the word too comes first.
    assert_eq!(by_meaning[0], [WATCH.trim_end(), ROAD.trim_end()]);
    assert_eq!(by_meaning[1][0], WATCH.trim_end());
    // Nothing has the word and nothing lies near it: nothing is found, as before.
    assert_eq!(by_meaning[2], Vec::<String>::new());
    assert_eq!(by_meaning[3][0], BOAT.trim_end());
    for line in [
        "embedder: words (64 numbers a text), its answers kept in ",
        "; NOT confined",
        "knowledge: where the 3 passage(s) of \"laws\" lie is known: 3 asked of the embedder now, the rest kept from before",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    // The passages asked about in one lot, whatever documents they are of; and each question.
    let mut first = asked(&dir);
    first.sort();
    assert_eq!(
        first,
        ["passage 3", "query 1", "query 1", "query 1", "query 1"]
    );
    // Its place of work is cleared, and what it said is kept under its name: a file a document.
    let index = dir.join("index");
    assert_eq!(fs::read_dir(index.join("work")).unwrap().count(), 0);
    let under = kept_under(&dir, "words-64-");
    assert_eq!(under.len(), 1, "{under:?}");
    let kept: Vec<PathBuf> = fs::read_dir(&under[0])
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(kept.len(), 3, "{kept:?}");
    assert!(kept.iter().all(|path| {
        let name = path.file_name().unwrap().to_str().unwrap();
        name.len() == 64 + 4
            && name.ends_with(".vec")
            && fs::metadata(path).unwrap().len() == 12 + 8 + 64 * 4
    }));

    // Another run: nothing is asked about again but the questions, and the answers are the same.
    let (base, again) = described(&dir, "again", &ASKS, Some(json!({})));
    let (said, code) = run(&base, &again);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("lie is known: 0 asked of the embedder now"),
        "{said}"
    );
    assert_eq!(found(&base), by_meaning);
    assert_eq!(asked(&dir).len(), 5 + 4);

    // What is kept and is not what it should be is asked for anew: a file cut short, one that is
    // for other passages, one of another embedder's length; and a text that changed is new.
    let mut kept = kept;
    kept.sort();
    fs::write(&kept[0], &fs::read(&kept[0]).unwrap()[..40]).unwrap();
    let mut other = fs::read(&kept[1]).unwrap();
    other[12] ^= 1; // where its passage begins
    fs::write(&kept[1], other).unwrap();
    fs::write(
        dir.join("knowledge").join("laws").join("boat.txt"),
        "A vessel keeps to the left.\n",
    )
    .unwrap();
    let (base, mended) = described(&dir, "mended", &ASKS[..1], Some(json!({})));
    let (said, code) = run(&base, &mended);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(found(&base)[0], by_meaning[0]);
    // The changed text is new, and the two files that would not do are made again: two or
    // three asked about, in one lot, as the changed text's file was or was not one of the two.
    let lines = asked(&dir);
    let again: Vec<&String> = (lines[9..].iter())
        .filter(|line| line.starts_with("passage "))
        .collect();
    assert!(
        again == ["passage 2"] || again == ["passage 3"],
        "{lines:?}"
    );
    let again = &again[0]["passage ".len()..];
    assert!(
        said.contains(&format!("{again} asked of the embedder now")),
        "{said}"
    );
    for path in &kept[..2] {
        assert_eq!(fs::metadata(path).unwrap().len(), 12 + 8 + 64 * 4);
    }
    // An embedder that gives other numbers keeps its answers apart.
    let (base, short) = described(
        &dir,
        "short",
        &ASKS[..1],
        Some(json!({"dims": 32, "args": ["--dims", "32"]})),
    );
    let (said, code) = run(&base, &short);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("3 asked of the embedder now"), "{said}");
    assert_eq!(kept_under(&dir, "words-32-").len(), 1);
    // And so does the same program started with other words: it may be another model.
    let other = json!({"args": ["--same", "car=vessel"]});
    let (base, other) = described(&dir, "other", &ASKS[..1], Some(other));
    let (said, code) = run(&base, &other);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("3 asked of the embedder now"), "{said}");
    assert_eq!(kept_under(&dir, "words-64-").len(), 2);
    // What a run that was cut off left in the place of work is cleared as the next begins.
    let left = dir.join("index").join("work").join("left").join("out");
    fs::create_dir_all(&left).unwrap();
    fs::write(left.join("vectors"), "x").unwrap();
    let (base, clean) = described(&dir, "clean", &ASKS[..1], Some(json!({})));
    let (said, code) = run(&base, &clean);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(
        fs::read_dir(dir.join("index").join("work"))
            .unwrap()
            .count(),
        0
    );

    // How alike a passage must be to count as near: with a number none comes to, words alone.
    let (base, far) = described(&dir, "far", &ASKS, Some(json!({"at_least": 1.0})));
    let (said, code) = run(&base, &far);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(found(&base)[0], by_words[0]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_run_does_not_begin_with_an_embedder_that_does_not_answer() {
    let dir = dir("refused");
    laws(&dir);
    for (wrong, why) in [
        ("fail", "it failed (it ended with 3)"),
        (
            "short",
            "it did not write 768 bytes of numbers, 256 for each of 3 text(s)",
        ),
        ("nothing", "it did not write 768 bytes of numbers"),
        (
            "nan",
            "it wrote what is no number, or nothing but zeros for a text",
        ),
        (
            "zeros",
            "it wrote what is no number, or nothing but zeros for a text",
        ),
        ("slow", "it took too long"),
    ] {
        let more = json!({"args": ["--wrong", wrong], "wait_ms": 400});
        let (base, with) = described(&dir, wrong, &ASKS[..1], Some(more));
        let (said, code) = run(&base, &with);
        assert_ne!(code, Some(0), "{wrong}: {said}");
        assert!(
            said.contains(&format!("the embedder did not answer for \"laws\": {why}")),
            "{wrong}: {said}"
        );
        // Nothing began: no actor was answered, nothing is kept, and another run may begin here.
        assert!(!base.join("analyst-own").join("answers.json").exists() || found(&base).is_empty());
        assert!(!base.join("watch").join("running").exists(), "{wrong}");
        assert!(kept_under(&dir, "words-64-").is_empty(), "{wrong}");
        assert_eq!(
            fs::read_dir(dir.join("index").join("work"))
                .unwrap()
                .count(),
            0
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_question_the_embedder_does_not_answer_for_is_searched_for_by_words() {
    let dir = dir("words");
    laws(&dir);
    for wrong in ["query-fail", "query-nan", "query-nothing", "query-slow"] {
        let log = dir.join(format!("{wrong}.log"));
        let more = json!({
            "args": ["--wrong", wrong, "--same", "car=automobile", "--log", log.to_str().unwrap()],
            "wait_ms": 300,
        });
        // Five questions: it is asked for three, and after three unanswered not again.
        let asks = ["car stop", "watchdog", "car stop", "watchdog", "car stop"];
        let (base, with) = described(&dir, wrong, &asks, Some(more));
        let (said, code) = run(&base, &with);
        assert_eq!(code, Some(0), "{wrong}: {said}");
        let got = found(&base);
        assert_eq!(got.len(), 5);
        assert!(
            got.iter().all(|found| found == &[WATCH.trim_end()]),
            "{wrong}: {got:?}"
        );
        let told = "knowledge: the embedder did not answer for a question (";
        assert_eq!(said.matches(told).count(), 3, "{wrong}: {said}");
        assert!(
            said.contains("): it was searched for by words alone"),
            "{said}"
        );
        let over = "knowledge: the embedder did not answer for 3 questions one after another: it is not asked again in this run";
        assert_eq!(said.matches(over).count(), 1, "{wrong}: {said}");
        let log = fs::read_to_string(&log).unwrap();
        assert_eq!(log.matches("query 1").count(), 3, "{wrong}: {log}");
        assert_eq!(
            fs::read_dir(dir.join("index").join("work"))
                .unwrap()
                .count(),
            0
        );
    }
    // One it answers for between two it does not: it is asked each time.
    let log = dir.join("some.log");
    let more = json!({"args": ["--wrong", "query-fail-odd", "--log", log.to_str().unwrap()]});
    let asks = ["car stop"; 6];
    let (base, with) = described(&dir, "some", &asks, Some(more));
    let (said, code) = run(&base, &with);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(
        fs::read_to_string(&log).unwrap().matches("query 1").count(),
        6
    );
    assert!(!said.contains("it is not asked again"), "{said}");
    assert_eq!(
        said.matches("did not answer for a question").count(),
        3,
        "{said}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_embedder_is_described_as_one_is_and_keeps_a_place_of_its_own() {
    let dir = dir("described");
    laws(&dir);
    let knowledge = dir.join("knowledge");
    let inside = knowledge.join("index");
    let cases = [
        (
            json!({"dims": 0}),
            "\"dims\" is how many numbers it gives for a text: 1 to 4096",
        ),
        (json!({"dims": 4097}), "\"dims\" is how many numbers"),
        (json!({"dims": "64"}), "\"dims\" is how many numbers"),
        (
            json!({"name": "Big Model"}),
            "\"name\" is what its answers are kept under",
        ),
        (json!({"name": ""}), "the embedder needs \"name\", as text"),
        (
            json!({"program": 5}),
            "the embedder needs \"program\", as text",
        ),
        (json!({"program": "no-such-program-here"}), "the embedder: "),
        (
            json!({"index": ""}),
            "the embedder needs \"index\", as text",
        ),
        (
            json!({"index": inside.to_str().unwrap()}),
            "is a directory of its own",
        ),
        (
            json!({"index": knowledge.parent().unwrap().to_str().unwrap()}),
            "is a directory of its own",
        ),
        (
            json!({"wait_ms": 5}),
            "\"wait_ms\" must be a whole number from 100 to 3600000",
        ),
        (json!({"args": "one"}), "\"args\" must be a list of texts"),
        (json!({"reads": ["no/such/place"]}), "\"reads\": "),
        (
            json!({"at_least": 1.5}),
            "\"at_least\" is a number from 0 to 1",
        ),
        (
            json!({"at_least": "0.2"}),
            "\"at_least\" is a number from 0 to 1",
        ),
        (
            json!({"model": "x"}),
            "the embedder must be a table of name, dims, program, index",
        ),
    ];
    for (n, (more, why)) in cases.iter().enumerate() {
        let (base, with) = described(&dir, &format!("case-{n}"), &ASKS[..1], Some(more.clone()));
        let (said, code) = run(&base, &with);
        assert_ne!(code, Some(0), "{more}: {said}");
        assert!(said.contains(why), "{more}: {said}");
    }
    // Where its answers are kept is a place of the run's own: nothing else the run names is in
    // it or around it, and no actor is given it or anything in it.
    let (base, mut with) = described(&dir, "around", &ASKS[..1], Some(json!({})));
    with["embedder"]["index"] = json!(base.to_str().unwrap());
    let (said, code) = run(&base, &with);
    assert_ne!(code, Some(0), "{said}");
    assert!(
        said.contains("the embedder's \"index\" is a directory of its own"),
        "{said}"
    );
    fs::create_dir_all(dir.join("index").join("words")).unwrap();
    for given in ["index", "index/words"] {
        let (base, mut with) = described(&dir, "given", &ASKS[..1], Some(json!({})));
        let path = dir.join(given);
        with["actors"][0]["reads"] = json!([path.to_str().unwrap()]);
        let (said, code) = run(&base, &with);
        assert_ne!(code, Some(0), "{given}: {said}");
        assert!(
            said.contains("is given to an actor, and where those texts lie is kept lies there"),
            "{given}: {said}"
        );
    }
    // An embedder is for what a run keeps to be read.
    let (base, mut with) = described(&dir, "alone", &[], Some(json!({})));
    with.as_object_mut().unwrap().remove("knowledge");
    with["policy"] = json!({"version": 1});
    let (said, code) = run(&base, &with);
    assert_ne!(code, Some(0), "{said}");
    assert!(
        said.contains("\"embedder\" goes with \"knowledge\""),
        "{said}"
    );
    let (base, mut with) = described(&dir, "list", &ASKS[..1], Some(json!({})));
    with["embedder"] = json!(["words"]);
    let (said, _) = run(&base, &with);
    assert!(said.contains("the embedder must be a table"), "{said}");
    assert!(asked(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

/// Where the system confines a process, the embedder is confined as a converter is: it answers
/// from the texts it is given and writes where it is let, and what it said is kept from the
/// actors as the texts are.
#[test]
fn a_confined_embedder_answers_and_what_it_said_is_not_an_actors_to_read() {
    if !pscript_confine::probe().files {
        return;
    }
    let dir = dir("confined");
    laws(&dir);
    let more = json!({"args": ["--same", "car=automobile", "--same", "stop=halt"]});
    let (base, mut with) = described(&dir, "run", &[], Some(more));
    with.as_object_mut().unwrap().remove("confine");
    // Something that stands where the answers are kept, before the run.
    let note = dir.join("index").join("note.txt");
    fs::create_dir_all(dir.join("index")).unwrap();
    fs::write(&note, "kept").unwrap();
    let steps = json!([
        search("car stop"),
        {"stub": "try", "read": note},
        {"stub": "try", "write": dir.join("index").join("planted.vec")},
    ]);
    fs::write(
        base.join("analyst-own").join("steps.json"),
        steps.to_string(),
    )
    .unwrap();
    let (said, code) = run(&base, &with);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("; confined to the texts it is given and the file it writes"),
        "{said}"
    );
    let file = base.join("analyst-own").join("answers.json");
    let got: Vec<Value> = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    let texts: Vec<&str> = got[0]["v"]["passages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, [WATCH.trim_end(), ROAD.trim_end()], "{got:?}");
    assert_eq!(got[1], json!("refused"), "{got:?}");
    assert_eq!(got[2], json!("refused"), "{got:?}");
    assert_eq!(kept_under(&dir, "words-64-").len(), 1);
    assert!(!dir.join("index").join("planted.vec").exists());
    let _ = fs::remove_dir_all(&dir);
}

/// A run asked to end while its passages are asked about ends between two lots, as one asked to
/// end, with nothing asked of any actor.
#[test]
fn a_run_asked_to_end_while_the_embedder_is_asked_ends_as_asked() {
    let dir = dir("asked");
    let laws = dir.join("knowledge").join("laws");
    fs::create_dir_all(&laws).unwrap();
    // More passages than are asked about at once: two lots.
    for n in 0..300 {
        fs::write(laws.join(format!("{n}.txt")), format!("text number {n}\n")).unwrap();
    }
    let end = dir.join("run").join("watch").join("end");
    let log = dir.join("asked.log");
    // The embedder itself asks the run to end, as it is started for the first lot.
    let args = json!({"args": ["--touch", end.to_str().unwrap(), "--log", log.to_str().unwrap()]});
    let (base, with) = described(&dir, "run", &ASKS[..1], Some(args));
    let (said, code) = run(&base, &with);
    assert_eq!(code, Some(6), "{said}");
    assert!(
        said.contains("the run was asked to end while the embedder was asked where its texts lie: nothing was asked of any actor"),
        "{said}"
    );
    assert_eq!(asked(&dir), ["passage 256"]);
    assert!(!end.exists() && !base.join("watch").join("running").exists());
    assert!(!base.join("analyst-own").join("answers.json").exists() || found(&base).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn where_the_answers_are_kept_is_one_runs_at_a_time() {
    let dir = dir("one");
    laws(&dir);
    // Held as a run holds it: by a lock on a file in it.
    fs::create_dir_all(dir.join("index")).unwrap();
    let lock = fs::File::create(dir.join("index").join("lock")).unwrap();
    lock.try_lock().unwrap();
    let (base, with) = described(&dir, "second", &ASKS[..1], Some(json!({})));
    let (said, code) = run(&base, &with);
    assert_ne!(code, Some(0), "{said}");
    assert!(said.contains(": in use by another run"), "{said}");
    assert!(asked(&dir).is_empty());
    drop(lock);
    let (said, code) = run(&base, &with);
    assert_eq!(code, Some(0), "{said}");
    let _ = fs::remove_dir_all(&dir);
}
