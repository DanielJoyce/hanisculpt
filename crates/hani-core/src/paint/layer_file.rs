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

use std::io::Read;

use super::layers::{Blend, LayerMeta, LayerState, MAX_LAYER_NAME_BYTES, MAX_LAYERS};
use crate::io::project::ProjectError;
use crate::io::project::charge::{BrickOf, Charge, Refused};
use crate::io::project::piece::Piece;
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
            // Of a stack, which keeps no longer a name (`LayerMeta::named_to_fit`).
            debug_assert!(meta.name.len() <= MAX_LAYER_NAME_BYTES);
            out.extend_from_slice(&(meta.name.len() as u16).to_le_bytes());
            out.extend_from_slice(meta.name.as_bytes());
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
/// one that had only the layer every body has: all that is left of `piece`.
///
/// Each layer's paint is charged to `charge` brick by brick as it is read
/// ([`super::file::decode`]), and then the most each stack can be put
/// together into once it is restored ([`LayerState::most_composed`]), before
/// the next stack is read: a stack of uniform bricks is a few bytes a brick
/// here and 131,072 once put together (issue 529).
pub(crate) fn decode(
    piece: &mut Piece<'_>,
    bodies: usize,
    charge: &mut Charge,
) -> Result<Vec<Option<LayerState>>, Refused> {
    let word = |piece: &mut Piece<'_>| piece.array().map(u32::from_le_bytes);
    if word(piece)? as usize != bodies {
        return Err(Refused::Unreadable);
    }
    let mut out = Vec::with_capacity(bodies);
    for _ in 0..bodies {
        match piece.array()? {
            [0] => {
                out.push(None);
                continue;
            }
            [1] => {}
            _ => return Err(Refused::Unreadable),
        }
        let active = word(piece)? as usize;
        let count = word(piece)? as usize;
        if count == 0 || count > MAX_LAYERS || active >= count {
            return Err(Refused::Unreadable);
        }
        let mut metas = Vec::with_capacity(count);
        for _ in 0..count {
            let id = word(piece)?;
            let length = usize::from(u16::from_le_bytes(piece.array()?));
            if length > MAX_LAYER_NAME_BYTES {
                return Err(Refused::Unreadable);
            }
            let mut name = vec![0; length];
            piece.read_exact(&mut name)?;
            let name = String::from_utf8(name).map_err(|_| Refused::Unreadable)?;
            let [blend] = piece.array()?;
            let blend = Blend::from_code(blend).ok_or(Refused::Unreadable)?;
            let opacity = f32::from_le_bytes(piece.array()?);
            if !(0.0..=1.0).contains(&opacity) {
                return Err(Refused::Unreadable);
            }
            let [flags] = piece.array()?;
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
        let length = u64::from_le_bytes(piece.array()?);
        let mut paint = piece.within(length).ok_or(Refused::Unreadable)?;
        let fields = if length == 0 {
            vec![super::field::PaintField::default(); count]
        } else {
            super::file::decode(&mut paint, count, charge)?
        };
        let stack = LayerState { metas, fields, active };
        charge.bricks(BrickOf::Paint, true, stack.most_composed())?;
        out.push(Some(stack));
    }
    if piece.left() != 0 {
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
        let length = bytes.len() as u64;
        let mut rest = bytes;
        super::decode(&mut Piece::new(&mut rest, length, true), bodies, &mut Charge::document())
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

    /// However a layer comes by it, no more of a name is kept than its file
    /// has, cut on a character; and one that says it is longer is refused.
    #[test]
    fn a_name_is_kept_as_far_as_its_file_has_it() {
        let mut volume = painted_ball();
        let long = "é".repeat(40_000);
        volume.add_layer(long.as_str(), Blend::Normal).expect("room");
        volume.duplicate_layer(1).expect("room");
        let meta = LayerMeta { name: long, ..volume.layers().metas()[0].clone() };
        volume.set_layer_meta(0, meta);
        let state = volume.layer_state();
        for meta in &state.metas {
            assert!(meta.name.starts_with(&"é".repeat(MAX_LAYER_NAME_BYTES / 2)));
            assert!(meta.name.len() <= MAX_LAYER_NAME_BYTES, "{} bytes", meta.name.len());
        }
        let mut bytes = encode(&[Some(state.clone())]).expect("a section");
        let back = decode(&bytes, 1).expect("it reads");
        assert_eq!(back[0].as_ref().expect("a stack").metas, state.metas);

        // The first name's length follows the count of bodies, the byte that
        // says there is a stack, the active layer, the count of layers and the
        // layer's id. A letter more is put in, so that all else would read.
        let at = 4 + 1 + 4 + 4 + 4;
        let length = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        assert_eq!(usize::from(length), state.metas[0].name.len());
        for more in 1..=2 {
            bytes[at..at + 2].copy_from_slice(&(length + more).to_le_bytes());
            bytes.insert(at + 2, b'a');
            assert_eq!(
                decode(&bytes, 1).is_ok(),
                usize::from(length + more) <= MAX_LAYER_NAME_BYTES,
                "{more} more"
            );
        }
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
