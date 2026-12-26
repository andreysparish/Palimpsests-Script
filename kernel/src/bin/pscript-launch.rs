//! Start a program, but only once told to, and confined if asked.
//!
//! ```text
//! pscript-launch [--limit <name>=<number>]… [--confine [--as <name>] [--read <path>]… [--write <path>]… --] <program> [<argument> …]
//! ```
//!
//! It waits for one byte on its input. If that byte is the agreed one, the
//! program takes this process's place (where the system has no such thing,
//! it is started and waited for), with the same input and output. If the
//! input ends first, or the byte is another, nothing is started.
//!
//! The kernel starts every actor's program this way when it runs with a
//! watchdog: the byte is sent only after the watchdog has taken the process,
//! so a kernel that is gone in between leaves nothing running.
//!
//! With `--confine` the process is confined by the operating system before
//! the program begins (see the `pscript-confine` crate): it may read the
//! program itself and the paths after `--read`, read and write the paths
//! after `--write`, and has no network. The paths are given as they really
//! are, whole and with no links in them; one that leads elsewhere by the
//! time it is opened is not taken. On Linux this process confines itself;
//! on macOS the program is started through the system's `sandbox-exec`,
//! which does; on Windows the program is started in an AppContainer. If that cannot be done, on this
//! system or with these paths, the program is not started.
//!
//! Where the system makes a process confined (Windows), a program that
//! could not be started so counts as not confined.
//!
//! With `--limit` the process is held to that much of the machine before
//! the program begins, and so is every process the program starts: each
//! by itself on Linux and macOS, all of them together, this one among
//! them, on Windows. `memory=<bytes>` of memory, `cpu=<seconds>` on a
//! processor, `file=<bytes>` a file it writes can be long (see
//! `pscript_confine::limits`). Where the system cannot hold a process to
//! one of them, the program is not started. On Windows a program that
//! comes to its seconds is ended by the system together with this one.
//!
//! It ends with 124 when it could not be confined or limited, 125 when it was not told
//! to start, 126 when the program could not be started, and 2 when it was
//! started wrongly itself.

use std::ffi::OsString;
use std::io::Read;
use std::process::{Command, ExitCode};

use pscript_confine::{Limits, Spec, Start};
use pscript_kernel::broker::GO;

/// What stands before the program: what to hold it to, and how to confine, if at all.
fn confinement(
    args: &mut impl Iterator<Item = OsString>,
) -> Result<(Limits, Option<Spec>, OsString), ()> {
    let mut limits = Limits::default();
    let mut first = args.next().ok_or(())?;
    while first == "--limit" {
        let word = args.next().ok_or(())?.into_string().map_err(|_| ())?;
        limits.take(&word).map_err(|_| ())?;
        first = args.next().ok_or(())?;
    }
    if first != "--confine" {
        return Ok((limits, None, first));
    }
    let mut spec = Spec::default();
    loop {
        let word = args.next().ok_or(())?;
        let into = match word.to_str() {
            Some("--") => break,
            Some("--as") => {
                // Whose confinement it is: kept apart from any other's.
                spec.apart = args.next().ok_or(())?.into_string().map_err(|_| ())?;
                continue;
            }
            Some("--read") => &mut spec.reads,
            Some("--write") => &mut spec.writes,
            _ => return Err(()),
        };
        into.push(args.next().ok_or(())?.into());
    }
    let program = args.next().ok_or(())?;
    Ok((limits, Some(spec), program))
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Ok((limits, confine, program)) = confinement(&mut args) else {
        eprintln!(
            "usage: pscript-launch [--limit <name>=<number>]... [--confine [--as <name>] [--read <path>]... [--write <path>]... --] <program> [<argument> ...]"
        );
        return ExitCode::from(2);
    };
    // Whoever starts this sends the byte and then nothing until the program
    // asks for something, so no more than the byte is ever taken from the input.
    let mut byte = [0_u8; 1];
    if !matches!(std::io::stdin().lock().read(&mut byte), Ok(1)) || byte[0] != GO {
        return ExitCode::from(125);
    }
    // Held to its limits first: from here on this process is, and so is
    // whatever takes its place or is started by it.
    if let Err(why) = limits.apply() {
        eprintln!("pscript-launch: cannot limit: {why}");
        return ExitCode::from(124);
    }
    // Last, so that what this program itself needed is not in the way; and
    // before the program, which begins confined or not at all.
    let mut command = Command::new(&program);
    if let Some(mut spec) = confine {
        // The program itself is among what may be read and run: where it
        // really is, since a path is given with no links in it.
        let prepared = std::fs::canonicalize(&program)
            .map_err(|error| format!("{}: {error}", program.to_string_lossy()))
            .and_then(|real| {
                spec.reads.push(real.clone());
                Ok((pscript_confine::prepare(&spec)?, real))
            });
        match prepared {
            Err(why) => {
                eprintln!("pscript-launch: cannot confine: {why}");
                return ExitCode::from(124);
            }
            // This process is confined now.
            Ok((Start::Here, _)) => {}
            // The system confines through a program of its own, which
            // becomes the actor's program.
            Ok((
                Start::Through {
                    program,
                    args: first,
                },
                real,
            )) => {
                command = Command::new(program);
                command.args(first).arg(real);
            }
            // The system makes the process confined: it is started, and
            // waited for, here.
            Ok((Start::Run(confined), real)) => {
                let args: Vec<OsString> = args.collect();
                return match confined.run(&real, &args) {
                    // The whole code, as the system carries it.
                    Ok(code) => std::process::exit(code),
                    Err(why) => {
                        eprintln!("pscript-launch: cannot confine: {why}");
                        ExitCode::from(124)
                    }
                };
            }
        }
    }
    command.args(args);
    #[cfg(unix)]
    {
        let error = std::os::unix::process::CommandExt::exec(&mut command);
        eprintln!("pscript-launch: {error}");
        ExitCode::from(126)
    }
    #[cfg(not(unix))]
    match command.status() {
        // The whole code, as the system carries it.
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("pscript-launch: {error}");
            ExitCode::from(126)
        }
    }
}
