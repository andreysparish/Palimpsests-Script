//! The watchdog process: `pscript-watchdog --dir <directory> --silence-ms <n>`.
//!
//! It is started by the kernel's process and serves it on its standard
//! input and output. Everything it does is in `pscript_kernel::watch`.
//!
//! It ends with 0 when the kernel said goodbye and nothing was stopped, 1
//! after a stop, 2 when it was started wrongly, and 3 when a stop was
//! already in effect.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use pscript_kernel::watch::{serve, Config, MAX_SILENCE, MIN_SILENCE};

fn config() -> Option<Config> {
    let mut args = std::env::args_os().skip(1);
    let (mut dir, mut silence) = (None, None);
    while let Some(name) = args.next() {
        let value = args.next()?;
        match name.to_str()? {
            "--dir" if dir.is_none() => dir = Some(PathBuf::from(value)),
            "--silence-ms" if silence.is_none() => {
                let wait = Duration::from_millis(value.to_str()?.parse().ok()?);
                silence = Some(wait).filter(|wait| (MIN_SILENCE..=MAX_SILENCE).contains(wait));
                silence?;
            }
            _ => return None,
        }
    }
    Some(Config {
        dir: dir.filter(|dir| dir.is_dir())?,
        silence: silence?,
    })
}

fn main() -> ExitCode {
    let Some(config) = config() else {
        eprintln!("usage: pscript-watchdog --dir <directory> --silence-ms <100..600000>");
        return ExitCode::from(2);
    };
    ExitCode::from(serve(&config, std::io::stdin(), std::io::stdout()) as u8)
}
