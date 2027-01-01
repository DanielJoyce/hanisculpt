// SPDX-License-Identifier: AGPL-3.0-only

//! Cutting a body.
//!
//! Five ways, written at five times, that sat side by side in the crate's
//! root until 2026-12-15: by a plane ([`clip`]), by a cutter drawn on the
//! screen that need not be convex ([`sweep`]), by a disc ([`sever`], the ring
//! cut), into its loose parts ([`split`]), and into two that fit back
//! together ([`part`]). They are together so that the next cut is written
//! with the other five in view. What the last
//! three share, one body replaced by several, is [`apart`]. The crumbs a cut
//! leaves are taken off with it, by every one that makes them (`crumbs`).

pub mod apart;
pub mod clip;
pub(crate) mod crumbs;
pub mod part;
pub mod sever;
pub mod split;
pub mod sweep;
