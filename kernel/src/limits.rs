//! What a run says of the limits its processes are held to.
//!
//! In a run's description an actor or a converter may have
//! `"limits": {"memory_mb": n, "cpu_s": n, "file_mb": n}`: how much
//! memory its processes have, for how many seconds they run on a
//! processor, and how long a file it writes can be: each process by
//! itself, or all of them together, as the system has it. What the
//! system does with them, and what they are not, is in `pscript_confine::limits`.
//!
//! An actor is held to what its run says, and to
//! nothing if it says nothing: how much a model needs is its run's to
//! know. A converter is held to limits whatever the run says, wherever
//! the system holds a process to any: it is given a file from outside and
//! nothing else bounds what such a file can ask of the program that takes
//! it apart.

use std::time::Duration;

use pscript_confine::limits::Available;
use pscript_confine::Limits;
use serde_json::Value;

/// What a converter is held to unless its run says otherwise.
pub const CONVERTER_MEMORY_MB: u64 = 1024;
pub const CONVERTER_FILE_MB: u64 = 64;
/// As many seconds on a processor as it is given to end in, for so many
/// threads at once: a converter that works in several is not ended for it.
pub const CONVERTER_THREADS: u64 = 4;

/// The most that can be said for each: 4 TiB, and a year.
const MB_AT_MOST: u64 = 4 << 20;
const SECONDS_AT_MOST: u64 = 366 * 24 * 60 * 60;
const MB_AT_LEAST: u64 = pscript_confine::limits::LEAST_MEMORY >> 20;

/// What a converter is held to where the run says nothing: one that is
/// given so long to end in, and may make a file of so many bytes.
pub fn of_a_converter(wait: Duration, makes: u64) -> Limits {
    let seconds = wait
        .as_secs()
        .saturating_add(u64::from(wait.subsec_nanos() > 0));
    // No more than can be said as a limit, whatever it is given.
    let most = pscript_confine::limits::MOST;
    Limits {
        memory: Some(CONVERTER_MEMORY_MB << 20),
        cpu: Some(seconds.max(1).saturating_mul(CONVERTER_THREADS).min(most)),
        // Never less than what its rule lets it make, with room for what it writes besides.
        file: Some(
            (CONVERTER_FILE_MB << 20)
                .max(makes.saturating_add(1 << 20))
                .min(most),
        ),
    }
}

/// Read `"limits"` as a run gives it. What it does not say stays as `unsaid` has it.
///
/// What the run says and this system cannot hold a process to is refused:
/// whoever asks for a limit and cannot have it is not given a process
/// without one. What only `unsaid` asks for is left out there.
pub fn read(what: &str, given: Option<&Value>, unsaid: Limits) -> Result<Limits, String> {
    read_on(what, given, unsaid, pscript_confine::limits::available())
}

/// `read`, on a system that holds a process to these.
pub fn read_on(
    what: &str,
    given: Option<&Value>,
    unsaid: Limits,
    here: Available,
) -> Result<Limits, String> {
    let empty = serde_json::Map::new();
    let table = match given {
        None => &empty,
        Some(Value::Object(table)) => table,
        Some(_) => return Err(format!("{what}: \"limits\" must be a table")),
    };
    let keys = ["memory_mb", "cpu_s", "file_mb"];
    if let Some(key) = table.keys().find(|key| !keys.contains(&key.as_str())) {
        return Err(format!(
            "{what}: \"limits\" has \"memory_mb\", \"cpu_s\" and \"file_mb\", and not {key:?}"
        ));
    }
    let number = |key: &str, least: u64, most: u64| -> Result<Option<u64>, String> {
        match table.get(key) {
            None => Ok(None),
            Some(number) => number
                .as_u64()
                .filter(|number| (least..=most).contains(number))
                .map(Some)
                .ok_or_else(|| {
                    format!(
                        "{what}: \"limits\": {key:?} must be a whole number from {least} to {most}"
                    )
                }),
        }
    };
    let said = Limits {
        memory: number("memory_mb", MB_AT_LEAST, MB_AT_MOST)?.map(|mb| mb << 20),
        cpu: number("cpu_s", 1, SECONDS_AT_MOST)?,
        file: number("file_mb", 1, MB_AT_MOST)?.map(|mb| mb << 20),
    };
    if let Some(name) = said.not_held_on(here) {
        return Err(format!(
            "{what}: \"limits\": {name} cannot be limited on this system"
        ));
    }
    Ok(Limits {
        memory: said.memory.or(unsaid.memory.filter(|_| here.memory)),
        cpu: said.cpu.or(unsaid.cpu.filter(|_| here.cpu)),
        file: said.file.or(unsaid.file.filter(|_| here.file)),
    })
}

/// What is said of the limits where a run says what it does: who is held to what.
pub fn told(held: impl Iterator<Item = (String, Limits)>) -> String {
    told_on(held, pscript_confine::limits::available())
}

/// `told`, on a system that holds a process to these: what it cannot hold one to is said too.
pub fn told_on(held: impl Iterator<Item = (String, Limits)>, here: Available) -> String {
    told_as(held, here, pscript_confine::limits::whole())
}

/// `told_on`, where the limits are on all that a process starts together (`whole`) or on each by itself.
pub fn told_as(
    held: impl Iterator<Item = (String, Limits)>,
    here: Available,
    whole: bool,
) -> String {
    let not_here: Vec<&str> = [
        ("memory", here.memory),
        ("processor time", here.cpu),
        ("the length of a file", here.file),
    ]
    .into_iter()
    .filter_map(|(name, held)| (!held).then_some(name))
    .collect();
    let cannot = match not_here.len() {
        0 => String::new(),
        3 => ". Nothing can be limited on this system".into(),
        _ => format!(". Not limited on this system: {}", not_here.join(", ")),
    };
    let held: Vec<(String, Limits)> = held.collect();
    if held.iter().all(|(_, limits)| limits.is_none()) {
        return format!(
            "limits: none: a process can take as much of the machine as the system lets it{cannot}"
        );
    }
    let said: Vec<String> = held
        .iter()
        .map(|(name, limits)| match limits.told() {
            Some(told) => format!("{name}: {told}"),
            None => format!("{name}: NOT limited"),
        })
        .collect();
    let on = if whole {
        "on all that each starts, together"
    } else {
        "on each process and not on all that one starts"
    };
    format!("limits, {on}: {}{cannot}", said.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// What is said where each process is held by itself.
    fn told_each(held: impl Iterator<Item = (String, Limits)>, here: Available) -> String {
        told_as(held, here, false)
    }

    #[test]
    fn what_a_run_says_of_limits_is_read_and_held_to_its_bounds() {
        let none = Limits::default();
        assert_eq!(read("x", None, none), Ok(none));
        assert_eq!(read("x", Some(&json!({})), none), Ok(none));
        for bad in [
            json!(null),
            json!(7),
            json!([]),
            json!({"threads": 4}),
            json!({"memory_mb": 15}),
            json!({"memory_mb": 4194305}),
            json!({"memory_mb": "64"}),
            json!({"memory_mb": 64.5}),
            json!({"memory_mb": -64}),
            json!({"cpu_s": 0}),
            json!({"cpu_s": 31622401}),
            json!({"cpu_s": true}),
            json!({"file_mb": 0}),
            json!({"file_mb": 4194305}),
        ] {
            let refused = read("the actor \"a\"", Some(&bad), none);
            assert!(
                refused
                    .as_ref()
                    .is_err_and(|why| why.starts_with("the actor \"a\": \"limits\"")),
                "{bad}: {refused:?}"
            );
        }
        let here = pscript_confine::limits::available();
        // The seconds it is given, a whole one for any part of one, for four threads; a file as long as
        // it may make and a little over, and no shorter than a converter's files are let be.
        let unsaid = of_a_converter(Duration::from_millis(30_500), 1000);
        assert_eq!(
            unsaid,
            Limits {
                memory: Some(1 << 30),
                cpu: Some(124),
                file: Some(64 << 20)
            }
        );
        assert_eq!(of_a_converter(Duration::from_millis(100), 0).cpu, Some(4));
        assert_eq!(of_a_converter(Duration::from_secs(2), 0).cpu, Some(8));
        assert_eq!(of_a_converter(Duration::ZERO, 0).cpu, Some(4));
        assert_eq!(
            of_a_converter(Duration::from_secs(1), 100_000_000).file,
            Some(100_000_000 + (1 << 20))
        );
        assert_eq!(
            of_a_converter(Duration::from_secs(1), (64 << 20) - (1 << 20)).file,
            Some(64 << 20)
        );
        // Nothing it is given makes a number that is no limit.
        let most = pscript_confine::limits::MOST;
        assert_eq!(
            of_a_converter(Duration::from_secs(1), u64::MAX).file,
            Some(most)
        );
        assert_eq!(of_a_converter(Duration::MAX, 0).cpu, Some(most));
        // Each of the three is left out by itself where it is not held, and no other is.
        for (memory, cpu, file) in [
            (true, false, true),
            (true, true, false),
            (false, true, true),
        ] {
            let here = Available { memory, cpu, file };
            let read = read_on("x", None, unsaid, here).unwrap();
            assert_eq!(
                (
                    read.memory.is_some(),
                    read.cpu.is_some(),
                    read.file.is_some()
                ),
                (memory, cpu, file)
            );
        }
        // On a system that holds a process to nothing: what is said is refused, and what is unsaid is
        // left out. On one that holds it to some: each by itself.
        let nothing = Available::default();
        assert_eq!(read_on("x", None, unsaid, nothing), Ok(none));
        for said in [
            json!({"memory_mb": 64}),
            json!({"cpu_s": 5}),
            json!({"file_mb": 5}),
        ] {
            let refused = read_on("x", Some(&said), unsaid, nothing).unwrap_err();
            assert!(
                refused.contains("cannot be limited on this system"),
                "{refused}"
            );
        }
        let some = Available {
            memory: false,
            cpu: true,
            file: true,
        };
        assert_eq!(
            read_on("x", Some(&json!({"cpu_s": 5})), unsaid, some),
            Ok(Limits {
                memory: None,
                cpu: Some(5),
                file: unsaid.file
            })
        );
        let refused = read_on(
            "x",
            Some(&json!({"cpu_s": 5, "memory_mb": 64})),
            unsaid,
            some,
        );
        assert_eq!(
            refused,
            Err("x: \"limits\": memory cannot be limited on this system".into())
        );
        let all = Available {
            memory: true,
            cpu: true,
            file: true,
        };
        assert_eq!(read_on("x", None, unsaid, all), Ok(unsaid));
        // What is not said stays as it is unsaid, where this system holds a process to it; and nowhere else.
        let read_unsaid = read("x", None, unsaid).unwrap();
        assert_eq!(read_unsaid.memory, unsaid.memory.filter(|_| here.memory));
        assert_eq!(read_unsaid.cpu, unsaid.cpu.filter(|_| here.cpu));
        assert_eq!(read_unsaid.file, unsaid.file.filter(|_| here.file));
        // What is said is held, or the run is refused: never passed over.
        let all = json!({"memory_mb": 16, "cpu_s": 31622400, "file_mb": 4194304});
        match read("x", Some(&all), unsaid) {
            Ok(limits) => {
                assert!(here.memory && here.cpu && here.file);
                assert_eq!(
                    limits,
                    Limits {
                        memory: Some(16 << 20),
                        cpu: Some(31_622_400),
                        file: Some(4_194_304 << 20)
                    }
                );
            }
            Err(why) => {
                assert!(!(here.memory && here.cpu && here.file));
                assert!(why.contains("cannot be limited on this system"), "{why}");
            }
        }
        if here.cpu {
            let one = read("x", Some(&json!({"cpu_s": 5})), unsaid).unwrap();
            assert_eq!(
                (one.cpu, one.file),
                (Some(5), unsaid.file.filter(|_| here.file))
            );
        }
    }

    #[test]
    fn who_is_held_to_what_is_said_in_a_line() {
        let held = Limits {
            memory: Some(1 << 30),
            cpu: Some(60),
            file: None,
        };
        let none = Limits::default();
        // On a system that holds a process to all three.
        let everything = Available {
            memory: true,
            cpu: true,
            file: true,
        };
        assert_eq!(
            told_each([("analyst".to_string(), none), ("the converter pdf".to_string(), held)].into_iter(), everything),
            "limits, on each process and not on all that one starts: analyst: NOT limited; the converter pdf: memory 1024 MiB, processor 60 s"
        );
        assert_eq!(
            told_each(
                [("a".to_string(), none), ("b".to_string(), none)].into_iter(),
                everything
            ),
            "limits: none: a process can take as much of the machine as the system lets it"
        );
        // And on this one, whatever it is: said as it is on a system that holds what this one does.
        let here = pscript_confine::limits::available();
        assert_eq!(
            told([("a".to_string(), held)].into_iter()),
            told_on([("a".to_string(), held)].into_iter(), here)
        );
        assert_eq!(
            told(std::iter::empty()),
            told([("a".to_string(), none)].into_iter())
        );
        // What this system cannot hold a process to is said with it: one kind, two, or all.
        let some = Available {
            memory: false,
            cpu: true,
            file: true,
        };
        let on_some = Limits {
            memory: None,
            ..held
        };
        assert_eq!(
            told_each([("c".to_string(), on_some)].into_iter(), some),
            "limits, on each process and not on all that one starts: c: processor 60 s. \
             Not limited on this system: memory"
        );
        let few = Available {
            memory: false,
            cpu: true,
            file: false,
        };
        assert_eq!(
            told_each([("c".to_string(), on_some)].into_iter(), few),
            "limits, on each process and not on all that one starts: c: processor 60 s. \
             Not limited on this system: memory, the length of a file"
        );
        assert_eq!(
            told_each([("a".to_string(), none)].into_iter(), Available::default()),
            "limits: none: a process can take as much of the machine as the system lets it. \
             Nothing can be limited on this system"
        );
        // Where the limits are on all that a process starts together, that is what is said.
        assert_eq!(
            told_as([("c".to_string(), on_some)].into_iter(), some, true),
            "limits, on all that each starts, together: c: processor 60 s. Not limited on this system: memory"
        );
        let all = Available {
            memory: true,
            cpu: true,
            file: true,
        };
        assert_eq!(
            told_each([("a".to_string(), none)].into_iter(), all),
            "limits: none: a process can take as much of the machine as the system lets it"
        );
    }
}
