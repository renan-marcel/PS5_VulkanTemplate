// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! What a backdrop or post overlay should paint (no GL here).

use crate::gfx::draw_list::Color;

/// What the fragment shader paints behind (or over) the draw list. Each mode
/// reads the four colours and the four parameters in its own way; see
/// docs/BACKDROPS.md for the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum BackdropMode {
    /// nothing is drawn
    #[default]
    None = 0,
    /// c0 top, c1 bottom, c2 highlight at (p0, p1) of strength p2
    Gradient = 1,
    /// slow domain-warped colour clouds: c0/c1 base, c2/c3 clouds
    Aurora = 2,
    /// synthwave floor and sun: c0 sky top, c1 horizon, c2 lines, c3 sun
    Grid = 3,
    /// star field with a nebula: c0/c1 space, c2/c3 nebula; p0,p1 camera
    Stars = 4,
    /// layered sine ribbons: c0/c1 base, c2/c3 ribbons
    Waves = 5,
    /// drifting soft discs: c0/c1 base, c2/c3 discs
    Bokeh = 6,
    /// CRT glass: c0 dark, c1 centre glow
    Phosphor = 7,
    /// warm paper with grain: c0/c1 paper, c2 light from the top-left
    Paper = 8,
    /// dot matrix with a travelling pulse: c0/c1 base, c2 dots
    Dots = 9,
    /// parallax ridges under a sky, a stand-in game world: c0 sky,
    Vista = 10,
    /// c1 horizon haze, c2 far ridge, c3 near ridge; p0 scroll speed
    /// Post overlays, blended over the finished frame:
    /// CRT lines and vignette: p0 line strength, p1 vignette
    Scanlines = 20,
    /// darkened corners: c0 tint, p0 strength
    Vignette = 21,
}

impl BackdropMode {
    /// Every value, in order.
    pub const ALL: [Self; 13] = [
        Self::None,
        Self::Gradient,
        Self::Aurora,
        Self::Grid,
        Self::Stars,
        Self::Waves,
        Self::Bokeh,
        Self::Phosphor,
        Self::Paper,
        Self::Dots,
        Self::Vista,
        Self::Scanlines,
        Self::Vignette,
    ];
}

#[derive(Clone, Copy)]
pub struct BackdropSpec {
    pub mode: BackdropMode,
    pub colors: [Color; 4],
    pub params: [f32; 4],
    /// seconds; freeze it to stop the motion
    pub time: f32,
}

impl BackdropSpec {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        mode: BackdropMode::None,
        colors: [Color::DEFAULT; 4],
        params: [0.0, 0.0, 0.0, 0.0],
        time: 0.0,
    };
}

impl Default for BackdropSpec {
    fn default() -> Self {
        Self::DEFAULT
    }
}
