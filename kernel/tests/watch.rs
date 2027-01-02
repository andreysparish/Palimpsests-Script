//! The watchdog as a process of its own: the stop that does not need the kernel.

use std::fs;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use pscript_kernel::broker::{Broker, Spawn};
use pscript_kernel::watch::{Watch, STOP_FILE};
use pscript_kernel::wire::{read_frame, write_frame};
use pscript_kernel::{parse_manifest, parse_policy, Kernel, MemoryJournal, SystemState};
use serde_json::{json, Value};

const LIMIT: Duration = Duration::from_secs(60);
const WATCHDOG: &str = env!("CARGO_BIN_EXE_pscript-watchdog");
const STUB: &str = env!("CARGO_BIN_EXE_pscript-stub-actor");

fn kernel() -> Kernel<MemoryJournal> {
    let policy = parse_policy(&json!({"version": 1})).unwrap();
    let actors = [
        json!({"actor": {"id": "planner", "class": "deliberative"}}),
        json!({"actor": {"id": "worker", "class": "deliberative"}}),
        json!({"actor": {"id": "safe", "class": "fallback"}}),
    ];
    let manifests = actors
        .iter()
        .map(|actor| parse_manifest(actor).unwrap())
        .collect();
    let started = Instant::now();
    let clock = Box::new(move || started.elapsed().as_nanos() as i64);
    Kernel::new(policy, manifests, MemoryJournal::default(), clock).unwrap()
}

/// An empty directory for one test.
fn dir(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pscript-watch-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn watch(dir: &Path, silence_ms: u64) -> Watch {
    Watch {
        program: WATCHDOG.into(),
        dir: dir.to_path_buf(),
        silence: Duration::from_millis(silence_ms),
        launcher: env!("CARGO_BIN_EXE_pscript-launch").into(),
    }
}

/// The arguments of a stub that sleeps for a minute.
fn sleeper(dir: &Path, name: &str) -> Vec<PathBuf> {
    let steps = dir.join(format!("{name}.steps.json"));
    fs::write(&steps, json!([{"stub": "sleep", "ms": 60000}]).to_string()).unwrap();
    vec![steps, dir.join(format!("{name}.answers.json"))]
}

fn asleep(dir: &Path, actor: &str) -> Spawn {
    Spawn {
        actor: actor.to_string(),
        program: STUB.into(),
        args: sleeper(dir, actor).into_iter().map(Into::into).collect(),
        env: Vec::new(),
        dir: None,
        confine: None,
        limits: Default::default(),
    }
}

fn everyone(dir: &Path) -> Vec<Spawn> {
    ["planner", "worker", "safe"]
        .iter()
        .map(|actor| asleep(dir, actor))
        .collect()
}

fn full_stops(broker: &Broker<MemoryJournal>) -> Vec<Value> {
    let journal = broker.kernel().journal();
    journal
        .events
        .iter()
        .filter(|event| event.kind == "full_stop")
        .map(|event| event.to_value())
        .collect()
}

/// Step the broker until the kernel has taken the watchdog's stop for its own.
fn until_stopped(broker: &mut Broker<MemoryJournal>) {
    let started = Instant::now();
    while broker.kernel().system() != SystemState::FullStop {
        assert!(
            started.elapsed() < LIMIT,
            "the kernel never learned of the stop"
        );
        broker.step(Duration::from_millis(20));
    }
}

/// Wait for something that happens without the broker being stepped.
fn wait_for(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < LIMIT, "waited too long for: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn report(dir: &Path, n: u32) -> Value {
    let path = dir.join(format!("full-stop-{n}.json"));
    wait_for("the report to be written", || {
        fs::read(&path).is_ok_and(|text| serde_json::from_slice::<Value>(&text).is_ok())
    });
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn the_stop_file_stops_everything_and_stays_as_the_latch() {
    let dir = dir("file");
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    // A broker that is stepped is not taken for hung, however long it runs.
    for _ in 0..20 {
        broker.step(Duration::from_millis(10));
    }
    assert_eq!(broker.kernel().system(), SystemState::Running);
    assert!(!dir.join(STOP_FILE).exists());

    // The operator's control is a file. The kernel is not asked and does nothing here.
    fs::write(dir.join(STOP_FILE), "anna\nsecond line\n").unwrap();
    let told = report(&dir, 1);
    assert_eq!(told["operator"], "anna");
    assert_eq!(told["via"], "stop-file");
    assert_eq!(told["killed"], json!(["planner", "worker"]));
    assert_eq!(told["failed"], json!([]));
    assert_eq!(told["left_running"], json!(["safe"]));
    assert_eq!(told["latch_written"], true);
    assert!(told["wall_clock_ms"].as_i64().unwrap() > 0);

    // At its next step the kernel takes the stop for its own, and records it once.
    until_stopped(&mut broker);
    until_stopped(&mut broker);
    assert_eq!(broker.kernel().system(), SystemState::FullStop);
    assert!(broker.kernel().latched());
    assert!(!broker.is_open("planner") && !broker.is_open("worker") && broker.is_open("safe"));
    let stops = full_stops(&broker);
    assert_eq!(stops.len(), 1, "{stops:?}");
    assert_eq!(stops[0]["operator"], "anna");
    assert_eq!(stops[0]["via"], "watchdog:stop-file");
    assert!(broker.start().is_err());
    drop(broker);

    // The file is the latch: while it is there, nothing with a watchdog begins.
    assert_eq!(
        fs::read_to_string(dir.join(STOP_FILE)).unwrap(),
        "anna\nsecond line\n"
    );
    let error = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000))
        .err()
        .unwrap();
    assert!(
        error.contains("a full stop is in effect: remove"),
        "{error}"
    );
    // Removing it permits a start, and the earlier report is kept.
    fs::remove_file(dir.join(STOP_FILE)).unwrap();
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    broker.full_stop("op", "button");
    assert_eq!(report(&dir, 2)["operator"], "op");
    assert_eq!(report(&dir, 1)["operator"], "anna");
}

#[test]
fn a_stop_file_with_no_name_in_it_stops_all_the_same() {
    for (n, content) in [&b""[..], b"\n", b"\xff\xfe", b"a\x07b", &[b'x'; 5000]]
        .iter()
        .enumerate()
    {
        let dir = dir(&format!("unnamed{n}"));
        let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
        broker.start().unwrap();
        fs::write(dir.join(STOP_FILE), content).unwrap();
        assert_eq!(report(&dir, 1)["operator"], "(unnamed)");
        until_stopped(&mut broker);
        assert_eq!(full_stops(&broker)[0]["operator"], "(unnamed)");
    }
    // Anything at all under that name is the stop, a directory too.
    let dir = dir("unnamed-dir");
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
    fs::create_dir(dir.join(STOP_FILE)).unwrap();
    assert_eq!(report(&dir, 1)["via"], "stop-file");
    until_stopped(&mut broker);
    assert_eq!(broker.kernel().system(), SystemState::FullStop);
}

#[test]
fn a_kernel_that_goes_silent_is_stopped_without_it() {
    let dir = dir("silent");
    // The silence is long enough that a machine which stalls for a moment under load is not
    // taken for a kernel that hangs.
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 1500)).unwrap();
    broker.start().unwrap();
    // Stepped for more than twice the silence, in waits longer than it: still running.
    for _ in 0..2 {
        broker.step(Duration::from_millis(2000));
    }
    assert_eq!(broker.kernel().system(), SystemState::Running);
    assert!(broker.is_open("worker"));
    // Now the kernel does nothing at all, as one that hangs.
    let told = report(&dir, 1);
    assert_eq!(told["operator"], "(watchdog)");
    assert_eq!(told["via"], "kernel-silent");
    // Without a kernel nothing is left running, not the fallback either.
    assert_eq!(told["killed"], json!(["planner", "worker", "safe"]));
    assert_eq!(told["left_running"], json!([]));
    assert_eq!(
        fs::read_to_string(dir.join(STOP_FILE)).unwrap(),
        "(watchdog)\nkernel-silent\n"
    );
    // The kernel has not noticed anything yet. When it comes back, it does.
    assert_eq!(broker.kernel().system(), SystemState::Running);
    until_stopped(&mut broker);
    assert_eq!(broker.kernel().system(), SystemState::FullStop);
    assert_eq!(full_stops(&broker)[0]["via"], "watchdog:kernel-silent");
    assert!(!broker.is_open("worker") && broker.is_open("safe"));
}

fn end(pid: u32) {
    #[cfg(unix)]
    let (program, args) = ("kill", vec!["-KILL".to_string(), pid.to_string()]);
    #[cfg(windows)]
    let (program, args) = (
        "taskkill",
        vec!["/F".to_string(), "/PID".to_string(), pid.to_string()],
    );
    let done = Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(done.success());
}

#[test]
fn a_kernel_that_loses_its_watchdog_stops_everything_itself() {
    let dir = dir("lost");
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    end(broker.watchdog_pid().unwrap());
    let started = Instant::now();
    while broker.kernel().system() != SystemState::FullStop {
        assert!(started.elapsed() < LIMIT, "the loss was never noticed");
        broker.step(Duration::from_millis(20));
    }
    let stops = full_stops(&broker);
    assert_eq!(stops.len(), 1);
    assert_eq!(stops[0]["operator"], "(kernel)");
    assert_eq!(stops[0]["via"], "watchdog-lost");
    assert!(!broker.is_open("planner") && !broker.is_open("worker") && broker.is_open("safe"));
    // The watchdog was ended before it could set the latch, so the kernel did.
    assert_eq!(
        fs::read_to_string(dir.join(STOP_FILE)).unwrap(),
        "(kernel)\nwatchdog-lost\n"
    );
    broker.step(Duration::from_millis(20));
    assert_eq!(full_stops(&broker).len(), 1);
    drop(broker);
    assert!(Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).is_err());
}

#[test]
fn the_brokers_own_full_stop_sets_the_latch_and_is_recorded_once() {
    let dir = dir("own");
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    broker.full_stop("op", "button");
    assert!(!broker.is_open("worker") && broker.is_open("safe"));
    // The watchdog was asked, and the latch was set under it: it reports whichever it saw first.
    let told = report(&dir, 1);
    assert_eq!(told["operator"], "op");
    assert!(told["via"] == "button" || told["via"] == "stop-file");
    assert_eq!(
        fs::read_to_string(dir.join(STOP_FILE)).unwrap(),
        "op\nbutton\n"
    );
    // What the watchdog says back about the stop is not a second stop.
    for _ in 0..10 {
        broker.step(Duration::from_millis(20));
    }
    assert_eq!(full_stops(&broker).len(), 1);
    assert_eq!(full_stops(&broker)[0]["via"], "button");
    // Released in the kernel alone, the stop still holds where it matters.
    broker.reset_full_stop("op", None).unwrap();
    for _ in 0..10 {
        broker.step(Duration::from_millis(20));
    }
    assert_eq!(full_stops(&broker).len(), 1);
    assert!(broker.start().is_err());
    drop(broker);
    assert!(Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).is_err());
}

/// A stub that ends by itself after so long.
fn ends_after(dir: &Path, actor: &str, ms: u64) -> Spawn {
    let steps = dir.join(format!("{actor}.short.json"));
    fs::write(&steps, json!([{"stub": "sleep", "ms": ms}]).to_string()).unwrap();
    Spawn {
        args: vec![
            steps.into(),
            dir.join(format!("{actor}.answers.json")).into(),
        ],
        ..asleep(dir, actor)
    }
}

#[test]
fn a_fallback_that_ends_while_actors_are_there_stops_everything_and_sets_the_latch() {
    let dir = dir("fallback");
    let spawns = vec![
        asleep(&dir, "planner"),
        asleep(&dir, "worker"),
        ends_after(&dir, "safe", 200),
    ];
    let mut broker = Broker::watched(kernel(), spawns, &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    until_stopped(&mut broker);
    assert!(!broker.is_open("planner") && !broker.is_open("worker") && !broker.is_open("safe"));
    // The kernel made the stop by itself; the watchdog was told and the latch is set.
    let stops = full_stops(&broker);
    assert_eq!(stops.len(), 1);
    assert_eq!(
        (&stops[0]["operator"], &stops[0]["via"]),
        (&json!("(kernel)"), &json!("fallback-ended"))
    );
    assert_eq!(
        fs::read_to_string(dir.join(STOP_FILE)).unwrap(),
        "(kernel)\nfallback-ended\n"
    );
    report(&dir, 1);
    for _ in 0..10 {
        broker.step(Duration::from_millis(20));
    }
    assert_eq!(full_stops(&broker).len(), 1);
    drop(broker);
    assert!(Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).is_err());
}

#[test]
fn a_fallback_that_ends_after_a_full_stop_is_no_second_stop() {
    let dir = dir("fallback-after");
    let spawns = vec![asleep(&dir, "planner"), ends_after(&dir, "safe", 300)];
    let mut broker = Broker::watched(kernel(), spawns, &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    broker.full_stop("op", "button");
    assert!(broker.run_until_ended(&["safe"], Duration::from_secs(20)));
    for _ in 0..10 {
        broker.step(Duration::from_millis(20));
    }
    // The stop is the one that was made, by whom it was made.
    assert_eq!(full_stops(&broker).len(), 1);
    assert_eq!(
        fs::read_to_string(dir.join(STOP_FILE)).unwrap(),
        "op\nbutton\n"
    );
}

#[test]
fn a_fallback_that_ends_after_every_other_actor_stops_nothing() {
    let dir = dir("fallback-last");
    let spawns = vec![
        ends_after(&dir, "planner", 50),
        ends_after(&dir, "worker", 50),
        ends_after(&dir, "safe", 600),
    ];
    let mut broker = Broker::watched(kernel(), spawns, &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    assert!(broker.run_until_ended(&["planner", "worker", "safe"], Duration::from_secs(20)));
    assert_eq!(broker.kernel().system(), SystemState::Running);
    assert!(full_stops(&broker).is_empty());
    drop(broker);
    assert!(!dir.join(STOP_FILE).exists());
}

#[test]
fn a_broker_that_was_stopped_with_its_watchdog_does_not_start_again() {
    // Only the fallback actor has a process, so no ended process stands in the way of a start.
    for own in [false, true] {
        let dir = dir(&format!("again{own}"));
        let mut broker =
            Broker::watched(kernel(), vec![asleep(&dir, "safe")], &watch(&dir, 5000)).unwrap();
        broker.start().unwrap();
        if own {
            broker.full_stop("op", "button");
        } else {
            fs::write(dir.join(STOP_FILE), "anna").unwrap();
            report(&dir, 1);
            until_stopped(&mut broker);
        }
        assert_eq!(broker.kernel().system(), SystemState::FullStop);
        assert!(broker.is_open("safe"));
        broker.reset_full_stop("op", None).unwrap();
        // The kernel is released; the latch outside it is not.
        let error = broker.start().unwrap_err().to_string();
        assert!(
            error.contains("a full stop is in effect: remove"),
            "{error}"
        );
        assert_eq!(broker.kernel().system(), SystemState::Ready);
        assert!(dir.join(STOP_FILE).exists());
    }
}

#[test]
fn a_stop_that_could_not_be_latched_holds_the_broker_until_it_is() {
    let dir = dir("unlatched");
    let mut broker =
        Broker::watched(kernel(), vec![asleep(&dir, "safe")], &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    // Nothing can be written where the latch goes: a file stands in the directory's place.
    fs::remove_dir_all(&dir).unwrap();
    fs::write(&dir, "").unwrap();
    broker.full_stop("op", "button");
    broker.reset_full_stop("op", None).unwrap();
    let error = broker.start().unwrap_err().to_string();
    assert!(error.contains("could not be latched"), "{error}");
    // Once it can be written, it is: the stop is then held like any other.
    fs::remove_file(&dir).unwrap();
    let error = broker.start().unwrap_err().to_string();
    assert!(
        error.contains("a full stop is in effect: remove"),
        "{error}"
    );
    assert_eq!(
        fs::read_to_string(dir.join(STOP_FILE)).unwrap(),
        "op\nbutton\n"
    );
    fs::remove_file(dir.join(STOP_FILE)).unwrap();
    broker.start().unwrap();
    assert_eq!(broker.kernel().system(), SystemState::Running);
}

#[test]
fn with_the_latch_removed_a_new_run_begins_under_a_new_watchdog() {
    let dir = dir("renew");
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    let first = broker.watchdog_pid().unwrap();
    fs::write(dir.join(STOP_FILE), "anna").unwrap();
    until_stopped(&mut broker);
    assert!(!broker.is_open("worker") && broker.is_open("safe"));
    broker.reset_full_stop("op", None).unwrap();
    assert!(broker.start().is_err());
    assert!(
        !broker.is_open("worker"),
        "nothing is started under the latch"
    );
    fs::remove_file(dir.join(STOP_FILE)).unwrap();
    broker.start().unwrap();
    assert_eq!(broker.kernel().system(), SystemState::Running);
    assert!(broker.is_open("planner") && broker.is_open("worker") && broker.is_open("safe"));
    assert_ne!(broker.watchdog_pid().unwrap(), first);
    for _ in 0..10 {
        broker.step(Duration::from_millis(20));
    }
    assert_eq!(broker.kernel().system(), SystemState::Running);
    // The new watchdog holds every process, the one the stop left running too.
    fs::write(dir.join(STOP_FILE), "boris").unwrap();
    let told = report(&dir, 2);
    assert_eq!(told["operator"], "boris");
    assert_eq!(told["killed"], json!(["planner", "worker"]));
    assert_eq!(told["left_running"], json!(["safe"]));
    until_stopped(&mut broker);
    assert_eq!(full_stops(&broker).len(), 2);
}

#[test]
fn a_stop_made_before_the_start_is_known_at_the_start() {
    let dir = dir("before");
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
    fs::write(dir.join(STOP_FILE), "anna").unwrap();
    report(&dir, 1);
    assert!(broker.start().is_err());
    assert_eq!(broker.kernel().system(), SystemState::FullStop);
    assert_eq!(full_stops(&broker).len(), 1);
}

/// A watchdog that is there and does nothing is a lost one.
#[cfg(unix)]
#[test]
fn a_watchdog_that_hangs_is_found_and_the_kernel_stops_everything_itself() {
    let dir = dir("hung");
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 400)).unwrap();
    broker.start().unwrap();
    let pid = broker.watchdog_pid().unwrap().to_string();
    assert!(Command::new("kill")
        .args(["-STOP", &pid])
        .status()
        .unwrap()
        .success());
    let started = Instant::now();
    while broker.kernel().system() != SystemState::FullStop {
        assert!(started.elapsed() < Duration::from_secs(10), "never noticed");
        broker.step(Duration::from_millis(20));
    }
    assert_eq!(full_stops(&broker)[0]["via"], "watchdog-lost");
    assert!(!broker.is_open("worker") && broker.is_open("safe"));
    assert!(dir.join(STOP_FILE).exists());
    // It is not left there to wake up later and act on what it knew.
    #[cfg(target_os = "linux")]
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
}

/// Something under the name `stop` that never answers a reader stops all the same.
#[cfg(unix)]
#[test]
fn a_stop_that_cannot_be_read_does_not_hold_the_stop_up() {
    let dir = dir("fifo");
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    let made = Command::new("mkfifo").arg(dir.join(STOP_FILE)).status();
    assert!(made.unwrap().success());
    let told = report(&dir, 1);
    assert_eq!(
        (&told["operator"], &told["via"]),
        (&json!("(unnamed)"), &json!("stop-file"))
    );
    assert_eq!(told["killed"], json!(["planner", "worker"]));
    until_stopped(&mut broker);
    assert_eq!(broker.kernel().system(), SystemState::FullStop);
}

#[test]
fn a_run_that_ends_quietly_leaves_no_latch_and_no_report() {
    let dir = dir("quiet");
    let mut broker = Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    broker
        .operator_stop("op", "worker", pscript_kernel::StopLevel::Stop, "")
        .unwrap();
    assert!(!broker.is_open("worker"));
    drop(broker);
    assert!(!dir.join(STOP_FILE).exists());
    assert!(!dir.join("full-stop-1.json").exists());
    // And another run can begin there.
    drop(Broker::watched(kernel(), everyone(&dir), &watch(&dir, 5000)).unwrap());
}

#[test]
fn a_watched_broker_is_refused_what_cannot_be_watched() {
    let dir = dir("refused");
    for silence_ms in [0, 99, 600_001] {
        let error = Broker::watched(kernel(), everyone(&dir), &watch(&dir, silence_ms))
            .err()
            .unwrap();
        assert!(error.contains("the silence must be between"), "{error}");
    }
    let mut missing = watch(&dir, 5000);
    missing.program = dir.join("no-such-watchdog");
    let error = Broker::watched(kernel(), everyone(&dir), &missing)
        .err()
        .unwrap();
    assert!(error.contains("cannot start the watchdog"), "{error}");
    // Something that is not a watchdog: it never says it is ready.
    let mut wrong = watch(&dir, 5000);
    wrong.program = STUB.into();
    let error = Broker::watched(kernel(), everyone(&dir), &wrong)
        .err()
        .unwrap();
    assert!(error.contains("did not begin to serve"), "{error}");
}

// ---- the watchdog alone, with the test in the kernel's place --------------------

struct Dog {
    process: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Dog {
    fn start(dir: &Path, silence_ms: u64) -> Dog {
        let mut process = Command::new(WATCHDOG)
            .arg("--dir")
            .arg(dir)
            .args(["--silence-ms", &silence_ms.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (input, output) = (process.stdin.take(), process.stdout.take().unwrap());
        Dog {
            process,
            input,
            output: BufReader::new(output),
        }
    }

    fn tell(&mut self, what: Value) {
        let input = self.input.as_mut().unwrap();
        write_frame(input, what.to_string().as_bytes(), 1 << 20).unwrap();
    }

    fn hear(&mut self) -> Option<Value> {
        let frame = read_frame(&mut self.output, 1 << 20).unwrap()?;
        Some(serde_json::from_slice(&frame).unwrap())
    }

    /// Wait for the watchdog to end, and give how it ended.
    fn ended(mut self) -> i32 {
        self.input = None;
        let started = Instant::now();
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                return status.code().unwrap();
            }
            assert!(started.elapsed() < LIMIT, "the watchdog did not end");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// A process of the test's own for the watchdog to end.
fn victim(dir: &Path, name: &str) -> Child {
    Command::new(STUB)
        .args(sleeper(dir, name))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

fn is_ended(process: &mut Child) -> bool {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(5) {
        if process.try_wait().unwrap().is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn is_running(process: &mut Child) -> bool {
    std::thread::sleep(Duration::from_millis(200));
    let running = process.try_wait().unwrap().is_none();
    let _ = process.kill();
    let _ = process.wait();
    running
}

#[test]
fn when_the_kernel_is_gone_the_watchdog_stops_what_it_left() {
    let dir = dir("gone");
    let (mut doomed, mut kept) = (victim(&dir, "doomed"), victim(&dir, "kept"));
    let mut dog = Dog::start(&dir, 5000);
    assert_eq!(dog.hear().unwrap(), json!({"ev": "ready"}));
    dog.tell(json!({"op": "register", "actor": "doomed", "pid": doomed.id(), "stays": false}));
    assert_eq!(
        dog.hear().unwrap(),
        json!({"ev": "registered", "actor": "doomed"})
    );
    dog.tell(json!({"op": "register", "actor": "kept", "pid": kept.id(), "stays": true}));
    assert_eq!(dog.hear().unwrap()["ev"], "registered");
    assert!(dog.process.try_wait().unwrap().is_none());
    // The kernel's end of the pipe closes, as when its process dies.
    assert_eq!(dog.ended(), 1);
    assert!(is_ended(&mut doomed));
    assert!(
        is_ended(&mut kept),
        "with no kernel a fallback actor is not left running"
    );
    let told = report(&dir, 1);
    assert_eq!(told["via"], "kernel-gone");
    assert_eq!(
        (&told["killed"], &told["left_running"]),
        (&json!(["doomed", "kept"]), &json!([]))
    );
    assert!(dir.join(STOP_FILE).exists());
}

/// What a full stop spared runs only as long as the kernel is there: when
/// the kernel is gone, the watchdog ends that too, and says so.
#[test]
fn what_a_full_stop_spared_is_ended_when_the_kernel_is_gone() {
    let dir = dir("spared");
    let (mut doomed, mut kept) = (victim(&dir, "doomed"), victim(&dir, "kept"));
    let mut dog = Dog::start(&dir, 5000);
    assert_eq!(dog.hear().unwrap(), json!({"ev": "ready"}));
    dog.tell(json!({"op": "register", "actor": "doomed", "pid": doomed.id(), "stays": false}));
    assert_eq!(dog.hear().unwrap()["ev"], "registered");
    dog.tell(json!({"op": "register", "actor": "kept", "pid": kept.id(), "stays": true}));
    assert_eq!(dog.hear().unwrap()["ev"], "registered");
    dog.tell(json!({"op": "stop", "operator": "op", "via": "button"}));
    assert_eq!(dog.hear().unwrap()["ev"], "full_stop");
    let first = report(&dir, 1);
    assert_eq!(
        (&first["killed"], &first["left_running"]),
        (&json!(["doomed"]), &json!(["kept"]))
    );
    assert!(is_ended(&mut doomed) && is_running(&mut kept));
    // The kernel's end of the pipe closes, as when its process dies.
    dog.ended();
    assert!(
        is_ended(&mut kept),
        "with no kernel what the stop spared is not left running"
    );
    let second = report(&dir, 2);
    assert_eq!(second["after_full_stop"], json!(true));
    assert_eq!(second["via"], "kernel-gone");
    // It was ended. A process of this test's own is not collected until the
    // test looks, so the watchdog may not have seen it go.
    let named = [&second["killed"], &second["failed"]];
    assert!(named.contains(&&json!(["kept"])), "{second}");
    assert_eq!(second["left_running"], json!([]));
}

#[test]
fn the_report_says_what_could_not_be_signalled_and_whether_the_latch_was_set() {
    let dir = dir("honest");
    // A process that has ended and been collected: nothing by that id takes a signal.
    let mut ended = victim(&dir, "ended");
    let pid = ended.id();
    ended.kill().unwrap();
    ended.wait().unwrap();
    let mut dog = Dog::start(&dir, 5000);
    assert_eq!(dog.hear().unwrap()["ev"], "ready");
    dog.tell(json!({"op": "register", "actor": "ended", "pid": pid, "stays": false}));
    assert_eq!(dog.hear().unwrap()["ev"], "registered");
    // And a directory in which the latch cannot be written: a file stands in its place.
    fs::remove_dir_all(&dir).unwrap();
    fs::write(&dir, "").unwrap();
    dog.tell(json!({"op": "stop", "operator": "op", "via": "button"}));
    let said = dog.hear().unwrap();
    assert_eq!(said["ev"], "full_stop");
    assert_eq!(
        (&said["killed"], &said["failed"]),
        (&json!([]), &json!(["ended"]))
    );
    assert_eq!(said["latch_written"], false);
    assert_eq!(said["report_written"], false);
    assert_eq!(dog.ended(), 1);
}

#[test]
fn a_kernel_that_talks_all_the_time_does_not_keep_the_stop_file_from_being_seen() {
    let dir = dir("busy");
    let mut doomed = victim(&dir, "doomed");
    let mut dog = Dog::start(&dir, 5000);
    assert_eq!(dog.hear().unwrap()["ev"], "ready");
    dog.tell(json!({"op": "register", "actor": "doomed", "pid": doomed.id(), "stays": false}));
    assert_eq!(dog.hear().unwrap()["ev"], "registered");
    fs::write(dir.join(STOP_FILE), "anna").unwrap();
    // Frames with no pause between them: the file is looked for after each one.
    let started = Instant::now();
    let stopped = loop {
        assert!(started.elapsed() < Duration::from_secs(10), "never stopped");
        dog.tell(json!({"op": "beat"}));
        let said = dog.hear().unwrap();
        if said["ev"] == "full_stop" {
            break said;
        }
    };
    assert_eq!(stopped["operator"], "anna");
    assert!(is_ended(&mut doomed));
}

#[test]
fn what_the_watchdog_cannot_read_stops_everything() {
    let broken = [
        json!({"op": "dance"}),
        json!({"no": "op"}),
        json!([1, 2]),
        json!({"op": "register", "actor": "x", "pid": 1, "stays": false}),
        json!({"op": "register", "actor": "x", "pid": 0, "stays": false}),
        json!({"op": "register", "actor": "x", "pid": 4294967295u64, "stays": false}),
        json!({"op": "register", "actor": "x", "pid": "7", "stays": false}),
        json!({"op": "register", "actor": "x", "pid": 4000000, "stays": 1}),
        json!({"op": "register", "actor": "doomed", "pid": 4000000, "stays": false}),
        json!({"op": "register", "actor": 7, "pid": 4000000, "stays": false}),
        json!({"op": "gone"}),
        json!({"op": "stop", "operator": "op"}),
    ];
    for (n, what) in broken.iter().enumerate() {
        let dir = dir(&format!("broken{n}"));
        let mut doomed = victim(&dir, "doomed");
        let mut dog = Dog::start(&dir, 5000);
        assert_eq!(dog.hear().unwrap()["ev"], "ready");
        dog.tell(json!({"op": "register", "actor": "doomed", "pid": doomed.id(), "stays": false}));
        assert_eq!(dog.hear().unwrap()["ev"], "registered");
        dog.tell(what.clone());
        let said = dog.hear().unwrap();
        assert_eq!(said["ev"], "full_stop", "{what}");
        assert_eq!(said["via"], "kernel-broken", "{what}");
        assert_eq!(said["killed"], json!(["doomed"]));
        assert!(dog.hear().is_none());
        assert_eq!(dog.ended(), 1);
        assert!(is_ended(&mut doomed), "{what}");
    }
    // Bytes that are not a frame of anything.
    let dir = dir("broken-bytes");
    let mut dog = Dog::start(&dir, 5000);
    assert_eq!(dog.hear().unwrap()["ev"], "ready");
    let input = dog.input.as_mut().unwrap();
    input.write_all(&[0xFF; 4]).unwrap();
    input.flush().unwrap();
    assert_eq!(dog.hear().unwrap()["via"], "kernel-broken");
    assert_eq!(dog.ended(), 1);
}

#[test]
fn after_a_stop_the_watchdog_takes_nothing_and_ends_what_it_is_given() {
    let dir = dir("late");
    let (mut late, mut kept) = (victim(&dir, "late"), victim(&dir, "kept"));
    let mut dog = Dog::start(&dir, 5000);
    assert_eq!(dog.hear().unwrap()["ev"], "ready");
    dog.tell(json!({"op": "stop", "operator": "op", "via": "button"}));
    let said = dog.hear().unwrap();
    assert_eq!(
        (&said["ev"], &said["operator"], &said["via"]),
        (&json!("full_stop"), &json!("op"), &json!("button"))
    );
    dog.tell(json!({"op": "register", "actor": "late", "pid": late.id(), "stays": false}));
    assert_eq!(
        dog.hear().unwrap(),
        json!({"ev": "refused", "actor": "late"})
    );
    assert!(is_ended(&mut late));
    // Nothing is taken up after a stop, whatever it is.
    dog.tell(json!({"op": "register", "actor": "kept", "pid": kept.id(), "stays": true}));
    assert_eq!(dog.hear().unwrap()["ev"], "refused");
    assert!(is_ended(&mut kept));
    // A second stop is not a second report, and forgetting is still confirmed.
    dog.tell(json!({"op": "stop", "operator": "other", "via": "again"}));
    dog.tell(json!({"op": "gone", "actor": "late"}));
    assert_eq!(dog.hear().unwrap(), json!({"ev": "gone", "actor": "late"}));
    dog.tell(json!({"op": "bye"}));
    assert_eq!(dog.ended(), 1);
    assert!(!dir.join("full-stop-2.json").exists());
}

#[test]
fn a_forgotten_process_is_not_touched_and_a_goodbye_ends_the_watchdog_quietly() {
    let dir = dir("forgotten");
    let mut spared = victim(&dir, "spared");
    let mut dog = Dog::start(&dir, 1500);
    assert_eq!(dog.hear().unwrap()["ev"], "ready");
    dog.tell(json!({"op": "register", "actor": "spared", "pid": spared.id(), "stays": false}));
    assert_eq!(dog.hear().unwrap()["ev"], "registered");
    // Beats keep it from taking the kernel for hung: they go on for longer than it waits, and
    // it waits long enough that a slow machine between two of them is not a silence.
    for _ in 0..20 {
        dog.tell(json!({"op": "beat"}));
        assert_eq!(
            dog.hear().unwrap(),
            json!({"ev": "beat"}),
            "every beat is answered"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    dog.tell(json!({"op": "gone", "actor": "spared"}));
    assert_eq!(dog.hear().unwrap()["ev"], "gone");
    dog.tell(json!({"op": "bye"}));
    assert_eq!(dog.ended(), 0);
    assert!(is_running(&mut spared));
    assert!(!dir.join(STOP_FILE).exists() && !dir.join("full-stop-1.json").exists());

    // A goodbye that leaves a process behind is not a quiet end.
    let mut left = victim(&dir, "left");
    let mut dog = Dog::start(&dir, 5000);
    assert_eq!(dog.hear().unwrap()["ev"], "ready");
    dog.tell(json!({"op": "register", "actor": "left", "pid": left.id(), "stays": false}));
    assert_eq!(dog.hear().unwrap()["ev"], "registered");
    dog.tell(json!({"op": "bye"}));
    assert_eq!(dog.hear().unwrap()["via"], "kernel-gone");
    assert_eq!(dog.ended(), 1);
    assert!(is_ended(&mut left));
}

#[test]
fn the_watchdog_serves_nothing_while_a_stop_is_in_effect_or_when_started_wrongly() {
    let dir = dir("latched");
    fs::write(dir.join(STOP_FILE), "").unwrap();
    let mut dog = Dog::start(&dir, 5000);
    assert_eq!(dog.hear().unwrap(), json!({"ev": "latched"}));
    assert!(dog.hear().is_none());
    assert_eq!(dog.ended(), 3);
    assert!(!dir.join("full-stop-1.json").exists());

    let wrong: [&[&str]; 7] = [
        &[],
        &["--dir", "."],
        &["--silence-ms", "500"],
        &["--dir", ".", "--silence-ms", "99"],
        &["--dir", ".", "--silence-ms", "600001"],
        &["--dir", "no-such-directory-here", "--silence-ms", "500"],
        &["--dir", ".", "--silence-ms", "500", "--more", "x"],
    ];
    for args in wrong {
        let status = Command::new(WATCHDOG)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(2), "{args:?}");
    }
}

/// What an actor started is ended with it, by the watchdog alone.
#[cfg(target_os = "linux")]
#[test]
fn the_watchdog_ends_what_an_actor_started_too() {
    let dir = dir("tree");
    let pid_file = dir.join("child.pid");
    let mut spawns = everyone(&dir);
    let steps = dir.join("worker-with-child.steps.json");
    fs::write(
        &steps,
        json!([{"stub": "child", "pid_file": pid_file}, {"stub": "sleep", "ms": 60000}])
            .to_string(),
    )
    .unwrap();
    spawns[1].args = vec![steps.into(), dir.join("worker.answers.json").into()];
    let mut broker = Broker::watched(kernel(), spawns, &watch(&dir, 5000)).unwrap();
    broker.start().unwrap();
    wait_for("the worker to start a process of its own", || {
        fs::read_to_string(&pid_file).is_ok_and(|pid| !pid.is_empty())
    });
    let child = fs::read_to_string(&pid_file).unwrap();
    let alive = |pid: &str| {
        fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.contains(") Z "))
    };
    assert!(alive(&child));
    fs::write(dir.join(STOP_FILE), "anna").unwrap();
    // The broker is not stepped: this is the watchdog's doing alone.
    wait_for("the worker's child to be ended", || !alive(&child));
    assert_eq!(broker.kernel().system(), SystemState::Running);
    until_stopped(&mut broker);
}
