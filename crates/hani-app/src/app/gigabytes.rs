// SPDX-License-Identifier: AGPL-3.0-only

//! How a count of bytes is written wherever the memory ceiling is quoted.

/// A count of bytes as the document's memory ceiling is worded wherever it
/// is quoted: in gigabytes of 2^30 bytes, to a tenth ("3.4 GB"), or to the
/// precision asked for (`{:.0}` gives "6 GB").
///
/// One home for it, so that a refusal to add a body ([`hani_core::GrowthGuard`]), to
/// resample, and to save or open a file over the ceiling quote the same
/// ceiling in the same words.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Gigabytes(pub(crate) f64);

impl Gigabytes {
    /// `bytes` rounded UP to the next tenth of a gigabyte, for a size that
    /// is past a ceiling: worded to a tenth, the default, it never reads as
    /// the ceiling's own number. One byte over 6 GB is "6.1 GB"; a size
    /// that is a whole tenth is itself. A size worded to the nearest tenth
    /// read "6.0 GB, and a file holds at most 6 GB" for up to 0.05 GB over
    /// (the re-check of pull request 555).
    pub(crate) fn rounded_up(bytes: f64) -> Self {
        const GIGABYTE: f64 = 1024.0 * 1024.0 * 1024.0;
        Self((bytes / GIGABYTE * 10.0).ceil() / 10.0 * GIGABYTE)
    }

    /// `bytes` rounded DOWN to the tenth of a gigabyte, for a room that a
    /// size [`Gigabytes::rounded_up`] is past: worded side by side the two
    /// never read as one number.
    pub(crate) fn rounded_down(bytes: f64) -> Self {
        const GIGABYTE: f64 = 1024.0 * 1024.0 * 1024.0;
        Self((bytes / GIGABYTE * 10.0).floor() / 10.0 * GIGABYTE)
    }
}

impl std::fmt::Display for Gigabytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let places = f.precision().unwrap_or(1);
        write!(f, "{:.*} GB", places, self.0 / (1024.0 * 1024.0 * 1024.0))
    }
}
