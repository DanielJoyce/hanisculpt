// SPDX-License-Identifier: AGPL-3.0-only

//! What reading a HID report on Windows asks of arithmetic alone, with no call
//! to Windows in it, so that it is tested on the machine that has the tests.
//! `raw_input` is what calls it.

use std::ops::RangeInclusive;

/// What a device declares of one field of its reports, or of several alike
/// with a usage each: a number of it, and not a button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    /// The report it is in, by its id: nought where the device has but one.
    pub report: u8,
    pub page: u16,
    pub usages: RangeInclusive<u16>,
    /// The width it is sent in.
    pub bits: u16,
    pub minimum: i32,
    pub maximum: i32,
}

/// A field's value in one report, and what the device says it may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub value: i32,
    pub minimum: i32,
    pub maximum: i32,
}

impl Field {
    /// The field for `usage` among a device's: the one in the report with the
    /// id `report` if it is there too, for one usage may be in two reports at
    /// two widths, and else the first.
    pub(crate) fn of(fields: &[Self], page: u16, usage: u16, report: Option<u8>) -> Option<&Self> {
        let mut found = fields.iter().filter(|at| at.page == page && at.usages.contains(&usage));
        found.clone().find(|at| Some(at.report) == report).or_else(|| found.next())
    }

    /// `raw` as `HidP_GetUsageValue` gave it, with its sign if the field goes
    /// below nothing.
    pub(crate) fn read(&self, raw: u32) -> Reading {
        let value = if self.minimum < 0 { signed(raw, self.bits) } else { raw as i32 };
        Reading { value, minimum: self.minimum, maximum: self.maximum }
    }
}

/// A field of `bits` bits as Windows hands it over, its sign put back.
///
/// `HidP_GetUsageValue` fills the bits above the field with zeros: a tilt of
/// -1 in eight bits comes as 255, an axis of a puck at -1 in sixteen as 65535.
/// The width is the one the device declares for the field (`BitSize`) and not
/// one worked out of its range, which is narrower: -350 to 350 fits ten bits
/// and is sent in sixteen.
fn signed(raw: u32, bits: u16) -> i32 {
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

    /// The sign is put back where the range goes below nothing, and a number
    /// that fills its field, a pen's pressure say, is left as it is.
    #[test]
    fn a_field_has_a_sign_only_where_its_range_does() {
        let field = |minimum, maximum, bits| Field {
            report: 0,
            page: 1,
            usages: 0x30..=0x30,
            bits,
            minimum,
            maximum,
        };
        let tilt = field(-60, 60, 8).read(196);
        assert_eq!(tilt, Reading { value: -60, minimum: -60, maximum: 60 });
        assert_eq!(field(0, 255, 8).read(196).value, 196);
        assert_eq!(field(0, 65535, 16).read(65535).value, 65535);
    }

    #[test]
    fn a_field_is_the_one_in_the_report_being_read() {
        let field = |report, usages, bits| Field {
            report,
            page: 1,
            usages,
            bits,
            minimum: -350,
            maximum: 350,
        };
        let fields =
            [field(1, 0x30..=0x32, 16), field(2, 0x30..=0x30, 12), field(2, 0x33..=0x33, 16)];
        let bits = |usage, report| Field::of(&fields, 1, usage, report).map(|field| field.bits);
        assert_eq!(bits(0x30, Some(1)), Some(16));
        assert_eq!(bits(0x30, Some(2)), Some(12));
        // One of a range of usages, asked of no report, or of one it is not in.
        assert_eq!(bits(0x31, None), Some(16));
        assert_eq!(bits(0x31, Some(9)), Some(16));
        assert_eq!(bits(0x34, None), None);
        assert_eq!(Field::of(&fields, 2, 0x30, None), None);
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
