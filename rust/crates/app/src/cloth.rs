// SPDX-License-Identifier: GPL-3.0-or-later
//! A sheet of cloth that the GPU moves, tied along one side.
use crate::{
    Context, Result, SLOTS,
    gpu::{self, shader},
};
use alloc::vec::Vec;
use glam::Vec3;
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Place, Recording,
    Slot, Stage, ash, vk,
};

/// Width and height at rest, and where the lowest tied point is.
pub const SIZE: [f32; 2] = [3.2, 2.0];
pub const CORNER: Vec3 = Vec3::new(0.0, 1.5, 0.0);
/// The cloth always moves this far in time.
pub const STEP: f32 = 1.0 / 60.0;
/// Each step has some smaller ones.
const PARTS: usize = 8;
/// Points that one group of the shaders moves, along each side.
const GROUP: u32 = 8;
/// Two vectors, three numbers, two integers and padding.
const STEP_BYTES: u32 = 64;

/// How often each part of a step corrects the distances. More points need more.
/// The number is even, so the result is where it started.
fn corrections(side: u32) -> usize {
    if side > 64 { 12 } else { 6 }
}

/// What acts on the cloth during a step.
#[derive(Clone, Copy, Debug)]
pub struct Forces {
    pub ball: Vec3,
    pub radius: f32,
    /// In meters per second.
    pub wind: Vec3,
    /// In seconds, for the gusts.
    pub time: f32,
}

pub struct Cloth {
    /// Points in a row, and rows.
    pub side: u32,
    /// Everything as it starts.
    start: Buffer,
    zero: Buffer,
    /// The places, those between two corrections, the last ones, and what the
    /// picture needs.
    now: Buffer,
    next: Buffer,
    before: Buffer,
    shown: Buffer,
    touched: Buffer,
    /// A copy for the CPU in each slot.
    told: Vec<Buffer>,
    indices: Buffer,
    /// From one buffer of places to the other, and back.
    sets: [DescriptorSet; 2],
    layout: PipelineLayout,
    move_: Pipeline,
    pull: Pipeline,
    face: Pipeline,
}

/// A flat sheet that hangs beside its tied points.
pub fn at_rest(side: u32) -> Vec<Vec3> {
    let most = (side - 1) as f32;
    let place = |i: u32| {
        let (x, y) = ((i % side) as f32 / most, (i / side) as f32 / most);
        CORNER + Vec3::new(x * SIZE[0], y * SIZE[1], 0.0)
    };
    (0..side * side).map(place).collect()
}

impl Cloth {
    pub fn new(context: &Context<'_>, side: u32) -> Result<Self> {
        let device = context.device;
        let points = at_rest(side);
        // The places, and then the vertices.
        let mut words: Vec<[f32; 4]> = points.iter().map(|p| p.extend(0.0).to_array()).collect();
        let vertices = points.iter().flat_map(|p| {
            let (place, normal) = (p.extend(1.0), Vec3::Z.extend(0.0));
            [place.to_array(), normal.to_array()]
        });
        words.extend(vertices);
        // Nothing moves yet.
        words.resize(points.len() * 4, [0.0; 4]);
        let storage = vk::BufferUsageFlags::STORAGE_BUFFER;
        let copied = vk::BufferUsageFlags::TRANSFER_SRC;
        let filled = vk::BufferUsageFlags::TRANSFER_DST;
        let start = gpu::buffer(context, gpu::bytes(&words), copied)?;
        let size = points.len() * 16;
        let make = |size, usage| Buffer::new(device, size, usage, Place::Device);
        let now = make(size, storage | copied | filled)?;
        let next = make(size, storage | filled)?;
        let before = make(size, storage | filled)?;
        let vertex = vk::BufferUsageFlags::VERTEX_BUFFER;
        let shown = make(size * 2, storage | vertex | filled)?;
        let touched = make(4, storage | copied | filled)?;
        let told = (0..SLOTS).map(|_| Buffer::with(device, &[0; 4], filled));

        let mut indices = Vec::new();
        for y in 0..side - 1 {
            for x in 0..side - 1 {
                let (a, b) = (y * side + x, (y + 1) * side + x);
                indices.extend([a, a + 1, b + 1, a, b + 1, b]);
            }
        }
        let usage = vk::BufferUsageFlags::INDEX_BUFFER;
        let indices = gpu::buffer(context, gpu::bytes(&indices), usage)?;

        let compute = vk::ShaderStageFlags::COMPUTE;
        let kind = vk::DescriptorType::STORAGE_BUFFER;
        let slots = [0, 1, 2, 3, 4].map(|binding| Slot::new(binding, kind, compute));
        let slots = DescriptorLayout::new(device, &slots)?;
        let set = |from: &Buffer, to: &Buffer| {
            let bindings = [from, to, &before, &shown, &touched].map(Binding::Storage);
            DescriptorSet::new(&slots, &bindings)
        };
        let sets = [set(&now, &next)?, set(&next, &now)?];
        let constants = vk::PushConstantRange::default()
            .stage_flags(compute)
            .size(STEP_BYTES);
        let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
        // The shaders have this set and these constants.
        let pipeline =
            |code: &[u32]| unsafe { crate::watch::compute(&layout, &Stage::new(compute, code)) };
        Ok(Self {
            side,
            start,
            zero: Buffer::with(device, &[0; 4], copied)?,
            told: told.collect::<ps5_vulkan::Result<_>>()?,
            move_: pipeline(shader!("rust/computecloth/move.comp.spv"))?,
            pull: pipeline(shader!("rust/computecloth/pull.comp.spv"))?,
            face: pipeline(shader!("rust/computecloth/face.comp.spv"))?,
            now,
            next,
            before,
            shown,
            touched,
            indices,
            sets,
            layout,
        })
    }

    /// Everything here outlives this frame.
    pub fn keep(&self, frame: &mut Recording) {
        let buffers = [
            &self.start,
            &self.zero,
            &self.now,
            &self.next,
            &self.before,
            &self.shown,
            &self.touched,
            &self.indices,
        ];
        for buffer in buffers.into_iter().chain(&self.told) {
            frame.keep(buffer);
        }
        for set in &self.sets {
            frame.keep(set);
        }
        for pipeline in [&self.move_, &self.pull, &self.face] {
            // Binding is what keeps a pipeline.
            unsafe { frame.bind_pipeline(pipeline, &[]) };
        }
    }

    /// The places of all points, as four floats each.
    pub fn places(&self) -> &Buffer {
        &self.now
    }

    /// Positions and normals, as four floats each.
    pub fn vertices(&self) -> &Buffer {
        &self.shown
    }

    /// Two triangles for each square between four points.
    pub fn indices(&self) -> &Buffer {
        &self.indices
    }

    /// Put the cloth where it starts.
    ///
    /// # Safety
    /// No pass may be open. This must live until the GPU finished.
    pub unsafe fn restart(&self, api: &ash::Device, commands: vk::CommandBuffer) {
        let size = u64::from(self.side * self.side) * 16;
        let places = [vk::BufferCopy::default().size(size)];
        let vertices = [vk::BufferCopy::default().src_offset(size).size(size * 2)];
        let still = [vk::BufferCopy::default().src_offset(size * 3).size(size)];
        let from = self.start.raw();
        unsafe {
            order(api, commands, READERS, FILLED);
            api.cmd_copy_buffer(commands, from, self.now.raw(), &places);
            api.cmd_copy_buffer(commands, from, self.before.raw(), &places);
            api.cmd_copy_buffer(commands, from, self.shown.raw(), &vertices);
            api.cmd_copy_buffer(commands, from, self.next.raw(), &still);
            order(api, commands, FILLED, READERS);
        }
    }

    /// Move the cloth once for each of these forces. The vertices are ready
    /// after that.
    ///
    /// # Safety
    /// As for [`restart`](Self::restart). The cloth must have started, and the
    /// GPU must have finished the last frame with this slot.
    pub unsafe fn run(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        slot: usize,
        steps: &[Forces],
    ) {
        let point = vk::PipelineBindPoint::COMPUTE;
        let groups = self.side.div_ceil(GROUP);
        let corrections = corrections(self.side);
        let layout = self.layout.raw();
        let copied = Use::new(
            vk::PipelineStageFlags::TRANSFER,
            vk::AccessFlags::TRANSFER_READ,
        );
        let host = Use::new(vk::PipelineStageFlags::HOST, vk::AccessFlags::HOST_READ);
        let word = [vk::BufferCopy::default().size(4)];
        let work = |pipeline: &Pipeline, set: usize| unsafe {
            api.cmd_bind_pipeline(commands, point, pipeline.raw());
            let sets = [self.sets[set].raw()];
            api.cmd_bind_descriptor_sets(commands, point, layout, 0, &sets, &[]);
            api.cmd_dispatch(commands, groups, groups, 1);
            // The next one reads everything that this one wrote.
            order(api, commands, SHADERS, SHADERS);
        };
        unsafe {
            order(api, commands, READERS, FILLED);
            api.cmd_copy_buffer(commands, self.zero.raw(), self.touched.raw(), &word);
            order(api, commands, FILLED, SHADERS);
            for (at, forces) in steps.iter().enumerate() {
                for part in 0..PARTS {
                    for turn in 0..=corrections {
                        let end = part + 1 == PARTS && turn == corrections;
                        let last = end && at + 1 == steps.len();
                        let words = self.constants(forces, last);
                        let stages = vk::ShaderStageFlags::COMPUTE;
                        api.cmd_push_constants(commands, layout, stages, 0, gpu::bytes(&words));
                        match turn {
                            0 => work(&self.move_, 0),
                            _ => work(&self.pull, (turn - 1) % 2),
                        }
                    }
                    // The next part feels the wind on these faces.
                    work(&self.face, 0);
                }
            }
            order(api, commands, SHADERS, copied);
            api.cmd_copy_buffer(commands, self.touched.raw(), self.told[slot].raw(), &word);
            order(api, commands, FILLED, host);
            order(api, commands, SHADERS, READERS);
        }
    }

    fn constants(&self, forces: &Forces, last: bool) -> [u32; STEP_BYTES as usize / 4] {
        let most = (self.side - 1) as f32;
        let ([x, y, z], [wx, wy, wz]) = (forces.ball.to_array(), forces.wind.to_array());
        let floats = [
            x,
            y,
            z,
            forces.radius,
            wx,
            wy,
            wz,
            forces.time,
            SIZE[0] / most,
            SIZE[1] / most,
            STEP / PARTS as f32,
        ];
        let mut out = [0; STEP_BYTES as usize / 4];
        for (to, value) in out.iter_mut().zip(floats) {
            *to = value.to_bits();
        }
        out[11] = self.side;
        out[12] = last.into();
        out
    }

    /// How many points touched the ball at the end of the last frame with this
    /// slot.
    ///
    /// # Safety
    /// The GPU must have finished it.
    pub unsafe fn touching(&self, slot: usize) -> Result<u32> {
        let mut bytes = [0; 4];
        unsafe { self.told[slot].read(0, &mut bytes) }?;
        Ok(u32::from_le_bytes(bytes))
    }
}

/// When and how something uses the buffers.
#[derive(Clone, Copy)]
struct Use {
    stages: vk::PipelineStageFlags,
    access: vk::AccessFlags,
}

impl Use {
    const fn new(stages: vk::PipelineStageFlags, access: vk::AccessFlags) -> Self {
        Self { stages, access }
    }
}

const FILLED: Use = Use::new(
    vk::PipelineStageFlags::TRANSFER,
    vk::AccessFlags::TRANSFER_WRITE,
);
const SHADERS: Use = Use::new(
    vk::PipelineStageFlags::COMPUTE_SHADER,
    vk::AccessFlags::from_raw(
        vk::AccessFlags::SHADER_READ.as_raw() | vk::AccessFlags::SHADER_WRITE.as_raw(),
    ),
);
/// The next simulation, the drawing, and copies.
const READERS: Use = Use::new(
    vk::PipelineStageFlags::from_raw(
        vk::PipelineStageFlags::COMPUTE_SHADER.as_raw()
            | vk::PipelineStageFlags::VERTEX_INPUT.as_raw()
            | vk::PipelineStageFlags::TRANSFER.as_raw(),
    ),
    vk::AccessFlags::from_raw(
        vk::AccessFlags::SHADER_READ.as_raw()
            | vk::AccessFlags::SHADER_WRITE.as_raw()
            | vk::AccessFlags::VERTEX_ATTRIBUTE_READ.as_raw()
            | vk::AccessFlags::TRANSFER_READ.as_raw(),
    ),
);

/// Finish what comes before, and let the rest see what it wrote.
unsafe fn order(api: &ash::Device, commands: vk::CommandBuffer, from: Use, to: Use) {
    let barrier = vk::MemoryBarrier::default()
        .src_access_mask(from.access)
        .dst_access_mask(to.access);
    let none = vk::DependencyFlags::empty();
    unsafe {
        let (before, after) = (from.stages, to.stages);
        api.cmd_pipeline_barrier(commands, before, after, none, &[barrier], &[], &[]);
    }
}

/// The longest thread between two neighbours, as a part of its length at rest.
pub fn stretch(places: &[Vec3], side: u32) -> f32 {
    let most = (side - 1) as f32;
    let size = |i: u32, other: u32| places[i as usize].distance(places[other as usize]);
    let mut longest = 0.0_f32;
    for i in 0..side * side {
        if i % side + 1 < side {
            longest = longest.max(size(i, i + 1) / (SIZE[0] / most));
        }
        if i / side + 1 < side {
            longest = longest.max(size(i, i + side) / (SIZE[1] / most));
        }
    }
    longest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloth_starts_without_tension() {
        for side in [16, 64, 128] {
            let points = at_rest(side);
            assert_eq!(points.len(), (side * side) as usize);
            assert!((stretch(&points, side) - 1.0).abs() < 1e-3);
            let last = points[points.len() - 1] - CORNER;
            assert!(last.distance(Vec3::new(SIZE[0], SIZE[1], 0.0)) < 1e-6);
        }
        let mut points = at_rest(16);
        points[17].x += 0.1;
        assert!(stretch(&points, 16) > 1.4);
    }

    #[test]
    fn corrections_end_where_they_start() {
        for side in [16, 64, 128] {
            assert_eq!(corrections(side) % 2, 0);
        }
    }
}
