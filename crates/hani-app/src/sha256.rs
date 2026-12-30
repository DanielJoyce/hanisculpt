// SPDX-License-Identifier: AGPL-3.0-only

//! SHA-256: the one hash of the application, on the desktop and in a
//! browser.
//!
//! Two callers, and each needs the same bytes to give the same hash on every
//! machine and in every build, which the standard library's hasher does not
//! promise:
//!
//! * **The updater** (`update.rs`, `update/apply.rs`) checks a downloaded
//!   package against the SHA-256 its signed manifest publishes, before the
//!   file is made executable, and checks a kept build before a revert runs it.
//! * **The library** (`app/library.rs`) names an item by the SHA-256 of its
//!   bytes, so that a picture taken in in a browser and one taken in on the
//!   desktop are the same item.
//!
//! From `hmac-sha256`: one file of Rust with no dependencies of its own, by
//! the author of `minisign-verify`, which the updater already trusts for the
//! manifest's signature. `ring` gave it on the desktop until issue 467, kept
//! for this alone; `sha2` was six crates (`docs/DEPENDENCIES.md`). Hand
//! rolling it is not done: this is the check that decides whether bytes from
//! the network get the execute bit.
//!
//! A hash is kept as its 32 bytes and compared as bytes. It is written as 64
//! lowercase hexadecimal digits, and read back from 64 of either case.

use contracts::debug_ensures;

/// The SHA-256 of some bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hash([u8; 32]);

/// The most bytes this can hash in a browser: the count of bits is kept in a
/// `usize`, 32 bits wide there, and 512 MiB is one bit too many. The library,
/// the only one that hashes there, refuses more on every platform
/// (`Library::take_in`); the updater, which is not in a browser, has no need
/// to.
pub const MOST_IN_A_BROWSER: u64 = u32::MAX as u64 / 8;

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
    /// item's file is called, what the index says it is, and what the
    /// updater's state file records.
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
    /// person mending a file by hand might type them, and so is space at
    /// either end; anything else that is not 64 hexadecimal digits is not a
    /// hash.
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
pub struct Hashing(hmac_sha256::Hash);

impl Hashing {
    pub fn new() -> Self {
        Self(hmac_sha256::Hash::new())
    }

    pub fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    pub fn finish(self) -> Hash {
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

    /// The published SHA-256 of known inputs: FIPS 180-2's examples (one
    /// block, two blocks, a million `a`), and the empty input.
    const KNOWN: [(&[u8], &str); 3] = [
        (b"", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        (b"abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        (
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        ),
    ];
    const MILLION_A: &str = "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";

    #[test]
    fn the_hash_is_sha_256() {
        for (bytes, expected) in KNOWN {
            assert_eq!(Hash::of(bytes).hex(), expected, "{} bytes", bytes.len());
        }
        assert_eq!(Hash::of(&[b'a'; 1_000_000]).hex(), MILLION_A);
        // The same million fed in pieces that are not a whole number of
        // 64-byte blocks: a piece's tail is carried into the next.
        let mut hashing = Hashing::new();
        for _ in 0..1_000_000 / 1000 {
            hashing.update(&[b'a'; 1000]);
        }
        assert_eq!(hashing.finish().hex(), MILLION_A, "in pieces of 1000");
    }

    #[test]
    fn a_file_is_hashed_as_its_bytes_are() {
        let directory = crate::paths::test_root().join("a-file-is-hashed");
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("big");
        // More than one buffer's worth, and not a whole number of them.
        let bytes: Vec<u8> = (0..700_001u32).map(|at| (at * 7 % 251) as u8).collect();
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(of_file(&file).unwrap(), Hash::of(&bytes));
        // And the million `a` from a file, against its published hash.
        std::fs::write(&file, [b'a'; 1_000_000]).unwrap();
        assert_eq!(of_file(&file).unwrap().hex(), MILLION_A);
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The count of bits of the most a browser hashes is a 32-bit number, and
    /// of one byte more is not.
    #[test]
    fn the_most_a_browser_hashes_is_counted_in_32_bits() {
        assert!((MOST_IN_A_BROWSER as u32).checked_mul(8).is_some());
        assert!((MOST_IN_A_BROWSER as u32 + 1).checked_mul(8).is_none());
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
        /// Whatever the bytes, a hash is written and read back as itself,
        /// and hashing in pieces is hashing whole.
        #[test]
        fn hashing_in_pieces_is_hashing_whole(
            bytes in proptest::collection::vec(any::<u8>(), 0..2000),
            cut in 0usize..2000,
        ) {
            let hash = Hash::of(&bytes);
            prop_assert_eq!(Hash::from_hex(&hash.hex()), Some(hash));
            let cut = cut.min(bytes.len());
            let mut hashing = Hashing::new();
            hashing.update(&bytes[..cut]);
            hashing.update(&bytes[cut..]);
            prop_assert_eq!(hashing.finish(), hash);
        }
    }
}
