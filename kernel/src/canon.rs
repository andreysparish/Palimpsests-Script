//! One text form for data, so that a digest is the same in every kernel.
//!
//! The form is JSON with keys in code-point order, no spaces, text as UTF-8.
//! Numbers are 64-bit integers: a fraction has no single agreed text form
//! across languages, so quantities travel as integers in a stated unit.

use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// How deeply data may nest.
pub const MAX_DEPTH: usize = 64;
/// How long a caller-supplied name may be, in characters.
pub const MAX_TEXT: usize = 1024;

/// The canonical text of a value. `serde_json` keeps object keys sorted and
/// writes no spaces, which is exactly the form.
pub fn canonical<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).expect("plain data always has a text form")
}

/// SHA-256 over the canonical text, in lower-case hex.
pub fn digest<T: Serialize + ?Sized>(value: &T) -> String {
    digest_of(canonical(value).as_bytes())
}

/// SHA-256 over these bytes, in lower-case hex.
pub fn digest_of(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// These bytes in lower-case hex.
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(2 * bytes.len());
    for byte in bytes {
        out.push(char::from_digit(u32::from(byte >> 4), 16).expect("a nibble is a hex digit"));
        out.push(char::from_digit(u32::from(byte & 15), 16).expect("a nibble is a hex digit"));
    }
    out
}

/// Whether a value is plain data: bounded nesting, integers that fit 64 bits.
pub fn is_plain(value: &Value) -> bool {
    plain_at(value, 0)
}

/// The same for a table of fields, which is what a body or a patch is.
pub fn is_plain_table(table: &Map<String, Value>) -> bool {
    table.values().all(|item| plain_at(item, 1))
}

fn plain_at(value: &Value, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    match value {
        Value::Null | Value::Bool(_) | Value::String(_) => true,
        Value::Number(number) => number.as_i64().is_some(),
        Value::Array(items) => items.iter().all(|item| plain_at(item, depth + 1)),
        Value::Object(map) => map.values().all(|item| plain_at(item, depth + 1)),
    }
}

/// Whether a caller-supplied name can go into a record as it is.
pub fn is_text(text: &str) -> bool {
    text.chars().count() <= MAX_TEXT
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_are_sorted_and_text_is_not_escaped() {
        let value = json!({"b": 1, "a": [true, null, "ю"], "é": {"z": -2, "y": "\n"}});
        assert_eq!(
            canonical(&value),
            "{\"a\":[true,null,\"ю\"],\"b\":1,\"é\":{\"y\":\"\\n\",\"z\":-2}}"
        );
    }

    #[test]
    fn digest_of_an_empty_object_is_the_known_sha256() {
        assert_eq!(
            digest(&json!({})),
            "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
        );
    }

    #[test]
    fn fractions_and_oversized_integers_are_not_plain() {
        assert!(is_plain(&json!({"a": [1, -1, i64::MAX, i64::MIN]})));
        assert!(!is_plain(&json!({"a": 0.5})));
        assert!(!is_plain(&json!(u64::MAX)));
        let mut deep = json!(1);
        for _ in 0..=MAX_DEPTH {
            deep = json!([deep]);
        }
        assert!(!is_plain(&deep));
    }

    #[test]
    fn text_is_bounded_in_characters() {
        assert!(is_text(&"ю".repeat(MAX_TEXT)));
        assert!(!is_text(&"x".repeat(MAX_TEXT + 1)));
    }
}
