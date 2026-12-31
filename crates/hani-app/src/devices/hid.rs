// SPDX-License-Identifier: AGPL-3.0-only

//! What reading a HID report on Windows asks of arithmetic alone, with no call
//! to Windows in it, so that it is tested on the machine that has the tests.
//! `raw_input` is what calls it.

/// A field of `bits` bits as Windows hands it over, its sign put back.
///
/// `HidP_GetUsageValue` fills the bits above the field with zeros: a tilt of
/// -1 in eight bits comes as 255, an axis of a puck at -1 in sixteen as 65535.
/// The width is the one the device declares for the field (`BitSize`) and not
/// one worked out of its range, which is narrower: -350 to 350 fits ten bits
/// and is sent in sixteen.
pub(crate) fn signed(raw: u32, bits: u16) -> i32 {
    let above = 32_u32.saturating_sub(u32::from(bits));
    if above == 32 {
        return 0;
    }
    ((raw << above) as i32) >> above
}

/// The reports in `read`, which begin at `start`, `count` of them of `size`
/// bytes each. None at all when `read` is too short for what it says it holds.
pub(crate) fn reports(
    read: &[u8],
    start: usize,
    size: usize,
    count: usize,
) -> impl Iterator<Item = &[u8]> {
    let end = size.checked_mul(count).and_then(|all| all.checked_add(start));
    let held = end.and_then(|end| read.get(start..end)).unwrap_or_default();
    held.chunks_exact(size.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_value_below_nothing_comes_out_so_at_the_width_it_is_sent_in() {
        // A puck's axis, -350 to 350 in sixteen bits, and a pen's tilt, -60
        // to 60 in eight.
        assert_eq!(signed(65535, 16), -1);
        assert_eq!(signed(65186, 16), -350);
        assert_eq!(signed(350, 16), 350);
        assert_eq!(signed(196, 8), -60);
        assert_eq!(signed(u32::MAX, 32), -1);
        assert_eq!(signed(7, 0), 0);
    }

    proptest! {
        #[test]
        fn a_value_sent_in_any_width_that_holds_it_is_itself(value: i32, bits in 1_u16..=32) {
            let above = 32 - u32::from(bits);
            let value = (value << above) >> above;
            let sent = ((value as u32) << above) >> above;
            prop_assert_eq!(signed(sent, bits), value);
        }

        #[test]
        fn reports_are_whole_and_inside_what_was_read(
            read in prop::collection::vec(any::<u8>(), 0..64),
            start in 0_usize..70,
            size in 0_usize..20,
            count in 0_usize..8,
        ) {
            let found: Vec<&[u8]> = reports(&read, start, size, count).collect();
            if size > 0 && start + size * count <= read.len() {
                prop_assert_eq!(found.len(), count);
                prop_assert_eq!(found.concat(), &read[start..start + size * count]);
            } else {
                prop_assert!(found.is_empty());
            }
        }
    }

    #[test]
    fn a_count_too_large_to_multiply_is_no_report() {
        assert_eq!(reports(&[0; 8], 0, usize::MAX, 2).count(), 0);
    }
}
