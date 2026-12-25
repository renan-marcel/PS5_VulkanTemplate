// SPDX-License-Identifier: GPL-3.0-or-later
//! What samples that trace rays share: shapes, and scenes made of them.
use crate::{
    Context, Error, Result, camera::Camera, gpu, gpu::shader, model::floats, run::WAIT_NS,
};
use alloc::{format, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    AccelerationStructure, Binding, Buffer, DescriptorLayout, DescriptorSet, Hit, Image, ImageInfo,
    PipelineLayout, Place, RayGroups, RayPipeline, Recording, Slot, Stage, vk,
};

/// Triangles for rays. The points are the first three floats of each vertex.
pub struct Shape<'a> {
    /// All vertices, as bytes.
    pub vertices: &'a [u8],
    /// From one vertex to the next, in bytes.
    pub stride: usize,
    /// Three for each triangle, all of them inside of the vertices.
    pub indices: &'a [u32],
    /// Rays never ask a shader whether they hit it.
    pub opaque: bool,
}

/// One use of a shape in a scene.
#[derive(Clone, Copy)]
pub struct Copied<'a> {
    pub shape: &'a AccelerationStructure,
    pub place: Mat4,
    /// Shaders see this number of 24 bits.
    pub id: u32,
    /// Only rays with one of these bits see it.
    pub mask: u8,
    /// Where its hit shaders start in the table, in 24 bits.
    pub record: u32,
    pub flags: vk::GeometryInstanceFlagsKHR,
}

impl<'a> Copied<'a> {
    /// Seen by every ray, from both sides.
    pub fn new(shape: &'a AccelerationStructure, place: Mat4, id: u32) -> Self {
        Self {
            shape,
            place,
            id,
            mask: 0xFF,
            record: 0,
            flags: vk::GeometryInstanceFlagsKHR::TRIANGLE_FACING_CULL_DISABLE,
        }
    }

    /// As the GPU reads it.
    fn words(&self) -> Result<[u32; 16]> {
        const LOW: u32 = 0xFF_FFFF;
        if self.id > LOW || self.record > LOW {
            return Err(Error::Data("number of a copy for rays"));
        }
        let address = self.shape.address()?;
        let mut out = [0; 16];
        for row in 0..3 {
            let values = self.place.row(row).to_array().map(f32::to_bits);
            out[row * 4..row * 4 + 4].copy_from_slice(&values);
        }
        out[12] = self.id | u32::from(self.mask) << 24;
        out[13] = self.record | self.flags.as_raw() << 24;
        out[14] = address as u32;
        out[15] = (address >> 32) as u32;
        Ok(out)
    }
}

/// Memory that only the build reads.
fn input(context: &Context<'_>, data: &[u8]) -> Result<(Buffer, vk::DeviceOrHostAddressConstKHR)> {
    let usage = vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
        | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
    let buffer = gpu::buffer(context, data, usage)?;
    let address = vk::DeviceOrHostAddressConstKHR {
        device_address: buffer.address()?,
    };
    Ok((buffer, address))
}

/// Arrange the triangles of a shape.
pub fn shape(context: &Context<'_>, shape: &Shape<'_>) -> Result<AccelerationStructure> {
    let count = shape.vertices.len() / shape.stride.max(1);
    let outside = |&at: &u32| at as usize >= count;
    if shape.stride < 12
        || !shape.stride.is_multiple_of(4)
        || shape.indices.is_empty()
        || !shape.indices.len().is_multiple_of(3)
        || shape.indices.iter().any(outside)
    {
        return Err(Error::Data("triangles for rays"));
    }
    let (_vertices, vertex_data) = input(context, shape.vertices)?;
    let (_indices, index_data) = input(context, gpu::bytes(shape.indices))?;
    let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
        .vertex_format(vk::Format::R32G32B32_SFLOAT)
        .vertex_data(vertex_data)
        .vertex_stride(shape.stride as u64)
        .max_vertex(count as u32 - 1)
        .index_type(vk::IndexType::UINT32)
        .index_data(index_data);
    let flags = match shape.opaque {
        true => vk::GeometryFlagsKHR::OPAQUE,
        false => vk::GeometryFlagsKHR::empty(),
    };
    let geometry = vk::AccelerationStructureGeometryKHR::default()
        .flags(flags)
        .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
        .geometry(vk::AccelerationStructureGeometryDataKHR { triangles });
    let count = shape.indices.len() as u32 / 3;
    // All indices are inside, and the buffers live until the end of this function.
    Ok(unsafe { AccelerationStructure::build(context.device, WAIT_NS, geometry, count, &[]) }?)
}

/// Arrange copies of shapes. The scene keeps the shapes.
pub fn scene(context: &Context<'_>, copies: &[Copied<'_>]) -> Result<AccelerationStructure> {
    if copies.is_empty() {
        return Err(Error::Data("empty scene for rays"));
    }
    let words: Vec<_> = copies.iter().map(Copied::words).collect::<Result<_>>()?;
    let (_copies, data) = input(context, gpu::bytes(&words))?;
    let instances = vk::AccelerationStructureGeometryInstancesDataKHR::default().data(data);
    let geometry = vk::AccelerationStructureGeometryKHR::default()
        .geometry_type(vk::GeometryTypeKHR::INSTANCES)
        .geometry(vk::AccelerationStructureGeometryDataKHR { instances });
    let used: Vec<_> = copies.iter().map(|copy| copy.shape).collect();
    let count = copies.len() as u32;
    // Every copy refers to one of the shapes, which are kept.
    Ok(unsafe { AccelerationStructure::build(context.device, WAIT_NS, geometry, count, &used) }?)
}

/// A pipeline that traces rays, with its layout.
pub struct Tracer {
    layout: PipelineLayout,
    pipeline: RayPipeline,
}

impl Tracer {
    /// `words` are small values for the shaders that start rays. No shader
    /// starts more rays from what a ray found.
    ///
    /// # Safety
    /// The shaders must match the slots and the words.
    pub unsafe fn new(
        context: &Context<'_>,
        slots: &DescriptorLayout,
        words: u32,
        shaders: &[Stage<'_>],
        groups: &RayGroups<'_>,
    ) -> Result<Self> {
        let range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::RAYGEN_KHR)
            .size(words * 4);
        let ranges = [range];
        let ranges = if words > 0 { &ranges[..] } else { &[] };
        let layout = PipelineLayout::new(context.device, &[slots], ranges)?;
        // The caller promises the rest.
        let pipeline = unsafe { RayPipeline::new(&layout, shaders, groups, 1, None) }?;
        Ok(Self { layout, pipeline })
    }

    /// Start one ray for every pixel, with the start shader at `first`.
    ///
    /// # Safety
    /// The set and the words must match, and its images must be ready.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        set: &DescriptorSet,
        words: &[u32],
        first: u32,
        extent: vk::Extent2D,
    ) -> Result<()> {
        frame.keep(set);
        frame.keep(&self.pipeline);
        let (api, commands) = frame.raw();
        let point = vk::PipelineBindPoint::RAY_TRACING_KHR;
        let layout = self.layout.raw();
        unsafe {
            api.cmd_bind_pipeline(commands, point, self.pipeline.pipeline().raw());
            api.cmd_bind_descriptor_sets(commands, point, layout, 0, &[set.raw()], &[]);
            if !words.is_empty() {
                let stage = vk::ShaderStageFlags::RAYGEN_KHR;
                api.cmd_push_constants(commands, layout, stage, 0, gpu::bytes(words));
            }
            let size = [extent.width, extent.height, 1];
            Ok(self.pipeline.trace(commands, first, size)?)
        }
    }
}

/// An image that rays or compute shaders fill.
pub fn canvas(context: &Context<'_>, format: vk::Format, extent: vk::Extent2D) -> Result<Image> {
    let info = ImageInfo {
        format,
        extent,
        levels: 1,
        samples: vk::SampleCountFlags::TYPE_1,
        usage: vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED,
        aspect: vk::ImageAspectFlags::COLOR,
    };
    Ok(Image::new(context.device, &info)?)
}

/// What `rays/camera.glsl` reads.
pub fn camera(camera: &Camera, aspect: f32, flags: [u32; 4]) -> Vec<f32> {
    let back = [camera.view().inverse(), camera.projection(aspect).inverse()];
    let mut out = floats(&back, &[]);
    out.extend(flags.map(f32::from_bits));
    out
}

/// Bytes of [`camera`].
pub const CAMERA: usize = (2 * 16 + 4) * 4;

/// Trace rays with every part of a table, and compare each of them with the CPU.
pub fn check(context: &Context<'_>) -> Result<()> {
    const SIZE: [u32; 3] = [64, 48, 1];
    if !context.extras.tracing {
        let line = format_args!("rays: left out. This GPU has no ray tracing pipelines");
        context.platform.log(line);
        return Ok(());
    }
    let device = context.device;
    let points = [[-1.0_f32, -1.0, 0.0], [1.0, -1.0, 0.0], [-1.0, 1.0, 0.0]];
    let triangle = shape(
        context,
        &Shape {
            vertices: gpu::bytes(&points),
            stride: 12,
            indices: &[0, 1, 2],
            opaque: true,
        },
    )?;
    let size = Vec3::new(0.4, 0.8, 1.0);
    let middles = [Vec3::new(-0.5, 0.0, 0.25), Vec3::new(0.5, 0.0, 0.5)];
    let at = |middle| Mat4::from_translation(middle) * Mat4::from_scale(size);
    let copies = [
        Copied::new(&triangle, at(middles[0]), 5),
        Copied {
            record: 1,
            ..Copied::new(&triangle, at(middles[1]), 9)
        },
        // In front of both, but these rays do not see it.
        Copied {
            mask: 0x02,
            ..Copied::new(&triangle, Mat4::from_scale(Vec3::splat(4.0)), 1)
        },
    ];
    let scene = scene(context, &copies)?;

    type On = vk::ShaderStageFlags;
    let slots = [
        Slot::new(
            0,
            vk::DescriptorType::ACCELERATION_STRUCTURE_KHR,
            On::RAYGEN_KHR,
        ),
        Slot::new(1, vk::DescriptorType::STORAGE_BUFFER, On::RAYGEN_KHR),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let start = shader!("rust/checks/rays.rgen.spv");
    let miss = shader!("rust/checks/rays.rmiss.spv");
    let with = |stage, code, constants| Stage {
        constants,
        ..Stage::new(stage, code)
    };
    let (red, more) = ([0.25_f32.to_bits()], [0.75_f32.to_bits()]);
    let shaders = [
        Stage::new(On::RAYGEN_KHR, start),
        with(On::RAYGEN_KHR, start, &[100]),
        with(On::MISS_KHR, miss, &red),
        with(On::MISS_KHR, miss, &more),
        Stage::new(On::CLOSEST_HIT_KHR, shader!("rust/checks/inside.rchit.spv")),
        Stage::new(On::CLOSEST_HIT_KHR, shader!("rust/checks/away.rchit.spv")),
        Stage::new(On::CALLABLE_KHR, shader!("rust/checks/rays.rcall.spv")),
    ];
    let hit = |closest| Hit {
        closest: Some(closest),
        ..Hit::default()
    };
    let groups = RayGroups {
        first: &[0, 1],
        miss: &[2, 3],
        hit: &[hit(4), hit(5)],
        call: &[6],
    };
    // The shaders read this set, and only the first ones start rays.
    let pipeline = unsafe { RayPipeline::new(&layout, &shaders, &groups, 1, None) }?;

    let count = (SIZE[0] * SIZE[1]) as usize;
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
    for first in 0..2 {
        let out = Buffer::new(device, count * 16, usage, Place::Host)?;
        let set = DescriptorSet::new(&slots, &[Binding::Scene(&scene), Binding::Storage(&out)])?;
        let point = vk::PipelineBindPoint::RAY_TRACING_KHR;
        let shown = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ)];
        let mut traced = Ok(());
        unsafe {
            device.run(WAIT_NS, |api, commands| {
                let raw = pipeline.pipeline().raw();
                api.cmd_bind_pipeline(commands, point, raw);
                let sets = [set.raw()];
                api.cmd_bind_descriptor_sets(commands, point, layout.raw(), 0, &sets, &[]);
                traced = pipeline.trace(commands, first, SIZE);
                api.cmd_pipeline_barrier(
                    commands,
                    vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR,
                    vk::PipelineStageFlags::HOST,
                    vk::DependencyFlags::empty(),
                    &shown,
                    &[],
                    &[],
                );
            })
        }?;
        traced?;
        let mut bytes = alloc::vec![0; count * 16];
        // The run ended.
        unsafe { out.read(0, &mut bytes) }?;
        let floats: Vec<_> = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let mut seen = [0; 3];
        for (at, found) in floats.chunks_exact(4).enumerate() {
            let (x, y) = (at as u32 % SIZE[0], at as u32 / SIZE[0]);
            let part = |at: u32, size: u32| (at as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let place = Vec3::new(part(x, SIZE[0]), part(y, SIZE[1]), 0.0);
            // Where it is inside of each triangle.
            let inside = middles.map(|middle| ((place - middle) / size + 1.0) / 2.0);
            let room = inside.map(|p| p.x.min(p.y).min(1.0 - p.x - p.y));
            if room.iter().any(|room| room.abs() < 1e-3) {
                // The last bit decides.
                continue;
            }
            let (kind, wanted) = match room.map(|room| room > 0.0) {
                [true, _] => (0, [inside[0].x, inside[0].y, 5.0, 1.0]),
                [_, true] => (1, [1.0 + middles[1].z, 0.0, 9.0, 2.0]),
                _ => (2, [[0.25, 0.75][x as usize % 2], -1.0, -1.0, 3.0]),
            };
            seen[kind] += 1;
            let own = 10.0 + first as f32 * 100.0;
            let wanted = [wanted[0], wanted[1], wanted[2], wanted[3] + own];
            if found.iter().zip(wanted).any(|(a, b)| (a - b).abs() > 1e-4) {
                let line = format!("rays, start {first}, {x} {y}: {found:?}, not {wanted:?}");
                context.platform.log(format_args!("{line}"));
                return Err(Error::Data("result of a ray"));
            }
        }
        context
            .platform
            .log(format_args!("rays, start {first}: {seen:?} as expected"));
        if seen.contains(&0) {
            return Err(Error::Data("rays that find nothing new"));
        }
    }
    Ok(())
}
