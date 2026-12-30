// SPDX-License-Identifier: AGPL-3.0-only

//! What a voxel of a Varnish layer holds: one finish and its coverage, and
//! what has gathered of a second one laid over it.
//!
//! # Why a second finish gathers
//!
//! A finish is a category (issue 434): a voxel holds one and never a mix of
//! two. When a light pass of another finish was laid over it, the voxel
//! kept the one with the larger share, and forgot the pass: an airbrush of
//! gloss held over a whole matte coat for ever left it matte, and over a
//! thin one it raised the matte's own coverage (issue 509). So what is
//! laid of the second finish is remembered, unseen, until there is as much
//! of it as there is left showing of the first. Then the voxel is of the
//! second finish and nothing is gathered.
//!
//! With `u` the coverage, `g` what is gathered and `a` what is laid:
//!
//! | Laid | Coverage | Gathered |
//! |---|---|---|
//! | the finish held | `a + u(1 - a)` | `g(1 - a)` |
//! | the finish gathering, or a first one | as it was | `a + g(1 - a)` |
//! | a third finish | as it was | the larger of `a`, of it, and `g(1 - a)` of the second |
//! | an eraser | `u(1 - a)` | nothing |
//!
//! and the voxel turns when what is gathered of what was laid is at least
//! `u(1 - g)`, to a coverage of `g + u(1 - g)`. One pass over a voxel with
//! nothing gathered turns it at half a coat over a whole one, as it always
//! did. What is gathered after many passes is one less the product of what
//! each leaves, so it is the same however the passes are cut up: an
//! airbrush turns a voxel after as much paint at thirty frames a second as
//! at two hundred.
//!
//! # How it is kept
//!
//! In a voxel's four bytes: the finish's code in the low half of the first
//! and the gathering one's in the high half, what is gathered in the next
//! two, high byte first, and the coverage in the last, where every reader
//! of paint looks for it. Two bytes and not one, since a frame of an
//! airbrush can lay less than a 255th of a coat, which one byte would round
//! away for ever. So with nothing gathering those two hold the coverage
//! itself, as finely, where it is not a whole number of 255ths; where it is,
//! they are 0, as a plain coat's always were.
//!
//! Anything else those bytes can say is no finish ([`Varnished::read`]), so
//! a stray byte does not read as one. A colour is four bytes too, and about
//! one in thirteen would read as a finish: nothing here puts a colour on a
//! Varnish layer, but 0.2.0 could, by a merge or by a layer's blend, and a
//! file of its may hold one.

use contracts::{debug_ensures, debug_requires};

use super::Finish;
use super::field::{BARE, Rgba};

/// All of a coat, as what is gathered is kept.
const WHOLE: f32 = u16::MAX as f32;

/// A 255th of a coat, of those.
const LEVEL: u16 = u16::MAX / 255;

/// The coverage byte of a coverage held finely: the nearest, and never none,
/// which would be no paint.
fn level(fine: u16) -> u8 {
    (f32::from(fine) / f32::from(LEVEL)).round().max(1.0) as u8
}

/// What one voxel of a Varnish layer holds. See the module's notes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Varnished {
    pub finish: Finish,
    /// How much of a coat it is, 0..=1.
    pub coverage: f32,
    /// Another finish laid over it, and how much of a coat of it.
    gathering: Option<(Finish, f32)>,
}

impl Varnished {
    /// What a voxel's bytes say, or `None` where they say no finish: bare,
    /// or bytes that nothing here writes, as a colour's are.
    pub(crate) fn read(held: Rgba) -> Option<Self> {
        let [codes, high, low, coverage] = held;
        if coverage == 0 {
            return None;
        }
        let finish = Finish::from_code(codes & 0xf)?;
        let fine = u16::from_be_bytes([high, low]);
        let whole = f32::from(coverage) / 255.0;
        if codes >> 4 == 0 {
            let plain = fine == 0;
            if !plain && (fine % LEVEL == 0 || level(fine) != coverage) {
                return None;
            }
            let coverage = if plain { whole } else { f32::from(fine) / WHOLE };
            return Some(Self { finish, coverage, gathering: None });
        }
        let second =
            Finish::from_code(codes >> 4).filter(|second| *second != finish && fine > 0)?;
        Some(Self { finish, coverage: whole, gathering: Some((second, f32::from(fine) / WHOLE)) })
    }

    /// As a voxel holds it, bare at no coverage.
    #[debug_ensures(ret == BARE || Self::read(ret).is_some(), "it reads back")]
    pub(crate) fn bytes(self) -> Rgba {
        let fine = |share: f32| (share.clamp(0.0, 1.0) * WHOLE).round() as u16;
        let coverage = fine(self.coverage);
        if coverage == 0 {
            return BARE;
        }
        let (second, [high, low]) = match self.gathering {
            Some((second, share)) if fine(share) > 0 => (second.code(), fine(share).to_be_bytes()),
            _ if coverage % LEVEL == 0 => (0, [0, 0]),
            _ => (0, coverage.to_be_bytes()),
        };
        [self.finish.code() | second << 4, high, low, level(coverage)]
    }

    /// What `before` holds once `a` of a coat of `finish` is laid on it.
    /// Nothing laid is `before` to the byte.
    #[debug_requires((0.0..=1.0).contains(&a), "a share of a coat")]
    pub(crate) fn laid(before: Rgba, finish: Finish, a: f32) -> Rgba {
        if a <= 0.0 {
            return super::field::stored(before);
        }
        let Some(was) = Self::read(before) else {
            return Self { finish, coverage: a, gathering: None }.bytes();
        };
        let left = |share: f32| share * (1.0 - a);
        if was.finish == finish {
            let coverage = a + left(was.coverage);
            let gathering = was.gathering.map(|(second, share)| (second, left(share)));
            return Self { finish, coverage, gathering }.bytes();
        }
        let gathered = match was.gathering {
            Some((second, share)) if second == finish => a + left(share),
            // A third finish has the one place if there is more of it.
            Some((second, share)) if left(share) > a => {
                return Self { gathering: Some((second, left(share))), ..was }.bytes();
            }
            _ => a,
        };
        let showing = was.coverage * (1.0 - gathered);
        if gathered >= showing {
            return Self { finish, coverage: gathered + showing, gathering: None }.bytes();
        }
        Self { gathering: Some((finish, gathered)), ..was }.bytes()
    }

    /// What `before` holds once `a` of a coat is taken off it, or `None`
    /// where it holds no finish. What had gathered goes at once: it is not to
    /// be seen, and while it is there the coverage is a byte, off which a
    /// light eraser takes nothing. Bare at less than half a 255th, which is
    /// not to be seen either.
    #[debug_requires((0.0..=1.0).contains(&a), "a share of a coat")]
    pub(crate) fn erased(before: Rgba, a: f32) -> Option<Rgba> {
        if a <= 0.0 {
            return Some(super::field::stored(before));
        }
        let was = Self::read(before)?;
        let coverage = was.coverage * (1.0 - a);
        if coverage * 255.0 < 0.5 {
            return Some(BARE);
        }
        Some(Self { coverage, gathering: None, ..was }.bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn finish() -> impl Strategy<Value = Finish> {
        proptest::sample::select(Finish::ALL.to_vec())
    }

    fn after(mut held: Rgba, finish: Finish, passes: usize, each: f32) -> Rgba {
        for _ in 0..passes {
            held = Varnished::laid(held, finish, each);
        }
        held
    }

    /// A finish with nothing gathering is the four bytes it was before any
    /// could gather, its code and its coverage, so that a file of before
    /// reads as it did (`CONTAINER_VERSION` in `io/project.rs`).
    #[test]
    fn a_finish_alone_is_its_code_and_its_coverage() {
        for finish in Finish::ALL {
            for coverage in 1..=255 {
                let held = [finish.code(), 0, 0, coverage];
                let read = Varnished::read(held).expect("a finish");
                assert_eq!((read.finish, read.gathering), (finish, None), "{held:?}");
                assert_eq!((read.bytes(), finish.coat(coverage)), (held, held));
            }
        }
    }

    /// Bytes that nothing writes are no finish: a stray byte beside a code
    /// (issue 509, `[3, 9, 9, 255]` read as Gloss), a second code with
    /// nothing gathered, the same code twice, a code there is not.
    #[test]
    fn a_stray_byte_is_not_a_finish() {
        let gloss = Finish::Gloss.code();
        for stray in [
            [gloss, 9, 9, 255],
            [gloss, 0, 1, 255],
            [gloss | 1 << 4, 0, 0, 255],
            [gloss | gloss << 4, 9, 9, 255],
            [gloss | 6 << 4, 9, 9, 255],
            [gloss | 6 << 4, 0, 0, 255],
            [6, 0, 0, 255],
            [0, 0, 0, 255],
            [200, 30, 20, 255],
            [gloss, 0, 0, 0],
        ] {
            assert_eq!(Finish::held(stray), None, "{stray:?}");
        }
        assert_eq!(Finish::held([gloss, 0, 0, 1]), Some(Finish::Gloss));
        assert_eq!(Finish::held([gloss | 1 << 4, 0, 1, 255]), Some(Finish::Gloss));
    }

    /// Light passes of gloss over a whole matte coat end gloss and are
    /// never anything between, and turn after as much paint however it is
    /// cut into passes.
    #[test]
    fn a_light_finish_takes_over_after_as_much_of_it_however_it_is_cut() {
        for each in [1.0 / 1000.0, 1.0 / 240.0, 1.0 / 60.0, 4.0 / 60.0, 0.25, 0.45] {
            let mut held = Finish::Matte.coat(255);
            let mut left = 1.0_f32;
            while Finish::held(held) == Some(Finish::Matte) {
                assert!(left > 0.45, "{each} a pass: still matte with {left} let through");
                assert_eq!(held[3], 255, "{each} a pass");
                held = Varnished::laid(held, Finish::Gloss, each);
                left *= 1.0 - each;
            }
            assert_eq!(held, Finish::Gloss.coat(255), "{each} a pass");
            assert!(left <= 0.501, "{each} a pass turned it with {left} let through");
        }
    }

    /// A light pass over a thin coat of another finish does not thicken it,
    /// and more of them are the second finish.
    #[test]
    fn a_light_finish_does_not_thicken_another() {
        for thin in [40, 128] {
            let mut held = Finish::Matte.coat(thin);
            let mut passes = 0;
            while Finish::held(held) == Some(Finish::Matte) {
                assert_eq!(held[3], thin, "after {passes}");
                held = Varnished::laid(held, Finish::Gloss, 0.01);
                passes += 1;
                assert!(passes < 100, "still matte");
            }
            assert_eq!(Finish::held(held), Some(Finish::Gloss));
            let gathering = Varnished::read(held).expect("a finish").gathering;
            assert!(held[3] > thin && gathering.is_none(), "{held:?}");
        }
    }

    /// On a bare voxel a finish builds up by how much of it is laid and not
    /// by how it is cut up: a pass of less than half a 255th was rounded
    /// away for ever, and 0.2 of a coat a second at 144 frames laid nothing.
    /// Rubbed out as lightly, it goes, or all of it that is to be seen.
    #[test]
    fn a_first_finish_builds_up_however_it_is_cut() {
        let whole = after(BARE, Finish::Gloss, 1, 0.33);
        for passes in [10, 100, 1000] {
            let each = 1.0 - 0.67_f32.powf(1.0 / passes as f32);
            let mut held = after(BARE, Finish::Gloss, passes, each);
            assert_eq!(Finish::held(held), Some(Finish::Gloss), "{passes}: {held:?}");
            assert!(held[3].abs_diff(whole[3]) <= 2, "{passes}: {held:?} and not {whole:?}");
            for _ in 0..20 * passes {
                held = Varnished::erased(held, each).unwrap_or(BARE);
            }
            assert!(held[3] <= 5, "{passes}: {held:?} is left when it is rubbed out");
        }
    }

    /// The finish held, laid again, wears down what gathered over it; a
    /// third takes the place when there is more of it; an eraser takes it off
    /// and leaves the finish what it is, and goes on taking that off however
    /// lightly it goes (found in review: it stuck where gloss had gathered).
    #[test]
    fn what_has_gathered_gives_way() {
        let light = after(Finish::Matte.coat(200), Finish::Gloss, 3, 0.1);
        let share = |held| Varnished::read(held).expect("a finish").gathering;
        let (second, gathered) = share(light).expect("gloss has gathered");
        assert!(second == Finish::Gloss && (gathered - 0.271).abs() < 1e-3, "{gathered}");

        let again = Varnished::laid(light, Finish::Matte, 0.5);
        assert!((share(again).unwrap().1 - gathered * 0.5).abs() < 1e-3);
        assert_eq!(Varnished::laid(light, Finish::Matte, 1.0), Finish::Matte.coat(255));

        let less = share(Varnished::laid(light, Finish::Satin, 0.05)).unwrap();
        assert!(less.0 == Finish::Gloss && less.1 < gathered, "{less:?}");
        let more = share(Varnished::laid(light, Finish::Satin, 0.25)).unwrap();
        assert!(more.0 == Finish::Satin && (more.1 - 0.25).abs() < 1e-3, "{more:?}");

        let erased = Varnished::erased(light, 0.5).expect("a finish");
        assert_eq!((Finish::held(erased), erased[3]), (Some(Finish::Matte), 100));
        assert_eq!(share(erased), None, "the eraser left what had gathered");
        assert_eq!(Varnished::erased(light, 1.0), Some(BARE));
        let mut rubbed = light;
        for _ in 0..1000 {
            rubbed = Varnished::erased(rubbed, 0.001).unwrap_or(BARE);
        }
        // 200 e^-1, by arithmetic.
        assert!(rubbed[3].abs_diff(74) <= 1, "a light eraser left {rubbed:?}");
    }

    proptest! {
        /// Whatever is laid in whatever order, a voxel is one of the
        /// finishes laid, reads back as what was written, and its coverage
        /// is never less than it was.
        #[test]
        fn a_voxel_is_always_one_of_the_finishes_laid(
            passes in proptest::collection::vec((finish(), 0.0f32..=1.0), 1..12),
        ) {
            let mut held = BARE;
            for (at, (finish, a)) in passes.iter().enumerate() {
                let next = Varnished::laid(held, *finish, *a);
                prop_assert!(next[3] >= held[3], "{held:?} to {next:?}");
                held = next;
                if let Some(read) = Varnished::read(held) {
                    prop_assert_eq!(read.bytes(), held);
                    prop_assert!(passes[..=at].iter().any(|(laid, _)| *laid == read.finish));
                } else {
                    prop_assert_eq!(held, BARE);
                }
            }
        }
    }
}
