//! Start a program, but only once told to.
//!
//! ```text
//! pscript-launch <program> [<argument> …]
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
//! It ends with 125 when it was not told to start, 126 when the program
//! could not be started, and 2 when it was started wrongly itself.

use std::io::Read;
use std::process::{Command, ExitCode};

use pscript_kernel::broker::GO;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(program) = args.next() else {
        eprintln!("usage: pscript-launch <program> [<argument> ...]");
        return ExitCode::from(2);
    };
    // Whoever starts this sends the byte and then nothing until the program
    // asks for something, so no more than the byte is ever taken from the input.
    let mut byte = [0_u8; 1];
    if !matches!(std::io::stdin().lock().read(&mut byte), Ok(1)) || byte[0] != GO {
        return ExitCode::from(125);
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
