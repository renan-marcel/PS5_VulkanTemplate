// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Easing curves and springs for UI motion.

use crate::math::Math;
use core::f32::consts::PI;

pub fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Where t sits between a and b, clamped to 0..1.
pub fn inverse_lerp(a: f32, b: f32, t: f32) -> f32 {
    if a == b {
        0.0
    } else {
        clamp01((t - a) / (b - a))
    }
}

pub fn smoothstep(mut t: f32) -> f32 {
    t = clamp01(t);
    t * t * (3.0 - 2.0 * t)
}

/// The default "arrive": fast start, gentle stop.
pub fn cubic_out(mut t: f32) -> f32 {
    t = clamp01(t);
    let u = 1.0 - t;
    1.0 - u * u * u
}

/// Things that leave: slow start, fast exit.
pub fn cubic_in(mut t: f32) -> f32 {
    t = clamp01(t);
    t * t * t
}

/// Moves that stay on screen from start to end.
pub fn cubic_in_out(mut t: f32) -> f32 {
    t = clamp01(t);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powf(3.0) * 0.5
    }
}

/// A sharper arrive for large moves (screen transitions, drawers).
pub fn quint_out(mut t: f32) -> f32 {
    t = clamp01(t);
    let u = 1.0 - t;
    1.0 - u * u * u * u * u
}

pub fn expo_out(mut t: f32) -> f32 {
    t = clamp01(t);
    if t >= 1.0 {
        1.0
    } else {
        1.0 - 2.0_f32.powf(-10.0 * t)
    }
}

/// Overshoots slightly before settling (card pops, star bursts).
pub fn back_out(mut t: f32) -> f32 {
    t = clamp01(t);
    const C1: f32 = 1.70158;
    const C3: f32 = C1 + 1.0;
    let u = t - 1.0;
    1.0 + C3 * u * u * u + C1 * u * u
}

/// Rings past the target a few times (badges, celebratory pops). Use rarely.
pub fn elastic_out(mut t: f32) -> f32 {
    t = clamp01(t);
    if t <= 0.0 || t >= 1.0 {
        return t;
    }
    const C4: f32 = 2.0943952; // 2 pi / 3
    2.0_f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * C4).sin() + 1.0
}

/// 0 -> 1 -> 0 over t in 0..1 (a press, a flash).
pub fn ping(mut t: f32) -> f32 {
    t = clamp01(t);
    (t * PI).sin()
}

/// The eased progress of item `index` in a staggered entrance that started
/// `elapsed` seconds ago: each item starts `step` seconds after the one before.
pub fn stagger(elapsed: f32, index: i32, step: f32, duration: f32) -> f32 {
    cubic_out((elapsed - index as f32 * step) / duration)
}

/// Critically damped spring toward a target; frame-rate independent. The
/// workhorse of the kit: set target, call update every frame, draw value.
#[derive(Clone, Copy, Default)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl Spring {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        value: 0.0,
        velocity: 0.0,
        target: 0.0,
    };

    pub fn snap(&mut self, v: f32) {
        self.target = v;
        self.value = v;
        self.velocity = 0.0;
    }

    /// omega ~ responsiveness (rad/s): 20 snappy, 12 default, 6 soft.
    pub fn update(&mut self, dt: f32, omega: f32) {
        // Exact solution of the critically damped oscillator over dt.
        let x = self.value - self.target;
        let e = (-omega * dt).exp();
        let next_x = (x + (self.velocity + omega * x) * dt) * e;
        self.velocity = (self.velocity - omega * (self.velocity + omega * x) * dt) * e;
        self.value = self.target + next_x;
        // The rest test scales with the value: float noise on a position of
        // several hundred pixels is larger than any fixed threshold.
        let rest = 0.0001 * self.target.abs().max(1.0);
        if (self.value - self.target).abs() < rest && self.velocity.abs() < rest * 10.0 {
            self.snap(self.target);
        }
    }

    pub fn settled(&self) -> bool {
        self.value == self.target && self.velocity == 0.0
    }
}

/// Underdamped spring: overshoots and settles. For playful pops and for
/// anything the player flicks. damping 1 is critical, 0.5 is lively.
#[derive(Clone, Copy, Default)]
pub struct Bounce {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl Bounce {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        value: 0.0,
        velocity: 0.0,
        target: 0.0,
    };

    pub fn snap(&mut self, v: f32) {
        self.target = v;
        self.value = v;
        self.velocity = 0.0;
    }

    pub fn kick(&mut self, impulse: f32) {
        self.velocity += impulse;
    }

    pub fn update(&mut self, dt: f32, omega: f32, damping: f32) {
        // Semi-implicit Euler in small steps keeps it stable on long frames.
        let steps = ((dt / 0.004).ceil() as i32).max(1);
        let h = dt / steps as f32;
        for _ in 0..steps {
            let acceleration =
                -omega * omega * (self.value - self.target) - 2.0 * damping * omega * self.velocity;
            self.velocity += acceleration * h;
            self.value += self.velocity * h;
        }
        // The rest test scales with the value: float noise on a position of
        // several hundred pixels is larger than any fixed threshold.
        let rest = 0.0001 * self.target.abs().max(1.0);
        if (self.value - self.target).abs() < rest && self.velocity.abs() < rest * 10.0 {
            self.snap(self.target);
        }
    }
}

/// A one-shot timeline value: 0 -> 1 over duration seconds.
#[derive(Clone, Copy)]
pub struct Timer {
    pub elapsed: f32,
    pub duration: f32,
    pub running: bool,
}

impl Timer {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        elapsed: 0.0,
        duration: 0.25,
        running: false,
    };
}

impl Default for Timer {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Timer {
    pub fn start(&mut self, seconds: f32) {
        self.elapsed = 0.0;
        self.duration = seconds;
        self.running = true;
    }

    pub fn update(&mut self, dt: f32) {
        if !self.running {
            return;
        }
        self.elapsed += dt;
        if self.elapsed >= self.duration {
            self.elapsed = self.duration;
            self.running = false;
        }
    }

    pub fn progress(&self) -> f32 {
        if self.duration > 0.0 {
            clamp01(self.elapsed / self.duration)
        } else {
            1.0
        }
    }
}
