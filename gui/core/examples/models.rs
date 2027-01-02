//! Say what model each file named is, as the window's catalog would: `models FILE...`.
//! Nothing of a model is run.

use pscript_gui_core::models;

fn main() {
    let mut failed = false;
    for file in std::env::args_os().skip(1) {
        match models::look(std::path::Path::new(&file)) {
            Ok(model) => println!("{}", serde_json::to_string(&model).unwrap_or_default()),
            Err(error) => {
                failed = true;
                eprintln!("{}", error.why);
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
