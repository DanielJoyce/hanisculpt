// SPDX-License-Identifier: AGPL-3.0-only

//! So many bytes of a file and no more, decoded as they are read: a section,
//! or the paint of one body's layers within one.
//!
//! A section was once read whole and then decoded, so that a painted document
//! was held twice while it opened: a whole brick of paint is as long in the
//! file as in memory (issue 557).

use std::io::{ErrorKind, Read, Result};

/// See the module.
pub(crate) struct Piece<'a> {
    input: &'a mut dyn Read,
    /// How many of its bytes are not read yet.
    left: u64,
    /// Whether the file is known to be long enough for it. Where it is not, a
    /// count in it may be a lie that only its bytes show.
    whole: bool,
    /// What the file gave in place of bytes: an error of its own, or its end
    /// before the piece's.
    failed: Option<std::io::Error>,
}

impl<'a> Piece<'a> {
    /// The next `length` bytes of `input`; `whole` where it is known to have
    /// them.
    pub(crate) fn new(input: &'a mut dyn Read, length: u64, whole: bool) -> Self {
        Piece { input, left: length, whole, failed: None }
    }

    /// How many of its bytes are not read yet.
    pub(crate) fn left(&self) -> u64 {
        self.left
    }

    /// The next `N` bytes.
    pub(crate) fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        self.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    /// The next `length` bytes of it, a piece themselves; `None` where it has
    /// not as many left. Read to their end before this one is read again.
    pub(crate) fn within(&mut self, length: u64) -> Option<Piece<'_>> {
        let whole = self.whole;
        (length <= self.left).then(|| Piece::new(self, length, whole))
    }

    /// All that is left of it, held whole: for a section whose length has a
    /// cap of its own. Grown as the bytes arrive and not made at the length
    /// claimed, so that a claim the file does not meet costs what it holds.
    pub(crate) fn rest(&mut self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Room for `count` things to make at once, of at least `each` bytes of
    /// the piece: none for a count nothing vouches for.
    pub(crate) fn room_for(&self, count: usize, each: u64) -> usize {
        let vouched = self.whole && (count as u64).saturating_mul(each) <= self.left;
        if vouched { count } else { 0 }
    }

    /// What the file gave in place of the piece's bytes, whatever was made of
    /// it since; what is left of the piece is read past first, to find out.
    pub(crate) fn failure(mut self) -> Option<std::io::Error> {
        // An error is kept in `failed`, which is what is asked for.
        let _ = std::io::copy(&mut self, &mut std::io::sink());
        self.failed
    }
}

impl Read for Piece<'_> {
    /// Its end is the end of the bytes, as of a file; the file's own end
    /// before that is an error.
    fn read(&mut self, into: &mut [u8]) -> Result<usize> {
        let most = into.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        if most == 0 {
            return Ok(0);
        }
        let failed = match self.input.read(&mut into[..most]) {
            Ok(0) => ErrorKind::UnexpectedEof.into(),
            Ok(read) => {
                self.left -= read as u64;
                return Ok(read);
            }
            Err(again) if again.kind() == ErrorKind::Interrupted => return Err(again),
            Err(other) => other,
        };
        let kind = failed.kind();
        self.failed = Some(failed);
        // The file is not asked again.
        self.left = 0;
        Err(kind.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A piece ends where its bytes do and leaves the rest to the next, a
    /// file that ends first is told apart from it, and so is one that fails.
    #[test]
    fn a_piece_ends_at_its_own_length() {
        let bytes = [1, 2, 3, 4, 5];
        let mut input = &bytes[..];
        let mut piece = Piece::new(&mut input, 3, true);
        assert_eq!((piece.room_for(3, 1), piece.room_for(2, 2)), (3, 0));
        assert_eq!(piece.array::<2>().expect("two of three"), [1, 2]);
        let past = piece.array::<2>().expect_err("one is left");
        assert_eq!(past.kind(), ErrorKind::UnexpectedEof);
        assert!(piece.failure().is_none(), "the piece's end is not the file's");
        assert_eq!(input, [4, 5]);

        let mut piece = Piece::new(&mut input, 3, false);
        assert_eq!(piece.room_for(1, 1), 0, "nothing vouches for the length");
        assert_eq!(piece.array::<1>().expect("one of two"), [4]);
        let cut = piece.failure().expect("the file is a byte short");
        assert_eq!(cut.kind(), ErrorKind::UnexpectedEof);

        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> Result<usize> {
                Err(std::io::Error::other("the disk"))
            }
        }
        let mut broken = Broken;
        let mut piece = Piece::new(&mut broken, 3, true);
        assert!(piece.rest().is_err());
        assert_eq!(piece.failure().expect("the disk failed").to_string(), "the disk");
    }
}
