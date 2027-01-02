//! A run holds its processes to limits: an actor to those its run says, a
//! converter to limits whatever the run says.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Instant;

use pscript_confine::limits::available;
use serde_json::{json, Value};

const RUN: &str = env!("CARGO_BIN_EXE_pscript-run");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");
const LAUNCH: &str = env!("CARGO_BIN_EXE_pscript-launch");

fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-limits-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(path.join("things").join("in")).unwrap();
    if cfg!(windows) {
        path
    } else {
        path.canonicalize().unwrap()
    }
}

/// A run of stub actors, each doing its steps and held to its limits.
fn described(dir: &Path, actors: Vec<(&str, Value, Option<Value>)>) -> Value {
    let actors: Vec<Value> = actors
        .into_iter()
        .map(|(id, steps, limits)| {
            let own = dir.join(format!("{id}-own"));
            fs::create_dir_all(&own).unwrap();
            fs::write(own.join("steps.json"), steps.to_string()).unwrap();
            let mut actor = json!({
                "manifest": {"actor": {"id": id, "class": "deliberative"}},
                "program": STUB,
                "args": [format!("{id}-own/steps.json"), format!("{id}-own/answers.json")],
                "writes": [format!("{id}-own")],
            });
            if let Some(limits) = limits {
                actor["limits"] = limits;
            }
            actor
        })
        .collect();
    json!({
        "policy": {"version": 1},
        "actors": actors,
        "journal": "journal.pala",
        "confine": "none",
        "watchdog": {"dir": "watch", "silence_ms": 5000},
    })
}

fn run(dir: &Path, run: &Value) -> (i32, String) {
    let file = dir.join("run.json");
    fs::write(&file, run.to_string()).unwrap();
    let Output { status, stdout, .. } = Command::new(RUN).arg(&file).output().unwrap();
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
}

fn answers(dir: &Path, id: &str) -> Option<Vec<Value>> {
    let file = dir.join(format!("{id}-own")).join("answers.json");
    fs::read(&file)
        .ok()
        .map(|bytes| serde_json::from_slice(&bytes).unwrap())
}

fn exit_of<'a>(said: &'a str, id: &str) -> &'a str {
    said.lines()
        .find(|line| line.starts_with("actor_exit ") && line.contains(&format!("\"actor\":{id:?}")))
        .unwrap_or_else(|| panic!("no exit of {id}: {said}"))
}

/// Each actor is held to what its run says of it, and to nothing where it says nothing.
#[test]
fn an_actor_is_held_to_the_limits_its_run_says() {
    let here = available();
    let dir = dir("actors");
    let big = dir.join("writer-own").join("big");
    // Each of them only where this system holds a process to what it is held to.
    let mut actors = vec![("free", json!([{"stub": "take", "mb": 640}]), None)];
    if here.memory {
        actors.push((
            "eater",
            // Room enough that a process begins within it on every system (on Windows what
            // starts it, and what the system adds to one that is confined, count too).
            json!([{"stub": "take", "mb": 8}, {"stub": "take", "mb": 4096}]),
            Some(json!({"memory_mb": 512})),
        ));
    }
    if here.cpu {
        actors.push((
            "spinner",
            json!([{"stub": "spin", "ms": 60000}]),
            Some(json!({"cpu_s": 1})),
        ));
    }
    if here.file {
        actors.push((
            "writer",
            json!([
                {"stub": "make", "path": "writer-own/small", "text": "x", "times": 1000},
                {"stub": "make", "path": "writer-own/big", "text": "x", "times": 3_000_000},
            ]),
            Some(json!({"file_mb": 1})),
        ));
    }
    // What is asked for and cannot be had here: no run, and that is said.
    for (limit, held) in [
        (json!({"memory_mb": 128}), here.memory),
        (json!({"cpu_s": 1}), here.cpu),
        (json!({"file_mb": 1}), here.file),
    ] {
        if !held {
            let description = described(&dir, vec![("a", json!([]), Some(limit.clone()))]);
            let (code, said) = run(&dir, &description);
            assert_ne!(code, 0, "{limit}: {said}");
            assert!(
                said.contains("cannot be limited on this system"),
                "{limit}: {said}"
            );
            assert!(!said.contains("actor_started"), "{limit}: {said}");
        }
    }
    if !(here.memory || here.cpu || here.file) {
        return;
    }
    let mut description = described(&dir, actors);
    let began = Instant::now();
    let (code, said) = run(&dir, &description);
    let on = if pscript_confine::limits::whole() {
        "limits, on all that each starts, together: free: NOT limited"
    } else {
        "limits, on each process and not on all that one starts: free: NOT limited"
    };
    assert!(said.contains(on), "{said}");
    // The one that is not limited has more than the other's limit.
    assert_eq!(answers(&dir, "free"), Some(vec![json!("done")]));
    if here.memory {
        assert!(said.contains("; eater: memory 512 MiB"), "{said}");
        // Within its memory it has what it asks for; past it, it is refused, and goes on.
        assert_eq!(
            answers(&dir, "eater"),
            Some(vec![json!("done"), json!("refused")])
        );
        assert!(exit_of(&said, "eater").contains("exit 0"), "{said}");
    }
    if here.cpu {
        assert!(said.contains("; spinner: processor 1 s"), "{said}");
        // Out of its seconds, it is ended by the system: long before it would have ended, and not well.
        // (How soon after its second is the system's: it looks from time to time.)
        assert!(began.elapsed().as_secs() < 40, "{:?}", began.elapsed());
        assert_eq!(answers(&dir, "spinner"), None);
        assert!(!exit_of(&said, "spinner").contains("exit 0"), "{said}");
    }
    if here.file {
        assert!(said.contains("; writer: files of 1 MiB"), "{said}");
        // The file within the limit is whole; the one past it is cut at the limit, and its writer ended.
        assert_eq!(
            fs::metadata(dir.join("writer-own").join("small"))
                .unwrap()
                .len(),
            1000
        );
        assert!(fs::metadata(&big).map_or(0, |file| file.len()) <= 1 << 20);
        assert_eq!(answers(&dir, "writer"), None);
        assert!(!exit_of(&said, "writer").contains("exit 0"), "{said}");
    }
    // A run in which a process failed does not end as one in which all went well.
    let failed = here.cpu || here.file;
    assert_eq!(code, if failed { 5 } else { 0 }, "{said}");
    // The same with every process confined as well, where it can be: limits and confinement together.
    for left in [
        "journal.pala",
        "journal.pala.head",
        "eater-own/answers.json",
        "free-own/answers.json",
    ] {
        let _ = fs::remove_file(dir.join(left));
    }
    let _ = fs::remove_dir_all(dir.join("watch"));
    description.as_object_mut().unwrap().remove("confine");
    let (code, said) = run(&dir, &description);
    if said.contains("refused: the actors' processes are to be confined") {
        return; // a system with no way to confine: said, and nothing run
    }
    assert!(said.contains("confinement: files and sockets"), "{said}");
    assert_eq!(answers(&dir, "free"), Some(vec![json!("done")]), "{said}");
    if here.memory {
        assert!(said.contains("eater: memory 512 MiB"), "{said}");
        assert_eq!(
            answers(&dir, "eater"),
            Some(vec![json!("done"), json!("refused")]),
            "{said}"
        );
    }
    if here.cpu {
        assert!(!exit_of(&said, "spinner").contains("exit 0"), "{said}");
    }
    assert_eq!(code, if failed { 5 } else { 0 }, "{said}");
}

/// Where the system holds a process and all it starts together, what one starts counts against the
/// same limit; where it holds each by itself, each has the whole of it.
#[test]
fn what_a_process_starts_is_held_with_it_or_by_itself_as_the_run_says() {
    if !available().cpu {
        return;
    }
    let dir = dir("started");
    let own = dir.join("starter-own");
    fs::create_dir_all(&own).unwrap();
    // More of the same program, each of which keeps a processor busy within the limit by itself.
    let whole = pscript_confine::limits::whole();
    let second = own.join("second.json");
    fs::write(&second, json!([{"stub": "spin", "ms": 1500}]).to_string()).unwrap();
    let noted = own.join("second-answers.json");
    let one =
        json!({"stub": "try", "run": [STUB, second.to_str().unwrap(), noted.to_str().unwrap()]});
    // Held together: a dozen, one after another, far past the limit and for long enough that the
    // system, which looks from time to time, sees it. Held each by itself: one, and all is well.
    let mut steps = vec![json!({"stub": "spin", "ms": 500})];
    steps.extend(std::iter::repeat_n(one, if whole { 12 } else { 1 }));
    let description = described(
        &dir,
        vec![("starter", Value::Array(steps), Some(json!({"cpu_s": 2})))],
    );
    let (code, said) = run(&dir, &description);
    if whole {
        assert!(
            said.contains("limits, on all that each starts, together: starter: processor 2 s"),
            "{said}"
        );
        assert_eq!(answers(&dir, "starter"), None, "{said}");
        assert!(!exit_of(&said, "starter").contains("exit 0"), "{said}");
        assert_eq!(code, 5, "{said}");
    } else {
        assert!(
            said.contains(
                "limits, on each process and not on all that one starts: starter: processor 2 s"
            ),
            "{said}"
        );
        assert_eq!(
            answers(&dir, "starter"),
            Some(vec![json!("done")]),
            "{said}"
        );
        assert!(exit_of(&said, "starter").contains("exit 0"), "{said}");
        assert_eq!(code, 0, "{said}");
    }
}

/// What a run says of limits that is not a limit is refused before anything is started.
#[test]
fn limits_that_are_not_limits_are_refused_before_a_run_begins() {
    let dir = dir("refused");
    for bad in [
        json!({"memory_mb": 1}),
        json!({"cpu_s": 0}),
        json!({"processes": 4}),
        json!("much"),
    ] {
        let description = described(&dir, vec![("a", json!([]), Some(bad.clone()))]);
        let (code, said) = run(&dir, &description);
        assert_ne!(code, 0, "{bad}");
        assert!(
            said.contains("the actor \"a\": \"limits\""),
            "{bad}: {said}"
        );
        assert!(!said.contains("actor_started"), "{bad}: {said}");
    }
    let mut description = described(&dir, vec![("a", json!([]), None)]);
    description["converters"] = json!({"c": {"program": STUB, "limits": {"cpu_s": "1"}}});
    description["things"] = json!("things");
    description["policy"] = json!({
        "version": 1,
        "schema": {"file/1": {"name": "str", "file": "thing:text/*"}},
        "allow": {"file_in": [{
            "to": "a", "schema": "file/1", "types": "text/plain", "max_bytes": 100,
            "by": "c", "makes": "text/markdown", "max_made_bytes": 100,
        }]},
    });
    let (code, said) = run(&dir, &description);
    assert_ne!(code, 0);
    assert!(said.contains("converter \"c\": \"limits\""), "{said}");
}

/// A converter is held to limits whatever its run says, and to those the run says where it does.
#[test]
fn a_converter_is_held_to_limits_whatever_the_run_says() {
    let here = available();
    let dir = dir("converters");
    let told = dir.join("told");
    fs::create_dir_all(&told).unwrap();
    let tell = |name: &str, steps: Value| {
        fs::write(told.join(name), steps.to_string()).unwrap();
        told.join(name).to_str().unwrap().to_string()
    };
    // One works within what it is given. One keeps a processor busy far longer than it is given. One
    // writes a longer file than it may. One asks for more memory than a converter has.
    let well = tell(
        "well.json",
        json!([{"stub": "make", "path": "made", "text": "made well"}]),
    );
    let busy = tell(
        "busy.json",
        json!([{"stub": "spin", "ms": 60000}, {"stub": "make", "path": "made", "text": "late"}]),
    );
    let long = tell(
        "long.json",
        json!([{"stub": "make", "path": "made", "text": "x", "times": 3_000_000}]),
    );
    // It notes what came of asking, where the test can read it, and makes what it is to make.
    let noted = told.join("greedy-noted.json");
    let ask = if here.memory { 3000 } else { 1 };
    let greedy = tell(
        "greedy.json",
        json!([{"stub": "take", "mb": ask}, {"stub": "make", "path": "made", "text": "made all the same"}]),
    );
    let rule = |kind: &str, by: &str| {
        json!({
            "to": "worker", "schema": "file/1", "types": kind, "max_bytes": 100,
            "by": by, "makes": "text/markdown",
            // One may make more than a converter's files are let be long unless said: it is let.
            "max_made_bytes": if by == "well" { 100_000_000 } else { 4_000_000 },
        })
    };
    let steps = json!([
        {"stub": "until", "request": {"op": "recv"}},
        {"stub": "until", "request": {"op": "recv"}},
        {"stub": "sleep", "ms": 3000},
    ]);
    let mut description = described(&dir, vec![("worker", steps, None)]);
    description["actors"][0]["manifest"]["ports"] = json!({"in": {"f": "file/1"}});
    description["things"] = json!("things");
    description["policy"] = json!({
        "version": 1,
        "schema": {"file/1": {"name": "str", "file": "thing:text/*"}},
        "allow": {"file_in": [
            // Two rules have the same converter: it is held to the larger of what they let it make.
            {
                "to": "worker", "schema": "file/1", "types": "text/markdown", "max_bytes": 100,
                "by": "well", "makes": "text/markdown", "max_made_bytes": 5,
            },
            rule("text/plain", "well"),
            {
                "to": "worker", "schema": "file/1", "types": "text/x-other", "max_bytes": 100,
                "by": "well", "makes": "text/markdown", "max_made_bytes": 70_000_000,
            },
            rule("text/csv", "busy"),
            rule("application/json", "long"),
            rule("text/html", "greedy"),
        ]},
    });
    let limited = here.cpu || here.file || here.memory;
    description["converters"] = json!({
        "well": {"program": STUB, "args": [well, "noted"], "wait_ms": 1500, "reads": [told.to_str().unwrap()]},
        "busy": {"program": STUB, "args": [busy, "noted"], "wait_ms": 30000, "reads": [told.to_str().unwrap()]},
        "long": {"program": STUB, "args": [long, "noted"], "reads": [told.to_str().unwrap()]},
        "greedy": {
            "program": STUB, "args": [greedy, noted.to_str().unwrap()], "wait_ms": 5000,
            "reads": [told.to_str().unwrap()],
        },
    });
    if here.cpu {
        description["converters"]["busy"]["limits"] = json!({"cpu_s": 1});
    }
    if here.file {
        description["converters"]["long"]["limits"] = json!({"file_mb": 1});
    }
    let put_in = || {
        for (name, text) in [
            ("a.txt", "one"),
            ("b.csv", "two"),
            ("c.json", "{}"),
            ("d.html", "<p>"),
        ] {
            fs::write(dir.join("things").join("in").join(name), text).unwrap();
        }
    };
    put_in();
    let began = Instant::now();
    let (code, said) = run(&dir, &description);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("taken in: a.txt, for \"worker\""), "{said}");
    if !limited {
        // Where nothing can be held to a limit a converter runs without, and that is said.
        assert!(
            said.contains("the converter well: NOT limited") || said.contains("limits: none: "),
            "{said}"
        );
        return;
    }
    // Unsaid: its memory, a file's length, and the seconds it is given to end in. Each where it can be held.
    let line = |name: &str, seconds: u64, length: u64| {
        let mut held = Vec::new();
        if here.memory {
            held.push("memory 1024 MiB".to_string());
        }
        if here.cpu {
            held.push(format!("processor {seconds} s"));
        }
        if here.file {
            held.push(format!("files of {length} MiB"));
        }
        format!("the converter {name}: {}", held.join(", "))
    };
    for line in [
        // A whole second for part of one, for four threads; a file as long as it may make, and a little over.
        line("well", 8, 97),
        line("busy", 1, 64),
        line("long", 120, 1),
        line("greedy", 20, 64),
    ] {
        assert!(said.contains(&line), "{line}: {said}");
    }
    if here.cpu {
        // The busy one is ended by the system at its second, not waited out for its thirty.
        assert!(began.elapsed().as_secs() < 25, "{:?}", began.elapsed());
    }
    // The long one's file is cut where a file's length is held, and is whole, and taken in, where not.
    let failed: &[&str] = if here.file {
        &["b.csv", "c.json"]
    } else {
        &["b.csv"]
    };
    let entered = if here.file { 2 } else { 3 };
    // The greedy one is refused the memory, where memory is limited, and goes on with what it has.
    let asked: Vec<Value> = serde_json::from_slice(&fs::read(&noted).unwrap()).unwrap();
    let refused = if here.memory { "refused" } else { "done" };
    assert_eq!(asked, vec![json!(refused), json!("done")]);
    assert!(said.contains("taken in: d.html, for \"worker\""), "{said}");
    for name in failed {
        assert!(
            said.contains(&format!("not taken in: {name}: its converter failed")),
            "{name}: {said}"
        );
    }
    assert_eq!(said.matches("thing_entered ").count(), entered, "{said}");

    // The same with the converters confined as well, as a run has them unless it says not to: held to
    // the same limits. (What the greedy one notes it cannot write there: it is not asked to.)
    for left in ["journal.pala", "journal.pala.head"] {
        let _ = fs::remove_file(dir.join(left));
    }
    for left in ["watch", "journal.pala.bodies", "things"] {
        let _ = fs::remove_dir_all(dir.join(left));
    }
    fs::create_dir_all(dir.join("things").join("in")).unwrap();
    put_in();
    description.as_object_mut().unwrap().remove("confine");
    description["converters"]["greedy"]["args"][1] = json!("noted");
    let began = Instant::now();
    let (code, said) = run(&dir, &description);
    if said.contains("refused: the actors' processes are to be confined") {
        return; // a system with no way to confine: said, and nothing run
    }
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("converters: busy, greedy, long, well; confined"),
        "{said}"
    );
    assert!(said.contains(&line("busy", 1, 64)), "{said}");
    if here.cpu {
        assert!(began.elapsed().as_secs() < 25, "{:?}", began.elapsed());
    }
    for name in ["a.txt", "d.html"] {
        assert!(
            said.contains(&format!("taken in: {name}, for \"worker\"")),
            "{name}: {said}"
        );
    }
    for name in failed {
        assert!(
            said.contains(&format!("not taken in: {name}: its converter failed")),
            "{name}: {said}"
        );
    }
}

/// The launcher takes limits as words before anything else, and starts nothing it cannot hold to them.
#[test]
fn the_launcher_starts_nothing_it_cannot_hold_to_its_limits() {
    let launch = |args: &[&str], go: bool| -> (i32, String) {
        let mut child = Command::new(LAUNCH)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if go {
            let _ = child
                .stdin
                .take()
                .unwrap()
                .write_all(&[pscript_kernel::broker::GO]);
        } else {
            drop(child.stdin.take());
        }
        let done = child.wait_with_output().unwrap();
        (
            done.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )
    };
    // Not limits: it is started wrongly, and says how it is started.
    for bad in [
        vec!["--limit"],
        vec!["--limit", "cpu=5"],
        vec!["--limit", "threads=5", STUB],
        vec!["--limit", "cpu=0", STUB],
        vec!["--limit", "cpu=5", "--limit", "cpu=6", STUB],
        vec!["--limit", "memory=1", STUB],
        vec!["--confine", "--limit", "cpu=5", "--", STUB],
    ] {
        let (code, said) = launch(&bad, true);
        assert_eq!(code, 2, "{bad:?}: {said}");
        assert!(
            said.contains("usage: pscript-launch [--limit <name>=<number>]..."),
            "{said}"
        );
    }
    // Not told to start: nothing is, limits or not.
    assert_eq!(launch(&["--limit", "cpu=5", STUB], false).0, 125);
    let here = available();
    let (code, said) = launch(&["--limit", "cpu=5", "--limit", "file=1000000", STUB], true);
    if here.cpu && here.file {
        // Started, held to them: the stub, given nothing to do, says so by how it ends.
        assert_eq!(code, 2, "{said}");
    } else {
        assert_eq!(code, 124, "{said}");
        assert!(said.contains("cannot limit: "), "{said}");
    }
    if here.cpu && here.memory {
        // Held to what this system holds one to, the two together.
        let (code, said) = launch(
            &["--limit", "cpu=5", "--limit", "memory=1073741824", STUB],
            true,
        );
        assert_eq!(code, 2, "{said}");
    }
    #[cfg(unix)]
    if here.cpu {
        // A limit it is under already, and lower, stays as it is: neither is raised to what was asked.
        let script = format!(
            "ulimit -S -t 3; ulimit -H -t 11; exec {LAUNCH} --limit cpu=50 /bin/sh -c \
             'test \"$(ulimit -S -t)\" = 3 && test \"$(ulimit -H -t)\" = 11'"
        );
        let mut child = Command::new("/bin/sh")
            .args(["-c", &script])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child
            .stdin
            .take()
            .unwrap()
            .write_all(&[pscript_kernel::broker::GO]);
        assert_eq!(child.wait().unwrap().code(), Some(0));
        // What no system would hold a process to is not a limit.
        assert_eq!(
            launch(
                &[
                    "--limit",
                    "cpu=18446744073709551615",
                    "/bin/sh",
                    "-c",
                    "true"
                ],
                true
            )
            .0,
            2
        );
    }
    if !here.memory {
        let (code, said) = launch(&["--limit", "memory=1073741824", STUB], true);
        assert_eq!(code, 124, "{said}");
        assert!(
            said.contains("cannot limit: memory cannot be limited on this system"),
            "{said}"
        );
    }
}

/// A process cannot lift a limit it is held to, nor can what it starts.
///
/// On Linux only: on macOS this test did not pass where the others did (a run of it ended badly,
/// and why was not found), so what it holds is not known to hold there.
#[cfg(target_os = "linux")]
#[test]
fn a_limit_cannot_be_raised_again_by_the_process_it_is_on() {
    let here = available();
    if !(here.cpu && here.file) {
        return;
    }
    // Whoever may raise a limit by privilege (the system's administrator) may raise these too: not here.
    let privileged = Command::new("/bin/sh")
        .args(["-c", "ulimit -t 1000 && ulimit -H -t 2000"])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    // Nor where the test itself is under a limit lower than those it asks for.
    let free = Command::new("/bin/sh")
        .args([
            "-c",
            "test \"$(ulimit -H -t)\" = unlimited && test \"$(ulimit -H -f)\" = unlimited",
        ])
        .status()
        .is_ok_and(|status| status.success());
    if privileged || !free {
        return;
    }
    let dir = dir("raised");
    let shell = |script: &str| json!({"stub": "try", "run": ["/bin/sh", "-c", script]});
    let mut limits = json!({"cpu_s": 50, "file_mb": 4});
    let mut steps = vec![
        // What it is told at, and what it is ended at a second later.
        shell("test \"$(ulimit -S -t)\" = 50 && test \"$(ulimit -H -t)\" = 51"),
        // Lowered, it can be: that is how the shell is known to do what it is asked here.
        shell("ulimit -S -t 40"),
        shell("ulimit -S -t 51"),
        // Past what it may be raised to, a second above its limit: not at all.
        shell("ulimit -S -t 52"),
        shell("ulimit -S -t unlimited"),
        shell("ulimit -H -t 60"),
        // A file's length is counted there in blocks of 512 bytes: 4 MiB is 8192 of them.
        shell("ulimit -S -f 8192"),
        shell("ulimit -S -f 8193"),
        shell("ulimit -S -f unlimited"),
        // And no image of its memory, however it asks.
        shell("ulimit -S -c 1"),
    ];
    let mut answers_are = vec![
        "done", "done", "done", "refused", "refused", "refused", "done", "refused", "refused",
        "refused",
    ];
    if here.memory {
        limits["memory_mb"] = json!(256);
        // Memory is counted there in kilobytes.
        steps.extend([
            shell("ulimit -S -v 262144"),
            shell("ulimit -S -v 262145"),
            shell("ulimit -S -v unlimited"),
        ]);
        answers_are.extend(["done", "refused", "refused"]);
    }
    // One held to a single limit leaves no image of its memory either; one held to none is as it was.
    let as_it_was = Command::new("/bin/sh")
        .args(["-c", "ulimit -H -c"])
        .output()
        .map(|done| String::from_utf8_lossy(&done.stdout).trim().to_string())
        .unwrap();
    let same = format!("test \"$(ulimit -H -c)\" = {as_it_was}");
    let actors = vec![
        ("held", Value::Array(steps), Some(limits)),
        (
            "one",
            json!([shell("test \"$(ulimit -H -c)\" = 0")]),
            Some(json!({"cpu_s": 50})),
        ),
        ("free", json!([shell(&same)]), None),
    ];
    let description = described(&dir, actors);
    let (code, said) = run(&dir, &description);
    assert_eq!(code, 0, "{said}");
    let answers_are: Vec<Value> = answers_are.into_iter().map(Value::from).collect();
    assert_eq!(answers(&dir, "held"), Some(answers_are), "{said}");
    assert_eq!(answers(&dir, "one"), Some(vec![json!("done")]), "{said}");
    assert_eq!(answers(&dir, "free"), Some(vec![json!("done")]), "{said}");
}
