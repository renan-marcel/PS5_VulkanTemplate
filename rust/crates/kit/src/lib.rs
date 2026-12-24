// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! A kit for full-screen interfaces: motion, text, shapes, input and complete
//! designs, without a renderer.
//!
//! This is the kit of `PS5_VKHomebrewUI` in Rust. A design moves with the time
//! and the controller, and writes what it shows into a
//! [`DrawList`](gfx::draw_list::DrawList); another crate draws those lists. The
//! modules have the names and the contents of the C++ files they come from.
#![no_std]
// The original passes places, sizes and colors one by one, and its limits may cross.
#![allow(clippy::too_many_arguments, clippy::manual_clamp)]
// Drawing callbacks take a canvas, a place and a state, and a value may be in motion.
#![allow(clippy::type_complexity, clippy::misnamed_getters)]
// Rows, their places and their springs are walked with one index.
#![allow(clippy::needless_range_loop)]
// With the standard library, numbers have the methods of the math module.
#![cfg_attr(test, allow(unused_imports))]

extern crate alloc;

pub mod app;
pub mod audio;
pub mod concepts;
pub mod core;
pub mod demo;
pub mod gfx;
pub mod math;
pub mod ui;

/// Sorts by a function that tells whether one thing goes before another, and
/// leaves equal things in their order.
/// The same with a function that takes values.
pub(crate) fn order_values<T: Copy>(items: &mut [T], before: impl Fn(T, T) -> bool) {
    order(items, |a, b| before(*a, *b));
}

pub(crate) fn order<T>(items: &mut [T], before: impl Fn(&T, &T) -> bool) {
    use ::core::cmp::Ordering::{Equal, Greater, Less};
    items.sort_by(|a, b| {
        if before(a, b) {
            Less
        } else if before(b, a) {
            Greater
        } else {
            Equal
        }
    });
}
