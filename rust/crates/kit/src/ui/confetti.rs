// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Confetti celebration drawn over a finished game.

use crate::gfx::draw_list::{Color, DrawList};
use crate::math::Math;
use alloc::vec::Vec;
use core::f32::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConfettiShape {
    #[default]
    Strip,
    Dot,
    Star,
}

impl ConfettiShape {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Strip, Self::Dot, Self::Star];
}

#[derive(Clone, Copy, Default)]
pub struct ConfettiPiece {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    /// radians, radians/s
    pub angle: f32,
    pub spin: f32,
    /// tumble phase (fakes the paper turning over)
    pub flip: f32,
    pub flip_speed: f32,
    pub size: f32,
    pub age: f32,
    pub life: f32,
    pub color: Color,
    pub shape: ConfettiShape,
}

impl ConfettiPiece {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        x: 0.0,
        y: 0.0,
        vx: 0.0,
        vy: 0.0,
        angle: 0.0,
        spin: 0.0,
        flip: 0.0,
        flip_speed: 0.0,
        size: 0.0,
        age: 0.0,
        life: 0.0,
        color: Color::DEFAULT,
        shape: ConfettiShape::Strip,
    };
}

/// Paper strips, dots and stars thrown from both bottom corners, tumbling
/// under gravity and drag. Deterministic for a given seed (snapshots, tests).
#[derive(Clone)]
pub struct Confetti {
    pieces: Vec<ConfettiPiece>,
    state: u32,
}

impl Confetti {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        pieces: Vec::new(),
        state: 1,
    };
}

impl Default for Confetti {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Confetti {
    /// Fires both cannons; accent tints part of the palette. reduced keeps a
    /// gentle, sparse fall with no spin.
    pub fn burst(&mut self, accent: Color, seed: u32, reduced: bool) {
        self.state = if seed == 0 { 0x9e3779b9 } else { seed };
        let per_side = if reduced { 30 } else { 110 };
        for side in 0_i32..2 {
            let origin_x = if side == 0 { -20.0 } else { 1940.0 };
            let direction = if side == 0 { 1.0 } else { -1.0 };
            for _ in 0..per_side {
                let mut p = ConfettiPiece {
                    color: Color::new(0.0, 0.0, 0.0, 1.0),
                    ..ConfettiPiece::default()
                };
                p.x = origin_x + self.random(-10.0, 10.0);
                p.y = 1100.0 + self.random(-20.0, 20.0);
                // Aim up and inward, about 55-80 degrees above the horizon.
                let angle = self.random(45.0, 78.0) * PI / 180.0;
                let speed = if reduced {
                    self.random(700.0, 1100.0)
                } else {
                    self.random(1100.0, 2000.0)
                };
                p.vx = direction * angle.cos() * speed;
                p.vy = -angle.sin() * speed;
                p.angle = self.random(0.0, 2.0 * PI);
                p.spin = if reduced { 0.0 } else { self.random(-9.0, 9.0) };
                p.flip = self.random(0.0, 2.0 * PI);
                p.flip_speed = if reduced { 0.0 } else { self.random(5.0, 13.0) };
                p.size = self.random(9.0, 16.0);
                p.life = self.random(2.6, 3.6);
                let pick = self.random(0.0, 1.0);
                p.shape = if pick < 0.72 {
                    ConfettiShape::Strip
                } else if pick < 0.9 {
                    ConfettiShape::Dot
                } else {
                    ConfettiShape::Star
                };
                let index = self.random(0.0, 8.999) as i32;
                p.color = if index >= 7 {
                    accent
                } else {
                    Color::rgb(PALETTE[index as usize], 1.0)
                };
                self.pieces.push(p);
            }
        }
    }

    pub fn update(&mut self, dt: f32) {
        let damping = (-DRAG * dt).exp();
        for p in &mut self.pieces {
            p.vy += GRAVITY * dt;
            p.vx *= damping;
            p.vy *= damping;
            // A little sideways sway once the piece is drifting down.
            p.x += (p.vx + p.flip.sin() * 40.0) * dt;
            p.y += p.vy * dt;
            p.angle += p.spin * dt;
            p.flip += p.flip_speed * dt;
            p.age += dt;
        }
        self.pieces.retain(|p| !(p.age >= p.life || p.y > 1200.0));
    }

    pub fn draw(&self, list: &DrawList) {
        for p in &self.pieces {
            let remaining = p.life - p.age;
            let alpha = (remaining / 0.5).clamp(0.0, 1.0);
            // Paper turning over: the visible width swings and the face darkens.
            let turn = p.flip.cos();
            let shade = 0.72 + 0.28 * turn.abs();
            let c = Color::new(
                p.color.r * shade,
                p.color.g * shade,
                p.color.b * shade,
                p.color.a * alpha,
            );
            match p.shape {
                ConfettiShape::Strip => {
                    let half = p.size * (0.35 + 0.65 * turn.abs());
                    let dx = p.angle.cos() * half;
                    let dy = p.angle.sin() * half;
                    list.line(p.x - dx, p.y - dy, p.x + dx, p.y + dy, p.size * 0.55, c);
                }
                ConfettiShape::Dot => {
                    list.circle(p.x, p.y, p.size * 0.38 * (0.6 + 0.4 * turn.abs()), c);
                }
                ConfettiShape::Star => {
                    list.star(p.x, p.y, p.size * 0.75, c, 0.0);
                }
            }
        }
    }

    pub fn active(&self) -> bool {
        !self.pieces.is_empty()
    }

    pub fn size(&self) -> usize {
        self.pieces.len()
    }

    fn random(&mut self, low: f32, high: f32) -> f32 {
        // xorshift32: cheap, deterministic, good enough for scattering paper.
        self.state ^= self.state << 13;
        self.state ^= self.state >> 17;
        self.state ^= self.state << 5;
        low + (high - low) * (self.state & 0xffffff) as f32 / 16777215.0
    }
}

/// virtual px/s^2
const GRAVITY: f32 = 980.0;
/// 1/s, pulls pieces to terminal velocity
const DRAG: f32 = 1.6;
static PALETTE: [u32; 7] = [
    0xffd166, 0xef476f, 0x06d6a0, 0x118ab2, 0xf78c6b, 0xb388ff, 0xffffff,
];
