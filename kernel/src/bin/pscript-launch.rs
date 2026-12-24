//! Start a program, but only once told to, and confined if asked.
//!
//! ```text
//! pscript-launch [--confine [--read <path>]… [--write <path>]… --] <program> [<argument> …]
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
//! time it is opened is not taken. If that cannot be done, on this
//! system or with these paths, the program is not started.
//!
//! It ends with 124 when it could not be confined, 125 when it was not told
//! to start, 126 when the program could not be started, and 2 when it was
//! started wrongly itself.

use std::ffi::OsString;
use std::io::Read;
use std::process::{Command, ExitCode};

use pscript_confine::Spec;
use pscript_kernel::broker::GO;

/// What stands before the program: how to confine, if at all.
fn confinement(args: &mut impl Iterator<Item = OsString>) -> Result<(Option<Spec>, OsString), ()> {
    let first = args.next().ok_or(())?;
    if first != "--confine" {
        return Ok((None, first));
    }
    let mut spec = Spec::default();
    loop {
        let word = args.next().ok_or(())?;
        let into = match word.to_str() {
            Some("--") => break,
            Some("--read") => &mut spec.reads,
            Some("--write") => &mut spec.writes,
            _ => return Err(()),
        };
        into.push(args.next().ok_or(())?.into());
    }
    let program = args.next().ok_or(())?;
    Ok((Some(spec), program))
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Ok((confine, program)) = confinement(&mut args) else {
        eprintln!(
            "usage: pscript-launch [--confine [--read <path>]... [--write <path>]... --] <program> [<argument> ...]"
        );
        return ExitCode::from(2);
    };
    // Whoever starts this sends the byte and then nothing until the program
    // asks for something, so no more than the byte is ever taken from the input.
    let mut byte = [0_u8; 1];
    if !matches!(std::io::stdin().lock().read(&mut byte), Ok(1)) || byte[0] != GO {
        return ExitCode::from(125);
    }
    // Last, so that what this program itself needed is not in the way; and
    // before the program, which begins confined or not at all.
    if let Some(mut spec) = confine {
        // The program itself is among what may be read and run: where it
        // really is, since a path is given with no links in it.
        let confined = std::fs::canonicalize(&program)
            .map_err(|error| format!("{}: {error}", program.to_string_lossy()))
            .and_then(|real| {
                spec.reads.push(real);
                pscript_confine::apply(&spec)
            });
        if let Err(why) = confined {
            eprintln!("pscript-launch: cannot confine: {why}");
            return ExitCode::from(124);
        }
    }
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(unix)]
    {
        let error = std::os::unix::process::CommandExt::exec(&mut command);
        eprintln!("pscript-launch: {error}");
        ExitCode::from(126)
    }
    #[cfg(not(unix))]
    match command.status() {
        Ok(status) => ExitCode::from(status.code().map_or(1, |code| (code & 0xff) as u8)),
        Err(error) => {
            eprintln!("pscript-launch: {error}");
            ExitCode::from(126)
        }
    }
}
