// SPDX-License-Identifier: GPL-3.0-or-later
//! Glass that bends, mirrors and colors light, in front of a pattern.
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
use alloc::{boxed::Box, format, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{RayGroups, Recording, Stage, vk};

pub const ENTRY: Entry = Entry {
    name: "raytracingrefractions",
    group: Group::Rays,
    title: "Light through glass",
    about: "A ball and a prism of glass that bend, mirror and color light",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 100,
    controls: "left stick turns, right stick zooms, Cross changes the object, Square its material, \
               Triangle shows how many surfaces light meets, up and down change the resolution, \
               left and right the limit of rays, Circle resets the camera",
    create,
};

/// No glass, and glass that is like air. Then objects, materials, the number of
/// surfaces, the smallest load, and other limits and sizes.
pub const VARIANTS: &[&str] = &[
    "none", "air", "ball", "prism", "diamond", "water", "count", "two", "many", "1080",
];

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.9, -5.2),
    rotation: Vec3::new(-10.0, 14.0, 0.0),
    angle: 45.0,
    far: 100.0,
    flip: true,
    ..Camera::ORBIT
};
const SIZES: [vk::Extent2D; 2] = [size(960, 540), size(1920, 1080)];
/// Name, index, and how strong it takes light away.
const GLASS: [(&str, f32, f32); 4] = [
    ("glass", 1.5, 1.0),
    ("diamond", 2.42, 0.25),
    ("water", 1.33, 0.6),
    ("air", 1.0, 0.0),
];
/// The last one is only for tests.
const OBJECTS: [&[usize]; 4] = [&[0, 1], &[0], &[1], &[]];
/// A ball needs three: in, out, and what is behind it.
const LIMITS: [u32; 4] = [3, 8, 16, 32];
const MATTE: u8 = 1;
const CLEAR: u8 = 2;

fn ball() -> Model {
    let mut model = Model::empty();
    model.ball(Vec3::ZERO, 0.8, 96, Vec3::ONE);
    model
}

/// Three sides that stand, a top and a bottom.
fn prism() -> Model {
    let mut model = Model::empty();
    let corner = |at: usize, y: f32| {
        let turn = glam::Vec2::from_angle(at as f32 / 3.0 * core::f32::consts::TAU);
        Vec3::new(turn.y * 0.75, y, turn.x * 0.75)
    };
    for at in 0..3 {
        let [a, b] = [corner(at, 0.0), corner(at + 1, 0.0)];
        let up = Vec3::Y * 0.85;
        model.sheet((a + b) / 2.0 + up, (b - a) / 2.0, up, Vec3::ONE);
    }
    model.triangle([0, 1, 2].map(|at| corner(at, 1.7)), Vec3::ONE);
    model.triangle([2, 1, 0].map(|at| corner(at, 0.0)), Vec3::ONE);
    model
}

/// A floor and a wall with squares, and a red post.
fn room() -> Model {
    let mut model = Model::empty();
    let squares = |x: i32, y: i32, colors: [Vec3; 2]| colors[((x + y) & 1) as usize];
    for y in 0..16 {
        for x in -8..8 {
            let at = |y: i32| y as f32 * 0.5 + 0.25;
            let half = 0.25;
            model.sheet(
                Vec3::new(at(x), 0.0, at(y) - 3.0),
                Vec3::Z * half,
                Vec3::X * half,
                squares(x, y, [Vec3::splat(0.72), Vec3::splat(0.34)]),
            );
            if y < 8 {
                model.sheet(
                    Vec3::new(at(x), at(y), -3.0),
                    Vec3::X * half,
                    Vec3::Y * half,
                    squares(
                        x,
                        y,
                        [Vec3::new(0.86, 0.80, 0.66), Vec3::new(0.16, 0.34, 0.46)],
                    ),
                );
            }
        }
    }
    model.column(
        Vec3::new(0.15, 0.0, -1.6),
        0.1,
        1.6,
        24,
        Vec3::new(0.8, 0.1, 0.08),
    );
    model
}

struct Refractions {
    aspect: f32,
    canvases: Canvases,
    tracer: Tracer,
    camera: Camera,
    objects: usize,
    glass: usize,
    limit: usize,
    size: usize,
    count: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    type On = vk::ShaderStageFlags;
    let slots = rays::slots(context, On::RAYGEN_KHR | On::CLOSEST_HIT_KHR, 4)?;
    let material = |kind, color| Material {
        color,
        kind,
        numbers: [0.0; 4],
    };
    let materials = [
        material(1, Vec3::new(0.55, 0.12, 0.28)),
        material(1, Vec3::new(0.70, 0.28, 0.08)),
        material(0, Vec3::ONE),
    ];
    let world = World::new(context, &[ball(), prism(), room()], &materials)?;
    let placed = OBJECTS.map(|objects| {
        // They almost touch the floor.
        let places = [Vec3::new(-0.85, 0.82, 0.0), Vec3::new(1.0, 0.02, -0.1)];
        let clear = objects.iter().map(|&at| Object {
            mesh: at,
            place: Mat4::from_translation(places[at]) * Mat4::from_rotation_y(0.35),
            material: at as u32,
            id: at as u32,
            mask: CLEAR,
            record: 0,
        });
        let room = Object {
            mesh: 2,
            place: Mat4::IDENTITY,
            material: 2,
            id: 2,
            mask: MATTE,
            record: 0,
        };
        let all: Vec<_> = clear.chain([room]).collect();
        world.place(context, &all)
    });
    let placed = placed.into_iter().collect::<Result<Vec<_>>>()?;
    let scenes: Vec<_> = placed.iter().map(|placed| world.bindings(placed)).collect();
    let scenes: Vec<_> = scenes.iter().map(|scene| &scene[..]).collect();
    let canvases = Canvases::new(context, &SIZES, &slots, rays::CAMERA, &scenes)?;
    let shaders = [
        Stage::new(
            On::RAYGEN_KHR,
            shader!("rust/raytracingrefractions/look.rgen.spv"),
        ),
        Stage::new(
            On::MISS_KHR,
            shader!("rust/raytracingrefractions/nothing.rmiss.spv"),
        ),
        Stage::new(
            On::MISS_KHR,
            shader!("rust/raytracingrefractions/open.rmiss.spv"),
        ),
        Stage::new(
            On::CLOSEST_HIT_KHR,
            shader!("rust/raytracingrefractions/surface.rchit.spv"),
        ),
    ];
    let groups = RayGroups {
        first: &[0],
        miss: &[1, 2],
        hit: &[closest(3)],
        call: &[],
    };
    let variant = context.variant.get();
    let glass = GLASS.iter().position(|&(name, ..)| name == variant);
    Ok(Box::new(Refractions {
        aspect: context.aspect(),
        canvases,
        // The shaders read these slots.
        tracer: unsafe { Tracer::new(context, &[&slots], 0, &shaders, &groups) }?,
        camera: CAMERA,
        objects: match variant {
            "ball" | "two" => 1,
            "prism" => 2,
            "none" => 3,
            _ => 0,
        },
        glass: glass.unwrap_or(0),
        limit: match variant {
            "two" => 0,
            "many" => 3,
            _ => 1,
        },
        size: usize::from(variant == "1080"),
        count: variant == "count",
    }))
}

impl Sample for Refractions {
    fn settings(&mut self, rows: &mut Rows) {
        let objects = ["both", "ball", "prism"];
        rows.choice("Objects", &mut self.objects, &objects);
        rows.choice("Material", &mut self.glass, &GLASS.map(|glass| glass.0));
        rows.switch("Count the surfaces", &mut self.count);
        let names = SIZES.map(|size| format!("{} lines", size.height));
        rows.choice("Resolution", &mut self.size, &names);
        let limits = LIMITS.map(|limit| format!("{limit}"));
        rows.choice("Most rays", &mut self.limit, &limits);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            // Always with glass.
            self.objects = (self.objects + 1) % (OBJECTS.len() - 1);
        }
        if input.pressed(button::SQUARE) {
            self.glass = (self.glass + 1) % GLASS.len();
        }
        self.count ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::UP) {
            self.size = SIZES.len() - 1;
        }
        if input.pressed(button::DOWN) {
            self.size = 0;
        }
        if input.pressed(button::RIGHT) {
            self.limit = (self.limit + 1).min(LIMITS.len() - 1);
        }
        if input.pressed(button::LEFT) {
            self.limit = self.limit.saturating_sub(1);
        }
        self.camera.step(input, seconds);
        // Stay over the floor and in front of the wall.
        let Camera {
            rotation, position, ..
        } = &mut self.camera;
        rotation.x = rotation.x.clamp(-60.0, -2.0);
        rotation.y = rotation.y.clamp(-70.0, 70.0);
        position.z = position.z.clamp(-9.0, -2.0);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        Vec::from([("most_rays_per_pixel", LIMITS[self.limit].into())])
    }

    fn mode(&self) -> &'static str {
        GLASS[self.glass].0
    }

    fn passes(&self) -> Vec<Pass> {
        Vec::from([self.canvases.pass(self.size)])
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (_, index, taken) = GLASS[self.glass];
        let flags = [
            index.to_bits(),
            LIMITS[self.limit],
            taken.to_bits(),
            self.count.into(),
        ];
        let camera = rays::camera(&self.camera, self.aspect, flags);
        let what = [self.size, self.objects];
        // The tracer has the slots of the canvases.
        unsafe { (self.canvases).run(frame, slot, what, &self.tracer, &camera) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.canvases.draw(frame, slot, self.size) };
        Ok(())
    }
}
