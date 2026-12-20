//! Run scripts of kernel calls and print what happened.
//!
//! Reads a JSON list of scripts from the file named as the only argument, or
//! from standard input, and writes the list of results as JSON.

use std::io::Read;
use std::process::ExitCode;

use pscript_kernel::script::{load_scripts, run_script};
use serde_json::Value;

fn main() -> ExitCode {
    let mut text = String::new();
    let read = match std::env::args().nth(1) {
        Some(path) => std::fs::read_to_string(path).map(|content| text = content),
        None => std::io::stdin().read_to_string(&mut text).map(|_| ()),
    };
    if let Err(error) = read {
        eprintln!("pscript-replay: cannot read the scripts: {error}");
        return ExitCode::from(2);
    }
    let scripts = match load_scripts(&text) {
        Ok(scripts) => scripts,
        Err(error) => {
            eprintln!("pscript-replay: not a file of scripts: {error}");
            return ExitCode::from(2);
        }
    };
    let results: Vec<Value> = scripts.iter().map(run_script).collect();
    println!("{}", Value::Array(results));
    ExitCode::SUCCESS
}
