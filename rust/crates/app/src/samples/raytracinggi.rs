// SPDX-License-Identifier: GPL-3.0-or-later
//! A box with a red and a green wall, whose colors reach everything in it.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    gpu::shader,
    hybrid::{Composer, Hybrid, Part, Values},
    input::{Input, button},
    metrics::Pass,
    model::Model,
    radiance::{Radiance, Settings, Way},
    rays::size,
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{DescriptorSet, Recording, vk};

pub const ENTRY: Entry = Entry {
    name: "raytracinggi",
    group: Group::Rays,
    title: "Light that bounces",
    about: "A lamp in a box, and its light after one or two other surfaces, one path a pixel",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 240,
    controls: "left stick turns, right stick zooms, Cross changes how often light bounces, \
               Square how noise goes away, Triangle shows one kind of light, up and down switch \
               the lamp, left and right swap the walls, Circle resets everything",
    create,
};

/// One bounce, the noise itself, all frames together, one kind of light, other
/// walls, and a lamp that goes off.
pub const VARIANTS: &[&str] = &[
    "one", "raw", "sum", "sumone", "direct", "bounced", "swapped", "off",
];

/// Of the straight light and of the rest.
const SIZES: [vk::Extent2D; 2] = [size(960, 540), size(480, 270)];
const PICTURE: vk::Extent2D = size(1920, 1080);
/// In percent. The last one is the lamp.
pub const SHINES: [u32; 2] = [0, 100];
/// Half of the box's width.
pub const HALF: f32 = 1.5;
/// Middle of the lamp, and half of its width.
pub const LAMP: (Vec3, f32) = (Vec3::new(0.0, 2.98, 0.0), 0.4);
/// Strength of the lamp, and of what comes from outside.
pub const STRENGTH: [f32; 2] = [32.0, 0.4];
pub const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 1.5, -5.2),
    rotation: Vec3::ZERO,
    angle: 45.0,
    far: 60.0,
    flip: true,
    ..Camera::ORBIT
};
/// When the lamp goes off in its variant.
const OFF: u32 = 200;
const WAYS: [(Way, &str); 3] = [
    (Way::Raw, "one path"),
    (Way::Filter, "a filter"),
    (Way::Sum, "the sum of all frames"),
];

/// The box, open toward the camera, with or without two blocks, and then the lamp.
pub fn cornell(blocks: bool) -> Vec<Part> {
    let (white, red, green) = (
        Vec3::new(0.73, 0.71, 0.68),
        Vec3::new(0.63, 0.06, 0.05),
        Vec3::new(0.14, 0.45, 0.09),
    );
    let (x, y, z) = (Vec3::X * HALF, Vec3::Y * HALF, Vec3::Z * HALF);
    let mut room = Model::empty();
    room.sheet(Vec3::ZERO, z, x, white);
    room.sheet(y * 2.0, x, z, white);
    room.sheet(y - z, x, y, white);
    room.sheet(y - x, -z, y, red);
    room.sheet(y + x, z, y, green);
    let all = [
        (
            Vec3::new(-0.5, 0.0, -0.45),
            Vec3::new(0.42, 0.9, 0.42),
            0.32,
        ),
        (
            Vec3::new(0.52, 0.0, 0.42),
            Vec3::new(0.42, 0.42, 0.42),
            -0.3,
        ),
    ];
    for (place, half, turn) in all.into_iter().filter(|_| blocks) {
        let mut block = Model::empty();
        block.cuboid(Vec3::Y * half.y, half, white);
        let turn = Mat4::from_rotation_y(turn);
        room.join(block, Mat4::from_translation(place) * turn);
    }
    room.close();
    let mut lamp = Model::empty();
    let (middle, half) = LAMP;
    lamp.sheet(middle, Vec3::X * half, Vec3::Z * half, Vec3::ONE);
    lamp.close();
    [Part::new(room), Part::new(lamp).shiny(&SHINES, 1)].into()
}

struct Bounces {
    hybrid: Hybrid,
    light: Radiance,
    composer: Composer,
    read: Vec<DescriptorSet>,
    camera: Camera,
    way: usize,
    bounces: u32,
    /// Both kinds of light, the straight one, or the rest.
    shown: u32,
    swapped: bool,
    lamp: bool,
    goes_off: bool,
    steps: u32,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let hybrid = Hybrid::new(context, PICTURE, cornell(true), &SHINES)?;
    let light = Radiance::new(context, &hybrid, SIZES)?;
    let composer = shader!("rust/raytracinggi/compose.frag.spv");
    // The shader reads the sets of the hybrid and two textures.
    let composer = unsafe { Composer::new(context, &hybrid, 2, composer) }?;
    let read = WAYS.map(|(way, _)| composer.set(context, &light.images(way)));
    let variant = context.variant.get();
    Ok(Box::new(Bounces {
        read: read.into_iter().collect::<Result<_>>()?,
        hybrid,
        light,
        composer,
        camera: CAMERA,
        way: match variant {
            "raw" => 0,
            "sum" | "sumone" | "off" => 2,
            _ => 1,
        },
        bounces: if variant.ends_with("one") { 1 } else { 2 },
        shown: match variant {
            "direct" => 1,
            "bounced" => 2,
            _ => 0,
        },
        swapped: variant == "swapped",
        lamp: true,
        goes_off: variant == "off",
        steps: 0,
    }))
}

impl Sample for Bounces {
    fn settings(&mut self, rows: &mut Rows) {
        let bounces = [(1, "1"), (2, "2")];
        let mut again = rows.pick("Bounces", &mut self.bounces, &bounces);
        let names = WAYS.map(|way| way.1);
        rows.choice("Against noise", &mut self.way, &names);
        let lights = [(0, "all light"), (1, "direct"), (2, "bounced")];
        rows.pick("Show", &mut self.shown, &lights);
        again |= rows.switch("Lamp", &mut self.lamp);
        again |= rows.switch("Swap the walls", &mut self.swapped);
        if again {
            self.light.reset();
        }
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        let before = (self.bounces, self.swapped, self.lamp);
        if input.pressed(button::CROSS) {
            self.bounces = 3 - self.bounces;
        }
        if input.pressed(button::SQUARE) {
            self.way = (self.way + 1) % WAYS.len();
        }
        if input.pressed(button::TRIANGLE) {
            self.shown = (self.shown + 1) % 3;
        }
        if input.pressed(button::UP) || input.pressed(button::DOWN) {
            self.lamp = input.pressed(button::UP);
        }
        self.swapped ^= input.pressed(button::LEFT) || input.pressed(button::RIGHT);
        self.steps += 1;
        if self.goes_off && self.steps == OFF {
            self.lamp = false;
        }
        self.camera.step(input, seconds);
        // Not through the walls.
        self.camera.rotation.x = self.camera.rotation.x.clamp(-12.0, 12.0);
        self.camera.rotation.y = self.camera.rotation.y.clamp(-30.0, 30.0);
        self.camera.position.z = self.camera.position.z.clamp(-9.0, -3.5);
        let circle = input.pressed(button::CIRCLE);
        if circle {
            self.camera = CAMERA;
        }
        if circle || before != (self.bounces, self.swapped, self.lamp) {
            self.light.reset();
        }
    }

    fn needs(&self) -> u32 {
        match WAYS[self.way].0 {
            Way::Raw => 1,
            Way::Filter => 40,
            Way::Sum if self.goes_off => ENTRY.frames - OFF + 10,
            Way::Sum => ENTRY.frames,
        }
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        Vec::from([("paths_per_pixel", 1), ("bounces", self.bounces.into())])
    }

    fn mode(&self) -> &'static str {
        WAYS[self.way].1
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from([self.hybrid.pass()]);
        passes.extend(self.light.passes(WAYS[self.way].0));
        passes
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let [lamp, outside] = if self.lamp { STRENGTH } else { [0.0; 2] };
        let values = Values {
            camera: self.camera,
            light: LAMP.0,
            size: LAMP.1,
            flags: [self.shown, self.swapped.into(), 0, 0],
            numbers: [lamp, outside, 0.0, 0.0],
        };
        let settings = Settings {
            way: WAYS[self.way].0,
            paths: 1,
            bounces: self.bounces,
            seed: self.steps,
        };
        let map = self.camera.projection(self.hybrid.aspect) * self.camera.view();
        // The rays follow the picture that they start from.
        unsafe {
            self.hybrid.run(frame, slot, &values)?;
            (self.light).run(frame, &self.hybrid, slot, map, &settings)
        }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let set = &self.read[self.way];
        unsafe { self.composer.draw(frame, &self.hybrid, slot, set) };
        Ok(())
    }
}
