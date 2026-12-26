// SPDX-License-Identifier: GPL-3.0-or-later
//! The first rays: a triangle, or three balls, and nothing else.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    gpu::{self, shader},
    input::{Input, button},
    metrics::Pass,
    model::{Model, Vertex},
    rays::{self, Canvases, Copied, Shape, Tracer, closest, size},
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{AccelerationStructure, Binding, RayGroups, Recording, Stage, vk};

pub const ENTRY: Entry = Entry {
    name: "raytracingbasic",
    group: Group::Rays,
    title: "First rays",
    about: "One ray for every pixel, and no triangle is ever drawn",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 60,
    controls: "left stick turns, right stick zooms, Cross changes between the triangle and three \
               balls, Square changes the resolution, Triangle shows what the rays hit, Circle \
               resets the camera",
    create,
};

/// The balls, what rays hit, and less rays.
pub const VARIANTS: &[&str] = &["balls", "mask", "ballmask", "small", "540"];

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.0, -2.5),
    far: 512.0,
    ..Camera::ORBIT
};
const SIZES: [vk::Extent2D; 3] = [size(256, 256), size(960, 540), size(1920, 1080)];
const MODES: [[&str; 3]; 2] = [
    ["triangle, 256", "triangle, 540", "triangle, 1080"],
    ["balls, 256", "balls, 540", "balls, 1080"],
];

struct Basic {
    aspect: f32,
    canvases: Canvases,
    tracer: Tracer,
    camera: Camera,
    balls: bool,
    size: usize,
    mask: bool,
}

fn triangle(context: &Context<'_>) -> Result<AccelerationStructure> {
    let points = [[1.0_f32, 1.0, 0.0], [-1.0, 1.0, 0.0], [0.0, -1.0, 0.0]];
    let shape = Shape {
        vertices: gpu::bytes(&points),
        stride: 12,
        indices: &[0, 1, 2],
        opaque: true,
    };
    let shape = rays::shape(context, &shape)?;
    rays::scene(context, &[Copied::new(&shape, Mat4::IDENTITY, 0)])
}

fn balls(context: &Context<'_>) -> Result<AccelerationStructure> {
    let mut model = Model::empty();
    model.ball(Vec3::ZERO, 1.0, 64, Vec3::ONE);
    let shape = Shape {
        vertices: gpu::bytes(&model.vertices),
        stride: size_of::<Vertex>(),
        indices: &model.indices,
        opaque: true,
    };
    let shape = rays::shape(context, &shape)?;
    let copies = [(-1.1, 0.3, 0.45), (0.0, 0.0, 0.6), (1.05, 0.25, 0.35)];
    let copies: Vec<_> = (0..)
        .zip(copies)
        .map(|(id, (x, y, radius))| {
            let place = Mat4::from_translation(Vec3::new(x, y, 0.0));
            Copied {
                // The shader of the balls is the second one.
                record: 1,
                ..Copied::new(&shape, place * Mat4::from_scale(Vec3::splat(radius)), id)
            }
        })
        .collect();
    rays::scene(context, &copies)
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    type On = vk::ShaderStageFlags;
    let slots = rays::slots(context, On::RAYGEN_KHR, 0)?;
    let scenes = [triangle(context)?, balls(context)?];
    let scenes = scenes.each_ref().map(|scene| [Binding::Scene(scene)]);
    let scenes = [&scenes[0][..], &scenes[1]];
    let canvases = Canvases::new(context, &SIZES, &slots, rays::CAMERA, &scenes)?;

    let shaders = [
        Stage::new(
            On::RAYGEN_KHR,
            shader!("rust/raytracingbasic/look.rgen.spv"),
        ),
        Stage::new(On::MISS_KHR, shader!("rust/raytracingbasic/sky.rmiss.spv")),
        Stage::new(
            On::CLOSEST_HIT_KHR,
            shader!("rust/raytracingbasic/inside.rchit.spv"),
        ),
        Stage::new(
            On::CLOSEST_HIT_KHR,
            shader!("rust/raytracingbasic/ball.rchit.spv"),
        ),
    ];
    let groups = RayGroups {
        first: &[0],
        miss: &[1],
        hit: &[closest(2), closest(3)],
        call: &[],
    };
    let variant = context.variant.get();
    Ok(Box::new(Basic {
        aspect: context.aspect(),
        canvases,
        // The shaders read these slots.
        tracer: unsafe { Tracer::new(context, &[&slots], 0, &shaders, &groups) }?,
        camera: CAMERA,
        balls: matches!(variant, "balls" | "ballmask"),
        size: match variant {
            "small" => 0,
            "540" => 1,
            _ => 2,
        },
        mask: matches!(variant, "mask" | "ballmask"),
    }))
}

impl Sample for Basic {
    fn settings(&mut self, rows: &mut Rows) {
        let scenes = [(false, "triangle"), (true, "three balls")];
        rows.pick("Scene", &mut self.balls, &scenes);
        let names = SIZES.map(|size| format!("{} lines", size.height));
        rows.choice("Resolution", &mut self.size, &names);
        rows.switch("Show the hits", &mut self.mask);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.balls ^= input.pressed(button::CROSS);
        self.mask ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::SQUARE) {
            self.size = (self.size + 1) % SIZES.len();
        }
        self.camera.step(input, seconds);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
    }

    fn mode(&self) -> &'static str {
        MODES[usize::from(self.balls)][self.size]
    }

    fn passes(&self) -> Vec<Pass> {
        Vec::from([self.canvases.pass(self.size)])
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let flags = [self.mask.into(), 0, 0, 0];
        let camera = rays::camera(&self.camera, self.aspect, flags);
        let what = [self.size, usize::from(self.balls)];
        // The tracer has the slots of the canvases.
        unsafe { (self.canvases).run(frame, slot, what, &self.tracer, &camera) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.canvases.draw(frame, slot, self.size) };
        Ok(())
    }
}
