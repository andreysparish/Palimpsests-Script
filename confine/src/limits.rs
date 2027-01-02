//! Limits on what a process uses, set before its program begins.
//!
//! Confinement says what a process can reach; this says how much of the
//! machine it can take. A process sets the limits on itself, once, before
//! the program begins in it; they hold for that program and for every
//! process it starts. On Linux and macOS they can be lowered afterwards
//! but not raised: unless the process has the privilege to raise limits,
//! which a run begun by the system's administrator has. On Windows they
//! can be neither: nothing is kept to change them by. Limits are for a
//! run begun as an ordinary user.
//!
//! On Linux and macOS a process sets limits on itself that each process
//! it starts then has by itself. On Windows it puts itself in a job, and
//! the limits are on all the job's processes together: what it is, and
//! all it starts. What can be limited, and where:
//!
//! - memory: how much address space a process has, which is no less than
//!   the memory it uses. Linux, on the machines whose number for it is
//!   known here. (macOS takes the number and does not hold a process to
//!   it, so it is not offered there.) On Windows: the memory the job's
//!   processes have been promised, all together.
//! - processor: for how many seconds a process runs on a processor, all
//!   its threads together; waiting does not count. Linux and macOS. A
//!   process that comes to its limit is told, which ends it; one that
//!   will not be told is ended a second later. On Windows: the seconds of
//!   all the job's processes together, in their own code and not in the
//!   system's on their behalf; at the limit all of them are ended.
//! - files: how long a file it writes can be. Linux and macOS; not on
//!   Windows, where a job has no such limit. A process
//!   that writes past it is ended by the system, unless it has chosen to
//!   be told instead.
//!
//! With any of these, a process that fails writes no image of its memory
//! as a file. (Where the system is set to hand such images to a program
//! of its own, that program decides, not this.)
//!
//! On Linux and macOS, on 64-bit systems only. On a 32-bit Windows a
//! limit on memory above what the system counts there is refused.
//!
//! What this is not:
//!
//! - on Linux and macOS, a limit on the whole of what a program starts.
//!   Each limit is on each process: a program that starts ten has ten
//!   times the memory and the seconds. How many processes it starts is
//!   not limited anywhere.
//! - on Linux, a limit on memory in use. Address space is what a process
//!   has asked for, used or not, a file it has mapped included: a program
//!   that maps a large file, a model's weights for one, needs a limit
//!   above that. (On Windows what is counted is what the system has
//!   promised: a file that is mapped to be read is not in it.)
//! - on Windows, proof against a program of the same user that is not
//!   confined and sets out to undo it: nothing here stops such a one from
//!   reaching into the process that started it.

#[cfg(windows)]
mod job;
#[cfg(all(unix, target_pointer_width = "64"))]
mod sys;

/// On Windows, a process this one began is ended when this one ends, however it ends;
/// what that process starts is not. For a program that stands before another and waits.
#[cfg(windows)]
pub fn ended_with_this(process: &impl std::os::windows::io::AsRawHandle) -> Result<(), String> {
    job::ended_with_this(process).map_err(|error| format!("a job: {error}"))
}

/// On Windows, this process is not ended by Ctrl+C at its console: it waits for the one
/// it began, which hears the same.
#[cfg(windows)]
pub fn outlast_interrupts() {
    job::outlast_interrupts();
}

/// The least memory a process can be held to: below this not even the
/// program that sets the limit goes on.
pub const LEAST_MEMORY: u64 = 16 << 20;
/// The most a limit can be said to be: far above anything there is, and
/// below every number a system reads as "no limit".
pub const MOST: u64 = 1 << 62;

/// What a process is held to. `None`: not held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of memory: each process, or all of them together where `whole()`.
    pub memory: Option<u64>,
    /// Seconds on a processor: each process, or all of them together where `whole()`.
    pub cpu: Option<u64>,
    /// Bytes a file it writes can be long.
    pub file: Option<u64>,
}

/// Which limits this system holds a process to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Available {
    pub memory: bool,
    pub cpu: bool,
    pub file: bool,
}

/// Which limits this system holds a process to.
pub fn available() -> Available {
    let unix = cfg!(all(unix, target_pointer_width = "64"));
    // The number address space goes by is not the same on every machine Linux runs on.
    let known = cfg!(any(target_arch = "x86_64", target_arch = "aarch64"));
    Available {
        memory: cfg!(windows) || unix && known && cfg!(target_os = "linux"),
        cpu: cfg!(windows) || unix && cfg!(any(target_os = "linux", target_os = "macos")),
        file: unix && cfg!(any(target_os = "linux", target_os = "macos")),
    }
}

/// Whether the limits here are on all that a process starts together, and
/// not on each process by itself.
pub fn whole() -> bool {
    cfg!(windows)
}

impl Limits {
    /// Whether nothing is limited.
    pub fn is_none(&self) -> bool {
        *self == Limits::default()
    }

    /// The limits as words, one for each: `memory=<bytes>`, `cpu=<seconds>`, `file=<bytes>`.
    pub fn words(&self) -> Vec<String> {
        [
            ("memory", self.memory),
            ("cpu", self.cpu),
            ("file", self.file),
        ]
        .into_iter()
        .filter_map(|(name, limit)| limit.map(|limit| format!("{name}={limit}")))
        .collect()
    }

    /// Take one such word. Each limit is said once, as a whole number that is not nothing.
    pub fn take(&mut self, word: &str) -> Result<(), String> {
        let (name, number) = word
            .split_once('=')
            .ok_or_else(|| format!("{word:?} is not a limit: <name>=<number>"))?;
        let digits = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
        let number: u64 = number
            .parse()
            .ok()
            .filter(|number| digits && (1..=MOST).contains(number))
            .ok_or_else(|| format!("{word:?}: a limit is a whole number from 1 to {MOST}"))?;
        let into = match name {
            "memory" if number < LEAST_MEMORY => {
                return Err(format!(
                    "{word:?}: no process goes on with less than {LEAST_MEMORY} bytes"
                ))
            }
            "memory" => &mut self.memory,
            "cpu" => &mut self.cpu,
            "file" => &mut self.file,
            _ => return Err(format!("{word:?}: the limits are memory, cpu and file")),
        };
        if into.is_some() {
            return Err(format!("{word:?}: said twice"));
        }
        *into = Some(number);
        Ok(())
    }

    /// The first limit asked for that this system does not hold a process to.
    pub fn not_held(&self) -> Option<&'static str> {
        self.not_held_on(available())
    }

    /// The first limit asked for that a system which holds a process to these does not.
    pub fn not_held_on(&self, here: Available) -> Option<&'static str> {
        [
            ("memory", self.memory, here.memory),
            ("processor time", self.cpu, here.cpu),
            ("the length of a file", self.file, here.file),
        ]
        .into_iter()
        .find_map(|(name, limit, held)| (limit.is_some() && !held).then_some(name))
    }

    /// Hold this process to them, for good: it and whatever it starts.
    ///
    /// A limit the process is under already, and lower, stays as it is.
    /// On an error some may be set and others not: the process must not go
    /// on to do what it was to be limited for.
    pub fn apply(&self) -> Result<(), String> {
        if self.is_none() {
            return Ok(());
        }
        if let Some(name) = self.not_held() {
            return Err(format!("{name} cannot be limited on this system"));
        }
        #[cfg(all(unix, target_pointer_width = "64"))]
        {
            let set = |what: &str, which: sys::Which, limit: u64, room: u64| {
                sys::lower(which, limit, room).map_err(|error| format!("{what}: {error}"))
            };
            // No image of its memory as a file, whatever the limits are.
            set("core files", sys::Which::Core, 0, 0)?;
            if let Some(file) = self.file {
                set("the length of a file", sys::Which::File, file, 0)?;
            }
            if let Some(cpu) = self.cpu {
                // Told at the limit, which ends it; ended a second later if it would not be told.
                set("processor time", sys::Which::Cpu, cpu, 1)?;
            }
            // Last: what is above needs no more memory after this.
            if let Some(memory) = self.memory {
                set("memory", sys::Which::Memory, memory, 0)?;
            }
            Ok(())
        }
        #[cfg(windows)]
        {
            job::hold(self.memory, self.cpu).map_err(|error| format!("a job: {error}"))
        }
        #[cfg(not(any(windows, all(unix, target_pointer_width = "64"))))]
        {
            Err("nothing can be limited on this system".into())
        }
    }

    /// What can be said to an operator about them, in a few words; nothing for no limits.
    pub fn told(&self) -> Option<String> {
        let mebibytes = |bytes: u64| format!("{} MiB", bytes.div_ceil(1 << 20));
        let said: Vec<String> = [
            self.memory
                .map(|memory| format!("memory {}", mebibytes(memory))),
            self.cpu.map(|cpu| format!("processor {cpu} s")),
            self.file
                .map(|file| format!("files of {}", mebibytes(file))),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!said.is_empty()).then(|| said.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_said_as_words_and_taken_back_from_them() {
        let limits = Limits {
            memory: Some(1 << 30),
            cpu: Some(60),
            file: Some(64 << 20),
        };
        assert_eq!(
            limits.words(),
            ["memory=1073741824", "cpu=60", "file=67108864"]
        );
        let mut taken = Limits::default();
        for word in limits.words() {
            taken.take(&word).unwrap();
        }
        assert_eq!(taken, limits);
        assert_eq!(
            limits.told().unwrap(),
            "memory 1024 MiB, processor 60 s, files of 64 MiB"
        );
        assert!(Limits::default().is_none() && Limits::default().told().is_none());
        assert!(Limits::default().words().is_empty());
        let one = Limits {
            file: Some(1),
            ..Limits::default()
        };
        assert_eq!(one.told().unwrap(), "files of 1 MiB");
        assert!(!one.is_none());
    }

    #[test]
    fn what_is_not_a_limit_is_not_taken() {
        for word in [
            "",
            "memory",
            "memory=",
            "=5",
            "memory=0",
            "cpu=0",
            "cpu=-1",
            "cpu=+1",
            "cpu= 1",
            "cpu=1.5",
            "cpu=1e3",
            "cpu=٣",
            "cpu=99999999999999999999",
            "cpu=4611686018427387905",
            "file=18446744073709551615",
            "memory=16777215",
            "threads=4",
            "Memory=33554432",
        ] {
            let mut limits = Limits::default();
            assert!(limits.take(word).is_err(), "{word:?}");
            assert!(limits.is_none(), "{word:?}");
        }
        let mut limits = Limits::default();
        limits.take("memory=16777216").unwrap();
        limits.take("cpu=1").unwrap();
        limits.take("file=1").unwrap();
        let mut most = Limits::default();
        most.take("cpu=4611686018427387904").unwrap();
        assert_eq!(most.cpu, Some(MOST));
        for again in ["memory=33554432", "cpu=2", "file=2"] {
            assert!(limits.take(again).unwrap_err().contains("said twice"));
        }
        assert_eq!(
            limits,
            Limits {
                memory: Some(16 << 20),
                cpu: Some(1),
                file: Some(1)
            }
        );
    }

    #[test]
    fn a_limit_this_system_does_not_hold_is_refused_and_none_is_no_work() {
        let here = available();
        assert!(Limits::default().apply().is_ok());
        let all = Limits {
            memory: Some(1 << 40),
            cpu: Some(1 << 30),
            file: Some(1 << 40),
        };
        // The first of them that is not held here, in the order they are said.
        let first = [
            ("memory", here.memory),
            ("processor time", here.cpu),
            ("the length of a file", here.file),
        ]
        .into_iter()
        .find_map(|(name, held)| (!held).then_some(name));
        assert_eq!(all.not_held(), first);
        let cpu_only = Limits {
            cpu: Some(5),
            ..Limits::default()
        };
        assert_eq!(cpu_only.not_held().is_none(), here.cpu);
        // On a system that holds a process to nothing, or to some: the first that is asked for and not held.
        let none = Available::default();
        assert_eq!(all.not_held_on(none), Some("memory"));
        assert_eq!(cpu_only.not_held_on(none), Some("processor time"));
        let some = Available {
            memory: false,
            cpu: true,
            file: false,
        };
        assert_eq!(all.not_held_on(some), Some("memory"));
        assert_eq!(cpu_only.not_held_on(some), None);
        let file_only = Limits {
            file: Some(5),
            ..Limits::default()
        };
        assert_eq!(file_only.not_held_on(some), Some("the length of a file"));
        assert_eq!(Limits::default().not_held_on(none), None);
        // Where the number address space goes by is known: all three. On other machines Linux runs on,
        // the two that go by the same number everywhere.
        let linux = cfg!(target_os = "linux") && cfg!(target_pointer_width = "64");
        let known = cfg!(any(target_arch = "x86_64", target_arch = "aarch64"));
        if linux {
            assert_eq!(
                here,
                Available {
                    memory: known,
                    cpu: true,
                    file: true
                }
            );
        }
        if cfg!(windows) {
            assert_eq!(
                here,
                Available {
                    memory: true,
                    cpu: true,
                    file: false
                }
            );
            assert!(all
                .apply()
                .unwrap_err()
                .contains("the length of a file cannot be limited"));
        }
        assert_eq!(whole(), cfg!(windows));
    }
}
