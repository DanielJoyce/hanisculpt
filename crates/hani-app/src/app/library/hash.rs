// SPDX-License-Identifier: AGPL-3.0-only

//! What an item of the library is: the SHA-256 of its bytes.
//!
//! The same bytes must give the same name on every machine and in every
//! build, which the standard library's hasher does not promise, so the
//! hash is SHA-256, written as 64 lowercase hexadecimal digits.
//!
//! * **On the desktop**, from `ring`, which the application already uses
//!   for the SHA-256 of an update's payload (`Cargo.toml`): no new crate.
//! * **In a browser**, where `ring` is not built, from `hmac-sha256`: one
//!   file of Rust with no dependencies of its own, by the author of
//!   `minisign-verify`, which the updater already trusts. One crate more
//!   in the browser build, where `sha2` was six (`docs/DEPENDENCIES.md`).
//!
//! The tests hold both to the published SHA-256 of known inputs, and to
//! each other on any bytes, so that a picture taken in in a browser and
//! one taken in on the desktop are the same item.

use contracts::debug_ensures;

/// The SHA-256 of an item's bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hash([u8; 32]);

/// How many hexadecimal digits a hash is written in.
pub const DIGITS: usize = 64;

impl Hash {
    /// The hash of `bytes`.
    pub fn of(bytes: &[u8]) -> Self {
        let mut hashing = Hashing::new();
        hashing.update(bytes);
        hashing.finish()
    }

    /// The hash written as [`DIGITS`] lowercase hexadecimal digits: what an
    /// item's file is called, and what the index says it is.
    #[debug_ensures(ret.len() == DIGITS && Hash::from_hex(&ret) == Some(*self))]
    pub fn hex(&self) -> String {
        const DIGIT: &[u8; 16] = b"0123456789abcdef";
        let mut text = String::with_capacity(DIGITS);
        for byte in self.0 {
            text.push(char::from(DIGIT[usize::from(byte >> 4)]));
            text.push(char::from(DIGIT[usize::from(byte & 0xf)]));
        }
        text
    }

    /// A hash from its [`hex`](Self::hex) spelling. Capitals are taken, as a
    /// person mending the index by hand might type them; anything else that
    /// is not 64 hexadecimal digits is not a hash.
    pub fn from_hex(text: &str) -> Option<Self> {
        let text = text.trim().as_bytes();
        if text.len() != DIGITS {
            return None;
        }
        let digit = |byte: u8| char::from(byte).to_digit(16).map(|digit| digit as u8);
        let mut bytes = [0; 32];
        for (at, pair) in text.as_chunks::<2>().0.iter().enumerate() {
            bytes[at] = (digit(pair[0])? << 4) | digit(pair[1])?;
        }
        Some(Self(bytes))
    }

    /// The first few digits, for a reader: what a log line says.
    pub fn short(&self) -> String {
        self.hex()[..12].to_string()
    }
}

impl std::fmt::Debug for Hash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Hash({})", self.short())
    }
}

impl std::fmt::Display for Hash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.hex())
    }
}

/// A hash being worked out a piece at a time, so that a file of hundreds
/// of megabytes is hashed as it is read and is never held whole.
pub struct Hashing(
    #[cfg(not(target_arch = "wasm32"))] ring::digest::Context,
    #[cfg(target_arch = "wasm32")] hmac_sha256::Hash,
);

impl Hashing {
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let inner = ring::digest::Context::new(&ring::digest::SHA256);
        #[cfg(target_arch = "wasm32")]
        let inner = hmac_sha256::Hash::new();
        Self(inner)
    }

    pub fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    pub fn finish(self) -> Hash {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut bytes = [0; 32];
            bytes.copy_from_slice(self.0.finish().as_ref());
            Hash(bytes)
        }
        #[cfg(target_arch = "wasm32")]
        Hash(self.0.finalize())
    }
}

impl Default for Hashing {
    fn default() -> Self {
        Self::new()
    }
}

/// The hash of a file's bytes, read a piece at a time.
pub fn of_file(path: &std::path::Path) -> std::io::Result<Hash> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hashing = Hashing::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(why) if why.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(why) => return Err(why),
        };
        hashing.update(&buffer[..read]);
    }
    Ok(hashing.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The browser's SHA-256, run here so it can be held to the desktop's.
    fn in_a_browser(bytes: &[u8]) -> Hash {
        Hash(hmac_sha256::Hash::hash(bytes))
    }

    /// The published SHA-256 of known inputs: FIPS 180-2's examples, and
    /// the empty input. The same name on every machine and in both builds.
    #[test]
    fn the_hash_is_sha_256() {
        let known: [(&[u8], &str); 4] = [
            (b"", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            (b"abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
            (
                &[b'a'; 1_000_000],
                "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
            ),
        ];
        for (bytes, expected) in known {
            assert_eq!(Hash::of(bytes).hex(), expected, "{} bytes", bytes.len());
            assert_eq!(in_a_browser(bytes).hex(), expected, "{} bytes in a browser", bytes.len());
        }
    }

    #[test]
    fn a_file_is_hashed_as_its_bytes_are() {
        let directory = std::env::temp_dir().join(format!("hani-hash-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("big");
        // More than one buffer's worth, and not a whole number of them.
        let bytes: Vec<u8> = (0..700_001u32).map(|at| (at * 7 % 251) as u8).collect();
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(of_file(&file).unwrap(), Hash::of(&bytes));
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn what_is_not_a_hash_is_not_read_as_one() {
        let hash = Hash::of(b"abc");
        assert_eq!(Hash::from_hex(&hash.hex().to_uppercase()), Some(hash));
        assert_eq!(Hash::from_hex(&format!("  {}  ", hash.hex())), Some(hash));
        assert_eq!(Hash::from_hex(&hash.hex()[1..]), None);
        assert_eq!(Hash::from_hex(&format!("{}0", hash.hex())), None);
        assert_eq!(Hash::from_hex(&"g".repeat(DIGITS)), None);
        assert_eq!(Hash::from_hex(&"é".repeat(DIGITS / 2)), None);
    }

    proptest! {
        /// Whatever the bytes, the two builds agree, a hash is written and
        /// read back as itself, and hashing in pieces is hashing whole.
        #[test]
        fn both_builds_agree_on_any_bytes(
            bytes in proptest::collection::vec(any::<u8>(), 0..2000),
            cut in 0usize..2000,
        ) {
            let hash = Hash::of(&bytes);
            prop_assert_eq!(hash, in_a_browser(&bytes));
            prop_assert_eq!(Hash::from_hex(&hash.hex()), Some(hash));
            let cut = cut.min(bytes.len());
            let mut hashing = Hashing::new();
            hashing.update(&bytes[..cut]);
            hashing.update(&bytes[cut..]);
            prop_assert_eq!(hashing.finish(), hash);
        }
    }
}
