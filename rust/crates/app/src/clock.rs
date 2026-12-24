// SPDX-License-Identifier: GPL-3.0-or-later
use core::f32::consts::TAU;
use glam::Vec2;

/// A turn that repeats forever.
pub struct Clock {
    /// From 0 to 1.
    turn: f32,
    /// Turns per second.
    speed: f32,
}

impl Clock {
    pub fn new(speed: f32) -> Self {
        Self { turn: 0.0, speed }
    }

    pub fn step(&mut self, seconds: f32) {
        self.turn += self.speed * seconds;
        if self.turn > 1.0 {
            self.turn -= 1.0;
        }
    }

    /// The angle in radians.
    pub fn angle(&self) -> f32 {
        self.turn * TAU
    }

    /// Cosine and sine, `ahead` radians later.
    pub fn circle(&self, ahead: f32) -> Vec2 {
        Vec2::from_angle(self.angle() + ahead)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_repeat() {
        let mut clock = Clock::new(0.25);
        clock.step(1.0);
        assert!((clock.circle(0.0) - Vec2::Y).length() < 1e-6);
        for _ in 0..4 {
            clock.step(1.0);
        }
        assert!((clock.circle(0.0) - Vec2::Y).length() < 1e-6);
    }
}
