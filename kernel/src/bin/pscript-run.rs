//! Carry out one run, or look after a journal file.
//!
//! ```text
//! pscript-run [--quiet] <run.json>     carry out the run the file describes
//! pscript-run --verify <journal>       read a journal and say whether it holds
//! pscript-run --set-aside <journal>    set a torn tail of a journal aside
//! ```
//!
//! Everything it does is in `pscript_kernel::run`. It ends with 0 when every
//! actor's process ended and nothing stopped the run (or the journal holds,
//! or was dealt with), 1 when nothing was started (or the journal does not
//! hold), 2 when it was started wrongly, 3 after a full stop, 4 when the
//! journal could not be written, and 5 when the run came to its end but an
//! actor's process had ended by itself with a failure.

use std::path::Path;
use std::process::ExitCode;

use pscript_kernel::run::{run, set_aside, verify};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ended = match args[..] {
        ["--verify", journal] => verify(Path::new(journal), std::io::stdout()),
        ["--set-aside", journal] => set_aside(Path::new(journal), std::io::stdout()),
        ["--quiet", file] | [file] if !file.starts_with("--") => {
            let description = std::fs::read_to_string(file)
                .map_err(|error| error.to_string())
                .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()));
            let description = match description {
                Ok(description) => description,
                Err(why) => {
                    eprintln!("pscript-run: {file}: {why}");
                    return ExitCode::from(2);
                }
            };
            let base = Path::new(file)
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            run(&description, base, args.len() == 1, std::io::stdout())
        }
        _ => {
            eprintln!(
                "usage: pscript-run [--quiet] <run.json> | --verify <journal> | --set-aside <journal>"
            );
            return ExitCode::from(2);
        }
    };
    ExitCode::from(ended as u8)
}
