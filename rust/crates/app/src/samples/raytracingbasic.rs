// SPDX-License-Identifier: GPL-3.0-or-later
//! The first rays: a triangle, or three balls, and nothing else.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Look},
    gpu::{self, shader},
    input::{Input, button},
    metrics::Pass,
    model::{Model, Vertex},
    rays::{self, Copied, Shape, Tracer},
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    AccelerationStructure, Binding, Buffer, DescriptorLayout, DescriptorSet, Hit, Image, Pipeline,
    PipelineLayout, RayGroups, Recording, Role, Slot, Stage, vk,
};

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

const fn size(width: u32, height: u32) -> vk::Extent2D {
    vk::Extent2D { width, height }
}

struct Slotted {
    uniform: Buffer,
    /// One for each size, with its set for each scene.
    images: Vec<(Image, [DescriptorSet; 2], DescriptorSet)>,
}

struct Basic {
    aspect: f32,
    slots: Vec<Slotted>,
    tracer: Tracer,
    layout: PipelineLayout,
    show: Pipeline,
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
    let device = context.device;
    let slots = DescriptorLayout::new(
        device,
        &[
            Slot::new(
                0,
                vk::DescriptorType::ACCELERATION_STRUCTURE_KHR,
                On::RAYGEN_KHR,
            ),
            Slot::new(1, vk::DescriptorType::STORAGE_IMAGE, On::RAYGEN_KHR),
            Slot::new(2, vk::DescriptorType::UNIFORM_BUFFER, On::RAYGEN_KHR),
        ],
    )?;
    let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let show_slots = DescriptorLayout::new(device, &[Slot::new(0, kind, On::FRAGMENT)])?;
    let scenes = [triangle(context)?, balls(context)?];
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;

    let slotted = gpu::uniforms(context, rays::CAMERA)?
        .into_iter()
        .map(|uniform| {
            let images = SIZES.map(|extent| -> Result<_> {
                let image = rays::canvas(context, vk::Format::R8G8B8A8_UNORM, extent)?;
                let set = |scene| {
                    let bindings = [
                        Binding::Scene(scene),
                        Binding::StorageImage(&image),
                        Binding::Uniform(&uniform),
                    ];
                    DescriptorSet::new(&slots, &bindings)
                };
                let sets = [set(&scenes[0])?, set(&scenes[1])?];
                let shown = DescriptorSet::new(&show_slots, &[Binding::Texture(&image, &smooth)])?;
                Ok((image, sets, shown))
            });
            let images = images.into_iter().collect::<Result<_>>()?;
            Ok(Slotted { uniform, images })
        });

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
    let hit = |at| Hit {
        closest: Some(at),
        ..Hit::default()
    };
    let groups = RayGroups {
        first: &[0],
        miss: &[1],
        hit: &[hit(2), hit(3)],
        call: &[],
    };
    let layout = PipelineLayout::new(device, &[&show_slots], &[])?;
    let show = Look {
        shaders: &[
            Stage::new(On::VERTEX, shader!("rust/ssao/cover.vert.spv")),
            Stage::new(
                On::FRAGMENT,
                shader!("rust/multithreadrecording/show.frag.spv"),
            ),
        ],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let variant = context.variant.get();
    Ok(Box::new(Basic {
        aspect: context.aspect(),
        slots: slotted.collect::<Result<_>>()?,
        // The shaders read these slots.
        tracer: unsafe { Tracer::new(context, &slots, 0, &shaders, &groups) }?,
        show: unsafe { show.build(&layout) }?,
        layout,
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
        Vec::from([Pass {
            name: "rays",
            extent: SIZES[self.size],
        }])
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let slot = &self.slots[slot];
        let (image, sets, _) = &slot.images[self.size];
        let flags = [self.mask.into(), 0, 0, 0];
        let camera = rays::camera(&self.camera, self.aspect, flags);
        frame.keep(image);
        let (api, commands) = frame.raw();
        // The GPU finished the last frame of this slot.
        unsafe {
            slot.uniform.write(0, gpu::bytes(&camera))?;
            image.change(api, commands, Role::NEW, Role::RAY_STORAGE);
            let set = &sets[usize::from(self.balls)];
            self.tracer.run(frame, set, &[], 0, SIZES[self.size])?;
            let (api, commands) = frame.raw();
            image.change(api, commands, Role::RAY_STORAGE, Role::FRAGMENT_TEXTURE);
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (.., set) = &self.slots[slot].images[self.size];
        // Everything matches the layout.
        unsafe {
            frame.bind_pipeline(&self.show, &[]);
            draw::bind(frame, &self.layout, 0, set);
            draw::cover(frame);
        }
        Ok(())
    }
}
