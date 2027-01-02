//! Confinement on Linux: Landlock for files, signals and TCP; a seccomp
//! filter for sockets and for the system calls that reach around both; and
//! no new privileges.
//!
//! In order: no new privileges (without it an unprivileged process may set
//! up neither of the others); the Landlock rules; the seccomp filter last,
//! since it forbids nothing the first two need.
//!
//! Landlock allows what it is told and refuses the rest of what it handles.
//! What it handles depends on the kernel: files from version 1 of its
//! interface, the cutting short of a file from 3, TCP from 4, signals and
//! abstract local sockets from 6. Version 3 (Linux 6.2) is required; the
//! others are applied where they exist, and `probe` says
//! which. Sockets do not depend on that: the seccomp filter refuses the
//! making of any socket, on any kernel that has seccomp filters, and lets
//! through only a pair of local sockets already joined to each other.
//!
//! The seccomp filter is a list of system calls that are refused, and so is
//! not complete by its nature. It is there for what the Landlock rules do
//! not reach, and these rest on it alone: sockets (a local socket could
//! otherwise be joined to any named socket its user may write to); what is
//! recorded about a file and can be changed by its name without opening it
//! (mode, owner, times, attributes); what one process can do to another of
//! its user without a signal (limits, priority, scheduling); memory and
//! queues shared by name; a process in a world of its own (namespaces);
//! the newer ways of doing input and output that pass the filter by;
//! looking into and writing to other processes; changing what the file
//! system looks like; loading code into the kernel. It is written for x86-64 and for
//! 64-bit ARM; on anything else `apply` refuses.

use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use crate::{Means, Probe, Spec};

mod sys;

// Rights over files, by the version of the interface that brought them.
const EXECUTE: u64 = 1 << 0;
const WRITE_FILE: u64 = 1 << 1;
const READ_FILE: u64 = 1 << 2;
const READ_DIR: u64 = 1 << 3;
const REMOVE_DIR: u64 = 1 << 4;
const REMOVE_FILE: u64 = 1 << 5;
const MAKE_DIR: u64 = 1 << 7;
const MAKE_REG: u64 = 1 << 8;
const MAKE_SYM: u64 = 1 << 12;
const V1: u64 = (1 << 13) - 1;
const REFER: u64 = 1 << 13; // version 2
const TRUNCATE: u64 = 1 << 14; // version 3
const IOCTL_DEV: u64 = 1 << 15; // version 5

/// The oldest version of the interface that is taken: the first that can
/// refuse the cutting short of a file by its name.
const OLDEST: u32 = 3;

/// Everything about files this version of the interface can refuse.
fn handled(version: u32) -> u64 {
    let mut all = V1 | REFER | TRUNCATE;
    if version >= 5 {
        all |= IOCTL_DEV;
    }
    all
}

const READING: u64 = EXECUTE | READ_FILE | READ_DIR;
const WRITING: u64 =
    READING | WRITE_FILE | REMOVE_DIR | REMOVE_FILE | MAKE_DIR | MAKE_REG | MAKE_SYM | TRUNCATE;
/// The rights that mean something for a file that is not a directory.
const OF_A_FILE: u64 = EXECUTE | WRITE_FILE | READ_FILE | TRUNCATE | IOCTL_DEV;

/// Where the system keeps its programs and what they are made of. A path
/// that is not there is passed over.
pub(crate) const SYSTEM: [&str; 9] = [
    "/usr", "/lib", "/lib32", "/lib64", "/bin", "/sbin", "/opt", "/nix", "/snap",
];
/// What a program needs of `/etc` to start at all, and of `/dev` to run.
pub(crate) const TO_READ: [&str; 7] = [
    "/etc/ld.so.cache",
    "/etc/ld.so.conf",
    "/etc/ld.so.conf.d",
    "/etc/localtime",
    "/dev/zero",
    "/dev/urandom",
    "/dev/random",
];

pub fn probe() -> Probe {
    let landlock = sys::landlock_version();
    Probe {
        files: landlock >= OLDEST && sys::machine_here().is_some(),
        signals: landlock >= 6,
        means: Means::Landlock(landlock),
    }
}

/// Allow these rights on a path, as far as this version knows them.
fn allow(ruleset: i32, path: &Path, rights: u64, version: u32, needed: bool) -> Result<(), String> {
    // Opened as a place only: nothing of it is read.
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(sys::O_PATH | sys::O_CLOEXEC)
        .open(path);
    let place = match opened {
        Ok(place) => place,
        Err(_) if !needed => return Ok(()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let is_dir = place
        .metadata()
        .map_err(|error| format!("{}: {error}", path.display()))?
        .is_dir();
    if needed {
        // What was opened is what was named: a path that leads elsewhere
        // through a link, put there since it was looked at, gives nothing.
        let opened = std::fs::read_link(format!("/proc/self/fd/{}", place.as_raw_fd())).map_err(
            |error| format!("{}: where it leads cannot be seen: {error}", path.display()),
        )?;
        if opened != path {
            return Err(format!(
                "{} leads to {}: a path is given as it really is, with no links in it",
                path.display(),
                opened.display()
            ));
        }
    }
    let mut rights = rights & handled(version);
    if !is_dir {
        rights &= OF_A_FILE;
    }
    sys::landlock_allow_path(ruleset, rights, place.as_raw_fd())
        .map_err(|error| format!("{}: cannot be allowed: {error}", path.display()))
}

pub fn apply(spec: &Spec) -> Result<(), String> {
    let found = probe();
    if !found.files {
        return Err(
            "this kernel has no Landlock, or one older than 6.2, or this is a machine the filter of system calls is not written for"
                .into(),
        );
    }
    let Means::Landlock(version) = found.means else {
        return Err("this kernel has no Landlock".into());
    };
    sys::no_new_privileges().map_err(|error| format!("no new privileges: {error}"))?;
    let ruleset = sys::landlock_ruleset(handled(version), version)
        .map_err(|error| format!("the rules cannot be made: {error}"))?;
    for path in SYSTEM {
        allow(
            ruleset.as_raw_fd(),
            Path::new(path),
            READING,
            version,
            false,
        )?;
    }
    for path in TO_READ {
        allow(
            ruleset.as_raw_fd(),
            Path::new(path),
            READ_FILE | READ_DIR,
            version,
            false,
        )?;
    }
    allow(
        ruleset.as_raw_fd(),
        Path::new("/dev/null"),
        READ_FILE | WRITE_FILE,
        version,
        false,
    )?;
    for path in &spec.reads {
        allow(ruleset.as_raw_fd(), path, READING, version, true)?;
    }
    for path in &spec.writes {
        allow(ruleset.as_raw_fd(), path, WRITING, version, true)?;
    }
    sys::landlock_restrict(ruleset.as_raw_fd())
        .map_err(|error| format!("the rules cannot be put on: {error}"))?;
    sys::seccomp().map_err(|error| format!("the socket filter cannot be put on: {error}"))
}

#[cfg(test)]
mod tests {
    use super::sys::*;

    /// Run a filter over one call, as the kernel would: what it returns.
    /// `arguments` are the call's, each as its lower and upper half.
    fn verdict(filter: &[Instruction], machine: u32, number: u32, arguments: [u64; 6]) -> u32 {
        let (mut at, mut held) = (0, 0);
        loop {
            let step = filter[at];
            at += 1;
            match step.code {
                LOAD => {
                    held = match step.k {
                        NUMBER => number,
                        MACHINE => machine,
                        k if (16..64).contains(&k) && k % 4 == 0 => {
                            let whole = arguments[(k as usize - 16) / 8];
                            (if k % 8 == 0 { whole } else { whole >> 32 }) as u32
                        }
                        other => panic!("loads from {other}"),
                    }
                }
                AND => held &= step.k,
                JUMP_IF_EQUAL => at += usize::from(if held == step.k { step.jt } else { step.jf }),
                JUMP_IF_AT_LEAST => {
                    at += usize::from(if held >= step.k { step.jt } else { step.jf })
                }
                RETURN => return step.k,
                other => panic!("instruction {other}"),
            }
        }
    }

    /// Arguments that are all `filler` but one.
    fn with(which: u32, value: u64, filler: u64) -> [u64; 6] {
        let mut arguments = [filler; 6];
        arguments[which as usize] = value;
        arguments
    }

    #[test]
    fn the_filter_refuses_what_it_lists_and_nothing_else() {
        const CLOEXEC_NONBLOCK: u64 = 0o2_004_000;
        const SIGCHLD: u64 = 17;
        for machine in [&X86_64, &AARCH64] {
            let filter = filter_for(machine);
            let on = |number, arguments| verdict(&filter, machine.audit, number, arguments);
            // No socket, whatever is asked of it.
            for second in [0, 1, 2, 5, 1 | CLOEXEC_NONBLOCK, u64::MAX] {
                assert_eq!(on(machine.socket, with(1, second, 1)), REFUSE);
            }
            // A pair: joined kinds only, with whatever flags.
            for kind in [u64::from(SOCK_STREAM), u64::from(SOCK_SEQPACKET)] {
                assert_eq!(on(machine.socketpair, with(1, kind, 2)), ALLOW);
                assert_eq!(
                    on(machine.socketpair, with(1, kind | CLOEXEC_NONBLOCK, 2)),
                    ALLOW
                );
            }
            for kind in [0, 2, 3, 4, 6, 10, 15, 2 | CLOEXEC_NONBLOCK, u64::MAX] {
                let verdict = on(machine.socketpair, with(1, kind, 1));
                assert_eq!(verdict, REFUSE, "pair of type {kind}");
            }
            // A new process or thread, but not one in a world of its own.
            for flags in [SIGCHLD, 0x003d_0f00, 0x0001_0000 | SIGCHLD, 0x8000_0000] {
                assert_eq!(on(machine.clone, with(0, flags, u64::MAX)), ALLOW);
            }
            for bit in [17, 25, 26, 27, 28, 29, 30] {
                let flags = (1 << bit) | SIGCHLD;
                assert_eq!(on(machine.clone, with(0, flags, 0)), REFUSE, "bit {bit}");
            }
            assert_eq!(NEW_WORLDS.count_ones(), 7);
            assert_eq!(on(machine.clone3, [0; 6]), NOT_THERE);
            // What reaches another process, or a file by name: on itself only.
            for &(name, number, which, must) in machine.only_on_itself {
                // Nothing in that argument, and, where it matters, one
                // process meant by it.
                let mut itself = with(which, 0, u64::MAX);
                if let Some((other, value)) = must {
                    itself[other as usize] = u64::from(value);
                }
                assert_eq!(on(number, itself), ALLOW, "{name}");
                for other in [1, 4321, 1 << 32, 0xffff_ffff_0000_0000, u64::MAX] {
                    let mut another = itself;
                    another[which as usize] = other;
                    assert_eq!(on(number, another), REFUSE, "{name} {other}");
                }
                if let Some((other, value)) = must {
                    // Nothing, but standing for a group or a user: refused.
                    for meant in [value + 1, value + 2, 7, u32::MAX] {
                        let mut all = itself;
                        all[other as usize] = u64::from(meant);
                        assert_eq!(on(number, all), REFUSE, "{name} for {meant}");
                    }
                }
            }
            // Every call of the list, whatever its arguments.
            for &(name, number) in machine.refused {
                assert_eq!(on(number, [0; 6]), REFUSE, "{name}");
                assert_eq!(on(number, [u64::MAX; 6]), REFUSE, "{name}");
            }
            // Every other number goes through.
            let mut named = vec![
                machine.socket,
                machine.socketpair,
                machine.clone,
                machine.clone3,
            ];
            named.extend(machine.refused.iter().map(|call| call.1));
            named.extend(machine.only_on_itself.iter().map(|call| call.1));
            // As the system counts them: for a priority, 0 is one process,
            // 1 a group, 2 a user; for the disk, 1, 2 and 3.
            let number_of = |name: &str| {
                let found = machine.only_on_itself.iter().find(|call| call.0 == name);
                found.map(|call| call.1).unwrap()
            };
            let (priority, disk) = (number_of("setpriority"), number_of("ioprio_set"));
            assert_eq!(on(priority, [0, 0, 5, 0, 0, 0]), ALLOW);
            assert_eq!(on(disk, [1, 0, 5, 0, 0, 0]), ALLOW);
            for all in [[1, 0, 5, 0, 0, 0], [2, 0, 5, 0, 0, 0]] {
                assert_eq!(on(priority, all), REFUSE);
            }
            for all in [[0, 0, 5, 0, 0, 0], [2, 0, 5, 0, 0, 0], [3, 0, 5, 0, 0, 0]] {
                assert_eq!(on(disk, all), REFUSE);
            }
            // What was once left out, and must stay in.
            for name in [
                "shmat",
                "shmctl",
                "semop",
                "semctl",
                "msgsnd",
                "msgrcv",
                "msgctl",
                "mq_unlink",
                "setsid",
                "setpgid",
                "sched_setparam",
            ] {
                let listed = machine.refused.iter().any(|call| call.0 == name)
                    || machine.only_on_itself.iter().any(|call| call.0 == name);
                assert!(listed, "{name}");
            }
            let both = ["setpriority", "ioprio_set"];
            let both = machine
                .only_on_itself
                .iter()
                .filter(|call| both.contains(&call.0));
            assert_eq!(both.filter(|call| call.3.is_some()).count(), 2);
            for number in (0..600).filter(|number| !named.contains(number)) {
                assert_eq!(on(number, [2; 6]), ALLOW, "call {number}");
            }
            // A call made for another machine ends the process.
            assert_eq!(verdict(&filter, machine.audit ^ 1, 0, [0; 6]), KILL_PROCESS);
            assert_eq!(verdict(&filter, 0x4000_0003, 1, [0; 6]), KILL_PROCESS);
            if let Some(from) = machine.other_calls_from {
                assert_eq!(on(from, [0; 6]), KILL_PROCESS);
                assert_eq!(on(from + 1, [0; 6]), KILL_PROCESS);
                assert_eq!(on(from - 1, [0; 6]), ALLOW);
            }
            // No number is named twice, and the filter is one the kernel takes.
            let all = named.len();
            named.sort_unstable();
            named.dedup();
            assert_eq!(named.len(), all);
            assert!(filter.len() < 4096);
        }
    }

    /// The numbers are the ones the system's own headers give, where the
    /// headers are there to be read. A name the headers do not know yet is
    /// passed over; one they know by another number is a failure.
    #[test]
    fn the_numbers_are_the_systems_own() {
        let tables = [
            (&X86_64, "/usr/include/x86_64-linux-gnu/asm/unistd_64.h"),
            (&AARCH64, "/usr/include/asm-generic/unistd.h"),
        ];
        for (machine, header) in tables {
            let Ok(text) = std::fs::read_to_string(header) else {
                continue;
            };
            let known = |name: &str| {
                text.lines().find_map(|line| {
                    let mut words = line.split_whitespace();
                    let named = words.next() == Some("#define")
                        && words.next().is_some_and(|word| {
                            word == format!("__NR_{name}") || word == format!("__NR3264_{name}")
                        });
                    named.then(|| words.next()?.parse::<u32>().ok()).flatten()
                })
            };
            let mut calls = vec![
                ("socket", machine.socket),
                ("socketpair", machine.socketpair),
                ("clone", machine.clone),
                ("clone3", machine.clone3),
            ];
            calls.extend(machine.refused);
            calls.extend(machine.only_on_itself.iter().map(|call| (call.0, call.1)));
            let mut found = 0;
            for (name, number) in calls {
                if let Some(theirs) = known(name) {
                    assert_eq!(number, theirs, "{name} in {header}");
                    found += 1;
                }
            }
            assert!(found > 40, "{header} names only {found} of the calls");
        }
    }

    #[test]
    fn what_can_be_refused_grows_with_the_version() {
        use super::{handled, IOCTL_DEV, REFER, TRUNCATE, V1};
        assert_eq!(handled(3), V1 | REFER | TRUNCATE);
        assert_eq!(handled(4), handled(3));
        assert_eq!(handled(7), V1 | REFER | TRUNCATE | IOCTL_DEV);
        assert_eq!(V1, 0x1fff);
    }
}
