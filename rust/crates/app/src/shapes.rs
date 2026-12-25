// SPDX-License-Identifier: GPL-3.0-or-later
//! Simple solids for the scenes that need no files. Y points up, lengths are
//! meters, and triangles turn left when seen from outside, as in glTF.
use crate::model::{Model, Part, Vertex};
use alloc::vec::Vec;
use core::f32::consts::{PI, TAU};
use glam::{Mat3, Mat4, Vec2, Vec3};

fn vertex(position: Vec3, normal: Vec3, place: Vec2, color: Vec3, tangent: Vec3) -> Vertex {
    let mut out = [0.0; 14];
    let values = [position, normal].into_iter().flat_map(|v| v.to_array());
    let values = values
        .chain(place.to_array())
        .chain(color.to_array())
        .chain(tangent.to_array());
    for (number, value) in out.iter_mut().zip(values) {
        *number = value;
    }
    out
}

impl Model {
    /// A scene without anything in it.
    pub fn empty() -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            parts: Vec::new(),
            pictures: Vec::new(),
            bones: Vec::new(),
            rig: None,
        }
    }

    /// A flat rectangle. `right` and `up` go from its middle to its edges, and
    /// the texture coordinates are meters from the middle.
    pub fn sheet(&mut self, middle: Vec3, right: Vec3, up: Vec3, color: Vec3) {
        let first = self.vertices.len() as u32;
        let normal = right.cross(up).normalize_or_zero();
        let (wide, high) = (right.length(), up.length());
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            self.vertices.push(vertex(
                middle + right * x + up * y,
                normal,
                Vec2::new(x * wide, -y * high),
                color,
                right.normalize_or_zero(),
            ));
        }
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
    }

    /// Seen from its front, the corners turn left.
    pub fn triangle(&mut self, corners: [Vec3; 3], color: Vec3) {
        let first = self.vertices.len() as u32;
        let [right, up] = [corners[1] - corners[0], corners[2] - corners[0]];
        let normal = right.cross(up).normalize_or_zero();
        let right = right.normalize_or_zero();
        for corner in corners {
            let away = corner - corners[0];
            let place = Vec2::new(away.dot(right), -away.dot(normal.cross(right)));
            self.vertices
                .push(vertex(corner, normal, place, color, right));
        }
        self.indices.extend([first, first + 1, first + 2]);
    }

    /// A box, given its middle and the way to its edges.
    pub fn cuboid(&mut self, middle: Vec3, half: Vec3, color: Vec3) {
        let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| axis * half);
        for at in 0..3 {
            let (out, right, up) = (axes[at], axes[(at + 1) % 3], axes[(at + 2) % 3]);
            self.sheet(middle + out, right, up, color);
            self.sheet(middle - out, up, right, color);
        }
    }

    /// Rows of points that turn around the Y axis. Each gives a radius, a height
    /// and the normal's part outwards and up.
    fn lathe(&mut self, middle: Vec3, rows: &[[f32; 4]], sides: u32, color: Vec3) {
        let first = self.vertices.len() as u32;
        for &[radius, height, out, up] in rows {
            for side in 0..=sides {
                let turn = Vec2::from_angle(side as f32 / sides as f32 * TAU);
                let away = Vec3::new(turn.y, 0.0, turn.x);
                self.vertices.push(vertex(
                    middle + away * radius + Vec3::Y * height,
                    (away * out + Vec3::Y * up).normalize_or_zero(),
                    Vec2::new(side as f32 / sides as f32 * TAU * radius, -height),
                    color,
                    Vec3::new(turn.x, 0.0, -turn.y),
                ));
            }
        }
        for row in 0..rows.len() as u32 - 1 {
            for side in 0..sides {
                let below = first + row * (sides + 1) + side;
                let above = below + sides + 1;
                self.indices
                    .extend([below, below + 1, above + 1, below, above + 1, above]);
            }
        }
    }

    /// A round column that stands on `base`, with its top.
    pub fn column(&mut self, base: Vec3, radius: f32, height: f32, sides: u32, color: Vec3) {
        let rows = [[radius, 0.0, 1.0, 0.0], [radius, height, 1.0, 0.0]];
        self.lathe(base, &rows, sides, color);
        let rows = [[radius, height, 0.0, 1.0], [0.0, height, 0.0, 1.0]];
        self.lathe(base, &rows, sides, color);
    }

    /// A closed line of points, each a radius and a height, that turns around the
    /// Y axis. Its normals are smooth.
    pub fn turned(&mut self, base: Vec3, line: &[[f32; 2]], sides: u32, color: Vec3) {
        let at = |at: usize| Vec2::from(line[at.min(line.len() - 1)]);
        let rows: Vec<_> = (0..line.len())
            .map(|row| {
                let way = (at(row + 1) - at(row.max(1) - 1)).normalize_or_zero();
                [line[row][0], line[row][1], way.y, -way.x]
            })
            .collect();
        self.lathe(base, &rows, sides, color);
    }

    pub fn ball(&mut self, middle: Vec3, radius: f32, sides: u32, color: Vec3) {
        let rows: Vec<_> = (0..=sides / 2)
            .map(|row| {
                let turn = Vec2::from_angle((row as f32 / (sides / 2) as f32 - 0.5) * PI);
                [turn.x * radius, turn.y * radius, turn.x, turn.y]
            })
            .collect();
        self.lathe(middle, &rows, sides, color);
    }

    /// A square of land. A function gives the height and the color of a place,
    /// from X and Z.
    pub fn field(&mut self, half: f32, cells: u32, at: impl Fn(Vec2) -> (f32, Vec3)) {
        let first = self.vertices.len() as u32;
        let step = half * 2.0 / cells as f32;
        for x in 0..=cells {
            for z in 0..=cells {
                let place = Vec2::new(x as f32, z as f32) * step - half;
                let height = |way: Vec2| at(place + way * step).0;
                let slope = |way: Vec2| (height(way) - height(-way)) / (2.0 * step);
                let normal = Vec3::new(-slope(Vec2::X), 1.0, -slope(Vec2::Y)).normalize();
                let (up, color) = at(place);
                let position = Vec3::new(place.x, up, place.y);
                self.vertices
                    .push(vertex(position, normal, place, color, Vec3::Z));
            }
        }
        for x in 0..cells {
            for z in 0..cells {
                let near = first + x * (cells + 1) + z;
                let far = near + cells + 1;
                self.indices
                    .extend([near, near + 1, far + 1, near, far + 1, far]);
            }
        }
    }

    /// A flying saucer around the origin, with lamps under its edge.
    pub fn saucer(&mut self) {
        let hull = Vec3::new(0.62, 0.65, 0.70);
        let below = [
            [0.0, -0.20, 0.0, -1.0],
            [0.45, -0.20, 0.15, -1.0],
            [1.20, -0.02, 0.35, -1.0],
        ];
        self.lathe(Vec3::ZERO, &below, 64, hull * 0.8);
        let above = [
            [1.20, -0.02, 0.3, 1.0],
            [1.18, 0.03, 0.25, 1.0],
            [0.50, 0.20, 0.25, 1.0],
        ];
        self.lathe(Vec3::ZERO, &above, 64, hull);
        let rows: Vec<_> = (0..=12)
            .map(|row| {
                let turn = Vec2::from_angle(row as f32 / 24.0 * PI);
                [turn.x * 0.50, 0.18 + turn.y * 0.36, turn.x, turn.y]
            })
            .collect();
        self.lathe(Vec3::ZERO, &rows, 48, Vec3::new(0.25, 0.55, 0.62));
        for lamp in 0..10 {
            let turn = Vec2::from_angle(lamp as f32 / 10.0 * TAU);
            let color = match lamp % 2 {
                0 => Vec3::new(1.25, 0.95, 0.35),
                _ => Vec3::new(0.35, 1.20, 1.10),
            };
            let place = Vec3::new(turn.x * 0.92, -0.10, turn.y * 0.92);
            self.ball(place, 0.065, 16, color);
        }
    }

    /// Make a part of what was added since the last one.
    pub fn close(&mut self) {
        let first = self.parts.last().map_or(0, |part| part.first + part.count);
        self.parts.push(Part {
            first,
            count: self.indices.len() as u32 - first,
            picture: None,
            place: Mat4::IDENTITY,
        });
    }

    /// Add another scene, with its pictures.
    pub fn join(&mut self, mut other: Self, place: Mat4) {
        other.bake();
        let turn = Mat3::from_mat4(place);
        let (vertices, indices) = (self.vertices.len() as u32, self.indices.len() as u32);
        let pictures = self.pictures.len();
        self.vertices.extend(other.vertices.iter().map(|v| {
            let part = |at: usize| Vec3::new(v[at], v[at + 1], v[at + 2]);
            let mut out = vertex(
                place.transform_point3(part(0)),
                (turn * part(3)).normalize_or_zero(),
                Vec2::new(v[6], v[7]),
                part(8),
                (turn * part(11)).normalize_or_zero(),
            );
            out[6..8].copy_from_slice(&v[6..8]);
            out
        }));
        self.indices
            .extend(other.indices.iter().map(|index| index + vertices));
        self.parts.extend(other.parts.iter().map(|part| Part {
            first: part.first + indices,
            picture: part.picture.map(|at| at + pictures),
            ..*part
        }));
        self.pictures.append(&mut other.pictures);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(model: &Model, index: u32) -> (Vec3, Vec3) {
        let v = &model.vertices[index as usize];
        (Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]))
    }

    /// Triangles, normals and the outside agree.
    #[test]
    fn solids_look_outwards() {
        let middle = Vec3::new(1.0, 2.0, 3.0);
        let mut cuboid = Model::empty();
        cuboid.cuboid(middle, Vec3::new(1.0, 2.0, 0.5), Vec3::ONE);
        let mut ball = Model::empty();
        ball.ball(middle, 2.0, 16, Vec3::ONE);
        let mut column = Model::empty();
        column.column(middle - Vec3::Y, 0.5, 2.0, 12, Vec3::ONE);
        for model in [&cuboid, &ball, &column] {
            let mut area = 0.0;
            for corners in model.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| corner(model, corners[i]));
                let face = (b.0 - a.0).cross(c.0 - a.0);
                area += face.length() / 2.0;
                if face.length() < 1e-6 {
                    continue;
                }
                for (position, normal) in [a, b, c] {
                    assert!((normal.length() - 1.0).abs() < 1e-5);
                    assert!(face.normalize().dot(normal) > 0.8);
                    assert!(normal.dot(position - middle) > 0.0);
                }
            }
            assert!(area > 5.0);
        }
        assert_eq!(cuboid.indices.len(), 36);
    }

    #[test]
    fn scenes_are_joined() {
        let mut one = Model::empty();
        one.cuboid(Vec3::ZERO, Vec3::ONE, Vec3::X);
        one.close();
        let mut two = Model::empty();
        two.sheet(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Y);
        two.close();
        two.ball(Vec3::ZERO, 1.0, 8, Vec3::Y);
        two.close();
        one.join(two, Mat4::from_translation(Vec3::Z * 5.0));
        assert_eq!(one.parts.len(), 3);
        assert_eq!((one.parts[1].first, one.parts[1].count), (36, 6));
        let last = one.parts[2];
        assert_eq!((last.first + last.count) as usize, one.indices.len());
        let (position, normal) = corner(&one, one.indices[36]);
        assert_eq!((position.z, normal), (5.0, Vec3::Z));
        let most = one.indices.iter().max().copied();
        assert_eq!(most, Some(one.vertices.len() as u32 - 1));
    }
}
