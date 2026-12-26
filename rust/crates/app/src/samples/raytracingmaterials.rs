// SPDX-License-Identifier: GPL-3.0-or-later
//! Three uses of one mesh, whose materials are found through the shader table
//! and a list.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    gpu::shader,
    input::{Input, button},
    metrics::Pass,
    model::Model,
    rays::{self, Canvases, Material, Object, Tracer, World, closest, size},
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{RayGroups, Recording, Stage, vk};

pub const ENTRY: Entry = Entry {
    name: "raytracingmaterials",
    group: Group::Rays,
    title: "Materials for rays",
    about: "Clay, gold and light on the same mesh, each with its own shader or numbers",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 90,
    controls: "left stick turns, right stick zooms, Cross moves the materials to the next object, \
               Square shows one object alone, Triangle shows the number of each object, Circle \
               resets the camera",
    create,
};

/// Other materials, objects listed backwards, one alone, numbers, and less rays.
pub const VARIANTS: &[&str] = &["next", "backwards", "alone", "ids", "nextids", "540"];

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.85, -5.6),
    rotation: Vec3::new(-14.0, 18.0, 0.0),
    angle: 45.0,
    far: 100.0,
    flip: true,
    ..Camera::ORBIT
};
const SIZES: [vk::Extent2D; 2] = [size(1920, 1080), size(960, 540)];
/// Shader of the table and numbers of each material. The last one is the floor's.
const MATERIALS: [(u32, Material); 4] = [
    (0, material(Vec3::new(0.72, 0.30, 0.20), 0.0)),
    (0, material(Vec3::new(1.00, 0.78, 0.36), 1.0)),
    (1, material(Vec3::new(0.35, 0.80, 1.00), 1.1)),
    (0, material(Vec3::ONE, 0.0)),
];
const FLOOR: u8 = 0x80;

const fn material(color: Vec3, number: f32) -> Material {
    Material {
        color,
        kind: 0,
        numbers: [number, 0.0, 0.0, 0.0],
    }
}

/// A piece of a board game, one meter high.
fn piece() -> Model {
    let mut line = Vec::from([
        [0.0, 0.0],
        [0.40, 0.0],
        [0.42, 0.03],
        [0.42, 0.10],
        [0.36, 0.15],
        [0.25, 0.20],
        [0.17, 0.30],
        [0.13, 0.45],
        [0.13, 0.55],
        [0.22, 0.60],
        [0.22, 0.63],
    ]);
    // The ball at its top.
    line.extend((0..=16).map(|at| {
        let turn =
            glam::Vec2::from_angle((at as f32 / 16.0 * 1.7 - 0.7) * core::f32::consts::FRAC_PI_2);
        [turn.x * 0.2, 0.8 + turn.y * 0.2]
    }));
    let mut model = Model::empty();
    model.turned(Vec3::ZERO, &line, 64, Vec3::ONE);
    model
}

fn floor() -> Model {
    let mut model = Model::empty();
    for z in -8..8 {
        for x in -8..8 {
            let middle = Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5);
            let light = if (x + z) & 1 == 0 { 0.66 } else { 0.42 };
            model.sheet(middle, Vec3::Z * 0.5, Vec3::X * 0.5, Vec3::splat(light));
        }
    }
    model
}

/// Every object, with the materials moved by `turn`.
fn objects(turn: usize, backwards: bool) -> Result<Vec<Object>> {
    let places = [
        (Vec3::new(-1.45, 0.0, 0.0), Vec3::new(1.5, 1.2, 1.5)),
        (Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.4, 1.8, 1.4)),
        // Flat from one side: its normals need more than a turn.
        (Vec3::new(1.45, 0.0, 0.0), Vec3::new(1.7, 1.4, 0.7)),
    ];
    let mut out: Vec<_> = (0..3)
        .zip(places)
        .map(|(id, (middle, scale))| {
            let material = (id + turn) % 3;
            Object {
                mesh: 0,
                place: Mat4::from_translation(middle) * Mat4::from_scale(scale),
                material: material as u32,
                id: id as u32,
                mask: 1 << id,
                record: MATERIALS[material].0,
            }
        })
        .collect();
    out.push(Object {
        mesh: 1,
        place: Mat4::IDENTITY,
        material: 3,
        id: 3,
        mask: FLOOR,
        record: MATERIALS[3].0,
    });
    if backwards {
        out.reverse();
    }
    Ok(out)
}

struct Materials {
    aspect: f32,
    canvases: Canvases,
    tracer: Tracer,
    camera: Camera,
    turn: usize,
    /// Zero is all of them.
    alone: u8,
    ids: bool,
    size: usize,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    type On = vk::ShaderStageFlags;
    let variant = context.variant.get();
    let slots = rays::slots(context, On::RAYGEN_KHR | On::CLOSEST_HIT_KHR, 4)?;
    let world = World::new(context, &[piece(), floor()], &MATERIALS.map(|(_, m)| m))?;
    let placed = [0, 1, 2].map(|turn| {
        let objects = objects(turn, variant == "backwards")?;
        world.place(context, &objects)
    });
    let placed = placed.into_iter().collect::<Result<Vec<_>>>()?;
    let scenes: Vec<_> = placed.iter().map(|placed| world.bindings(placed)).collect();
    let scenes: Vec<_> = scenes.iter().map(|scene| &scene[..]).collect();
    let canvases = Canvases::new(context, &SIZES, &slots, rays::CAMERA, &scenes)?;
    let shaders = [
        Stage::new(
            On::RAYGEN_KHR,
            shader!("rust/raytracingmaterials/look.rgen.spv"),
        ),
        Stage::new(
            On::MISS_KHR,
            shader!("rust/raytracingmaterials/nothing.rmiss.spv"),
        ),
        Stage::new(
            On::MISS_KHR,
            shader!("rust/raytracingmaterials/open.rmiss.spv"),
        ),
        Stage::new(
            On::CLOSEST_HIT_KHR,
            shader!("rust/raytracingmaterials/solid.rchit.spv"),
        ),
        Stage::new(
            On::CLOSEST_HIT_KHR,
            shader!("rust/raytracingmaterials/glow.rchit.spv"),
        ),
    ];
    let groups = RayGroups {
        first: &[0],
        miss: &[1, 2],
        hit: &[closest(3), closest(4)],
        call: &[],
    };
    Ok(Box::new(Materials {
        aspect: context.aspect(),
        canvases,
        // The shaders read these slots.
        tracer: unsafe { Tracer::new(context, &[&slots], 0, &shaders, &groups) }?,
        camera: CAMERA,
        turn: usize::from(variant.starts_with("next")),
        alone: if variant == "alone" { 2 } else { 0 },
        ids: variant.ends_with("ids"),
        size: usize::from(variant == "540"),
    }))
}

impl Sample for Materials {
    fn settings(&mut self, rows: &mut Rows) {
        let turns = ["as they are", "one further", "two further"];
        rows.choice("Materials", &mut self.turn, &turns);
        let objects = [
            (0, "all"),
            (1, "the first"),
            (2, "the second"),
            (3, "the third"),
        ];
        rows.pick("Objects", &mut self.alone, &objects);
        rows.switch("Show their numbers", &mut self.ids);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            self.turn = (self.turn + 1) % 3;
        }
        if input.pressed(button::SQUARE) {
            self.alone = (self.alone + 1) % 4;
        }
        self.ids ^= input.pressed(button::TRIANGLE);
        self.camera.step(input, seconds);
        // Stay over the floor.
        self.camera.rotation.x = self.camera.rotation.x.clamp(-85.0, -3.0);
        self.camera.position.z = self.camera.position.z.clamp(-12.0, -2.5);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
    }

    fn mode(&self) -> &'static str {
        ["all objects", "the first", "the second", "the third"][usize::from(self.alone)]
    }

    fn passes(&self) -> Vec<Pass> {
        Vec::from([self.canvases.pass(self.size)])
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let seen = match self.alone {
            0 => 0xFF,
            at => FLOOR | 1 << (at - 1),
        };
        let flags = [self.ids.into(), u32::from(seen), 0, 0];
        let camera = rays::camera(&self.camera, self.aspect, flags);
        let what = [self.size, self.turn];
        // The tracer has the slots of the canvases.
        unsafe { (self.canvases).run(frame, slot, what, &self.tracer, &camera) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.canvases.draw(frame, slot, self.size) };
        Ok(())
    }
}
