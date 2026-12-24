// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! What a finished frame is made of.

use crate::gfx::backdrop_spec::BackdropSpec;
use crate::gfx::draw_list::DrawList;

/// Something to draw over what came before.
pub enum Layer<'a> {
    /// A backdrop and its opacity.
    Backdrop(&'a BackdropSpec, f32),
    List(&'a DrawList),
    /// Blur a copy of all of that. The lists after it can show the copy.
    Glass,
}
