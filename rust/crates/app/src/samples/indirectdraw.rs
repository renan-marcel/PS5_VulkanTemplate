// SPDX-License-Identifier: GPL-3.0-or-later
//! Many plants whose draw commands come from the GPU's own memory.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh, Records},
    gpu::{self, Shape, shader},
    input::{Input, button},
    model::floats,
    random::Random,
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use core::f32::consts::{PI, TAU};
use glam::{Vec2, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "indirectdraw",
    group: Group::Graphics,
    title: "Indirect drawing",
    about: "Draw calls that the GPU reads from a buffer",
    needs: |_| true,
    whole_pad: false,
    // Nothing moves by itself.
    frames: 60,
    controls: "left stick walks, right stick looks, Circle resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.4, 1.25, 0.0),
    rotation: Vec3::new(-12.0, 159.0, 0.0),
    far: 512.0,
    walk: Some(5.0),
    ..Camera::ORBIT
};
/// Copies of each kind of plant.
const COPIES: u32 = 2048;
const RADIUS: f32 = 25.0;
/// Position, turn, size and number of the picture, as `u32`.
type Plant = [u32; 8];
type Command = vk::DrawIndexedIndirectCommand;

struct IndirectDraw {
    aspect: f32,
    plants: Mesh,
    ground: Mesh,
    sky: Mesh,
    places: Buffer,
    commands: Buffer,
    /// Commands that one call may run.
    at_once: u32,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    draw_plants: Pipeline,
    draw_ground: Pipeline,
    draw_sky: Pipeline,
    camera: Camera,
}

fn scatter(kinds: u32) -> Vec<Plant> {
    let mut random = Random::new();
    let plant = |i| {
        let around = Vec2::from_angle(TAU * random.unit());
        let up = 1.0 - 2.0 * random.unit();
        let side = Vec2::splat(1.0 - up * up).max(Vec2::ZERO).powf(0.5).x;
        let turn = PI * random.unit();
        let size = 1.0 + random.unit() * 2.0;
        let place = Vec2::new(side * around.x, up) * RADIUS;
        let [x, y, z] = [place.x, 0.0, place.y].map(f32::to_bits);
        [x, y, z, 0, turn.to_bits(), 0, size.to_bits(), i / COPIES]
    };
    (0..kinds * COPIES).map(plant).collect()
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let plants = Mesh::read(context, "assets/models/ps5/plants.gltf")?;
    // Each part of the model is one kind of plant.
    let commands: Vec<_> = (plants.parts.iter().zip(0..))
        .map(|(part, kind)| Command {
            index_count: part.count,
            instance_count: COPIES,
            first_index: part.first,
            vertex_offset: 0,
            first_instance: kind * COPIES,
        })
        .collect();
    let places = scatter(commands.len() as u32);
    let path = "assets/textures/ps5/texturearray_plants_rgba.ktx";
    let leaves = gpu::read(context, path, Shape::Array)?;
    let path = "assets/textures/ps5/ground_dry_rgba.ktx";
    let earth = gpu::read(context, path, Shape::Flat)?;
    let linear = vk::Filter::LINEAR;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let edge = gpu::sampler(context, linear, edge, 16.0)?;
    let repeat = gpu::sampler(context, linear, vk::SamplerAddressMode::REPEAT, 16.0)?;

    let picture = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex),
        Slot::new(1, picture, fragment),
        Slot::new(2, picture, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let pictures = [
        Binding::Texture(&leaves, &edge),
        Binding::Texture(&earth, &repeat),
    ];
    let uniforms = draw::uniform_sets(context, 2 * 64, &slots, &pictures)?;
    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let ground = Look {
        shaders: &[
            Stage::new(vertex, shader!("indirectdraw/ground.vert.spv")),
            Stage::new(fragment, shader!("indirectdraw/ground.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Texture, Field::Color],
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let leafy = Look {
        shaders: &[
            Stage::new(vertex, shader!("indirectdraw/indirectdraw.vert.spv")),
            Stage::new(fragment, shader!("indirectdraw/indirectdraw.frag.spv")),
        ],
        records: Some(Records {
            bytes: size_of::<Plant>() as u32,
            per_copy: true,
            fields: &[
                (vk::Format::R32G32B32_SFLOAT, 0),
                (vk::Format::R32G32B32_SFLOAT, 12),
                (vk::Format::R32_SFLOAT, 24),
                (vk::Format::R32_SINT, 28),
            ],
        }),
        // Leaves have two sides.
        cull: vk::CullModeFlags::NONE,
        ..ground
    };
    let sky = Look {
        shaders: &[
            Stage::new(vertex, shader!("indirectdraw/skysphere.vert.spv")),
            Stage::new(fragment, shader!("indirectdraw/skysphere.frag.spv")),
        ],
        cull: vk::CullModeFlags::FRONT,
        hides: false,
        ..ground
    };
    let usage = vk::BufferUsageFlags::INDIRECT_BUFFER;
    Ok(Box::new(IndirectDraw {
        aspect: context.aspect(),
        plants,
        ground: Mesh::read(context, "assets/models/ps5/ground_disc.gltf")?,
        sky: Mesh::read(context, "assets/models/ps5/skysphere.gltf")?,
        places: gpu::buffer(
            context,
            gpu::bytes(&places),
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?,
        at_once: match context.features.multi_draw_indirect {
            vk::TRUE => commands.len() as u32,
            _ => 1,
        },
        commands: gpu::buffer(context, gpu::bytes(&commands), usage)?,
        uniforms,
        // The shaders read these fields and this set.
        draw_plants: unsafe { leafy.build(&layout) }?,
        draw_ground: unsafe { ground.build(&layout) }?,
        draw_sky: unsafe { sky.build(&layout) }?,
        layout,
        camera: CAMERA,
    }))
}

impl Sample for IndirectDraw {
    fn settings(&mut self, rows: &mut Rows) {
        let kinds = self.commands.size() / size_of::<Command>();
        rows.fact("Objects", &format!("{}", kinds * COPIES as usize));
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
    }

    fn background(&self) -> [f32; 4] {
        [0.18, 0.27, 0.5, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (buffer, set) = &self.uniforms[slot];
        let matrices = [self.camera.projection(self.aspect), self.camera.view()];
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            buffer.write(0, gpu::bytes(&floats(&matrices, &[])))?;
            draw::bind(frame, &self.layout, 0, set);
            frame.bind_pipeline(&self.draw_sky, &[]);
            self.sky.draw(frame, 1);
            frame.bind_pipeline(&self.draw_ground, &[]);
            self.ground.draw(frame, 1);
            frame.bind_pipeline(&self.draw_plants, &[]);
            self.plants.bind(frame);
            draw::records(frame, 1, &self.places);
            frame.keep(&self.commands);
            let (api, commands) = frame.raw();
            let (from, size) = (self.commands.raw(), size_of::<Command>());
            let count = self.commands.size() / size;
            for first in (0..count).step_by(self.at_once.max(1) as usize) {
                let offset = (first * size) as u64;
                let stride = size as u32;
                api.cmd_draw_indexed_indirect(commands, from, offset, self.at_once, stride);
            }
        }
        Ok(())
    }
}
