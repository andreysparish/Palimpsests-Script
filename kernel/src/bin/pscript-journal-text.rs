//! `pscript-journal-text [--at-most <bytes>] <journal> <text file>`: a
//! journal told as text (see `pscript_kernel::telling`). The option may
//! stand before the two files or after them: a run puts the files last.
//!
//! It reads the one file and writes the other, which must not be there
//! yet, and does nothing else: it is made to be run confined, with a
//! journal that came from outside. It ends with 0 when the text is
//! written, whatever the text says of the journal, 1 when the journal
//! could not be read or the text not written, and 2 when it was started
//! wrongly.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use pscript_kernel::telling;

/// The most text written unless asked otherwise, and the most that can be asked for.
const AT_MOST: usize = 1 << 20;
const LARGEST: usize = 1 << 26;
/// The least that can be asked for: room for the lines read first, whatever the journal is called.
const LEAST: usize = 4_000;

fn main() -> ExitCode {
    // The option where it stands, once; the two files are what is left.
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    let mut limit = Some(AT_MOST);
    if let Some(at) = args.iter().position(|arg| arg == "--at-most") {
        limit = args
            .get(at + 1)
            .and_then(|bytes| bytes.to_str())
            .and_then(|bytes| bytes.parse().ok())
            .filter(|bytes| (LEAST..=LARGEST).contains(bytes));
        args.drain(at..(at + 2).min(args.len()));
    }
    let (Some(limit), [journal, out]) = (limit, args.as_slice()) else {
        eprintln!(
            "usage: pscript-journal-text [--at-most <{LEAST}..{LARGEST}>] <journal> <text file>"
        );
        return ExitCode::from(2);
    };
    let (journal, out) = (PathBuf::from(journal), PathBuf::from(out));
    let bytes = match std::fs::read(&journal) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{}: cannot read: {error}", journal.display());
            return ExitCode::from(1);
        }
    };
    let name = journal
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let told = telling::tell(&name, &bytes, limit);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&out)
        .and_then(|mut file| {
            file.write_all(told.text.as_bytes())
                .and_then(|()| file.sync_all())
        });
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: cannot write: {error}", out.display());
            ExitCode::from(1)
        }
    }
}
