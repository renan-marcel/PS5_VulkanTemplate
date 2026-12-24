// SPDX-License-Identifier: GPL-3.0-or-later
//! Cubes in one draw, whose faces choose their picture from an array.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Look, Records},
    gpu::{self, shader},
    input::{Input, button},
    model::{Picture, floats},
    random::Random,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "descriptorindexing",
    group: Group::Graphics,
    title: "Bindless textures",
    about: "One array of textures, indexed in the shader",
    needs: |extras| extras.indexing,
    whole_pad: false,
    // Nothing moves by itself.
    frames: 60,
    controls: "left stick turns, right stick zooms, Circle resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.0, -10.0),
    rotation: Vec3::new(-35.0, 0.0, 0.0),
    angle: 45.0,
    ..Camera::ORBIT
};
const PICTURES: u16 = 32;
const CUBES: u32 = 5;
/// Position, texture coordinates and number of the picture, as `u32`.
type Corner = [u32; 6];

/// The corners of each face, in the order of the original demo.
const FACES: [[[f32; 3]; 4]; 6] = {
    const A: f32 = -1.0;
    const B: f32 = 1.0;
    [
        [[A, A, B], [B, A, B], [B, B, B], [A, B, B]],
        [[B, B, B], [B, B, A], [B, A, A], [B, A, B]],
        [[A, A, A], [B, A, A], [B, B, A], [A, B, A]],
        [[A, A, A], [A, A, B], [A, B, B], [A, B, A]],
        [[B, B, B], [A, B, B], [A, B, A], [B, B, A]],
        [[A, A, A], [B, A, A], [B, A, B], [A, A, B]],
    ]
};

struct DescriptorIndexing {
    aspect: f32,
    corners: Buffer,
    indices: Buffer,
    count: u32,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    pipeline: Pipeline,
    camera: Camera,
}

/// Three by three pixels of any bright color.
fn picture(seed: u16) -> Picture {
    let mut random = Random::seeded(seed);
    let mut part = || (50 + random.up_to(205)) as u8;
    let pixels = (0..9).flat_map(|_| [part(), part(), part(), 255]).collect();
    Picture {
        width: 3,
        height: 3,
        pixels,
    }
}

fn cubes() -> Vec<Corner> {
    let mut random = Random::new();
    let mut out = Vec::new();
    for cube in 0..CUBES {
        let middle = 2.5 * cube as f32 - (CUBES as f32 * 2.5 / 2.0) + 1.25;
        for face in FACES {
            let picture = random.up_to(u32::from(PICTURES) - 1);
            let places = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            for ([x, y, z], [u, v]) in face.into_iter().zip(places) {
                let [x, y, z, u, v] = [x + middle, y, z, u, v].map(f32::to_bits);
                out.push([x, y, z, u, v, picture]);
            }
        }
    }
    out
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    // The original repeats one picture in its test runs.
    let seed = |i| if context.reference { 0 } else { i };
    let pictures = (0..PICTURES)
        .map(|i| gpu::texture(context, &picture(seed(i)), false))
        .collect::<Result<Vec<_>>>()?;
    let repeat = vk::SamplerAddressMode::REPEAT;
    let sampler = gpu::sampler(context, vk::Filter::NEAREST, repeat, 1.0)?;
    let array: Vec<_> = pictures.iter().map(|image| (image, &sampler)).collect();
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex),
        Slot {
            count: u32::from(PICTURES),
            ..Slot::new(1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment)
        },
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let layout = PipelineLayout::new(device, &[&slots], &[])?;

    let corners = cubes();
    let faces = 0..CUBES * 6;
    let indices: Vec<u32> = faces
        .flat_map(|face| [0, 1, 2, 0, 2, 3].map(|corner| face * 4 + corner))
        .collect();
    let look = Look {
        shaders: &[
            Stage::new(
                vertex,
                shader!("descriptorindexing/descriptorindexing.vert.spv"),
            ),
            Stage::new(
                fragment,
                shader!("descriptorindexing/descriptorindexing.frag.spv"),
            ),
        ],
        records: Some(Records {
            bytes: size_of::<Corner>() as u32,
            per_copy: false,
            fields: &[
                (vk::Format::R32G32B32_SFLOAT, 0),
                (vk::Format::R32G32_SFLOAT, 12),
                (vk::Format::R32_SINT, 20),
            ],
        }),
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let make = |data, usage| gpu::buffer(context, data, usage);
    Ok(Box::new(DescriptorIndexing {
        aspect: context.aspect(),
        corners: make(gpu::bytes(&corners), vk::BufferUsageFlags::VERTEX_BUFFER)?,
        indices: make(gpu::bytes(&indices), vk::BufferUsageFlags::INDEX_BUFFER)?,
        count: indices.len() as u32,
        uniforms: draw::uniform_sets(context, 3 * 64, &slots, &[Binding::Textures(&array)])?,
        // The shaders read these records and this set.
        pipeline: unsafe { look.build(&layout) }?,
        layout,
        camera: CAMERA,
    }))
}

impl Sample for DescriptorIndexing {
    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
    }

    fn background(&self) -> [f32; 4] {
        [0.025, 0.025, 0.025, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (buffer, set) = &self.uniforms[slot];
        let projection = self.camera.projection(self.aspect);
        let values = floats(&[projection, self.camera.view(), Mat4::IDENTITY], &[]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            buffer.write(0, gpu::bytes(&values))?;
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, set);
            draw::records(frame, 0, &self.corners);
            frame.keep(&self.indices);
            let (api, commands) = frame.raw();
            let kind = vk::IndexType::UINT32;
            api.cmd_bind_index_buffer(commands, self.indices.raw(), 0, kind);
            api.cmd_draw_indexed(commands, self.count, 1, 0, 0, 0);
        }
        Ok(())
    }
}
