// SPDX-License-Identifier: GPL-3.0-or-later
//! Gives the triangles of the windows to the GPU.
use super::shapes::{PICTURE, Run, Shapes, Vertex, picture};
use crate::{
    Context, Result, SLOTS,
    draw::{self, Blend, Look, Records},
    gpu::{self, shader},
};
use alloc::vec::Vec;
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Device, Pipeline, PipelineLayout, Place,
    Recording, Slot, Stage, vk,
};

const VERTEX: vk::ShaderStageFlags = vk::ShaderStageFlags::VERTEX;
const FRAGMENT: vk::ShaderStageFlags = vk::ShaderStageFlags::FRAGMENT;

/// The data of one frame.
#[derive(Default)]
struct Store {
    vertices: Option<Buffer>,
    indices: Option<Buffer>,
}

pub struct Paint {
    device: Device,
    letters: DescriptorSet,
    layout: PipelineLayout,
    pipeline: Pipeline,
    slots: Vec<Store>,
    runs: Vec<Run>,
    extent: vk::Extent2D,
}

/// Write the data, in a larger buffer if it does not fit.
///
/// # Safety
/// The GPU must not be using the buffer.
unsafe fn fill(
    device: &Device,
    buffer: &mut Option<Buffer>,
    data: &[u8],
    usage: vk::BufferUsageFlags,
) -> Result<()> {
    let old = buffer.take().filter(|buffer| buffer.size() >= data.len());
    let new = match old {
        Some(old) => old,
        None => {
            let size = data.len().next_power_of_two().max(1 << 16);
            Buffer::new(device, size, usage, Place::Host)?
        }
    };
    unsafe { new.write(0, data) }?;
    *buffer = Some(new);
    Ok(())
}

impl Paint {
    pub fn new(context: &Context<'_>) -> Result<Self> {
        let device = context.device;
        let [width, height] = PICTURE.map(|side| side as u32);
        let (format, extent) = (vk::Format::R8G8B8A8_UNORM, vk::Extent2D { width, height });
        let letters = gpu::upload(context, format, extent, &picture(), false)?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let sampler = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
        let slot = Slot::new(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, FRAGMENT);
        let slots = DescriptorLayout::new(device, &[slot])?;
        let letters = DescriptorSet::new(&slots, &[Binding::Texture(&letters, &sampler)])?;
        let range = vk::PushConstantRange::default()
            .stage_flags(VERTEX)
            .size(16);
        let layout = PipelineLayout::new(device, &[&slots], &[range])?;
        let look = Look {
            shaders: &[
                Stage::new(VERTEX, shader!("imgui/ui.vert.spv")),
                Stage::new(FRAGMENT, shader!("imgui/ui.frag.spv")),
            ],
            records: Some(Records {
                bytes: size_of::<Vertex>() as u32,
                per_copy: false,
                fields: &[
                    (vk::Format::R32G32_SFLOAT, 0),
                    (vk::Format::R32G32_SFLOAT, 8),
                    (vk::Format::R8G8B8A8_UNORM, 16),
                ],
            }),
            hidden: false,
            hides: false,
            blend: Blend::Cover,
            colors: &[context.color],
            depth: context.depth,
            ..Look::DEFAULT
        };
        // The shaders read these fields, this set and these constants.
        let pipeline = unsafe { look.build(&layout) }?;
        Ok(Self {
            device: device.clone(),
            letters,
            layout,
            pipeline,
            slots: (0..SLOTS).map(|_| Store::default()).collect(),
            runs: Vec::new(),
            extent: context.extent,
        })
    }

    /// Draw the windows in the open pass, over what is there. Returns how many
    /// vertices and indices they have.
    ///
    /// # Safety
    /// As for [`crate::Sample::draw`].
    pub unsafe fn draw<'a>(
        &mut self,
        frame: &mut Recording,
        slot: usize,
        windows: impl Iterator<Item = &'a Shapes>,
    ) -> Result<[usize; 2]> {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        self.runs.clear();
        for shapes in windows {
            let first = vertices.len() as u32;
            vertices.extend_from_slice(&shapes.vertices);
            indices.extend(shapes.indices.iter().map(|index| first + index));
            self.runs.extend_from_slice(&shapes.runs);
        }
        let counts = [vertices.len(), indices.len()];
        if indices.is_empty() {
            return Ok(counts);
        }
        let vk::Extent2D { width, height } = self.extent;
        let scale = [2.0 / width as f32, 2.0 / height as f32, -1.0, -1.0];
        let (device, store) = (&self.device, &mut self.slots[slot]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout. The indices are those of the vertices.
        unsafe {
            let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
            fill(device, &mut store.vertices, gpu::bytes(&vertices), usage)?;
            let usage = vk::BufferUsageFlags::INDEX_BUFFER;
            fill(device, &mut store.indices, gpu::bytes(&indices), usage)?;
            let (Some(vertices), Some(indices)) = (&store.vertices, &store.indices) else {
                return Ok(counts);
            };
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, &self.letters);
            draw::push(frame, &self.layout, VERTEX, &scale.map(f32::to_bits));
            draw::view_all(frame, self.extent);
            draw::records(frame, 0, vertices);
            frame.keep(indices);
            let (api, commands) = frame.raw();
            api.cmd_bind_index_buffer(commands, indices.raw(), 0, vk::IndexType::UINT32);
            let mut first = 0;
            for run in &self.runs {
                let [x, y] = run.clip.min.max(glam::Vec2::ZERO).to_array();
                let size = run.clip.size();
                let clip = vk::Rect2D {
                    offset: vk::Offset2D {
                        x: x as i32,
                        y: y as i32,
                    },
                    extent: vk::Extent2D {
                        width: size.x as u32,
                        height: size.y as u32,
                    },
                };
                api.cmd_set_scissor(commands, 0, &[clip]);
                api.cmd_draw_indexed(commands, run.count, 1, first, 0, 0);
                first += run.count;
            }
        }
        Ok(counts)
    }
}
