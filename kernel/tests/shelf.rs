//! A run that keeps texts to be read answers what its actors ask of them,
//! and the journal says what each was shown.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-shelf-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    if cfg!(windows) {
        path
    } else {
        path.canonicalize().unwrap()
    }
}

const STOPS: &str = "# Stops\r\n\r\nA full stop ends every actor at once.\r\n\r\nThe watchdog makes a full stop sure, whatever the kernel does.\n";
const JOURNAL: &str =
    "Журнал — це ланцюг записів.\n\nКожен запис названо дайджестом попереднього.\n";

fn search(collection: &str, query: &str) -> Value {
    json!({"op": "search", "collection": collection, "query": query})
}

/// An analyst who asks, then tries a tool; and a clerk whom no rule lets ask.
fn described(dir: &Path, knowledge: Option<&str>) -> Value {
    let actor = |id: &str, steps: Value| {
        let own = dir.join(format!("{id}-own"));
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("steps.json"), steps.to_string()).unwrap();
        json!({
            "manifest": {"actor": {"id": id, "class": "deliberative"}},
            "program": STUB,
            "args": [format!("{id}-own/steps.json"), format!("{id}-own/answers.json")],
            "writes": [format!("{id}-own")],
        })
    };
    let add = json!({"op": "tool_call", "tool": "add", "args": {}});
    let mut run = json!({
        "policy": {
            "version": 1,
            "allow": {
                "tool": [{"actor": ["analyst", "clerk"], "tool": "add"}],
                // The rule for the notes first: how many passages the laws may answer with is its own
                // rule's to say, and not the first rule's.
                "search": [
                    {"actor": "analyst", "collection": "notes", "returns_untrusted": false},
                    {"actor": "analyst", "collection": "laws", "labels": ["law"], "max_passages": 2},
                ],
            },
        },
        "actors": [
            actor("analyst", json!([
                search("notes", "anything"),
                add,
                {"op": "tool_result", "call": 1, "result": {}},
                search("laws", "what does the watchdog do at a full stop"),
                search("laws", "записи журналу"),
                search("laws", "zebra"),
                search("laws", "the"),
                search("other", "x"),
                add,
                search("laws", "zanzibar"),
                search("notes", "zanzibar"),
            ])),
            actor("clerk", json!([search("laws", "stop")])),
        ],
        "journal": "journal.pala",
        "bodies": "bodies",
        "confine": "none",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
    });
    if let Some(knowledge) = knowledge {
        run["knowledge"] = json!(knowledge);
    }
    run
}

/// Run it to its end; what it said, and what it ended with.
fn run(dir: &Path, run: &Value) -> (String, Option<i32>) {
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    let done = Command::new(RUN).arg(&file).output().unwrap();
    (String::from_utf8(done.stdout).unwrap(), done.status.code())
}

fn answers(dir: &Path, actor: &str) -> Vec<Value> {
    let file = dir.join(format!("{actor}-own")).join("answers.json");
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn an_actor_is_answered_from_the_texts_and_the_journal_says_what_it_was_shown() {
    let dir = dir("answers");
    let laws = dir.join("knowledge").join("laws");
    fs::create_dir_all(&laws).unwrap();
    fs::create_dir_all(dir.join("knowledge").join("notes")).unwrap();
    fs::write(laws.join("stops.md"), STOPS).unwrap();
    fs::write(laws.join("journal.txt"), JOURNAL).unwrap();
    fs::write(laws.join("third.txt"), "The third text of the laws.").unwrap();
    fs::write(
        laws.join("fourth.txt"),
        "The fourth text, the last of the laws.",
    )
    .unwrap();
    fs::write(
        dir.join("knowledge").join("notes").join("n.txt"),
        "A note about Zanzibar.",
    )
    .unwrap();
    // The same text under another name is one document; what is no text is passed over and said.
    fs::write(laws.join("stops-again.txt"), STOPS).unwrap();
    fs::write(laws.join("scan.pdf"), "%PDF").unwrap();
    fs::write(laws.join("latin1.txt"), [b'c', b'a', b'f', 0xe9]).unwrap();
    fs::create_dir(laws.join("more.txt")).unwrap();
    // A collection no rule names is not read.
    fs::create_dir_all(dir.join("knowledge").join("unused")).unwrap();
    fs::write(dir.join("knowledge").join("unused").join("x.txt"), [0xff]).unwrap();

    let (said, code) = run(&dir, &described(&dir, Some("knowledge")));
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("knowledge: the collection \"laws\" has 4 text(s) in 4 passage(s)"),
        "{said}"
    );
    assert!(
        said.contains("knowledge: the collection \"notes\" has 1 text(s) in 1 passage(s)"),
        "{said}"
    );
    assert!(
        said.contains("knowledge: 3 thing(s) in \"laws\" passed over")
            && said.contains("[\"latin1.txt\", \"more.txt\", \"scan.pdf\"]"),
        "{said}"
    );
    assert!(!said.contains("unused"), "{said}");

    let got = answers(&dir, "analyst");
    let outcome: Vec<&str> = got
        .iter()
        .map(|answer| answer["r"].as_str().unwrap())
        .collect();
    assert_eq!(
        outcome,
        ["ok", "ok", "ok", "ok", "ok", "ok", "ok", "denied", "denied", "ok", "ok"],
        "{got:?}"
    );
    // What an operator vouched for and found nothing in marks no one: the tool is still its to call.
    assert_eq!(got[0]["v"]["passages"], json!([]));
    // The passage with the words asked for, named by its file's digest and the byte it begins at.
    let found = &got[3]["v"]["passages"];
    assert_eq!(found.as_array().unwrap().len(), 2, "{found}");
    assert_eq!(found[0]["doc"], json!(digest(STOPS.as_bytes())));
    assert_eq!(found[0]["at"], 0);
    let text = found[0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("# Stops\n\nA full stop") && text.ends_with("the kernel does."),
        "{text}"
    );
    // In another tongue and another form of the word: "журналу" finds "Журнал".
    let found = &got[4]["v"]["passages"];
    assert_eq!(found[0]["doc"], json!(digest(JOURNAL.as_bytes())));
    assert!(found[0]["text"].as_str().unwrap().starts_with("Журнал"));
    assert_eq!(got[5]["v"]["passages"], json!([]));
    // What is in one collection is not found by asking of another.
    assert_eq!(got[9]["v"]["passages"], json!([]));
    assert_eq!(
        got[10]["v"]["passages"][0]["text"],
        "A note about Zanzibar."
    );
    // No more passages than the rule lets an answer have: three have the word.
    assert_eq!(got[6]["v"]["passages"].as_array().unwrap().len(), 2);
    // The clerk has no rule: it is refused, and nothing of it is among what was asked.
    let clerk = answers(&dir, "clerk");
    assert_eq!(clerk[0]["r"].as_str(), Some("denied"));
    assert!(
        !said.contains("search_asked {\"actor\":\"clerk\""),
        "{said}"
    );

    // The journal: who asked, what was shown, under the digest the actor was given.
    for answer in [&got[0], &got[3], &got[4], &got[5], &got[6]] {
        let digest = answer["v"]["digest"].as_str().unwrap();
        assert!(
            said.contains(&format!("\"digest\":\"{digest}\"")),
            "{digest} in {said}"
        );
    }
    let asked = said.matches("search_asked ").count();
    assert_eq!(
        (asked, said.matches("search_answered ").count()),
        (7, 7),
        "{said}"
    );
    assert!(
        said.contains("\"labels\":[\"law\",\"untrusted:search:laws\"]"),
        "{said}"
    );
    assert!(
        said.contains(&format!("\"docs\":[\"{}\"]", digest(JOURNAL.as_bytes()))),
        "{said}"
    );
    assert!(!said.contains("search_failed"), "{said}");
    // And what the journal names is kept beside it: the run's own check finds it whole.
    let check = |how: &[&str]| {
        let journal = dir.join("journal.pala");
        let done = Command::new(RUN)
            .arg(how[0])
            .arg(journal)
            .args(&how[1..])
            .output()
            .unwrap();
        String::from_utf8(done.stdout).unwrap()
    };
    assert!(check(&["--verify"]).contains("the journal is what it says"));
    let kept = check(&["--kept", dir.join("bodies").to_str().unwrap()]);
    assert!(
        kept.contains(" 0 not kept, 0 changed; 0 file(s) there that it does not name"),
        "{kept}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// Where the system confines an actor's process, the texts are not the actor's to read: it has what
/// the kernel gives it of them, and no more.
#[test]
fn a_confined_actor_reads_the_texts_only_through_the_kernel() {
    if !pscript_confine::probe().files {
        return;
    }
    let dir = dir("confined");
    let laws = dir.join("knowledge").join("laws");
    fs::create_dir_all(&laws).unwrap();
    fs::create_dir_all(dir.join("knowledge").join("notes")).unwrap();
    fs::write(laws.join("stops.md"), STOPS).unwrap();
    let mut described = described(&dir, Some("knowledge"));
    described.as_object_mut().unwrap().remove("confine");
    let file = laws.join("stops.md");
    let steps = json!([
        {"stub": "try", "read": file},
        {"stub": "try", "write": laws.join("planted.txt")},
        search("laws", "watchdog"),
        {"stub": "try", "read": file},
    ]);
    fs::write(
        dir.join("analyst-own").join("steps.json"),
        steps.to_string(),
    )
    .unwrap();
    let (said, code) = run(&dir, &described);
    assert_eq!(code, Some(0), "{said}");
    let got = answers(&dir, "analyst");
    assert_eq!(got[0], json!("refused"), "{got:?}");
    assert_eq!(got[1], json!("refused"), "{got:?}");
    assert_eq!(
        got[2]["v"]["passages"][0]["doc"],
        json!(digest(STOPS.as_bytes())),
        "{got:?}"
    );
    assert_eq!(got[3], json!("refused"), "{got:?}");
    assert!(!laws.join("planted.txt").exists());
    let _ = fs::remove_dir_all(&dir);
}

/// A question made to be long to answer does not make the run look dead: the watchdog is told that
/// the kernel is alive while the search goes on.
#[test]
fn a_long_search_does_not_bring_a_full_stop() {
    let dir = dir("long");
    let laws = dir.join("knowledge").join("laws");
    fs::create_dir_all(&laws).unwrap();
    fs::create_dir_all(dir.join("knowledge").join("notes")).unwrap();
    // Many passages that all have every word of the question: each of them is looked at for each
    // word. Twenty to a text, each as long as a passage is, so that there are many of them in
    // few files: nearly as much as a run may keep to be read. A search that ended within the
    // silence, on a machine quick enough, would show nothing of whether the kernel said that it
    // was alive.
    let words: Vec<String> = (0..32).map(|n| format!("word{n:03}")).collect();
    let passage = format!("{} {}", words.join(" "), "pad ".repeat(240));
    for n in 0..2_500 {
        let text: Vec<String> = (0..20).map(|at| format!("{passage}t{n}p{at}")).collect();
        fs::write(laws.join(format!("{n}.txt")), text.join("\n\n")).unwrap();
    }
    let mut described = described(&dir, Some("knowledge"));
    // The silence is long enough that a machine which stalls for a moment as the run begins is
    // not taken for a kernel that hangs, and far shorter than one of these searches is.
    described["watchdog"]["silence_ms"] = json!(800);
    let steps: Vec<Value> = (0..2).map(|_| search("laws", &words.join(" "))).collect();
    fs::write(
        dir.join("analyst-own").join("steps.json"),
        json!(steps).to_string(),
    )
    .unwrap();
    let began = std::time::Instant::now();
    let (said, code) = run(&dir, &described);
    assert!(
        !said.contains("full_stop") && code == Some(0),
        "after {:?}: {said}",
        began.elapsed()
    );
    assert_eq!(said.matches("search_answered ").count(), 2, "{said}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_run_does_not_begin_without_what_its_policy_lets_be_searched() {
    let dir = dir("places");
    fs::create_dir_all(dir.join("knowledge").join("laws")).unwrap();
    // The other collection the policy names is not there.
    let (said, code) = run(&dir, &described(&dir, Some("knowledge")));
    assert!(
        said.contains("refused: the policy lets the collection \"notes\" be searched")
            && code != Some(0),
        "{said}"
    );
    assert!(
        !dir.join("journal.pala").exists(),
        "the journal was touched"
    );
    // Nor where it is no directory of its own, or is an actor's.
    fs::create_dir_all(dir.join("knowledge").join("notes")).unwrap();
    for (place, why) in [
        ("analyst-own/knowledge", "is given to an actor"),
        ("watch", "\"knowledge\" is a directory of its own"),
        ("bodies/knowledge", "is a directory of its own"),
        ("a/../knowledge", "\"..\""),
    ] {
        let (said, code) = run(&dir, &described(&dir, Some(place)));
        assert!(
            said.contains("refused:") && said.contains(why) && code != Some(0),
            "{place}: {said}"
        );
    }
    let mut odd = described(&dir, Some("knowledge"));
    odd["knowledge"] = json!(5);
    assert!(run(&dir, &odd).0.contains("refused:"));
    // A collection that is a link is not followed.
    #[cfg(unix)]
    {
        fs::remove_dir(dir.join("knowledge").join("notes")).unwrap();
        fs::create_dir_all(dir.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(dir.join("elsewhere"), dir.join("knowledge").join("notes"))
            .unwrap();
        let (said, _) = run(&dir, &described(&dir, Some("knowledge")));
        assert!(
            said.contains("refused: the policy lets the collection \"notes\" be searched"),
            "{said}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_run_that_keeps_nothing_to_be_read_says_so_on_the_record() {
    let dir = dir("none");
    let (said, code) = run(&dir, &described(&dir, None));
    assert_eq!(code, Some(0), "{said}");
    let got = answers(&dir, "analyst");
    // Asked and let through, the analyst is marked all the same; nothing was found for it to read.
    assert_eq!(
        (got[0]["r"].as_str(), got[3]["r"].as_str()),
        (Some("error"), Some("error")),
        "{got:?}"
    );
    assert_eq!(
        (got[1]["r"].as_str(), got[8]["r"].as_str()),
        (Some("ok"), Some("denied"))
    );
    assert_eq!(said.matches("search_failed ").count(), 7, "{said}");
    assert!(
        said.contains("\"reason\":\"the run keeps nothing to be read\""),
        "{said}"
    );
    assert!(!said.contains("search_answered"), "{said}");
    let _ = fs::remove_dir_all(&dir);
}
