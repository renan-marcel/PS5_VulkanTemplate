// SPDX-License-Identifier: GPL-3.0-or-later
//! A flat wall that looks like cobblestones. The shader follows each ray into a
//! picture of heights, all in the pass of the screen.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    clock::Clock,
    draw::{self, Field, Look, Mesh},
    gpu::{self, shader},
    input::{Input, button},
    model::{Model, Picture, floats},
    random::Random,
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Vec2, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "parallaxmapping",
    group: Group::Graphics,
    title: "Parallax mapping",
    about: "Stones that stand out of a flat wall, with their own shadows",
    needs: |_| true,
    whole_pad: false,
    frames: 120,
    controls: "left stick turns, right stick zooms, Cross changes the method, Square switches the \
               shadows, Triangle compares all methods, up and down change the relief, Circle \
               resets the camera",
    create,
};

/// Full pictures for checks: a wall without relief must be the one that only
/// has normals.
pub const VARIANTS: &[&str] = &["normal", "flat", "occlusion"];

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.0, -1.9),
    rotation: Vec3::new(-14.0, 26.0, 0.0),
    ..Camera::ORBIT
};
/// Half of the wall in meters, and the meters that a picture covers.
const WALL: Vec3 = Vec3::new(2.4, 1.35, 1.0);
/// Meters.
const RELIEF: f32 = 0.06;
const MOST_RELIEF: f32 = 0.12;
const METHODS: [&str; 4] = ["only colors", "normals", "one offset", "occlusion"];
/// Pixels on each side of the pictures. Tests do not look at them.
const SIDE: u32 = if cfg!(test) { 32 } else { 1024 };
/// Rows and columns of stones in the pictures.
const ROWS: usize = 8;
const COLUMNS: usize = 5;

/// Smooth noise that repeats after 1 on both axes, from 0 to 1.
struct Noise {
    values: [f32; 256],
}

impl Noise {
    fn new(random: &mut Random) -> Self {
        Self {
            values: core::array::from_fn(|_| random.unit()),
        }
    }

    /// `cells` is how many values each axis has.
    fn at(&self, place: Vec2, cells: u32) -> f32 {
        let place = place * cells as f32;
        let corner = place.floor();
        let part = place - corner;
        let part = part * part * (Vec2::splat(3.0) - 2.0 * part);
        let value = |x: i32, y: i32| {
            let wrap = |v: f32, add: i32| (v as i32 + add).rem_euclid(cells as i32) as usize;
            let (x, y) = (wrap(corner.x, x), wrap(corner.y, y));
            self.values[(x * 57 + y * 131 + cells as usize * 17) % 256]
        };
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let top = mix(value(0, 0), value(1, 0), part.x);
        let bottom = mix(value(0, 1), value(1, 1), part.x);
        mix(top, bottom, part.y)
    }
}

/// The part after the point, also for negative numbers.
fn repeated(value: f32) -> f32 {
    value - libm::floorf(value)
}

struct Stone {
    /// How far it reaches into the gap around it, in parts of its place.
    size: Vec2,
    height: f32,
    color: Vec3,
}

/// The surface that both pictures show. It repeats after 1 on both axes.
struct Stones {
    noise: Noise,
    stones: Vec<Stone>,
}

impl Stones {
    fn new() -> Self {
        let mut random = Random::new();
        let noise = Noise::new(&mut random);
        let stones = (0..ROWS * COLUMNS).map(|_| {
            let mut between = |low: f32, high: f32| low + (high - low) * random.unit();
            let size = Vec2::new(between(0.86, 0.95), between(0.80, 0.92));
            let grey = between(0.34, 0.60);
            Stone {
                size,
                height: between(0.72, 0.95),
                color: Vec3::new(grey * between(1.0, 1.16), grey, grey * between(0.82, 0.98)),
            }
        });
        Self {
            stones: stones.collect(),
            noise,
        }
    }

    /// Height from 0 to 1, and color.
    fn at(&self, place: Vec2) -> (f32, Vec3) {
        // The rows wave a little, and every other one is moved by half a stone.
        let wave = Vec2::new(
            self.noise.at(place, 6) - 0.5,
            self.noise.at(place + Vec2::splat(0.5), 6) - 0.5,
        );
        let y = repeated(place.y + wave.y * 0.022) * ROWS as f32;
        let row = (y as usize).min(ROWS - 1);
        let x = place.x + wave.x * 0.030 + row as f32 * 0.5 / COLUMNS as f32;
        let x = repeated(x) * COLUMNS as f32;
        let column = (x as usize).min(COLUMNS - 1);
        let stone = &self.stones[row * COLUMNS + column];
        // From the middle, 1 at the edges of its place.
        let from = (Vec2::new(x - column as f32, y - row as f32) * 2.0 - Vec2::ONE) / stone.size;
        let round = from.abs().powf(5.0).element_sum();
        // One in the middle, and zero in the gap.
        let edge = ((1.0 - round) * 2.2).clamp(0.0, 1.0);
        let edge = edge * edge * (3.0 - 2.0 * edge);
        let rough = self.noise.at(place, 16) * 0.6 + self.noise.at(place, 48) * 0.4;
        let height = edge * (stone.height - 0.10 * rough - 0.08 * from.length_squared())
            + (1.0 - edge) * 0.10 * rough;
        let mortar = Vec3::new(0.23, 0.20, 0.17) * (0.7 + 0.6 * rough);
        let color = mortar.lerp(stone.color * (0.72 + 0.56 * rough), edge);
        (height.clamp(0.0, 1.0), color)
    }

    /// The colors, then the normals with the height as alpha.
    fn pictures(&self, side: u32) -> [Picture; 2] {
        let step = 1.0 / side as f32;
        let points: Vec<_> = (0..side * side)
            .map(|i| self.at((Vec2::new((i % side) as f32, (i / side) as f32) + 0.5) * step))
            .collect();
        let height = |x: u32, y: u32| points[(y % side * side + x % side) as usize].0;
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let (mut colors, mut normals) = (Vec::new(), Vec::new());
        for y in 0..side {
            for x in 0..side {
                let color = points[(y * side + x) as usize].1;
                colors.extend(color.to_array().map(byte));
                colors.push(255);
                // The picture covers WALL.z meters, and the heights RELIEF meters.
                let slope = RELIEF / (2.0 * step * WALL.z);
                let across = height(x + 1, y) - height(x + side - 1, y);
                let down = height(x, y + 1) - height(x, y + side - 1);
                let normal = Vec3::new(-across * slope, -down * slope, 1.0).normalize();
                normals.extend((normal * 0.5 + 0.5).to_array().map(byte));
                normals.push(byte(height(x, y)));
            }
        }
        [colors, normals].map(|pixels| Picture {
            width: side,
            height: side,
            pixels,
        })
    }
}

/// Two triangles that look along Z, with the tangent along X.
fn wall() -> Model {
    let vertices =
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y): (f32, f32)| {
            [
                x * WALL.x,
                y * WALL.y,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                1.0,
                1.0,
                1.0,
                1.0,
                0.0,
                0.0,
            ]
        });
    Model {
        vertices: vertices.into(),
        indices: [0, 1, 2, 0, 2, 3].into(),
        ..Model::empty()
    }
}

struct Parallax {
    aspect: f32,
    width: f32,
    wall: Mesh,
    slots: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    look: Pipeline,
    camera: Camera,
    clock: Clock,
    method: usize,
    relief: f32,
    shadow: bool,
    split: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let [colors, normals] = Stones::new().pictures(SIDE);
    let colors = gpu::texture(context, &colors, true)?;
    let normals = gpu::texture(context, &normals, true)?;
    let repeat = vk::SamplerAddressMode::REPEAT;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, repeat, 8.0)?;
    let picture = |binding| {
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        Slot::new(binding, kind, fragment)
    };
    let uniform = Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment);
    let sets = DescriptorLayout::new(device, &[uniform, picture(1), picture(2)])?;
    let layout = PipelineLayout::new(device, &[&sets], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/parallaxmapping/wall.vert.spv")),
            Stage::new(fragment, shader!("rust/parallaxmapping/wall.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Tangent],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let others = [
        Binding::Texture(&colors, &sampler),
        Binding::Texture(&normals, &sampler),
    ];
    let (method, relief, split) = match context.variant.get() {
        "normal" => (1, RELIEF, false),
        "flat" => (3, 0.0, false),
        "occlusion" => (3, RELIEF, false),
        _ => (3, RELIEF, true),
    };
    Ok(Box::new(Parallax {
        aspect: context.aspect(),
        width: context.extent.width as f32,
        wall: Mesh::new(context, &wall())?,
        slots: draw::uniform_sets(context, UNIFORM * 4, &sets, &others)?,
        // The shaders read these fields and this set.
        look: unsafe { look.build(&layout) }?,
        layout,
        camera: CAMERA,
        clock: Clock::new(0.125),
        method,
        relief,
        shadow: true,
        split,
    }))
}

/// Numbers in the uniform buffer, whose size is a multiple of 16 bytes.
const UNIFORM: usize = 2 * 16 + 3 * 4 + 8;

impl Parallax {
    fn uniform(&self) -> Vec<f32> {
        let turn = self.clock.circle(0.0);
        let light = Vec3::new(turn.x * 1.3, -0.35 + turn.y * 0.5, 0.75);
        let eye = self.camera.eye();
        let matrices = [self.camera.projection(self.aspect), self.camera.view()];
        let vectors = [light, eye, WALL].map(|v| v.extend(0.0));
        let mut values = floats(&matrices, &vectors);
        // The shader reads the last ones as integers.
        let whole = [
            self.method as u32,
            u32::from(self.shadow),
            u32::from(self.split),
        ];
        values.extend([self.relief, self.width]);
        values.extend(whole.map(f32::from_bits));
        values.resize(UNIFORM, 0.0);
        values
    }
}

impl Sample for Parallax {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Compare all", &mut self.split);
        rows.choice("Method", &mut self.method, &METHODS);
        rows.switch("Shadows", &mut self.shadow);
        rows.number("Relief", &mut self.relief, [0.0, MOST_RELIEF], 0.01);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            // The first press leaves the comparison.
            match self.split {
                true => self.split = false,
                false => self.method = (self.method + 1) % METHODS.len(),
            }
        }
        self.shadow ^= input.pressed(button::SQUARE);
        self.split ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::UP) {
            self.relief = (self.relief + 0.01).min(MOST_RELIEF);
        }
        if input.pressed(button::DOWN) {
            self.relief = (self.relief - 0.01).max(0.0);
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        self.clock.step(seconds);
    }

    fn background(&self) -> [f32; 4] {
        [0.02, 0.025, 0.035, 1.0]
    }

    fn mode(&self) -> &'static str {
        match self.split {
            true => "all methods",
            false => METHODS[self.method],
        }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (uniform, set) = &self.slots[slot];
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            uniform.write(0, gpu::bytes(&self.uniform()))?;
            frame.bind_pipeline(&self.look, &[]);
            draw::bind(frame, &self.layout, 0, set);
            self.wall.draw(frame, 1);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The normals must be those of the heights, and both must repeat.
    #[test]
    fn normals_follow_the_heights() {
        let stones = Stones::new();
        let side = 256;
        let [_, picture] = stones.pictures(side);
        let pixel = |x: u32, y: u32| {
            let at = ((y % side * side + x % side) * 4) as usize;
            let p = &picture.pixels[at..at + 4];
            let unit = |v: u8| f32::from(v) / 255.0;
            let normal = Vec3::new(unit(p[0]), unit(p[1]), unit(p[2])) * 2.0 - 1.0;
            (normal, unit(p[3]) * RELIEF)
        };
        let meters = WALL.z / side as f32;
        let (mut steep, mut wrong) = (0, 0);
        for i in 0..side * side {
            let (x, y) = (i % side, i / side);
            let (normal, _) = pixel(x, y);
            assert!(normal.z > 0.0);
            // Along the surface, so across the normal.
            let rise = pixel(x + 1, y).1 - pixel(x + side - 1, y).1;
            let along = Vec3::new(2.0 * meters, 0.0, rise).normalize();
            steep += u32::from(rise.abs() > meters);
            wrong += u32::from(along.dot(normal).abs() > 0.08);
        }
        // Heights have 256 steps, so some slopes are not exact.
        assert!(steep > 1000 && wrong * 100 < side * side, "{steep} {wrong}");
        // No seam where the picture repeats.
        for i in 0..64 {
            let y = i as f32 / 64.0;
            let (left, right) = (Vec2::new(1e-4, y), Vec2::new(1.0 - 1e-4, y));
            assert!((stones.at(left).0 - stones.at(right).0).abs() < 0.05);
            let (top, bottom) = (Vec2::new(y, 1e-4), Vec2::new(y, 1.0 - 1e-4));
            assert!((stones.at(top).0 - stones.at(bottom).0).abs() < 0.05);
        }
    }

    #[test]
    fn stones_stand_over_the_gaps() {
        let stones = Stones::new();
        let heights: Vec<_> = (0..10_000)
            .map(|i| {
                stones
                    .at(Vec2::new((i % 100) as f32, (i / 100) as f32) / 100.0)
                    .0
            })
            .collect();
        let part = |test: fn(f32) -> bool| heights.iter().filter(|h| test(**h)).count();
        assert!(part(|h| h < 0.2) > 800 && part(|h| h > 0.5) > 5000);
    }
}
