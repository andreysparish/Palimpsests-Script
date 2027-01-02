//! `pscript`, where the programs are given to a person whole: a Python of
//! their own beside them, and this in the place of the script an installed
//! package would have.
//!
//! A package installed with `pip` has a `pscript` that names the Python it
//! was installed into by where that Python is. A bundle is put wherever the
//! person puts it, so nothing in it can name a place: this finds the Python
//! by where it is itself (`../python`), and has it run the package's
//! command with what it was given. Isolated (`-I`): for this command the
//! Python looks at nothing of the person's own, not their packages and not
//! their environment's word on where packages are. The programs a run
//! names (its actors, its converters) are begun by the kernel as the run
//! describes them, and are not begun so.
//!
//! On Unix this program becomes that Python. On Windows, where a program
//! cannot, it begins it, waits, and ends with the code it ended with; the
//! Python is ended if this program is (what the Python itself began goes
//! on: a run begun with `--start` is not ended with the command that
//! began it), and Ctrl+C is left to the Python to hear.

use std::path::PathBuf;
use std::process::{Command, ExitCode};

/// Where the bundle's Python is, from where this program is: `bin/` and `python/` lie side by side.
fn python() -> Result<PathBuf, String> {
    let here = std::env::current_exe()
        .map_err(|error| format!("where this program is cannot be told: {error}"))?;
    // Where a link to this program leads is where the bundle is. Not asked on Windows,
    // where the answer is a path in a form (`\\?\`) that not every program takes, and
    // that the Python would hand on as its own place to all it begins.
    #[cfg(unix)]
    let here = here
        .canonicalize()
        .map_err(|error| format!("where this program is cannot be told: {error}"))?;
    let root = here
        .parent()
        .and_then(|bin| bin.parent())
        .ok_or("this program is not in a bundle's bin directory")?;
    let python = if cfg!(windows) {
        root.join("python").join("python.exe")
    } else {
        root.join("python").join("bin").join("python3")
    };
    if !python.is_file() {
        return Err(format!(
            "{}: the bundle's Python is not there; this `pscript` is for a bundle, with `python` beside `bin`",
            python.display()
        ));
    }
    Ok(python)
}

fn main() -> ExitCode {
    let python = match python() {
        Ok(python) => python,
        Err(why) => {
            eprintln!("pscript: {why}");
            return ExitCode::from(2);
        }
    };
    let mut command = Command::new(&python);
    command
        .args(["-I", "-m", "palimpsests_script.cli"])
        .args(std::env::args_os().skip(1));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Comes back only if it could not be begun.
        let error = command.exec();
        eprintln!("pscript: {}: {error}", python.display());
        ExitCode::from(2)
    }
    #[cfg(not(unix))]
    {
        #[cfg(windows)]
        pscript_confine::limits::outlast_interrupts();
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                eprintln!("pscript: {}: {error}", python.display());
                return ExitCode::from(2);
            }
        };
        // Where the system will not have it, the Python is only not ended with this.
        #[cfg(windows)]
        let _ = pscript_confine::limits::ended_with_this(&child);
        match child.wait() {
            // The whole code, as the system carries it.
            Ok(status) => std::process::exit(status.code().unwrap_or(1)),
            Err(error) => {
                eprintln!("pscript: {}: {error}", python.display());
                ExitCode::from(2)
            }
        }
    }
}
