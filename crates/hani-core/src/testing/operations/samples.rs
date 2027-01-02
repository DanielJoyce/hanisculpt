// SPDX-License-Identifier: AGPL-3.0-only

//! The bodies the operations are measured on: three shapes, each made in code
//! and with its top face up, and three coats.

use std::sync::OnceLock;

use glam::{IVec3, Vec3};

use crate::brick::{INSIDE, OUTSIDE};
use crate::brush::{BrushDirection, Stamp};
use crate::paint::layers::Blend;
use crate::volume::Volume;

/// Millimetres a voxel: what the application begins with.
pub const VOXEL: f32 = 0.25;

/// Half of how wide a sample is, in voxels: the largest brush's ball and a
/// stroke of it lie within it.
const HALF: f32 = 136.0;

/// Half of how thick the block is, in voxels.
const BLOCK: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Smooth all over: the simplest there is.
    Ball,
    /// A block whose top is all bumps and hollows, 12 voxels from one to the
    /// next and 4 from the foot of one to its head: hollows for a film to pool
    /// in, and something for every action to change. A stroke goes at half
    /// their height, so that a plane there both fills and cuts.
    Bumpy,
    /// A plate 6 voxels thick, both of whose sides a brush reaches.
    Plate,
}

/// What is on a sample's surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coat {
    Bare,
    /// One layer, all over.
    Painted,
    /// Six layers over the upper half, which is the one a brush goes over,
    /// three of them films: what is put together and what has to be carried are
    /// at their most. The lower half is bare, for a film over it costs as much
    /// again to make ready and no brush of 48 voxels or less comes to it.
    Layered,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Ball, Shape::Bumpy, Shape::Plate];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Ball => "ball",
            Shape::Bumpy => "bumpy",
            Shape::Plate => "plate",
        }
    }

    /// The signed distance at `p`, in voxels from the sample's middle, near
    /// enough to a distance for a brush.
    fn distance(self, p: Vec3) -> f32 {
        let slab = |half: Vec3, p: Vec3| (p.abs() - half).max_element();
        match self {
            Shape::Ball => p.length() - HALF,
            Shape::Bumpy => {
                let turn = std::f32::consts::TAU / 12.0;
                let bump = 2.0 * (p.x * turn).sin() * (p.z * turn).sin();
                let up = bump * (p.y / BLOCK).max(0.0);
                slab(Vec3::new(HALF, BLOCK, HALF), p - Vec3::Y * up)
            }
            Shape::Plate => slab(Vec3::new(HALF, 3.0, HALF), p),
        }
    }

    /// How far up its top is, in voxels.
    fn top(self) -> f32 {
        match self {
            Shape::Ball => HALF,
            Shape::Bumpy => BLOCK,
            Shape::Plate => 3.0,
        }
    }

    /// The stamp `along` millimetres into a stroke over the top, going along X.
    pub fn stamp(self, along: f32) -> Stamp {
        let top = self.top() * VOXEL;
        let (at, normal) = match self {
            Shape::Ball => {
                let (across, up) = (along / top).sin_cos();
                (Vec3::new(across, up, 0.0) * top, Vec3::new(across, up, 0.0))
            }
            _ => (Vec3::new(along, top, 0.0), Vec3::Y),
        };
        let mut stamp = Stamp::new(at, normal, BrushDirection::Add);
        stamp.tangent = Vec3::new(normal.y, -normal.x, 0.0);
        stamp
    }

    fn made(self) -> Volume {
        let mut volume = Volume::new(VOXEL);
        let half = Vec3::new(HALF, self.top(), HALF) + 4.0;
        volume.edit_box(-half * VOXEL, half * VOXEL, move |p, _| {
            self.distance(p / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }
}

impl Coat {
    pub const ALL: [Coat; 3] = [Coat::Bare, Coat::Painted, Coat::Layered];

    pub fn name(self) -> &'static str {
        match self {
            Coat::Bare => "bare",
            Coat::Painted => "painted",
            Coat::Layered => "layered",
        }
    }

    fn laid(self, mut volume: Volume) -> Volume {
        let side = IVec3::splat(HALF as i32 + 8);
        let low = if self == Coat::Layered { side.with_y(0) } else { side };
        let over = |volume: &mut Volume, colour| volume.edit_paint(-low, side, |_, _, _, _| colour);
        if self != Coat::Bare {
            over(&mut volume, [200, 190, 170, 255]);
        }
        if self == Coat::Layered {
            for (name, blend, colour) in [
                ("Second", Blend::Normal, [180, 90, 60, 120]),
                ("Wash", Blend::Wash, [40, 30, 20, 255]),
                ("Glaze", Blend::Glaze, [150, 60, 30, 160]),
                ("Third", Blend::Normal, [90, 120, 60, 60]),
                ("Contrast", Blend::Contrast, [30, 40, 90, 200]),
            ] {
                volume.add_layer(name, blend).expect("room for a layer");
                over(&mut volume, colour);
            }
        }
        // What is drawn of the stack is put together, and nothing waits.
        volume.finish_films();
        volume.take_dirty(&mut Vec::new());
        volume
    }
}

/// A sample to do as one likes with: a copy, whose voxels are shared with the
/// one that is kept until they are written. So the first write of a brick
/// copies it, as the first of a stroke does for its undo.
pub fn sample(shape: Shape, coat: Coat) -> Volume {
    static KEPT: [[OnceLock<Volume>; 3]; 3] = [const { [const { OnceLock::new() }; 3] }; 3];
    let kept = KEPT[shape as usize][coat as usize].get_or_init(|| match coat {
        Coat::Bare => shape.made(),
        _ => coat.laid(sample(shape, Coat::Bare)),
    });
    let mut copy = kept.duplicated_to_go_on(true);
    copy.take_dirty(&mut Vec::new());
    copy
}
