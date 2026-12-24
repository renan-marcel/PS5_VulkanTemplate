// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Reusable motion helpers built on the springs in core/tween.rs.

use crate::core::tween::Spring;
use crate::gfx::draw_list::{Color, Rect};
use crate::math::Math;
use core::f32::consts::TAU;

/// A rectangle that glides to wherever the focus is: the moving highlight
/// behind a list row, the ring around a card. Snap it when a screen opens,
/// then set target every frame.
#[derive(Clone, Copy, Default)]
pub struct SpringRect {
    pub x: Spring,
    pub y: Spring,
    pub w: Spring,
    pub h: Spring,
}

impl SpringRect {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        x: Spring::DEFAULT,
        y: Spring::DEFAULT,
        w: Spring::DEFAULT,
        h: Spring::DEFAULT,
    };

    pub fn snap(&mut self, r: Rect) {
        self.x.snap(r.x);
        self.y.snap(r.y);
        self.w.snap(r.w);
        self.h.snap(r.h);
    }

    pub fn target(&mut self, r: Rect) {
        self.x.target = r.x;
        self.y.target = r.y;
        self.w.target = r.w;
        self.h.target = r.h;
    }

    pub fn update(&mut self, dt: f32, omega: f32) {
        self.x.update(dt, omega);
        self.y.update(dt, omega);
        self.w.update(dt, omega);
        self.h.update(dt, omega);
    }

    pub fn value(&self) -> Rect {
        Rect::new(self.x.value, self.y.value, self.w.value, self.h.value)
    }
}

/// A colour that eases toward a target: backdrops and accents that follow
/// the focused item instead of snapping to it.
#[derive(Clone, Copy, Default)]
pub struct SpringColor {
    pub r: Spring,
    pub g: Spring,
    pub b: Spring,
}

impl SpringColor {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        r: Spring::DEFAULT,
        g: Spring::DEFAULT,
        b: Spring::DEFAULT,
    };

    pub fn snap(&mut self, c: Color) {
        self.r.snap(c.r);
        self.g.snap(c.g);
        self.b.snap(c.b);
    }

    pub fn target(&mut self, c: Color) {
        self.r.target = c.r;
        self.g.target = c.g;
        self.b.target = c.b;
    }

    pub fn update(&mut self, dt: f32, omega: f32) {
        self.r.update(dt, omega);
        self.g.update(dt, omega);
        self.b.update(dt, omega);
    }

    pub fn value(&self, alpha: f32) -> Color {
        Color::new(self.r.value, self.g.value, self.b.value, alpha)
    }
}

/// Scroll position that follows the focus: call reveal() with the focused
/// item's span and the view's size; draw content shifted by -offset().
#[derive(Clone, Copy, Default)]
pub struct Scroller {
    pub position: Spring,
}

impl Scroller {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        position: Spring::DEFAULT,
    };

    /// Keeps [start, end) inside the view with `margin` to spare, moving the
    /// least distance needed. limit is the content size (0 = unbounded).
    pub fn reveal(&mut self, start: f32, end: f32, view: f32, margin: f32, limit: f32) {
        let mut wanted = self.position.target;
        if start - margin < wanted {
            wanted = start - margin;
        }
        if end + margin > wanted + view {
            wanted = end + margin - view;
        }
        if limit > 0.0 {
            wanted = wanted.min((limit - view).max(0.0));
        }
        self.position.target = wanted.max(0.0);
    }

    pub fn update(&mut self, dt: f32, omega: f32) {
        self.position.update(dt, omega);
    }

    pub fn offset(&self) -> f32 {
        self.position.value
    }
}

/// A value that flashes to 1 and decays: press feedback, error shakes,
/// "something happened here" glints.
#[derive(Clone, Copy, Default)]
pub struct Pulse {
    pub value: f32,
}

impl Pulse {
    /// The values it starts with.
    pub const DEFAULT: Self = Self { value: 0.0 };

    pub fn trigger(&mut self, strength: f32) {
        self.value = strength;
    }

    /// rate ~ how fast it fades (1/s): 6 slow, 12 quick.
    pub fn update(&mut self, dt: f32, rate: f32) {
        self.value *= (-rate * dt).exp();
        if self.value < 0.001 {
            self.value = 0.0;
        }
    }
}

/// Horizontal offset of a decaying shake (refused input): x += shake(pulse, t).
pub fn shake(pulse: f32, time: f32, amplitude: f32, hz: f32) -> f32 {
    (time * hz * TAU).sin() * amplitude * pulse
}

/// A slow breathing value in 0..1 (idle glows, "press to continue").
pub fn breathe(time: f32, period: f32) -> f32 {
    0.5 - 0.5 * (time * TAU / period).cos()
}

/// Stereo position for a sound made at virtual x (0..1920): subtle on purpose.
pub fn pan_for_x(x: f32) -> f32 {
    ((x - 960.0) / 960.0).clamp(-1.0, 1.0) * 0.55
}
