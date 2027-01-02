//! An embedder for tests: it says where a text lies by the words in it,
//! with no model. Each word adds one to a place found from its letters,
//! so that texts with the same words lie alike; words the test calls the
//! same (`--same car=automobile`) go to one place, which is how a test
//! has a question found in a text that has none of its words.
//!
//! ```text
//! pscript-stub-embedder [--dims N] [--same a=b]… [--log FILE] [--touch FILE] [--wrong HOW] passage|query <texts> <vectors>
//! ```
//!
//! `--log` has a line added for each start: which the texts were, and how
//! many. `--wrong` makes it answer wrongly: `fail` (ends with 3), `short`
//! (a row too few), `nan`, `zeros`, `nothing` (writes no file), `slow`
//! (does not end), each for every start, or with `query-` before it only
//! when the texts are a question; `query-fail-odd` fails for every other
//! question, the first among them.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::ExitCode;

fn place(word: &str, dims: usize) -> usize {
    // FNV-1a: the same everywhere, which a test needs and a model does not.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in word.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    (hash % dims as u64) as usize
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let (mut dims, mut same, mut log, mut wrong) = (64usize, BTreeMap::new(), None, String::new());
    let mut touch = None;
    while args.first().is_some_and(|word| word.starts_with("--")) {
        let (flag, value) = (args.remove(0), args.remove(0));
        match flag.as_str() {
            "--dims" => dims = value.parse().unwrap_or(64),
            "--same" => {
                if let Some((one, other)) = value.split_once('=') {
                    same.insert(one.to_string(), other.to_string());
                }
            }
            "--log" => log = Some(value),
            "--wrong" => wrong = value,
            "--touch" => touch = Some(value),
            _ => return ExitCode::from(2),
        }
    }
    let [kind, texts, vectors] = args.as_slice() else {
        return ExitCode::from(2);
    };
    let Ok(read) = std::fs::read_to_string(texts) else {
        return ExitCode::from(2);
    };
    let read: Vec<String> = read
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    if let Some(log) = &log {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log);
        if let Ok(mut file) = file {
            let _ = writeln!(file, "{kind} {}", read.len());
        }
    }
    // A file made when it is started: how a test has something happen while it is asked.
    if let Some(touch) = touch {
        let _ = std::fs::write(touch, "");
    }
    let wrong = match wrong.strip_prefix("query-") {
        // `fail-odd`: for the first question, the third, the fifth: by how many it has been asked.
        Some("fail-odd") if kind == "query" => {
            let before = std::fs::read_to_string(log.as_deref().unwrap_or_default());
            let asked = before.unwrap_or_default().matches("query").count();
            ["", "fail"][asked % 2]
        }
        Some(how) if kind == "query" => how,
        Some(_) => "",
        None => wrong.as_str(),
    };
    match wrong {
        "fail" => return ExitCode::from(3),
        "nothing" => return ExitCode::SUCCESS,
        "slow" => loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        },
        _ => {}
    }
    let mut bytes = Vec::new();
    for (n, text) in read.iter().enumerate() {
        if wrong == "short" && n + 1 == read.len() {
            break;
        }
        let mut row = vec![0f32; dims];
        for word in pscript_kernel::shelf::words(text) {
            let word = same.get(&word).unwrap_or(&word);
            row[place(word, dims)] += 1.0;
        }
        if row.iter().all(|x| *x == 0.0) && wrong != "zeros" {
            row[0] = 1.0;
        }
        if wrong == "zeros" {
            row.fill(0.0);
        }
        if wrong == "nan" {
            row[0] = f32::NAN;
        }
        bytes.extend(row.iter().flat_map(|x| x.to_le_bytes()));
    }
    match std::fs::write(vectors, bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(4),
    }
}
