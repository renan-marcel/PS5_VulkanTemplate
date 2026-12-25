// SPDX-License-Identifier: GPL-3.0-or-later
//! A station in orbit: a room, a corridor and an open deck, with a planet and
//! its ring of rocks. Everything is drawn into images, with the way that each
//! surface went since the last frame.
use crate::{
    Context, Error, Result,
    camera::Camera,
    cascades::{self, Cascade, Maps},
    culling::{Culling, Found, LODS, Object, View},
    draw::{self, Field, Look, Mesh, Records, Target},
    gpu::{self, Shape, shader},
    hiz::Pyramid,
    metrics::Pass,
    mirror::extent,
    model::{Model, Rig, floats},
    motion::{self, Film},
    occlusion::lens,
    random::Random,
    samples::{
        computecullandlod::rock,
        gltfskinning::{JOINTS, robot},
        hizocclusion::standing,
    },
};
use alloc::{vec, vec::Vec};
use core::f32::consts::{PI, TAU};
use glam::{Mat4, Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Place, Recording,
    Slot, Stage, vk,
};

/// To the sun, which shines through the windows at the right.
pub const LIGHT: Vec3 = Vec3::new(0.78, 0.46, 0.42);
/// Shadows end this far from the camera with one map, and with all.
const FAR: [f32; 2] = [22.0, 60.0];
const SIDE: u32 = 2048;
pub const MAPS: usize = 3;
/// Where the walls with the doors are. The camera walks to -Z.
pub const DOORS: [f32; 2] = [-9.1, -21.1];
/// The end of the deck.
pub const END: f32 = -33.4;
const ROCKS: usize = 9000;
const LIMITS: [f32; LODS - 1] = [8.0, 20.0, 50.0, 140.0];
const LAMPS: usize = 12;
const MOVERS: usize = 4;
/// Eight matrices, six vectors, eight numbers, the lamps, and the matrices of
/// both frames.
const UNIFORM: usize = (8 * 16 + 6 * 4 + 8 + LAMPS * 8 + 2 * 16 * (MOVERS + JOINTS)) * 4;

/// As in `scene.glsl`.
#[derive(Clone, Copy)]
enum Kind {
    Paint,
    Metal,
    Lamp,
    Screen,
    Cells,
    Floor,
    Planet,
}

/// Parts of the picture that can be left out.
pub mod effect {
    pub const OCCLUSION: u32 = 1;
    pub const REFLECTIONS: u32 = 2;
    pub const AIR: u32 = 4;
    pub const GLOW: u32 = 8;
    pub const SPARKS: u32 = 16;
    /// Rays for the sun's shadows, for reflections, and for light that bounces.
    pub const RAY_SUN: u32 = 32;
    pub const RAY_MIRRORS: u32 = 64;
    pub const BOUNCES: u32 = 128;
}

/// The station at one time.
#[derive(Clone)]
pub struct Moment {
    pub camera: Camera,
    pub time: f32,
    /// How open each door is, from 0 to 1.
    pub doors: [f32; 2],
    /// From where each joint of the robot rests to where it is.
    pub joints: Vec<Mat4>,
}

/// How a frame is drawn.
#[derive(Clone, Copy)]
pub struct Settings {
    /// Shadow maps. None turns the shadows off.
    pub maps: usize,
    /// Bits of [`effect`].
    pub effects: u32,
    /// What the last pass shows. 0 is the picture.
    pub shown: u32,
    pub sharp: f32,
    /// The sun, and the brightness of the screens.
    pub sun: Vec4,
    /// Times the colors of the lamps.
    pub lamps: Vec3,
}

/// The surfaces of one frame, beside those of a [`Film`].
pub struct Surfaces(Target);

impl Surfaces {
    pub fn new(context: &Context<'_>, extent: vk::Extent2D) -> Result<Self> {
        Ok(Self(Target::sized(
            context.device,
            extent,
            &SURFACES,
            None,
        )?))
    }

    /// The color, and in alpha how much it shines.
    pub fn colors(&self) -> &ps5_vulkan::Image {
        &self.0.colors[0]
    }

    /// The camera's directions, folded as in `lens.glsl`.
    pub fn normals(&self) -> &ps5_vulkan::Image {
        &self.0.colors[1]
    }

    /// A fourth of the light that surfaces have of their own.
    pub fn glows(&self) -> &ps5_vulkan::Image {
        &self.0.colors[2]
    }
}

const SURFACES: [vk::Format; 3] = [
    vk::Format::R8G8B8A8_UNORM,
    vk::Format::R16G16B16A16_SFLOAT,
    vk::Format::R8G8B8A8_UNORM,
];

pub struct Station {
    things: Mesh,
    robot: Mesh,
    bones: Buffer,
    rig: Rig,
    rocks: Mesh,
    culling: Culling,
    pyramid: Pyramid,
    walls: u32,
    pub maps: Maps,
    /// Set 0 of every pipeline.
    pub slots: DescriptorLayout,
    sets: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    /// Things, the robot and rocks.
    fill: [Pipeline; 3],
    sky: Pipeline,
    /// Things and the robot.
    cast: [Pipeline; 2],
    /// Slots that a frame used.
    used: [bool; crate::SLOTS],
    pub found: Found,
}

/// The model while it grows.
struct Works {
    model: Model,
    /// What hides rocks.
    walls: Vec<Object>,
}

impl Works {
    /// Give what was added since `from` its kind.
    fn mark(&mut self, from: usize, kind: Kind, mover: usize, own: f32) {
        for v in &mut self.model.vertices[from..] {
            v[11..14].copy_from_slice(&[kind as u32 as f32, mover as f32, own]);
        }
    }

    fn part(&mut self, kind: Kind, middle: [f32; 3], half: [f32; 3], color: Vec3) {
        let from = self.model.vertices.len();
        self.model.cuboid(middle.into(), half.into(), color);
        self.mark(from, kind, 0, 0.0);
    }

    /// A part that also hides what is behind it.
    fn wall(&mut self, kind: Kind, middle: [f32; 3], half: [f32; 3], color: Vec3) {
        self.part(kind, middle, half, color);
        let (middle, half) = (Vec3::from(middle), Vec3::from(half));
        let foot = middle - Vec3::Y * half.y;
        self.walls.push(standing(foot, half, 0.0));
    }

    /// A display. `right` and `up` go from its middle to its edges.
    fn screen(&mut self, middle: Vec3, right: Vec3, up: Vec3) {
        let from = self.model.vertices.len();
        self.model.sheet(middle, right, up, Vec3::ONE);
        let own = from as f32 * 0.13;
        self.mark(from, Kind::Screen, 0, own);
        let corners = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        for (v, corner) in self.model.vertices[from..].iter_mut().zip(corners) {
            v[6..8].copy_from_slice(&corner);
        }
        let back = right.cross(up).normalize_or_zero() * -0.03;
        let half = right.abs() + up.abs() + back.abs() + Vec3::splat(0.03);
        let frame = Vec3::splat(0.12);
        self.part(
            Kind::Metal,
            (middle + back * 2.2).to_array(),
            half.to_array(),
            frame,
        );
    }

    fn room(&mut self) {
        let white = Vec3::new(0.62, 0.64, 0.67);
        let gray = Vec3::new(0.40, 0.43, 0.47);
        let dark = Vec3::new(0.26, 0.28, 0.32);
        use Kind::{Floor, Lamp, Metal, Paint};
        self.wall(Floor, [0.0, -0.1, -4.5], [4.2, 0.1, 4.7], gray);
        self.wall(Paint, [0.0, 3.5, -4.5], [4.2, 0.1, 4.7], white * 0.8);
        self.wall(Paint, [-4.1, 1.7, -4.5], [0.1, 1.7, 4.7], white);
        self.wall(Paint, [0.0, 1.7, 0.1], [4.0, 1.7, 0.1], white);
        // Under and over the two windows, and beside them.
        self.wall(Paint, [4.1, 0.45, -4.5], [0.1, 0.45, 4.7], white);
        self.wall(Paint, [4.1, 3.05, -4.5], [0.1, 0.35, 4.7], white);
        for (z, half) in [(-0.7, 0.9), (-4.6, 0.6), (-8.4, 0.8)] {
            self.wall(Paint, [4.1, 1.8, z], [0.1, 0.9, half], white);
        }
        for z in [-2.4, -3.2, -6.0, -6.8] {
            self.part(Metal, [4.1, 1.8, z], [0.05, 0.9, 0.035], dark);
        }
        // The wall with the first door.
        for x in [-2.6, 2.6] {
            self.wall(Paint, [x, 1.7, DOORS[0]], [1.6, 1.7, 0.1], white);
        }
        self.wall(Paint, [0.0, 2.9, DOORS[0]], [1.0, 0.5, 0.1], white);
        // Beams, pipes and lamps.
        for z in [-0.1, -4.6, -8.9] {
            for x in [-3.92, 3.92] {
                self.part(Metal, [x, 1.7, z], [0.09, 1.7, 0.10], dark * 1.6);
            }
            self.part(Metal, [0.0, 3.32, z], [4.0, 0.08, 0.10], dark * 1.6);
        }
        for (x, size) in [(-3.6, 0.07), (-3.4, 0.05), (3.6, 0.07)] {
            self.part(Metal, [x, 3.2, -4.5], [size, size, 4.5], gray * 1.4);
        }
        for x in [-1.8, 1.8] {
            self.part(Metal, [x, 3.37, -4.5], [0.14, 0.04, 3.7], dark);
            let warm = Vec3::new(1.0, 0.93, 0.82);
            self.part(Lamp, [x, 3.32, -4.5], [0.07, 0.015, 3.5], warm);
        }
        let blue = Vec3::new(0.15, 0.50, 1.0);
        self.part(Lamp, [-3.985, 0.10, -4.5], [0.012, 0.02, 4.3], blue);
        self.part(Lamp, [3.985, 0.10, -4.5], [0.012, 0.02, 4.3], blue);
        // Desks with displays at the left.
        for z in [-2.0, -4.6, -7.2] {
            self.part(Metal, [-3.6, 0.42, z], [0.38, 0.42, 1.0], gray);
            self.part(Paint, [-3.55, 0.87, z], [0.45, 0.03, 1.06], dark);
            let (right, up) = (Vec3::Z * -0.95, Vec3::Y * 0.52);
            self.screen(Vec3::new(-3.93, 1.78, z), right, up);
            for side in [-0.55, 0.55] {
                let middle = Vec3::new(-3.60, 1.08, z + side);
                let up = Vec3::new(-0.10, 0.16, 0.0);
                self.screen(middle, Vec3::Z * -0.30, up);
            }
        }
        // Crates, and a stand with a planet over it.
        let orange = Vec3::new(0.72, 0.34, 0.10);
        for (x, y, z, half) in [
            (3.3, 0.36, -8.2, 0.36),
            (3.4, 0.98, -8.3, 0.26),
            (2.5, 0.28, -8.4, 0.28),
            (3.4, 0.30, -0.8, 0.30),
        ] {
            self.part(Metal, [x, y, z], [half; 3], orange);
            let edge = half + 0.012;
            self.part(Paint, [x, y, z], [edge, half * 0.12, edge], dark);
        }
        let from = self.model.vertices.len();
        let foot = Vec3::new(1.7, 0.0, -4.7);
        self.model.column(foot, 0.42, 0.72, 32, gray);
        self.model.column(foot, 0.50, 0.08, 32, dark);
        self.mark(from, Metal, 0, 0.0);
        let from = self.model.vertices.len();
        self.model
            .column(foot + Vec3::Y * 0.72, 0.34, 0.02, 32, blue);
        self.mark(from, Lamp, 0, 0.0);
    }

    fn corridor(&mut self) {
        let white = Vec3::new(0.58, 0.60, 0.63);
        let dark = Vec3::new(0.26, 0.28, 0.32);
        use Kind::{Floor, Lamp, Metal, Paint};
        let (middle, half) = (-15.1, 6.0);
        self.wall(
            Floor,
            [0.0, -0.1, middle],
            [1.8, 0.1, half],
            Vec3::splat(0.36),
        );
        self.wall(Paint, [0.0, 3.0, middle], [1.8, 0.1, half], white * 0.8);
        self.wall(Paint, [-1.7, 1.45, middle], [0.1, 1.45, half], white);
        // One long window at the right.
        self.wall(Paint, [1.7, 0.4, middle], [0.1, 0.4, half], white);
        self.wall(Paint, [1.7, 2.65, middle], [0.1, 0.25, half], white);
        self.wall(Paint, [1.7, 1.6, -12.2], [0.1, 0.8, 3.0], white);
        self.wall(Paint, [1.7, 1.6, -20.1], [0.1, 0.8, 1.0], white);
        for at in 0..6 {
            let z = DOORS[0] - 1.0 - at as f32 * 2.0;
            for x in [-1.55, 1.55] {
                self.part(Metal, [x, 1.45, z], [0.06, 1.45, 0.12], dark * 1.6);
            }
            self.part(Metal, [0.0, 2.84, z], [1.6, 0.07, 0.12], dark * 1.6);
            let warm = Vec3::new(1.0, 0.95, 0.88);
            self.part(Lamp, [0.0, 2.88, z - 1.0], [0.40, 0.02, 0.09], warm);
        }
        let blue = Vec3::new(0.15, 0.50, 1.0);
        for x in [-1.58, 1.58] {
            self.part(Lamp, [x, 0.06, middle], [0.012, 0.02, half - 0.2], blue);
        }
        self.part(Metal, [-1.45, 2.55, middle], [0.06, 0.06, half], dark * 2.0);
        self.part(Metal, [-1.45, 2.35, middle], [0.04, 0.04, half], dark * 1.4);
        self.screen(Vec3::new(-1.56, 1.5, -13.1), Vec3::Z * -0.7, Vec3::Y * 0.42);
        // The broken cable, where sparks fall.
        self.part(Metal, [1.40, 2.62, -17.2], [0.03, 0.16, 0.03], dark);
        // The wall with the second door.
        for x in [-1.4, 1.4] {
            self.wall(Paint, [x, 1.45, DOORS[1]], [0.4, 1.55, 0.1], white);
        }
        self.wall(Paint, [0.0, 2.7, DOORS[1]], [1.0, 0.3, 0.1], white);
        // Both doors have two halves. Each moves on its own.
        for (door, z) in DOORS.into_iter().enumerate() {
            for half in 0..2 {
                let from = self.model.vertices.len();
                let x = half as f32 - 0.5;
                let paint = Vec3::new(0.50, 0.53, 0.58);
                let middle = Vec3::new(x, 1.2, z);
                self.model.cuboid(middle, Vec3::new(0.5, 1.2, 0.05), paint);
                self.mark(from, Metal, 1 + door * 2 + half, 0.0);
                let from = self.model.vertices.len();
                let edge = Vec3::new(x * 0.12, 1.2, z);
                let yellow = Vec3::new(0.85, 0.62, 0.08);
                self.model
                    .cuboid(edge, Vec3::new(0.055, 1.18, 0.056), yellow);
                self.mark(from, Paint, 1 + door * 2 + half, 0.0);
            }
            let green = Vec3::new(0.20, 1.0, 0.45);
            self.part(Lamp, [0.0, 2.46, z], [0.7, 0.02, 0.115], green);
        }
    }

    fn outside(&mut self) {
        let white = Vec3::new(0.60, 0.61, 0.63);
        let gray = Vec3::new(0.36, 0.38, 0.41);
        use Kind::{Cells, Lamp, Metal, Paint};
        self.wall(Metal, [0.0, -0.2, -27.4], [5.0, 0.2, 6.2], gray * 1.3);
        let amber = Vec3::new(1.0, 0.55, 0.12);
        for at in 0..7 {
            let z = -21.6 - at as f32 * 1.95;
            for x in [-4.9, 4.9] {
                self.part(Metal, [x, 0.5, z], [0.03, 0.5, 0.03], gray);
                self.part(Lamp, [x * 0.95, 0.02, z], [0.06, 0.02, 0.06], amber);
            }
        }
        for y in [0.5, 1.0] {
            for x in [-4.9, 4.9] {
                self.part(Metal, [x, y, -27.4], [0.025, 0.025, 6.0], gray);
            }
            self.part(Metal, [0.0, y, -33.5], [4.9, 0.025, 0.025], gray);
        }
        // Arms with solar cells at both sides of the corridor.
        for side in [-1.0, 1.0] {
            self.part(
                Metal,
                [side * 11.0, 4.2, -15.0],
                [11.0, 0.18, 0.18],
                gray * 1.4,
            );
            for at in 0..3 {
                let x = side * (6.5 + at as f32 * 5.6);
                for z in [-19.4, -10.6] {
                    self.wall(Cells, [x, 4.2, z], [2.5, 0.04, 3.7], Vec3::ONE);
                }
            }
        }
        self.part(Metal, [0.0, 3.7, -15.0], [0.6, 0.6, 1.4], gray * 1.4);
        // Machines on the first room.
        self.part(Paint, [-1.5, 4.0, -3.5], [1.6, 0.5, 2.2], white);
        self.part(Metal, [2.2, 3.9, -6.2], [0.9, 0.3, 0.9], gray);
        let from = self.model.vertices.len();
        self.model
            .column(Vec3::new(2.2, 4.2, -6.2), 0.07, 5.5, 12, gray);
        self.mark(from, Metal, 0, 0.0);
        self.part(
            Lamp,
            [2.2, 9.75, -6.2],
            [0.09, 0.09, 0.09],
            Vec3::new(1.0, 0.1, 0.06),
        );
        // A wheel around the station.
        const PARTS: usize = 40;
        let radius = 24.0;
        for at in 0..PARTS {
            let turn = Mat4::from_rotation_z(at as f32 / PARTS as f32 * TAU);
            let place = Mat4::from_translation(Vec3::new(0.0, 1.5, -5.0)) * turn;
            let long = radius * libm::tanf(PI / PARTS as f32) + 0.02;
            let mut add = |kind, middle: [f32; 3], half: [f32; 3], color| {
                let mut one = Model::empty();
                one.cuboid(middle.into(), half.into(), color);
                one.close();
                let from = self.model.vertices.len();
                self.model.join(one, place);
                self.mark(from, kind, 0, 0.0);
            };
            add(Paint, [0.0, radius, 0.0], [long, 1.3, 1.7], white);
            add(Metal, [0.0, radius - 1.35, 0.0], [long, 0.1, 1.3], gray);
            let lit = Vec3::new(1.0, 0.85, 0.60) * if at % 5 == 3 { 0.05 } else { 0.55 };
            add(
                Lamp,
                [0.0, radius + 0.1, -1.7],
                [long * 0.7, 0.22, 0.03],
                lit,
            );
            if at % 10 == 5 {
                add(Metal, [0.0, 13.8, 0.0], [0.35, 9.0, 0.35], gray * 1.3);
            }
        }
    }
}

/// Where the planet is, and how large.
const PLANET: Vec4 = Vec4::new(300.0, 30.0, -430.0, 170.0);

/// A ring around the planet, and some rocks close to the station.
fn rocks() -> Vec<Object> {
    let mut random = Random::new();
    let turn = Mat4::from_rotation_z(0.30) * Mat4::from_rotation_x(0.16);
    let rock = |at: usize| {
        let mut part = |from: f32, to: f32| from + (to - from) * random.unit();
        let small = part(0.0, 1.0);
        let (place, radius) = if at < 500 {
            // Never through the station.
            let way = Vec2::from_angle(part(-2.9, 0.2)) * part(45.0, 190.0);
            let radius = 0.25 + 1.6 * small * small * small;
            (Vec3::new(way.x, part(-22.0, 26.0), way.y - 25.0), radius)
        } else {
            let away = 235.0 + 150.0 * part(0.0, 1.0);
            let way = Vec2::from_angle(part(0.0, TAU)) * away;
            let thick = part(-1.0, 1.0) * part(0.0, 1.0) * 7.0;
            let radius = 0.5 + 3.2 * small * small * small * small;
            let place = turn.transform_vector3(Vec3::new(way.x, thick, way.y));
            (PLANET.truncate() + place, radius)
        };
        let [x, y, z] = place.to_array();
        [x, y, z, radius, radius, radius, radius, 0.0]
    };
    (0..ROCKS).map(rock).collect()
}

/// Where each lamp is, in which part of the station, and its color.
const LAMP: [(Vec4, Vec3); LAMPS] = {
    const WARM: Vec3 = Vec3::new(2.5, 2.3, 2.0);
    const COOL: Vec3 = Vec3::new(1.5, 1.5, 1.45);
    const BLUE: Vec3 = Vec3::new(0.10, 0.42, 0.62);
    const AMBER: Vec3 = Vec3::new(2.4, 1.3, 0.35);
    [
        (Vec4::new(-1.8, 3.0, -2.4, 0.0), WARM),
        (Vec4::new(1.8, 3.0, -2.4, 0.0), WARM),
        (Vec4::new(-1.8, 3.0, -6.6, 0.0), WARM),
        (Vec4::new(1.8, 3.0, -6.6, 0.0), WARM),
        (Vec4::new(-3.0, 1.5, -4.6, 0.0), BLUE),
        (Vec4::new(1.7, 1.1, -4.7, 0.0), BLUE),
        (Vec4::new(0.0, 2.6, -11.1, 1.0), COOL),
        (Vec4::new(0.0, 2.6, -15.1, 1.0), COOL),
        (Vec4::new(0.0, 2.6, -19.1, 1.0), COOL),
        (Vec4::new(0.0, 1.1, -10.0, 1.0), BLUE),
        (Vec4::new(-3.6, 0.7, -25.5, 2.0), AMBER),
        (Vec4::new(3.6, 0.7, -29.5, 2.0), AMBER),
    ]
};

impl Works {
    /// Everything but the robot and the rocks.
    fn new(context: &Context<'_>) -> Result<Self> {
        let mut works = Works {
            model: Model::empty(),
            walls: Vec::new(),
        };
        works.room();
        works.corridor();
        works.outside();
        let mut ball = Model::read(context.platform, "assets/models/ps5/planet.gltf")?;
        ball.bake();
        ball.fit(2.0)?;
        for (place, turn) in [
            (PLANET, 0.6),
            // The small one over the stand is the same planet.
            (Vec4::new(1.7, 1.22, -4.7, 0.27), 0.6),
        ] {
            let from = works.model.vertices.len();
            let mut one = Model::empty();
            one.vertices = ball.vertices.clone();
            one.indices = ball.indices.clone();
            one.close();
            let place = Mat4::from_translation(place.truncate())
                * Mat4::from_scale(Vec3::splat(place.w))
                * Mat4::from_rotation_y(turn);
            works.model.join(one, place);
            works.mark(from, Kind::Planet, 0, 0.0);
        }
        Ok(works)
    }
}

/// What moves each door's halves, in the order of their numbers.
pub fn halves(doors: [f32; 2]) -> impl Iterator<Item = Mat4> {
    let half = |open: f32| [-1.0, 1.0].map(|side| Vec3::X * side * open * 0.98);
    let out = doors.into_iter().flat_map(half);
    out.map(Mat4::from_translation)
}

/// The triangles for which `like` says yes to one of their vertices.
fn pick(model: &Model, like: impl Fn(usize) -> bool) -> Model {
    let mut out = Model::empty();
    let mut new = vec![u32::MAX; model.vertices.len()];
    let triangles = model.indices.chunks_exact(3);
    for &old in triangles.filter(|t| like(t[0] as usize)).flatten() {
        let old = old as usize;
        if new[old] == u32::MAX {
            new[old] = out.vertices.len() as u32;
            out.vertices.push(model.vertices[old]);
        }
        out.indices.push(new[old]);
    }
    out
}

/// What moves as one piece: things, the four halves of the doors, and the robot
/// by joints, each with the number of its joint. Its few soft places are bent
/// like the joint that has most of them.
pub fn pieces(context: &Context<'_>) -> Result<(Vec<Model>, Vec<usize>)> {
    let model = Works::new(context)?.model;
    let moves = |at: usize| model.vertices[at][12] as usize;
    let mut pieces: Vec<_> = (0..=MOVERS)
        .map(|mover| pick(&model, |at| moves(at) == mover))
        .collect();
    let (robot, _) = robot(context)?;
    let joint = |at: usize| {
        let bones = &robot.bones[at];
        let heavy = (0..4).max_by(|&a, &b| bones.weights[a].total_cmp(&bones.weights[b]));
        bones.joints[heavy.unwrap_or(0)] as usize
    };
    let mut joints = Vec::new();
    for number in 0..JOINTS {
        let piece = pick(&robot, |at| joint(at) == number);
        if !piece.indices.is_empty() {
            pieces.push(piece);
            joints.push(number);
        }
    }
    Ok((pieces, joints))
}

impl Station {
    pub fn new(context: &Context<'_>) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let Works { model, walls } = Works::new(context)?;

        let (robot, rig) = robot(context)?;
        if rig.clips.is_empty() {
            return Err(Error::Data("glTF without a clip"));
        }
        let bones: Vec<_> = robot.bones.iter().map(|b| b.words()).collect();
        let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
        let bones = gpu::buffer(context, gpu::bytes(&bones), usage)?;
        let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
        let boxes = gpu::buffer(context, gpu::bytes(&walls), usage)?;
        let pyramid = Pyramid::new(context, extent(context, 540), &boxes)?;
        let objects = gpu::buffer(context, gpu::bytes(&rocks()), usage)?;
        let shape = rock();
        let levels = core::array::from_fn(|i| [shape.parts[i].first, shape.parts[i].count]);
        let depths = Some(pyramid.image());
        let count = ROCKS as u32;
        let culling = Culling::new(context, &objects, levels, count, Place::Device, depths)?;

        let maps = Maps::new(context, SIDE, MAPS, false)?;
        maps.open(context)?;
        let texture = |path, shape| gpu::read(context, path, shape);
        let plate = texture(
            "assets/textures/ps5/metalplate_nomips_rgba.ktx",
            Shape::Flat,
        )?;
        let planet = texture("assets/textures/ps5/lavaplanet_rgba.ktx", Shape::Flat)?;
        let stars = texture("assets/textures/ps5/cubemap_space.ktx", Shape::Cube)?;
        let linear = vk::Filter::LINEAR;
        let repeat = gpu::sampler(context, linear, vk::SamplerAddressMode::REPEAT, 16.0)?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let edge = gpu::sampler(context, linear, edge, 1.0)?;
        let compare = Maps::sampler(context)?;
        let picture = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        // Rays start in compute shaders, and also see the surfaces.
        let surfaces = fragment | vk::ShaderStageFlags::COMPUTE;
        let slots = [
            Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | surfaces),
            Maps::slot(1, false, fragment),
            Slot::new(2, picture, surfaces),
            Slot::new(3, picture, surfaces),
            Slot::new(4, picture, surfaces),
            Slot::new(5, vk::DescriptorType::STORAGE_BUFFER, vertex),
        ];
        let slots = DescriptorLayout::new(device, &slots)?;
        let sets = maps.bind(&compare, |map| {
            let others = [
                map,
                Binding::Texture(&plate, &repeat),
                Binding::Texture(&planet, &repeat),
                Binding::Texture(&stars, &edge),
                Binding::Storage(&objects),
            ];
            draw::uniform_sets(context, UNIFORM, &slots, &others)
        })?;
        let constants = vk::PushConstantRange::default()
            .stage_flags(vertex)
            .size(12);
        let layout = PipelineLayout::new(device, &[&slots], &[constants])?;

        let formats = [SURFACES.as_slice(), &[motion::MOTION, motion::WAS]].concat();
        let fields = &[
            Field::Position,
            Field::Normal,
            Field::Texture,
            Field::Color,
            Field::Tangent,
        ];
        let skin = Some(Records {
            bytes: 24,
            per_copy: false,
            fields: &[
                (vk::Format::R16G16B16A16_UINT, 0),
                (vk::Format::R32G32B32A32_SFLOAT, 8),
            ],
        });
        let ids = Some(Records {
            bytes: 4,
            per_copy: true,
            fields: &[(vk::Format::R32_UINT, 0)],
        });
        let codes: [&[u32]; 3] = [
            shader!("rust/station/things.vert.spv"),
            shader!("rust/station/robot.vert.spv"),
            shader!("rust/station/rocks.vert.spv"),
        ];
        let fill = |what: usize, records| {
            let look = Look {
                shaders: &[
                    Stage::new(vertex, codes[what]),
                    Stage::new(fragment, shader!("rust/station/fill.frag.spv")),
                ],
                fields,
                records,
                cull: vk::CullModeFlags::BACK,
                colors: &formats,
                depth: motion::DEPTH,
                ..Look::DEFAULT
            };
            // The shaders read these fields and this set.
            unsafe { look.build(&layout) }
        };
        let cast = |what: usize, records| {
            let look = Look {
                shaders: &[Stage {
                    constants: &[1],
                    ..Stage::new(vertex, codes[what])
                }],
                fields,
                records,
                // Without it, surfaces would shadow themselves.
                bias: Some([1.25, 1.75]),
                depth: cascades::FORMAT,
                ..Look::DEFAULT
            };
            unsafe { look.build(&layout) }
        };
        let sky = Look {
            shaders: &[
                Stage::new(vertex, shader!("rust/station/sky.vert.spv")),
                Stage::new(fragment, shader!("rust/station/sky.frag.spv")),
            ],
            colors: &formats,
            depth: motion::DEPTH,
            ..Look::DEFAULT
        };
        Ok(Self {
            things: Mesh::new(context, &model)?,
            robot: Mesh::new(context, &robot)?,
            rocks: Mesh::new(context, &shape)?,
            bones,
            rig,
            culling,
            pyramid,
            walls: walls.len() as u32,
            maps,
            sets,
            fill: [fill(0, None)?, fill(1, skin)?, fill(2, ids)?],
            cast: [cast(0, None)?, cast(1, skin)?],
            sky: unsafe { sky.build(&layout) }?,
            slots,
            layout,
            used: Default::default(),
            found: Found::default(),
        })
    }

    pub fn set(&self, slot: usize) -> &DescriptorSet {
        &self.sets[slot].1
    }

    pub fn at(&self, camera: Camera, time: f32, doors: [f32; 2]) -> Moment {
        let length = self.rig.clips[0].length.max(0.1);
        let poses = self
            .rig
            .pose(0, time - libm::floorf(time / length) * length);
        let place = Mat4::from_translation(Vec3::new(-1.5, 0.0, -5.6)) * Mat4::from_rotation_y(0.7);
        let joints = self.rig.palette(&poses);
        Moment {
            camera,
            time,
            doors,
            joints: joints.into_iter().map(|joint| place * joint).collect(),
        }
    }

    /// The shadow maps for a camera.
    pub fn fit(&self, camera: &Camera, aspect: f32, count: usize) -> [Cascade; cascades::MOST] {
        let light = LIGHT.normalize();
        let far = FAR[usize::from(count > 1)];
        cascades::fit(camera, aspect, light, far, 30.0, SIDE, count.max(1))
    }

    fn uniform(
        settings: &Settings,
        maps: &[Cascade; cascades::MOST],
        [now, before]: [&Moment; 2],
        film: &Film,
        shift: Vec2,
    ) -> Vec<f32> {
        let aspect = film.extent.width as f32 / film.extent.height as f32;
        let flat = now.camera.projection(aspect);
        let all = |at: &Moment| at.camera.projection(aspect) * at.camera.view();
        let mut matrices = Vec::from([
            motion::shifted(flat, shift),
            now.camera.view(),
            all(now),
            all(before),
        ]);
        matrices.extend(maps.map(|map| map.from_world));
        let vectors = [
            Vec4::from_array(maps.map(|map| map.end)),
            Vec4::from_array(maps.map(|map| map.texel)),
            lens(&flat),
            now.camera.eye().extend(1.0),
            LIGHT.normalize().extend(0.0),
            settings.sun,
        ];
        let mut values = floats(&matrices, &vectors);
        values.extend([now.time, before.time, film.detail]);
        // The shaders read these as integers.
        let words = [
            settings.maps as u32,
            settings.effects,
            settings.shown,
            LAMPS as u32,
        ];
        values.extend(words.map(f32::from_bits));
        values.push(settings.sharp);
        let mut vectors: Vec<_> = LAMP.iter().map(|lamp| lamp.0).collect();
        // Those outside do not change.
        vectors.extend(LAMP.iter().map(|&(place, color)| match place.w {
            2.0 => color.extend(color.max_element()),
            // The last number is how bright it is by day.
            _ => (color * settings.lamps).extend(color.max_element()),
        }));
        matrices.clear();
        for moment in [now, before] {
            matrices.extend(halves(moment.doors));
        }
        for moment in [now, before] {
            let missing = JOINTS.saturating_sub(moment.joints.len());
            matrices.extend(moment.joints.iter().take(JOINTS));
            matrices.extend(vec![Mat4::IDENTITY; missing]);
        }
        values.extend(vectors.iter().flat_map(|v| v.to_array()));
        values.extend(floats(&matrices, &[]));
        values
    }

    /// Draw everything into the images, after choosing the rocks and drawing the
    /// shadows. `shift` moves the picture by less than a pixel.
    ///
    /// # Safety
    /// No pass may be open, and the GPU must have finished the last frame with
    /// this slot.
    pub unsafe fn run(
        &mut self,
        frame: &mut Recording,
        slot: usize,
        settings: &Settings,
        (film, surfaces): (&Film, &Surfaces),
        moments: [&Moment; 2],
        shift: [f32; 2],
    ) -> Result<()> {
        let size = Vec2::new(film.extent.width as f32, film.extent.height as f32);
        let aspect = size.x / size.y;
        let camera = &moments[0].camera;
        let maps = self.fit(camera, aspect, settings.maps);
        let shift = Vec2::from(shift) / size;
        let values = Self::uniform(settings, &maps, moments, film, shift);
        let mut view = View::new(camera, aspect, LIMITS, ROCKS as u32);
        view.hide = true;
        unsafe {
            if self.used[slot] {
                self.found = self.culling.found(slot)?;
            }
            self.used[slot] = true;
            self.sets[slot].0.write(0, gpu::bytes(&values))?;
            self.pyramid.run(frame, camera, aspect, self.walls);
            self.culling.run(frame, slot, &view)?;
            frame.mark();
            let set = &self.sets[slot].1;
            for at in 0..settings.maps {
                self.maps.cast(frame, at, |frame| {
                    let push = |frame: &mut Recording| {
                        draw::bind(frame, &self.layout, 0, set);
                        let vertex = vk::ShaderStageFlags::VERTEX;
                        draw::push(frame, &self.layout, vertex, &[at as u32, 0, 0]);
                    };
                    frame.bind_pipeline(&self.cast[0], &[]);
                    push(frame);
                    self.things.draw(frame, 1);
                    frame.bind_pipeline(&self.cast[1], &[]);
                    draw::records(frame, 1, &self.bones);
                    self.robot.draw(frame, 1);
                });
                frame.mark();
            }
            let [colors, normals, glows] = [0, 1, 2].map(|at| &surfaces.0.colors[at]);
            let images = [colors, normals, glows, &film.motion, &film.was];
            motion::onto(frame, &images, Some(&film.depth), film.extent, |frame| {
                draw::bind(frame, &self.layout, 0, set);
                frame.bind_pipeline(&self.fill[0], &[]);
                self.things.draw(frame, 1);
                frame.bind_pipeline(&self.fill[1], &[]);
                draw::records(frame, 1, &self.bones);
                self.robot.draw(frame, 1);
                frame.bind_pipeline(&self.fill[2], &[]);
                self.rocks.bind(frame);
                for level in 0..LODS {
                    self.culling.draw(frame, slot, level);
                }
                frame.bind_pipeline(&self.sky, &[]);
                draw::cover(frame);
            });
            frame.mark();
        }
        Ok(())
    }

    /// The passes of [`Self::run`].
    pub fn passes(&self, maps: usize, extent: vk::Extent2D) -> Vec<Pass> {
        let mut passes = Vec::from(self.pyramid.passes());
        passes.push(self.culling.pass("culling"));
        let names = ["map 1", "map 2", "map 3"];
        passes.extend(names.iter().take(maps).map(|name| self.maps.pass(name)));
        let name = "geometry";
        passes.push(Pass { name, extent });
        passes
    }
}
