//! Carry out one run, or look after a journal file.
//!
//! ```text
//! pscript-run [--quiet] <run.json>                  carry out the run the file describes
//! pscript-run --verify <journal> [<head file>]      read a journal and say whether it holds
//! pscript-run --set-aside <journal> [<head file>]   set a torn tail of a journal aside
//! pscript-run --give-head <journal> [<head file>]   give a journal begun without a head file one
//! pscript-run --kept <journal> [<directory>]        say what of what a journal names is kept, and is what it was
//! ```
//!
//! A journal's head file is the one beside it, under its name with `.head`
//! added, unless another is named. `--verify` and `--set-aside` are refused
//! when it is not there: a journal is gone by alone only when `--no-head`
//! stands in the head file's place, and then they say what cannot be told.
//!
//! `--key <key file>` before any of the first three names the key the head
//! file's marks are made with. A head file whose marks say a key made them
//! is not gone by without it, unless `--no-key` stands there instead:
//! `--verify` then says that the marks were not checked.
//!
//! Everything it does is in `pscript_kernel::run`. It ends with 0 when every
//! actor's process ended and nothing stopped the run (or the journal holds,
//! or was dealt with), 1 when nothing was started (or the journal does not
//! hold), 2 when it was started wrongly, 3 after a full stop, 4 when the
//! journal could not be written, 5 when the run came to its end but an
//! actor's process had ended by itself with a failure, and 6 when the run
//! was asked to end by the `end` file in the watchdog's directory and did.

use std::path::Path;
use std::process::ExitCode;

use pscript_kernel::run::{give, kept, run, set_aside, verify, Check, With};

/// Which head file the words after a journal's name ask for.
fn with<'a>(words: &'a [&'a str]) -> Option<With<'a>> {
    match words {
        [] => Some(With::Beside),
        ["--no-head"] => Some(With::Alone),
        [named] if !named.starts_with("--") => Some(With::Named(Path::new(named))),
        _ => None,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // Which key, if the words begin by saying so: only for what reads a head file.
    let (check, args) = match args[..] {
        ["--key", file, ref rest @ ..] => (Check::With(Path::new(file)), rest),
        ["--no-key", ref rest @ ..] => (Check::Without, rest),
        ref all => (Check::Unasked, all),
    };
    let asked = !matches!(check, Check::Unasked);
    // A key that would not be used is not taken in silence.
    let unused = match args[..] {
        ["--verify" | "--set-aside", _, "--no-head"] => asked,
        ["--give-head", ..] => matches!(check, Check::Without),
        _ => false,
    };
    let ended = match args[..] {
        _ if unused => {
            eprintln!("pscript-run: a key is named, or said not to be, where no head file is read with one");
            return ExitCode::from(2);
        }
        ["--verify", journal, ref head @ ..] if with(head).is_some() => verify(
            Path::new(journal),
            with(head).unwrap_or(With::Beside),
            check,
            std::io::stdout(),
        ),
        ["--set-aside", journal, ref head @ ..] if with(head).is_some() => set_aside(
            Path::new(journal),
            with(head).unwrap_or(With::Beside),
            check,
            std::io::stdout(),
        ),
        ["--give-head", journal, ref head @ ..] if head.len() < 2 => give(
            Path::new(journal),
            head.first().map(Path::new),
            check,
            std::io::stdout(),
        ),
        ["--kept", journal, ref dir @ ..] if dir.len() < 2 && !asked => kept(
            Path::new(journal),
            dir.first().map(Path::new),
            std::io::stdout(),
        ),
        ["--quiet", file] | [file] if !file.starts_with("--") && !asked => {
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
                "usage: pscript-run [--quiet] <run.json> | [--key <key file> | --no-key] --verify <journal> [<head file> | --no-head] | [--key <key file> | --no-key] --set-aside <journal> [<head file> | --no-head] | [--key <key file>] --give-head <journal> [<head file>] | --kept <journal> [<directory>]"
            );
            return ExitCode::from(2);
        }
    };
    ExitCode::from(ended as u8)
}
