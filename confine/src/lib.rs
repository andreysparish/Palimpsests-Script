//! Confinement of an actor's process by the operating system.
//!
//! The kernel decides what an actor may do through its pipe. This crate is
//! about everything else a process can do on its own: open files, reach the
//! network, look at other processes. A process applies the confinement to
//! itself, once, before the actor's program begins in it; from then on it
//! holds for that program and everything it starts, and cannot be taken
//! off.
//!
//! What is here is for Linux (see `linux`), for macOS (see `macos`) and
//! for Windows (see `windows`). On every other system `probe` says that
//! nothing is available and `prepare` refuses: whoever asks for a confined process and cannot have one gets
//! none, not an unconfined one.
//!
//! What follows is what holds on Linux, where a process confines itself.
//! On macOS the same is asked of the system's own sandbox, and on Windows
//! the process is made in an AppContainer; what those give and do not give
//! is set out in `macos` and in `windows`.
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
//! - no other process to trace, read, write, limit or reschedule, one at a
//!   time or all of a user's at once, and no memory, semaphores or queues
//!   shared with others, by name or by number;
//! - no session or process group of its own: what it starts stays where
//!   ending its group reaches;
//! - no namespaces of its own, and no change to what the file system looks
//!   like;
//! - no new privileges through programs that carry them;
//! - where the kernel is new enough (see `Probe`): no signals to processes
//!   outside the confinement, and no local sockets to them by abstract name.
//!
//! What this refuses to ordinary programs on Linux, found by running them:
//! changing the mode, owner or times of its own files by name, so that
//! some ways of copying a file fail once the copying is done; a thread
//! setting its own affinity by its id; pools of processes in Python;
//! temporary files anywhere but in what it was given to write; the table
//! of users. Threads, starting other programs, archives and databases in
//! what it was given work.
//!
//! What it is not:
//!
//! - complete. Files that are opened are confined by rules that refuse
//!   whatever is not allowed. The rest is a list of system calls that are
//!   refused, and a list of what is forbidden is never whole: a newer
//!   kernel can bring a call that is not on it;
//! - a limit: a process can use as much memory and processor time, and
//!   start as many processes, as the system lets it. What there is of
//!   limits is apart from confinement, in `limits`;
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
//! calls have no other door. It is kept to the modules that make them:
//! `linux::sys`, `windows::sys`, `limits::sys` and `limits::job`.

use std::ffi::OsString;
use std::path::PathBuf;

pub mod limits;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod macos;
pub mod windows;

pub use limits::Limits;

/// What a process is to be left with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spec {
    /// Paths it may read, and run programs from. A directory stands for
    /// everything under it. Each is given as it really is: whole, and with
    /// no links in it.
    pub reads: Vec<PathBuf>,
    /// Paths it may read and write. A directory stands for everything under
    /// it, and what is made under it later.
    pub writes: Vec<PathBuf>,
    /// A name for what is confined: an actor's, in a run. Where confinement
    /// is a thing with a name that processes share, two processes given
    /// different names here are kept apart from each other though their
    /// paths are the same; with the same name and paths they are together.
    pub apart: String,
}

/// By what a process is confined on this system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Means {
    /// By nothing: there is no way here.
    #[default]
    Nothing,
    /// Linux: Landlock, of this version of its interface, and a filter of
    /// system calls.
    Landlock(u32),
    /// macOS: the system's sandbox, given a profile.
    Profile,
    /// Windows: a process made in an AppContainer.
    AppContainer,
}

/// What this system can do, found without changing anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Probe {
    /// Whether files can be confined, cutting them short by name included:
    /// without that nothing is applied.
    pub files: bool,
    /// Whether signals to processes outside can be stopped.
    pub signals: bool,
    /// By what.
    pub means: Means,
}

impl Probe {
    /// What can be said to an operator about it, in one line.
    pub fn told(&self) -> String {
        let how = match self.means {
            _ if !self.files => return "not available on this system".into(),
            Means::Nothing => return "not available on this system".into(),
            Means::Landlock(version) => format!("Landlock {version}, seccomp"),
            Means::Profile => "the system's sandbox".into(),
            Means::AppContainer => "an AppContainer".into(),
        };
        format!(
            "files and sockets ({how}){}",
            if self.signals {
                ", signals"
            } else {
                "; signals to other processes are NOT stopped by this kernel"
            }
        )
    }
}

/// What every confined process can read here whatever it is given: where
/// the system keeps its programs. What a run keeps from its actors is not
/// kept from them in one of these.
///
/// On Windows these are the places every program there is let read as a
/// rule; what an administrator has opened besides is not known here.
pub fn read_by_all() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        linux::SYSTEM
            .iter()
            .chain(linux::TO_READ.iter())
            .map(PathBuf::from)
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        macos::SYSTEM.iter().map(PathBuf::from).collect()
    }
    #[cfg(windows)]
    {
        [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
        ]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        Vec::new()
    }
}

/// What this system can do.
pub fn probe() -> Probe {
    #[cfg(target_os = "linux")]
    {
        linux::probe()
    }
    #[cfg(target_os = "macos")]
    {
        let there = std::path::Path::new(macos::SANDBOX_EXEC).is_file();
        Probe {
            files: there,
            signals: there,
            means: if there {
                Means::Profile
            } else {
                Means::Nothing
            },
        }
    }
    #[cfg(windows)]
    {
        let there = windows::available();
        Probe {
            files: there,
            signals: there,
            means: if there {
                Means::AppContainer
            } else {
                Means::Nothing
            },
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        Probe::default()
    }
}

/// How the program is to be started, once `prepare` has done its part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// This process is confined now, for good: the program is started in
    /// it, or takes its place.
    Here,
    /// The program is started through another, which confines itself and
    /// then becomes the program: that one is started with these arguments,
    /// then the program's whole path, then the program's own arguments.
    Through {
        program: PathBuf,
        args: Vec<OsString>,
    },
    /// The system makes a process confined, and nothing confines itself:
    /// `Confined::run` starts the program and waits for it.
    Run(Confined),
}

/// What it takes to start a program confined where the system makes the
/// process so (Windows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confined(Spec);

impl Confined {
    /// Start the program confined, wait for it, and give the code it ended
    /// with. `program` is its whole path.
    pub fn run(&self, program: &std::path::Path, args: &[OsString]) -> Result<i32, String> {
        #[cfg(windows)]
        {
            windows::run(&self.0, program, args)
        }
        #[cfg(not(windows))]
        {
            let _ = (&self.0, program, args);
            Err("a process is not made confined on this system".into())
        }
    }
}

/// Make ready to start a program confined, and say how it is started.
///
/// On Linux this confines the calling process, for good. On an error the
/// process may be partly confined: it must not go on to do what it was to
/// be confined for.
pub fn prepare(spec: &Spec) -> Result<Start, String> {
    #[cfg(target_os = "linux")]
    {
        linux::apply(spec).map(|()| Start::Here)
    }
    #[cfg(target_os = "macos")]
    {
        if !probe().files {
            return Err(format!("{} is not there", macos::SANDBOX_EXEC));
        }
        Ok(Start::Through {
            program: macos::SANDBOX_EXEC.into(),
            args: vec!["-p".into(), macos::profile_of(spec)?.into()],
        })
    }
    #[cfg(windows)]
    {
        if !probe().files {
            return Err("no AppContainer can be had on this system".into());
        }
        Ok(Start::Run(Confined(spec.clone())))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = spec;
        Err("confinement is not available on this system".into())
    }
}
