//! Confinement of an actor's process by the operating system.
//!
//! The kernel decides what an actor may do through its pipe. This crate is
//! about everything else a process can do on its own: open files, reach the
//! network, look at other processes. A process applies the confinement to
//! itself, once, before the actor's program begins in it; from then on it
//! holds for that program and everything it starts, and cannot be taken
//! off.
//!
//! What is here is for Linux (see `linux`). On every other system `probe`
//! says that nothing is available and `apply` refuses: whoever asks for a
//! confined process and cannot have one gets none, not an unconfined one.
//!
//! What a confined process is left with:
//!
//! - files: opening to read and run what lies under the system's own
//!   program directories, opening to read the paths it was given to read,
//!   to read and write the paths it was given to write, and a few devices
//!   (`/dev/null`, and the sources of randomness and zeros to read);
//! - no sockets, so no network and no talking to the services of the
//!   machine; only a pair of local sockets joined to each other, for a
//!   program that talks to itself or to what it starts;
//! - no changing of the mode, owner, times or attributes of a file by its
//!   name, given or not; a file it has open it can change through that;
//! - no other process to trace, read, write, limit or reschedule, and no
//!   memory or queues shared with others by name;
//! - no namespaces of its own, and no change to what the file system looks
//!   like;
//! - no new privileges through programs that carry them;
//! - where the kernel is new enough (see `Probe`): no signals to processes
//!   outside the confinement, and no local sockets to them by abstract name.
//!
//! What it is not:
//!
//! - complete. Files that are opened are confined by rules that refuse
//!   whatever is not allowed. The rest is a list of system calls that are
//!   refused, and a list of what is forbidden is never whole: a newer
//!   kernel can bring a call that is not on it;
//! - a limit: a process can use as much memory and processor time, and
//!   start as many processes, as the system lets it;
//! - blind: without opening a file a process can still learn that it is
//!   there, how big it is and when it changed, and be told when it changes;
//!   and everything under the system's program directories can be read,
//!   whatever was installed there;
//! - a rule about what code runs: a process can run code it brought or
//!   made, not only the programs it may open;
//! - able to tell a program's own threads and files from others': setting
//!   the scheduling of a thread by its id, or the mode of a file by its
//!   name, is refused even where it is the program's own;
//! - retroactive: whatever a process was given before the confinement (its
//!   pipes, and anything else left open in it) it keeps.
//!
//! The paths given are those of whoever describes the run: a path given to
//! write is a way out to whatever reads that path later, and a path given
//! to two processes is a way between them. A path is given as it really
//! is, whole and with no links in it; one that turns out to lead elsewhere
//! when it is opened is refused.
//!
//! This is the only crate of the project with `unsafe` in it: the system
//! calls have no other door. It is kept to one module, `linux::sys`.

use std::path::PathBuf;

#[cfg(target_os = "linux")]
pub mod linux;

/// What a process is to be left with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spec {
    /// Paths it may read, and run programs from. A directory stands for
    /// everything under it.
    pub reads: Vec<PathBuf>,
    /// Paths it may read and write. A directory stands for everything under
    /// it, and what is made under it later.
    pub writes: Vec<PathBuf>,
}

/// What this system can do, found without changing anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Probe {
    /// Whether files can be confined, cutting them short by name included:
    /// without that nothing is applied.
    pub files: bool,
    /// Whether signals to processes outside can be stopped.
    pub signals: bool,
    /// What this was found from, for people: the version of the kernel's
    /// interface, or 0.
    pub landlock: u32,
}

impl Probe {
    /// What can be said to an operator about it, in one line.
    pub fn told(&self) -> String {
        if !self.files {
            return "not available on this system".into();
        }
        format!(
            "files and sockets (Landlock {}, seccomp){}",
            self.landlock,
            if self.signals {
                ", signals"
            } else {
                "; signals to other processes are NOT stopped by this kernel"
            }
        )
    }
}

/// What this system can do.
pub fn probe() -> Probe {
    #[cfg(target_os = "linux")]
    {
        linux::probe()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Probe::default()
    }
}

/// Confine this process, for good. On an error the process may be partly
/// confined: it must not go on to do what it was to be confined for.
pub fn apply(spec: &Spec) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        linux::apply(spec)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = spec;
        Err("confinement is not available on this system".into())
    }
}
