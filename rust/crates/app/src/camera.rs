// SPDX-License-Identifier: GPL-3.0-or-later
use crate::input::Input;
use glam::{Mat4, Vec2, Vec3, Vec4};

const DEGREES_PER_SECOND: f32 = 90.0;

/// The world's Y axis points down, unless `flip` is set.
#[derive(Clone, Copy)]
pub struct Camera {
    pub position: Vec3,
    /// Degrees around each axis.
    pub rotation: Vec3,
    /// Vertical angle in degrees.
    pub angle: f32,
    pub near: f32,
    pub far: f32,
    /// The Y axis points up.
    pub flip: bool,
    /// Units per second of a camera that walks. The others turn around the
    /// origin.
    pub walk: Option<f32>,
}

impl Camera {
    /// Where most samples start from.
    pub const ORBIT: Self = Self {
        position: Vec3::ZERO,
        rotation: Vec3::ZERO,
        angle: 60.0,
        near: 0.1,
        far: 256.0,
        flip: false,
        walk: None,
    };

    /// Around the origin, the left stick turns, and the right one moves closer
    /// or away. While walking, the left stick moves and the right one looks.
    pub fn step(&mut self, input: &Input, seconds: f32) {
        if let Some(speed) = self.walk {
            let look = Vec3::new(-input.right[1], input.right[0], 0.0);
            self.rotation += look * DEGREES_PER_SECOND * seconds;
            self.rotation.x = self.rotation.x.clamp(-89.0, 89.0);
            let x = Vec2::from_angle(self.rotation.x.to_radians());
            let y = Vec2::from_angle(self.rotation.y.to_radians());
            let front = Vec3::new(-x.x * y.y, x.y, x.x * y.x);
            let side = front.cross(Vec3::Y).normalize_or_zero();
            let way = side * input.left[0] - front * input.left[1];
            self.position += way * speed * seconds;
            return;
        }
        let turn = Vec3::new(-input.left[1], input.left[0], 0.0);
        self.rotation += turn * DEGREES_PER_SECOND * seconds;
        let distance = self.position.z * (1.0 + input.right[1] * seconds);
        self.position.z = distance.clamp(-self.far / 2.0, -self.near * 2.0);
    }

    pub fn view(&self) -> Mat4 {
        let [x, y, z] = self.rotation.to_array().map(f32::to_radians);
        let sign = if self.flip { -1.0 } else { 1.0 };
        let position = self.position * Vec3::new(1.0, sign, 1.0);
        let place = Mat4::from_translation(position);
        let turn =
            Mat4::from_rotation_x(x * sign) * Mat4::from_rotation_y(y) * Mat4::from_rotation_z(z);
        match self.walk {
            Some(_) => turn * place,
            None => place * turn,
        }
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        let mut out = Mat4::perspective_rh(self.angle.to_radians(), aspect, self.near, self.far);
        if self.flip {
            out.y_axis.y = -out.y_axis.y;
        }
        out
    }

    /// Where the camera is in the world.
    pub fn eye(&self) -> Vec3 {
        self.view().inverse().w_axis.truncate()
    }

    /// The position as the original samples give it to their shaders.
    pub fn seen_from(&self) -> Vec4 {
        (self.position * Vec3::new(-1.0, 1.0, -1.0)).extend(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticks_turn_and_zoom_within_limits() {
        let start = Camera {
            position: Vec3::new(0.0, 0.0, -4.0),
            far: 64.0,
            ..Camera::ORBIT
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

    #[test]
    fn the_eye_is_where_nothing_is_far() {
        let camera = Camera {
            position: Vec3::new(1.0, 2.0, -4.0),
            rotation: Vec3::new(20.0, 130.0, 0.0),
            ..Camera::ORBIT
        };
        let seen = camera.view() * camera.eye().extend(1.0);
        assert!(seen.truncate().length() < 1e-5);
    }

    #[test]
    fn walking_moves_the_origin() {
        let mut camera = Camera {
            position: Vec3::new(0.0, 0.0, -4.0),
            walk: Some(2.0),
            ..Camera::ORBIT
        };
        let forward = Input {
            left: [0.0, -1.0],
            ..Input::default()
        };
        camera.step(&forward, 1.0);
        assert!((camera.view() * Vec4::W - Vec4::new(0.0, 0.0, -2.0, 1.0)).length() < 1e-5);
        // Looking right moves the origin to the left.
        let look = Input {
            right: [1.0, 0.0],
            ..Input::default()
        };
        camera.step(&look, 0.1);
        assert!((camera.view() * Vec4::W).x < -0.1);
    }

    #[test]
    fn flipped_cameras_show_up_above() {
        let camera = Camera {
            position: Vec3::new(0.0, 0.0, -4.0),
            flip: true,
            ..Camera::ORBIT
        };
        let up = camera.projection(1.0) * camera.view() * Vec3::Y.extend(1.0);
        // The screen's Y axis points down.
        assert!(up.y < 0.0);
    }
}
