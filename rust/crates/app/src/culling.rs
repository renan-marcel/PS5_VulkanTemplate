// SPDX-License-Identifier: GPL-3.0-or-later
//! The GPU chooses what to draw: it leaves out what the camera does not see,
//! and takes a simpler mesh for what is small. It can also leave out what is
//! behind something else.
use crate::{
    Context, Result, SLOTS,
    camera::Camera,
    gpu::{self, shader},
    metrics::Pass,
};
use alloc::{vec, vec::Vec};
use glam::{Mat4, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, Place,
    Recording, Slot, Stage, ash, vk,
};

/// Levels of detail, the finest first.
pub const LODS: usize = 5;
/// Objects that each group of the shader looks at.
const GROUP: u32 = 64;
const COMMAND: usize = size_of::<vk::DrawIndexedIndirectCommand>();
/// The commands, how many objects had no room, and how many are hidden.
const COMMANDS: usize = LODS * COMMAND + 8;

/// A ball around an object, the axis that it turns around, and radians per
/// second. To find what is hidden, half of its box instead of the axis.
pub type Object = [f32; 8];

/// What the shader needs to choose.
#[derive(Clone, Debug)]
pub struct View {
    /// Points inside are in front of all of them. Their normals have a length
    /// of one.
    pub planes: [Vec4; 6],
    pub eye: Vec3,
    /// Each level goes this many radii of an object far. The last has no end.
    pub limits: [f32; LODS - 1],
    /// Only the first objects count.
    pub count: u32,
    /// Without it, objects outside the picture stay too.
    pub test: bool,
    /// Leave out what is behind something else, if [`Culling`] can.
    pub hide: bool,
    /// From the world to the picture.
    pub all: Mat4,
}

impl View {
    pub fn new(camera: &Camera, aspect: f32, limits: [f32; LODS - 1], count: u32) -> Self {
        let all = camera.projection(aspect) * camera.view();
        let [x, y, z, w] = [0, 1, 2, 3].map(|row| all.row(row));
        let planes = [w + x, w - x, w + y, w - y, z, w - z];
        Self {
            planes: planes.map(|plane| plane / plane.truncate().length()),
            eye: camera.eye(),
            limits,
            count,
            test: true,
            hide: false,
            all,
        }
    }

    /// As the shader has it.
    pub fn words(&self, capacity: u32) -> Vec<u32> {
        let planes = self.planes.iter().flat_map(|p| p.to_array());
        let eye = self.eye.extend(1.0).to_array();
        let floats = planes.chain(eye).chain(self.limits).map(f32::to_bits);
        floats
            .chain([self.count, capacity, self.test.into(), self.hide.into()])
            .chain(self.all.to_cols_array().map(f32::to_bits))
            .collect()
    }

    /// The level of a ball, or nothing if it is outside the picture. The shader
    /// does the same.
    pub fn choose(&self, ball: Vec4) -> Option<usize> {
        let outside = |plane: &Vec4| plane.dot(ball.truncate().extend(1.0)) < -ball.w;
        if self.test && self.planes.iter().any(outside) {
            return None;
        }
        let away = ball.truncate().distance_squared(self.eye);
        let near = |limit: &f32| away < (ball.w * limit) * (ball.w * limit);
        Some(self.limits.iter().position(near).unwrap_or(LODS - 1))
    }
}

/// What the shader found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    /// Objects of each level.
    pub levels: [u32; LODS],
    /// Seen, but without room.
    pub dropped: u32,
    /// Behind something else.
    pub hidden: u32,
}

struct Frame {
    view: Buffer,
    commands: Buffer,
    ids: Buffer,
    found: Buffer,
    set: DescriptorSet,
}

/// Chooses among one list of objects for every frame.
pub struct Culling {
    layout: PipelineLayout,
    pipeline: Pipeline,
    /// Every command without copies.
    start: Buffer,
    frames: Vec<Frame>,
    capacity: u32,
}

impl Culling {
    /// `levels` has the first index and the number of indices of each mesh.
    /// Each level has room for `capacity` objects. `depths` is the image of a
    /// [`crate::hiz::Pyramid`], to find what is hidden.
    pub fn new(
        context: &Context<'_>,
        objects: &Buffer,
        levels: [[u32; 2]; LODS],
        capacity: u32,
        ids: Place,
        depths: Option<&Image>,
    ) -> Result<Self> {
        let device = context.device;
        let compute = vk::ShaderStageFlags::COMPUTE;
        let storage = vk::DescriptorType::STORAGE_BUFFER;
        let mut slots = Vec::from([
            Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, compute),
            Slot::new(1, storage, compute),
            Slot::new(2, storage, compute),
            Slot::new(3, storage, compute),
        ]);
        if depths.is_some() {
            let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
            slots.push(Slot::new(4, kind, compute));
        }
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let slots = DescriptorLayout::new(device, &slots)?;
        let layout = PipelineLayout::new(device, &[&slots], &[])?;
        let mut start: Vec<u32> = levels
            .iter()
            .flat_map(|&[first, count]| [count, 0, first, 0, 0])
            .collect();
        start.extend([0, 0]);
        let copied = vk::BufferUsageFlags::TRANSFER_SRC;
        let start = Buffer::with(device, gpu::bytes(&start), copied)?;
        let used = vk::BufferUsageFlags::STORAGE_BUFFER;
        let frames = gpu::uniforms(context, 52 * 4)?.into_iter().map(|view| {
            let usage = used
                | vk::BufferUsageFlags::INDIRECT_BUFFER
                | vk::BufferUsageFlags::TRANSFER_SRC
                | vk::BufferUsageFlags::TRANSFER_DST;
            let commands = Buffer::new(device, COMMANDS, usage, Place::Device)?;
            let usage = used | vk::BufferUsageFlags::VERTEX_BUFFER;
            let size = capacity as usize * LODS * 4;
            let ids = Buffer::new(device, size, usage, ids)?;
            let usage = vk::BufferUsageFlags::TRANSFER_DST;
            let mut bindings = Vec::from([
                Binding::Uniform(&view),
                Binding::Storage(objects),
                Binding::Storage(&commands),
                Binding::Storage(&ids),
            ]);
            bindings.extend(depths.map(|image| Binding::Texture(image, &exact)));
            Ok(Frame {
                set: DescriptorSet::new(&slots, &bindings)?,
                found: Buffer::with(device, &[0; COMMANDS], usage)?,
                view,
                commands,
                ids,
            })
        });
        let frames = frames.collect::<Result<Vec<_>>>()?;
        debug_assert_eq!(frames.len(), SLOTS);
        let code: &[u32] = match depths {
            Some(_) => shader!("rust/hizocclusion/hide.comp.spv"),
            None => shader!("rust/computecullandlod/cull.comp.spv"),
        };
        let shader = Stage::new(compute, code);
        Ok(Self {
            // The shader has this set.
            pipeline: unsafe { crate::watch::compute(&layout, &shader) }?,
            layout,
            start,
            frames,
            capacity,
        })
    }

    pub fn pass(&self, name: &'static str) -> Pass {
        let extent = Default::default();
        Pass { name, extent }
    }

    /// Choose for one frame.
    ///
    /// # Safety
    /// No pass may be open, and the GPU must have finished the last frame with
    /// this slot.
    pub unsafe fn run(&self, frame: &mut Recording, slot: usize, view: &View) -> Result<()> {
        let own = &self.frames[slot];
        for buffer in [&own.commands, &own.ids, &own.found, &self.start] {
            frame.keep(buffer);
        }
        frame.keep(&own.set);
        unsafe {
            frame.bind_pipeline(&self.pipeline, &[]);
            let (api, commands) = frame.raw();
            self.record(api, commands, slot, view)
        }
    }

    /// The same without keeping anything alive.
    ///
    /// # Safety
    /// As for [`run`](Self::run). This must live until the GPU finished.
    pub unsafe fn record(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        slot: usize,
        view: &View,
    ) -> Result<()> {
        let own = &self.frames[slot];
        let copy = [vk::BufferCopy::default().size(COMMANDS as u64)];
        let none = vk::DependencyFlags::empty();
        let point = vk::PipelineBindPoint::COMPUTE;
        let cleared = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)];
        let chosen = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(
                vk::AccessFlags::INDIRECT_COMMAND_READ
                    | vk::AccessFlags::VERTEX_ATTRIBUTE_READ
                    | vk::AccessFlags::TRANSFER_READ
                    | vk::AccessFlags::HOST_READ,
            )];
        let shown = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ)];
        let (copying, choosing) = (
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
        );
        let host = vk::PipelineStageFlags::HOST;
        let readers = vk::PipelineStageFlags::DRAW_INDIRECT
            | vk::PipelineStageFlags::VERTEX_INPUT
            | copying
            | host;
        unsafe {
            own.view.write(0, gpu::bytes(&view.words(self.capacity)))?;
            api.cmd_copy_buffer(commands, self.start.raw(), own.commands.raw(), &copy);
            api.cmd_pipeline_barrier(commands, copying, choosing, none, &cleared, &[], &[]);
            api.cmd_bind_pipeline(commands, point, self.pipeline.raw());
            let sets = [own.set.raw()];
            api.cmd_bind_descriptor_sets(commands, point, self.layout.raw(), 0, &sets, &[]);
            api.cmd_dispatch(commands, view.count.div_ceil(GROUP), 1, 1);
            api.cmd_pipeline_barrier(commands, choosing, readers, none, &chosen, &[], &[]);
            api.cmd_copy_buffer(commands, own.commands.raw(), own.found.raw(), &copy);
            api.cmd_pipeline_barrier(commands, copying, host, none, &shown, &[], &[]);
        }
        Ok(())
    }

    /// Draw the objects of a level that [`run`](Self::run) chose. Their numbers
    /// are the records of binding 1.
    ///
    /// # Safety
    /// The mesh and everything of its pipeline must be bound.
    pub unsafe fn draw(&self, frame: &mut Recording, slot: usize, level: usize) {
        let (api, commands) = frame.raw();
        unsafe { self.draw_at(api, commands, slot, level, 1) };
    }

    /// The same, with the numbers at any binding.
    ///
    /// # Safety
    /// As for [`draw`](Self::draw). This must live until the GPU finished.
    pub unsafe fn draw_at(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        slot: usize,
        level: usize,
        binding: u32,
    ) {
        let own = &self.frames[slot];
        let first = (level * self.capacity as usize * 4) as u64;
        unsafe {
            api.cmd_bind_vertex_buffers(commands, binding, &[own.ids.raw()], &[first]);
            let command = (level * COMMAND) as u64;
            let (from, stride) = (own.commands.raw(), COMMAND as u32);
            api.cmd_draw_indexed_indirect(commands, from, command, 1, stride);
        }
    }

    /// What the last frame with this slot found.
    ///
    /// # Safety
    /// The GPU must have finished it.
    pub unsafe fn found(&self, slot: usize) -> Result<Found> {
        let mut bytes = [0; COMMANDS];
        unsafe { self.frames[slot].found.read(0, &mut bytes) }?;
        let word = |at: usize| {
            let at = at * 4;
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        Ok(Found {
            levels: core::array::from_fn(|level| word(level * COMMAND / 4 + 1)),
            dropped: word(LODS * COMMAND / 4),
            hidden: word(LODS * COMMAND / 4 + 1),
        })
    }

    /// The numbers of the objects of each level. Only for memory that the CPU
    /// can read.
    ///
    /// # Safety
    /// As for [`found`](Self::found).
    pub unsafe fn ids(&self, slot: usize) -> Result<[Vec<u32>; LODS]> {
        let levels = unsafe { self.found(slot) }?.levels;
        let mut out = [const { Vec::new() }; LODS];
        for (level, count) in levels.into_iter().enumerate() {
            let mut bytes = vec![0; count.min(self.capacity) as usize * 4];
            let first = level * self.capacity as usize * 4;
            unsafe { self.frames[slot].ids.read(first, &mut bytes) }?;
            let words = bytes.chunks_exact(4);
            out[level] = words
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: [f32; 4] = [8.0, 20.0, 60.0, 200.0];

    /// The planes and the picture agree.
    #[test]
    fn planes_follow_the_picture() {
        let camera = Camera {
            position: Vec3::new(1.0, 2.0, -7.0),
            rotation: Vec3::new(-20.0, 40.0, 0.0),
            flip: true,
            near: 0.5,
            far: 90.0,
            ..Camera::ORBIT
        };
        let view = View::new(&camera, 1.5, LIMITS, 1);
        let all = camera.projection(1.5) * camera.view();
        let mut seen = 0;
        for i in 0..4000 {
            let part = |n: i32| (i * n % 199) as f32 / 1.99 - 50.0;
            let point = Vec3::new(part(7), part(31), part(113));
            let at = all * point.extend(1.0);
            let room = [
                at.w + at.x,
                at.w - at.x,
                at.w + at.y,
                at.w - at.y,
                at.z,
                at.w - at.z,
            ];
            let least = room.into_iter().fold(f32::INFINITY, f32::min);
            if least.abs() > 1e-3 {
                assert_eq!(view.choose(point.extend(0.0)).is_some(), least > 0.0);
                seen += u32::from(least > 0.0);
            }
        }
        assert!(seen > 100);
    }

    #[test]
    fn limits_belong_to_the_next_level() {
        let view = View {
            planes: [Vec4::W; 6],
            eye: Vec3::ZERO,
            limits: LIMITS,
            count: 1,
            test: true,
            hide: false,
            all: Mat4::IDENTITY,
        };
        let level = |x: f32| view.choose(Vec4::new(x, 0.0, 0.0, 1.0));
        assert_eq!(
            [7.5, 8.0, 19.0, 60.0, 900.0].map(level),
            [0, 1, 1, 3, 4].map(Some)
        );
        // Twice as large, twice as far.
        assert_eq!(view.choose(Vec4::new(15.0, 0.0, 0.0, 2.0)), Some(0));
    }
}
