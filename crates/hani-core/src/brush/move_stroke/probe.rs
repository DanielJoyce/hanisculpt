// SPDX-License-Identifier: AGPL-3.0-only

//! A measurement, thrown away before the pull request.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use super::super::compound::Shape;
use super::super::{BrushKind, BrushScratch, MirrorAxis};
use super::*;

static ON: AtomicBool = AtomicBool::new(false);
static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

#[inline]
pub fn add(which: usize, by: u64) {
    if ON.load(Relaxed) {
        COUNTS[which].fetch_add(by, Relaxed);
    }
}

thread_local! {
    static LAPS: RefCell<([f32; 3], usize, Instant)> = RefCell::new(([0.0; 3], 2, Instant::now()));
}

/// End what was going and begin `part`: 0 the survey, 1 the writing, 2 none.
pub fn lap(part: usize) {
    LAPS.with_borrow_mut(|(took, of, since)| {
        took[*of] += since.elapsed().as_secs_f32() * 1000.0;
        (*of, *since) = (part, Instant::now());
    });
}

fn body(masked: bool) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 150.0);
    if masked {
        for x in -150..=0_i32 {
            let share = (-x as f32 / 4.0).clamp(0.0, 1.0);
            for (y, z) in (-150..=150).flat_map(|y| (-155..=155).map(move |z| (y, z))) {
                let far = Vec3::new(x as f32, y as f32, z as f32).length();
                if (140.0..156.0).contains(&far) {
                    volume.mask_mut_unrecorded().write(IVec3::new(x, y, z), (share * 255.0) as u8);
                }
            }
        }
    }
    volume
}

fn symmetry(copies: &str) -> Symmetry {
    match copies {
        "radial 8" => Symmetry::OFF.with_radial(8, MirrorAxis::Y),
        "3 mirrors" => {
            MirrorAxis::ALL.iter().fold(Symmetry::OFF, |all, &axis| all.with_axis(axis, true))
        }
        _ => Symmetry::OFF,
    }
}

#[test]
#[ignore = "a measurement, not a test"]
fn where_a_warp_goes() {
    let began = Instant::now();
    for (copies, plateau, masked) in [
        ("one", 0.0, false),
        ("one", 0.95, false),
        ("one", 0.95, true),
        ("radial 8", 0.95, true),
        ("3 mirrors", 0.95, true),
        ("3 mirrors", 0.6, true),
    ] {
        let first = || body(masked);
        for counting in [false, true] {
            if counting && began.elapsed().as_secs() > 240 {
                break;
            }
            let mut volume = first();
            let mut scratch = BrushScratch::new();
            let mut stroke = MoveStroke::new();
            let brush =
                Brush { kind: BrushKind::Move, radius: 40.0, strength: 1.0, ..Brush::default() };
            let profile = Profile { shape: Shape::Smooth, plateau };
            let from = Vec3::new(-45.0, 0.0, 143.0);
            volume.begin_stroke();
            stroke.begin_shaped(
                scratch.settle(&mut volume),
                &brush,
                profile,
                from,
                symmetry(copies),
                Vec3::ZERO,
            );
            ON.store(counting, Relaxed);
            LAPS.with_borrow_mut(|laps| *laps = ([0.0; 3], 2, Instant::now()));
            COUNTS.iter().for_each(|count| count.store(0, Relaxed));
            let mut worst = 0.0_f32;
            for event in 1..=6 {
                let one = Instant::now();
                stroke.drag_to(
                    scratch.settle(&mut volume),
                    from + Vec3::X * 15.0 * event as f32,
                    1.0,
                );
                worst = worst.max(one.elapsed().as_secs_f32() * 1000.0);
            }
            lap(2);
            ON.store(false, Relaxed);
            let took = LAPS.with_borrow(|laps| laps.0);
            let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
            let count: Vec<u64> = COUNTS.iter().map(|count| count.load(Relaxed) / 6).collect();
            if counting {
                println!(
                    "    an event: voxels {} of one share, {} mixed; traces {}, {:.1} steps each; boxes {}, {:.1} steps each",
                    count[4],
                    count[5],
                    count[0],
                    count[1] as f32 / count[0].max(1) as f32,
                    count[2],
                    count[3] as f32 / count[2].max(1) as f32
                );
            } else {
                println!(
                    "{copies}, flat {plateau}, masked {masked}: an event {:.1} ms (survey {:.1}, writing {:.1}), worst {worst:.1}; step {:.2}; load {}",
                    (took[0] + took[1]) / 6.0,
                    took[0] / 6.0,
                    took[1] / 6.0,
                    stroke.longest_step(),
                    load.split(' ').next().unwrap_or_default()
                );
            }
            stroke.end(scratch.settle(&mut volume));
            volume.end_stroke();
        }
    }
}

/// The map kept whole over a box: of each voxel where it was at the lock, and
/// the share the mask leaves it.
struct Map {
    lo: IVec3,
    /// Nodes along each axis, and how many voxels apart they are.
    size: IVec3,
    apart: i32,
    held: Vec<(Vec3, f32)>,
}

impl Map {
    fn index(&self, at: IVec3) -> usize {
        let at = at.clamp(IVec3::ZERO, self.size - 1);
        (at.x + (at.y + at.z * self.size.y) * self.size.x) as usize
    }

    fn corners(&self, at: Vec3) -> ([usize; 8], [f32; 8]) {
        let at = (at - self.lo.as_vec3()) / self.apart as f32;
        let low = at.floor();
        let (part, low) = (at - low, low.as_ivec3());
        let corner = |index: i32| IVec3::new(index & 1, index >> 1 & 1, index >> 2);
        let share = |index: i32| {
            let by = corner(index).as_vec3();
            (by * part + (1.0 - by) * (1.0 - part)).to_array().iter().product()
        };
        (
            std::array::from_fn(|index| self.index(low + corner(index as i32))),
            std::array::from_fn(|index| share(index as i32)),
        )
    }

    /// How far what is at `at` has come, read between the voxels.
    fn source(&self, at: Vec3) -> Vec3 {
        let (places, shares) = self.corners(at);
        let read = |index: usize| self.held[places[index]].0 * shares[index];
        (0..8).map(read).sum()
    }
}

/// What a map carried from step to step costs, and how near it is to the way
/// traced from the lock.
#[test]
#[ignore = "a measurement, not a test"]
fn what_a_carried_map_costs() {
    use rayon::prelude::*;
    let threads = rayon::current_num_threads();
    for (mirrored, plateau, feather) in [
        (false, 0.0, None),
        (false, 0.95, None),
        (false, 0.95, Some(4.0)),
        (false, 0.95, Some(1.0)),
        (false, 0.6, Some(4.0)),
        (true, 0.95, Some(4.0)),
    ] {
        let masked = feather.is_some();
        let feather = feather.unwrap_or(1.0_f32);
        let profile = Profile { shape: Shape::Smooth, plateau };
        let step = max_drag(profile, 40.0, 1.0) * if masked { 0.5 } else { 1.0 };
        let reach = Reach {
            radius: 40.0,
            step,
            slope: profile.slope(),
            steepest: profile.max_slope(1.0 / 40.0) / 40.0,
        };
        let from = Vec3::new(-45.0, 0.0, 143.0);
        let count = (90.0 / step).round() as usize;
        let one: Vec<Vec3> = (0..=count).map(|at| from + Vec3::X * (step * at as f32)).collect();
        let mut ways = vec![one.clone()];
        if mirrored {
            ways.push(one.iter().map(|at| *at * Vec3::new(-1.0, 1.0, 1.0)).collect());
        }
        let (lo, hi) = (IVec3::new(-90, -44, 98), IVec3::new(90, 44, 188));
        let size = hi - lo + 1;
        let places: Vec<IVec3> = (0..size.element_product())
            .map(|at| lo + IVec3::new(at % size.x, at / size.x % size.y, at / size.x / size.y))
            .collect();
        // The mask of `body`, on the lattice as there.
        let of_lattice = |x: f32| {
            if masked {
                1.0 - ((-x / feather).clamp(0.0, 1.0) * 255.0).floor() / 255.0
            } else {
                1.0
            }
        };
        let mask = |at: Vec3| {
            let low = at.x.floor();
            of_lattice(low) + (of_lattice(low + 1.0) - of_lattice(low)) * (at.x - low)
        };
        // The way of every step at once, the least share by going up it.
        let whole = Course { ways: ways.clone(), reach };
        let near_the_surface = |at: Vec3| (at.length() - 150.0).abs() < 1.0;
        let sampled: Vec<(IVec3, Vec3)> = places
            .par_iter()
            .filter(|at| (at.x + 3 * at.y + 5 * at.z) % 7 == 0)
            .filter_map(|&voxel| {
                let at = voxel.as_vec3();
                let last = whole.reached(at, 1)?;
                let mut share = 0.0;
                if masked {
                    for tried in 0..=512 {
                        share = tried as f32 / 512.0;
                        if mask(whole.back(at, share, last)) <= share {
                            break;
                        }
                    }
                } else {
                    share = 1.0;
                }
                let from = whole.back(at, share, last);
                near_the_surface(from).then_some((voxel, from))
            })
            .collect();
        for (apart, long) in [(1, 15.0_f32), (2, 15.0)] {
            let size = (hi - lo) / apart + 1;
            let places: Vec<IVec3> = (0..size.element_product())
                .map(|at| IVec3::new(at % size.x, at / size.x % size.y, at / size.x / size.y))
                .collect();
            let place = |node: IVec3| (lo + node * apart).as_vec3();
            let each = ((long / step).round() as usize).max(1);
            let held = places.iter().map(|&at| (place(at), mask(place(at)))).collect();
            let mut map = Map { lo, size, apart, held };
            // What the drag began with, whole, to be read through the map.
            let whole_size = hi - lo + 1;
            let whole_at = |at: IVec3| {
                let at = (at - lo).clamp(IVec3::ZERO, whole_size - 1);
                (at.x + (at.y + at.z * whole_size.y) * whole_size.x) as usize
            };
            let start: Vec<(f32, u8)> = (0..whole_size.element_product())
                .map(|at| {
                    let at = lo
                        + IVec3::new(
                            at % whole_size.x,
                            at / whole_size.x % whole_size.y,
                            at / whole_size.x / whole_size.y,
                        );
                    let at = at.as_vec3();
                    ((at.length() - 150.0).clamp(-3.0, 3.0), (mask(at) * 255.0) as u8)
                })
                .collect();
            let read = |at: Vec3| {
                let low = at.floor();
                let (part, low) = (at - low, low.as_ivec3());
                (0..8).fold((0.0, 0.0), |sum: (f32, f32), index| {
                    let corner = IVec3::new(index & 1, index >> 1 & 1, index >> 2);
                    let by = corner.as_vec3();
                    let share: f32 =
                        (by * part + (1.0 - by) * (1.0 - part)).to_array().iter().product();
                    let held = start[whole_at(low + corner)];
                    (sum.0 + held.0 * share, sum.1 + f32::from(held.1) * share)
                })
            };
            let blocks: Vec<IVec3> = places
                .iter()
                .copied()
                .filter(|at| at.x % 4 == 0 && at.y % 4 == 0 && at.z % 4 == 0)
                .collect();
            let began = Instant::now();
            let (mut passes, mut written, mut mapping, mut copied) = (0, 0, 0.0, 0.0);
            for first in (0..count).step_by(each) {
                let lap = Instant::now();
                let last = (first + each).min(count);
                let ways: Vec<Vec<Vec3>> =
                    ways.iter().map(|way| way[first..=last].to_vec()).collect();
                let part = Course { ways, reach };
                let one = |node: IVec3| {
                    let at = place(node);
                    let Some(last) = part.reached(at, 1) else { return map.held[map.index(node)] };
                    let mut share = map.held[map.index(node)].1;
                    let mut source = map.source(part.back(at, share, last));
                    if masked {
                        for _ in 0..3 {
                            let now = mask(source);
                            if (now - share).abs() < 0.002 {
                                break;
                            }
                            share = now;
                            source = map.source(part.back(at, share, last));
                        }
                    }
                    (source, mask(source))
                };
                let wide = (4 * apart) as f32;
                let new: Vec<(IVec3, bool, [(Vec3, f32); 64])> = blocks
                    .par_iter()
                    .filter_map(|&block| {
                        let low = place(block);
                        let near = part
                            .ways
                            .iter()
                            .flatten()
                            .any(|at| at.clamp(low, low + wide).distance(*at) < 40.0);
                        if !near {
                            return None;
                        }
                        let ends: [(Vec3, f32); 8] = std::array::from_fn(|index| {
                            let index = index as i32;
                            one((block + 4 * IVec3::new(index & 1, index >> 1 & 1, index >> 2))
                                .min(size - 1))
                        });
                        let depth = ends.map(|end| end.0.length() - 150.0);
                        let (least, most) = (
                            depth.iter().copied().fold(f32::MAX, f32::min),
                            depth.iter().copied().fold(f32::MIN, f32::max),
                        );
                        let slack = (most - least) * 0.5 + 0.5;
                        let banded = least < 3.0 + slack && most > -3.0 - slack;
                        let held = std::array::from_fn(|index| {
                            let index = index as i32;
                            let by = IVec3::new(index & 3, index >> 2 & 3, index >> 4);
                            if banded {
                                return one((block + by).min(size - 1));
                            }
                            let part = by.as_vec3() / 4.0;
                            (0..8).fold((Vec3::ZERO, 0.0), |sum, end| {
                                let to = IVec3::new(end & 1, end >> 1 & 1, end >> 2).as_vec3();
                                let share: f32 = (to * part + (1.0 - to) * (1.0 - part))
                                    .to_array()
                                    .iter()
                                    .product();
                                let end = ends[end as usize];
                                (sum.0 + end.0 * share, sum.1 + end.1 * share)
                            })
                        });
                        Some((block, banded, held))
                    })
                    .collect();
                passes += 1;
                let copying = Instant::now();
                for (block, _, held) in &new {
                    for (index, held) in held.iter().enumerate() {
                        let index = index as i32;
                        let node = *block + IVec3::new(index & 3, index >> 2 & 3, index >> 4);
                        if node.cmplt(size).all() {
                            let index = map.index(node);
                            map.held[index] = *held;
                        }
                    }
                }
                copied += copying.elapsed().as_secs_f32() * 1000.0;
                mapping += lap.elapsed().as_secs_f32() * 1000.0;
                // The field and the mask read once each through the map.
                let banded: Vec<IVec3> = new.iter().filter(|new| new.1).map(|new| new.0).collect();
                written += banded
                    .par_iter()
                    .map(|&block| {
                        let from = lo + block * apart;
                        let voxels = 4 * apart;
                        let mut kept = Vec::with_capacity((voxels * voxels * voxels) as usize);
                        for index in 0..voxels * voxels * voxels {
                            let by = IVec3::new(
                                index % voxels,
                                index / voxels % voxels,
                                index / voxels / voxels,
                            );
                            let source = if apart == 1 {
                                map.held[map.index(block + by)].0
                            } else {
                                map.source((from + by).as_vec3())
                            };
                            kept.push(read(source));
                        }
                        std::hint::black_box(kept).len()
                    })
                    .sum::<usize>();
            }
            let took = began.elapsed().as_secs_f32() * 1000.0;
            let mut off: Vec<f32> = sampled
                .iter()
                .map(|(voxel, from)| (map.source(voxel.as_vec3()).length() - from.length()).abs())
                .collect();
            off.sort_by(f32::total_cmp);
            let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
            println!(
                "mirrored {mirrored}, flat {plateau}, masked {masked} feather {feather}, nodes {apart} apart, a pass {long} voxels: {:.1} ms an event of 15 voxels ({:.1} the map, {:.1} of that copying it back on one thread), {} written; off by {:.3} at the mean, {:.3} for 99 in 100, {:.2} at worst of {}; {passes} passes, {threads} threads, load {}",
                took / 6.0,
                mapping / 6.0,
                copied / 6.0,
                written / 6,
                off.iter().sum::<f32>() / off.len() as f32,
                off[off.len() * 99 / 100],
                off[off.len() - 1],
                off.len(),
                load.split(' ').next().unwrap_or_default()
            );
        }
    }
}
