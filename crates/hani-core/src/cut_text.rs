// SPDX-License-Identifier: AGPL-3.0-only

//! Text held to a number of bytes: a name as a file has room for it, a report
//! no longer than a form takes.

/// As much of `text` as fits in `most` bytes, cut on a character. What the
/// standard library's `floor_char_boundary` finds, which is newer than the
/// oldest compiler this builds with.
#[contracts::debug_ensures(ret.len() <= most && text.starts_with(ret))]
pub fn cut_to(text: &str, most: usize) -> &str {
    let mut end = most.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No more than fits, no character in part, and none left out that fits.
    #[test]
    fn it_is_cut_on_the_last_character_that_fits() {
        let text = "aé€😀";
        let fits = ["", "a", "a", "aé", "aé", "aé", "aé€", "aé€", "aé€", "aé€", text, text];
        for (most, whole) in fits.into_iter().enumerate() {
            assert_eq!(cut_to(text, most), whole, "{most}");
        }
    }
}
