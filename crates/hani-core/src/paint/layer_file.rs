// SPDX-License-Identifier: AGPL-3.0-only

//! The layers of paint in a project file: one optional section,
//! [`crate::project::Section::Layers`]. See [`super::layers`].
//!
//! A body whose one layer was never changed (its name, its lock and the rest:
//! `Layers::is_implicit`) has its paint in the paint section
//! ([`super::file`]) and nothing here; any other has its whole stack here,
//! of one layer or more, every layer's paint with it, and nothing in the
//! paint section. A document of the first kind of body alone writes no
//! section, and gains no bytes.
//!
//! # The bytes
//!
//! ```text
//! u32   bodies            every body of the document, in its own order
//! for each body:
//!   u8  0: the one layer, unchanged, nothing follows; 1: a stack follows
//!   u32 active            the active layer, bottom being 0
//!   u32 layers
//!   for each layer, bottom to top:
//!     u32 id
//!     u16 name length, then that many bytes of UTF-8
//!     u8  blend           see `Blend::code`
//!     f32 opacity
//!     u8  1: shown; 2: locked; 4: metal; 8: chrome, with 4 only;
//!                         16: a decal's
//!   u64 length of the layers' paint, then a paint section of that many
//!       bytes holding one field a layer (0 when every layer is empty)
//! ```
//!
//! All little endian. Strict as the paint section is: anything this
//! writer could not have written is refused, and the file with it. Chrome
//! (8) is a kind of metal and is written only beside metal (4), so a flags
//! byte with 8 and not 4, or with a bit past 16, is refused.

use super::layers::{Blend, LayerMeta, LayerState, MAX_LAYERS};
use crate::io::project::ProjectError;
use crate::io::project::charge::{BrickOf, Charge, Refused};
use crate::io::project::streams::Wanted;

const SHOWN: u8 = 1;
const LOCKED: u8 = 2;
const METAL: u8 = 4;
const CHROME: u8 = 8;
const DECAL: u8 = 16;

/// [`encode_while`] of layers nobody gives up.
#[cfg(test)]
pub(crate) fn encode(bodies: &[Option<LayerState>]) -> Option<Vec<u8>> {
    encode_while(bodies, Wanted::ALWAYS).expect("nobody gives them up")
}

/// The section for these bodies' stacks, each `None` for a body whose one
/// layer says nothing of its own ([`super::layers::Layers::is_implicit`]), or
/// `None` when every body's is. Given up as the paint's is
/// ([`super::file::encode_while`]).
pub(crate) fn encode_while(
    bodies: &[Option<LayerState>],
    wanted: Wanted,
) -> Result<Option<Vec<u8>>, ProjectError> {
    if bodies.iter().all(Option::is_none) {
        return Ok(None);
    }
    let mut out = Vec::new();
    out.extend_from_slice(&(bodies.len() as u32).to_le_bytes());
    for body in bodies {
        let Some(state) = body else {
            out.push(0);
            continue;
        };
        out.push(1);
        out.extend_from_slice(&(state.active as u32).to_le_bytes());
        out.extend_from_slice(&(state.metas.len() as u32).to_le_bytes());
        for meta in &state.metas {
            out.extend_from_slice(&meta.id.to_le_bytes());
            // Cut on a character, so that what is written is UTF-8 the
            // reader takes.
            let mut end = meta.name.len().min(u16::MAX as usize);
            while !meta.name.is_char_boundary(end) {
                end -= 1;
            }
            let name = &meta.name.as_bytes()[..end];
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(name);
            out.push(meta.blend.code());
            out.extend_from_slice(&meta.opacity.to_le_bytes());
            out.push(
                if meta.visible { SHOWN } else { 0 }
                    | if meta.locked { LOCKED } else { 0 }
                    | if meta.metal { METAL } else { 0 }
                    | if meta.metal && meta.chrome { CHROME } else { 0 }
                    | if meta.decal { DECAL } else { 0 },
            );
        }
        let paint = super::file::encode_while(state.fields.iter(), wanted)?.unwrap_or_default();
        out.extend_from_slice(&(paint.len() as u64).to_le_bytes());
        out.extend_from_slice(&paint);
    }
    Ok(Some(out))
}

/// Read a section back into a stack for each of `bodies` bodies, or `None` for
/// one that had only the layer every body has.
///
/// Each layer's paint is charged to `charge` brick by brick as it is read
/// ([`super::file::decode`]), and then the most each stack can be put
/// together into once it is restored ([`LayerState::most_composed`]), before
/// the next stack is read: a stack of uniform bricks is a few bytes a brick
/// here and 131,072 once put together (issue 529).
pub(crate) fn decode(
    bytes: &[u8],
    bodies: usize,
    charge: &mut Charge,
) -> Result<Vec<Option<LayerState>>, Refused> {
    let mut rest = bytes;
    let mut take = |count: usize| -> Result<&[u8], Refused> {
        if rest.len() < count {
            return Err(Refused::Unreadable);
        }
        let (head, tail) = rest.split_at(count);
        rest = tail;
        Ok(head)
    };
    let word = |bytes: &[u8]| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if word(take(4)?) as usize != bodies {
        return Err(Refused::Unreadable);
    }
    let mut out = Vec::with_capacity(bodies);
    for _ in 0..bodies {
        match take(1)?[0] {
            0 => {
                out.push(None);
                continue;
            }
            1 => {}
            _ => return Err(Refused::Unreadable),
        }
        let active = word(take(4)?) as usize;
        let count = word(take(4)?) as usize;
        if count == 0 || count > MAX_LAYERS || active >= count {
            return Err(Refused::Unreadable);
        }
        let mut metas = Vec::with_capacity(count);
        for _ in 0..count {
            let id = word(take(4)?);
            let length = take(2)?;
            let length = u16::from_le_bytes([length[0], length[1]]) as usize;
            let name =
                String::from_utf8(take(length)?.to_vec()).map_err(|_| Refused::Unreadable)?;
            let blend = Blend::from_code(take(1)?[0]).ok_or(Refused::Unreadable)?;
            let opacity = f32::from_le_bytes(take(4)?.try_into().map_err(|_| Refused::Unreadable)?);
            if !(0.0..=1.0).contains(&opacity) {
                return Err(Refused::Unreadable);
            }
            let flags = take(1)?[0];
            if flags > SHOWN | LOCKED | METAL | CHROME | DECAL || flags & (METAL | CHROME) == CHROME
            {
                return Err(Refused::Unreadable);
            }
            metas.push(LayerMeta {
                id,
                name,
                blend,
                opacity,
                visible: flags & SHOWN != 0,
                locked: flags & LOCKED != 0,
                metal: flags & METAL != 0,
                chrome: flags & CHROME != 0,
                decal: flags & DECAL != 0,
            });
        }
        let mut ids: Vec<u32> = metas.iter().map(|meta| meta.id).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() != count {
            return Err(Refused::Unreadable);
        }
        let length = take(8)?;
        let length = u64::from_le_bytes(length.try_into().map_err(|_| Refused::Unreadable)?);
        let length = usize::try_from(length).map_err(|_| Refused::Unreadable)?;
        let fields = if length == 0 {
            vec![super::field::PaintField::default(); count]
        } else {
            super::file::decode(take(length)?, count, charge)?
        };
        let stack = LayerState { metas, fields, active };
        charge.bricks(BrickOf::Paint, true, stack.most_composed())?;
        out.push(Some(stack));
    }
    if !rest.is_empty() {
        return Err(Refused::Unreadable);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The section read under the document's ceiling, which no test here
    /// comes near: the charge has tests of its own in the project's.
    fn decode(bytes: &[u8], bodies: usize) -> Result<Vec<Option<LayerState>>, Refused> {
        super::decode(bytes, bodies, &mut Charge::document())
    }
    use crate::Volume;
    use crate::paint::field::PaintField;
    use crate::paint::field::Rgba;
    use glam::{IVec3, Vec3};

    fn painted_ball() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 10.0);
        volume
    }

    fn coat(volume: &mut Volume, rgba: Rgba) {
        volume.edit_paint(IVec3::splat(-16), IVec3::splat(16), |_, _, _, _| rgba);
    }

    fn same(one: &PaintField, other: &PaintField) -> bool {
        let mut a: Vec<_> = one.bricks().keys().copied().collect();
        let mut b: Vec<_> = other.bricks().keys().copied().collect();
        a.sort_unstable();
        b.sort_unstable();
        a == b && a.iter().all(|coord| one.bricks()[coord] == other.bricks()[coord])
    }

    /// A stack written and read back is the stack, and a plain body stays
    /// plain.
    #[test]
    fn a_stack_reads_back_as_it_was_written() {
        let mut volume = painted_ball();
        coat(&mut volume, [200, 30, 30, 255]);
        volume.add_layer("Shade", Blend::Wash).expect("room");
        coat(&mut volume, [20, 20, 60, 128]);
        let mut meta = volume.layers().metas()[1].clone();
        meta.opacity = 0.25;
        meta.locked = true;
        volume.set_layer_meta(1, meta);
        volume.add_layer("Empty", Blend::Glaze).expect("room");
        volume.set_active_layer(1);
        let state = volume.layer_state();

        let bytes = encode(&[None, Some(state.clone())]).expect("a section");
        let back = decode(&bytes, 2).expect("it reads");
        assert!(back[0].is_none());
        let back = back[1].as_ref().expect("a stack");
        assert_eq!(back.metas, state.metas);
        assert_eq!(back.active, state.active);
        for (one, other) in back.fields.iter().zip(&state.fields) {
            assert!(same(one, other), "a layer's paint changed");
        }
        assert!(encode(&[None, None]).is_none(), "plain bodies gained bytes");
    }

    /// A chrome layer reads back as chrome, its flags byte carrying metal
    /// too; a metal layer reads back as metal and not chrome; and a flags
    /// byte this writer never makes (chrome without metal, a bit past a
    /// decal's) is refused.
    #[test]
    fn a_chrome_layer_reads_back_and_a_flag_never_written_is_refused() {
        let mut volume = painted_ball();
        volume.add_layer("Mirror", Blend::Normal).expect("room");
        coat(&mut volume, [200, 200, 210, 255]);
        let meta = volume.layers().metas()[1].clone();
        volume.set_layer_meta(1, LayerMeta { metal: true, chrome: true, ..meta });
        let bytes = encode(&[Some(volume.layer_state())]).expect("a section");
        let back = decode(&bytes, 1).expect("it reads");
        let back = &back[0].as_ref().expect("a stack").metas[1];
        assert!(back.metal && back.chrome, "{back:?}");

        // The layer's flags byte is the last byte of its entry: just
        // before the paint's length. Found by its value rather than by
        // counting, so a change to the entry's other fields cannot move
        // the test onto the wrong byte without failing it.
        let flags = SHOWN | METAL | CHROME;
        let at = bytes.iter().rposition(|byte| *byte == flags).expect("the chrome layer's flags");
        let mut other = bytes.clone();
        other[at] = SHOWN | METAL;
        let read = decode(&other, 1).expect("it reads");
        let read = &read[0].as_ref().expect("a stack").metas[1];
        assert!(read.metal && !read.chrome, "a metal layer read as {read:?}");
        other[at] = SHOWN | CHROME;
        assert!(decode(&other, 1).is_err(), "chrome without metal was read");
        other[at] = SHOWN | METAL | DECAL;
        let read = decode(&other, 1).expect("it reads");
        let read = &read[0].as_ref().expect("a stack").metas[1];
        assert!(read.metal && read.decal && !back.decal, "a decal's metal read as {read:?}");
        other[at] = SHOWN | METAL | 32;
        assert!(decode(&other, 1).is_err(), "a bit past a decal's was read");
    }

    /// A name longer than its length can say is cut on a character, so
    /// that the section reads back.
    #[test]
    fn a_name_too_long_for_its_length_is_cut_on_a_character() {
        let mut volume = painted_ball();
        let long = "é".repeat(40_000);
        volume.add_layer(long.as_str(), Blend::Normal).expect("room");
        let bytes = encode(&[Some(volume.layer_state())]).expect("a section");
        let back = decode(&bytes, 1).expect("it reads");
        let name = &back[0].as_ref().expect("a stack").metas[1].name;
        assert!(name.len() <= u16::MAX as usize && name.chars().all(|c| c == 'é'));
    }

    /// Anything cut short or out of its bounds is refused, never a panic.
    #[test]
    fn a_damaged_section_is_refused() {
        let mut volume = painted_ball();
        coat(&mut volume, [200, 30, 30, 255]);
        volume.add_layer("Top", Blend::Multiply).expect("room");
        let bytes = encode(&[Some(volume.layer_state())]).expect("a section");
        for cut in 0..bytes.len() {
            assert!(decode(&bytes[..cut], 1).is_err(), "cut at {cut}");
        }
        assert!(decode(&bytes, 2).is_err(), "the wrong count of bodies");
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(decode(&longer, 1).is_err(), "bytes after the end");
    }
}
