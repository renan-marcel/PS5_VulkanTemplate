// SPDX-License-Identifier: GPL-3.0-or-later
use crate::input::Input;
use glam::{Mat4, Vec3};

const DEGREES_PER_SECOND: f32 = 90.0;

/// A camera that turns around the origin. The world's Y axis points down.
#[derive(Clone, Copy)]
pub struct Camera {
    pub position: Vec3,
    /// Degrees around each axis.
    pub rotation: Vec3,
    /// Vertical angle in degrees.
    pub angle: f32,
    pub near: f32,
    pub far: f32,
}

impl Camera {
    /// The left stick turns, and the right one moves closer or away.
    pub fn step(&mut self, input: &Input, seconds: f32) {
        let turn = Vec3::new(-input.left[1], input.left[0], 0.0);
        self.rotation += turn * DEGREES_PER_SECOND * seconds;
        let distance = self.position.z * (1.0 + input.right[1] * seconds);
        self.position.z = distance.clamp(-self.far / 2.0, -self.near * 2.0);
    }

    pub fn view(&self) -> Mat4 {
        let [x, y, z] = self.rotation.to_array().map(f32::to_radians);
        Mat4::from_translation(self.position)
            * Mat4::from_rotation_x(x)
            * Mat4::from_rotation_y(y)
            * Mat4::from_rotation_z(z)
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(self.angle.to_radians(), aspect, self.near, self.far)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticks_turn_and_zoom_within_limits() {
        let start = Camera {
            position: Vec3::new(0.0, 0.0, -4.0),
            rotation: Vec3::ZERO,
            angle: 50.0,
            near: 0.1,
            far: 64.0,
        };
        // The origin is in front of the camera, in the middle of the screen.
        let seen = start.projection(1.0) * start.view() * Vec3::ZERO.extend(1.0);
        assert!(seen.w > 3.9 && seen.x == 0.0 && seen.z / seen.w < 1.0);
        let mut camera = start;
        let mut input = Input {
            left: [1.0, 0.0],
            right: [0.0, 1.0],
            ..Input::default()
        };
        for _ in 0..600 {
            camera.step(&input, 0.02);
        }
        assert_eq!(camera.position.z, -32.0);
        assert!((camera.rotation.y - 1080.0).abs() < 1.0);
        input.right[1] = -1.0;
        for _ in 0..600 {
            camera.step(&input, 0.02);
        }
        assert_eq!(camera.position.z, -0.2);
    }
}
