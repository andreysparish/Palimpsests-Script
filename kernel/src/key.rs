//! The key a journal's head file is marked with.
//!
//! A head file made without a key is checked by anyone and can be written by
//! anyone: whoever can write the journal and its head file can make the two
//! agree. With a key, every mark in the head file carries an HMAC-SHA-256
//! under it, and a mark the key did not make is refused. So a journal and
//! head file changed by someone who cannot read the key no longer pass.
//!
//! What the key does not do:
//!
//! - it is one secret for writing and for checking: whoever can check a
//!   mark can make one. Whoever is given the key to check a journal is
//!   trusted as its writer is;
//! - a journal and its head file both put back to an earlier state of
//!   theirs still agree, and the marks are the key's own: that needs a
//!   witness outside the machine, or a counter that cannot be turned back;
//! - a key is for one journal. Another journal kept with the same key, put
//!   with its head file in this one's place, is the key's own as well;
//! - with both files removed, a run begins a new journal with the key, and
//!   nothing says that there was one before;
//! - someone who can write the head file can spoil its newest mark. The
//!   journal's last record is then one that no mark stands for, and is set
//!   aside by its operator before the journal goes on: kept, and said to
//!   be a whole record, but no longer in the journal;
//! - it is a file, read by the run's program. What can read that file can
//!   make marks. It is kept where no actor is given anything, and on a
//!   system that has a way to say so, to its owner alone.
//!
//! A key file holds 64 hexadecimal digits: 32 bytes. This program does not
//! make keys: it has no source of randomness fit for one. A key is made by
//! `pscript key`, or by anything that gives 32 random bytes.
//!
//! HMAC is written out here (RFC 2104) over the SHA-256 the crate has
//! already, and checked against the vectors of RFC 4231.

use std::fmt;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

/// How many bytes a key is.
pub const LEN: usize = 32;
/// SHA-256 works on blocks of this many bytes.
const BLOCK: usize = 64;
/// What a key's id is the HMAC of.
const ID_OF: &[u8] = b"pscript head key id";

/// HMAC-SHA-256 of a message under a key of any length.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0_u8; BLOCK];
    if key.len() > BLOCK {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(block.map(|byte| byte ^ 0x36));
    inner.update(message);
    let mut outer = Sha256::new();
    outer.update(block.map(|byte| byte ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// Whether two runs of bytes are the same, taking as long whichever byte differs.
fn same(one: &[u8], other: &[u8]) -> bool {
    one.len() == other.len()
        && std::hint::black_box(
            one.iter()
                .zip(other)
                .fold(0_u8, |differ, (a, b)| differ | (a ^ b)),
        ) == 0
}

/// A key for the marks of a head file.
#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    secret: [u8; LEN],
    id: [u8; 8],
}

/// The key itself is never shown: only which key it is.
impl fmt::Debug for Key {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "Key({})", self.id_text())
    }
}

impl Key {
    /// A key of these bytes. One byte repeated is refused: that is what a
    /// file filled in by hand, or never filled in, holds.
    pub fn new(secret: [u8; LEN]) -> Result<Self, String> {
        if secret.iter().all(|&byte| byte == secret[0]) {
            return Err("one byte repeated is not a key".into());
        }
        let mut id = [0; 8];
        id.copy_from_slice(&hmac_sha256(&secret, ID_OF)[..8]);
        if id == [0; 8] {
            // A mark with an id of zeros is one made without a key.
            return Err("this key cannot be told from no key: take another".into());
        }
        Ok(Key { secret, id })
    }

    /// The key a text holds: 64 hexadecimal digits, and the end of a line
    /// after them or nothing.
    pub fn from_text(text: &str) -> Result<Self, String> {
        const NOT: &str = "not a key: a key file holds 64 hexadecimal digits";
        let digits = text
            .strip_suffix("\r\n")
            .or_else(|| text.strip_suffix('\n'))
            .unwrap_or(text)
            .as_bytes();
        if digits.len() != 2 * LEN {
            return Err(NOT.into());
        }
        let digit = |byte: u8| char::from(byte).to_digit(16).map(|value| value as u8);
        let mut secret = [0; LEN];
        for (at, pair) in digits.chunks(2).enumerate() {
            match (digit(pair[0]), digit(pair[1])) {
                (Some(high), Some(low)) => secret[at] = high << 4 | low,
                _ => return Err(NOT.into()),
            }
        }
        Self::new(secret)
    }

    /// Read a key from its file. What is said when that fails never holds
    /// anything the file held.
    pub fn read(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let fail = |why: String| format!("{}: {why}", path.display());
        let found = std::fs::symlink_metadata(path)
            .map_err(|error| fail(format!("cannot read the key: {error}")))?;
        if !found.is_file() {
            return Err(fail("not a file: a key is read from a file itself".into()));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = found.permissions().mode() & 0o777;
            if mode & 0o077 != 0 {
                return Err(fail(format!(
                    "others than its owner can read or write it (mode {mode:o}): a key is kept to its owner (chmod 600)"
                )));
            }
        }
        let file = std::fs::File::open(path)
            .map_err(|error| fail(format!("cannot read the key: {}", error.kind())))?;
        // What was opened is what was looked at: not something put under
        // the name between the two.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let opened = file
                .metadata()
                .map_err(|error| fail(format!("cannot read the key: {}", error.kind())))?;
            if (opened.dev(), opened.ino()) != (found.dev(), found.ino()) {
                return Err(fail("changed while it was read".into()));
            }
        }
        let mut text = String::new();
        file.take(2 * LEN as u64 + 3)
            .read_to_string(&mut text)
            .map_err(|error| fail(format!("cannot read the key: {}", error.kind())))?;
        Self::from_text(&text).map_err(fail)
    }

    /// Which key this is: eight bytes that say nothing else about it.
    pub fn id(&self) -> [u8; 8] {
        self.id
    }

    /// The id as it is shown.
    pub fn id_text(&self) -> String {
        self.id.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// What this key makes of these bytes.
    pub fn mac(&self, bytes: &[u8]) -> [u8; 32] {
        hmac_sha256(&self.secret, bytes)
    }

    /// Whether this key made this of these bytes.
    pub fn made(&self, bytes: &[u8], mac: &[u8]) -> bool {
        same(&self.mac(bytes), mac)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// RFC 4231, test cases 1, 2, 3 and 6.
    #[test]
    fn hmac_is_what_rfc_4231_says() {
        let cases: [(&[u8], &[u8], &str); 4] = [
            (
                &[0x0b; 20],
                b"Hi There",
                "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
            ),
            (
                b"Jefe",
                b"what do ya want for nothing?",
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
            ),
            (
                &[0xaa; 20],
                &[0xdd; 50],
                "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
            ),
            (
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First",
                "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
            ),
        ];
        for (key, message, mac) in cases {
            assert_eq!(hex(&hmac_sha256(key, message)), mac);
        }
        // A key of exactly one block is used as it is, one byte more is hashed.
        assert_eq!(
            hex(&hmac_sha256(&[7; 64], b"m")),
            "c8742a9676bce297af742209620e1ec9ed7de0130d3987798c86669f558030cb"
        );
        assert_eq!(
            hex(&hmac_sha256(&[7; 65], b"m")),
            "7fef12876f223808564122b62dffdf9f9deafac14c0b9651441d09924fb0cf70"
        );
    }

    fn text(byte: u8) -> String {
        let mut secret = [byte; LEN];
        secret[0] = 1;
        hex(&secret)
    }

    #[test]
    fn a_key_is_64_hexadecimal_digits() {
        let key = Key::from_text(&text(9)).unwrap();
        for ending in ["\n", "\r\n"] {
            assert_eq!(Key::from_text(&(text(9) + ending)).unwrap(), key);
        }
        assert_eq!(Key::from_text(&text(9).to_uppercase()).unwrap(), key);
        assert_ne!(Key::from_text(&text(8)).unwrap(), key);
        assert_ne!(Key::from_text(&text(8)).unwrap().id(), key.id());
        let not = [
            String::new(),
            text(9)[1..].to_string(),
            text(9) + "0",
            text(9) + "\n\n",
            text(9) + " ",
            " ".to_string() + &text(9)[1..],
            "g".to_string() + &text(9)[1..],
            "+".to_string() + &text(9)[1..],
            "é".to_string() + &text(9)[2..],
        ];
        for text in not {
            let error = Key::from_text(&text).unwrap_err();
            assert!(error.contains("not a key"), "{text:?}: {error}");
        }
        for byte in [0, 0x11, 0xff] {
            let error = Key::from_text(&hex(&[byte; LEN])).unwrap_err();
            assert!(error.contains("one byte repeated"), "{error}");
        }
    }

    #[test]
    fn a_key_makes_what_no_other_key_and_no_other_bytes_make() {
        let key = Key::from_text(&text(9)).unwrap();
        let other = Key::from_text(&text(8)).unwrap();
        let mac = key.mac(b"a mark");
        assert_eq!(
            mac,
            hmac_sha256(&Key::from_text(&text(9)).unwrap().secret, b"a mark")
        );
        assert!(key.made(b"a mark", &mac));
        assert!(!key.made(b"a mark.", &mac));
        assert!(!other.made(b"a mark", &mac));
        assert!(!key.made(b"a mark", &mac[..31]));
        assert!(!key.made(b"a mark", &[0; 32]));
        for at in 0..32 {
            let mut changed = mac;
            changed[at] ^= 0x80;
            assert!(!key.made(b"a mark", &changed), "byte {at}");
        }
        // Showing a key shows which one it is and nothing of it.
        let shown = format!("{key:?}");
        assert_eq!(shown, format!("Key({})", key.id_text()));
        assert!(!shown.contains(&text(9)[..8]));
    }

    #[test]
    fn a_key_is_read_from_a_file_of_its_owner_alone() {
        let path = std::env::temp_dir().join(format!("pscript-key-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert!(Key::read(&path)
            .unwrap_err()
            .contains("cannot read the key"));
        std::fs::write(&path, text(9) + "\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for mode in [0o644, 0o640, 0o604, 0o620, 0o602, 0o610, 0o601] {
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
                let error = Key::read(&path).unwrap_err();
                assert!(error.contains("kept to its owner"), "{mode:o}: {error}");
            }
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert_eq!(Key::read(&path).unwrap(), Key::from_text(&text(9)).unwrap());
        // What is wrong with a file is said without what the file holds.
        std::fs::write(&path, "secret-".to_string() + &text(9)).unwrap();
        let error = Key::read(&path).unwrap_err();
        assert!(
            error.contains("not a key") && !error.contains("secret"),
            "{error}"
        );
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(Key::read(&path)
            .unwrap_err()
            .contains("cannot read the key"));
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(Key::read(&path).unwrap_err().contains("not a file"));
        std::fs::remove_dir(&path).unwrap();
        #[cfg(unix)]
        {
            let aim = path.with_extension("aim");
            std::fs::write(&aim, text(9)).unwrap();
            std::os::unix::fs::symlink(&aim, &path).unwrap();
            assert!(Key::read(&path).unwrap_err().contains("not a file"));
            std::fs::remove_file(&path).unwrap();
            std::fs::remove_file(&aim).unwrap();
        }
    }
}
