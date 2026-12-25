// SPDX-License-Identifier: GPL-3.0-or-later
//! What samples that trace rays share: shapes, and scenes made of them.
use crate::{
    Context, Error, Result,
    camera::Camera,
    draw::{self, Look},
    gpu,
    gpu::shader,
    metrics::Pass,
    model::{Model, Vertex, floats},
    run::WAIT_NS,
};
use alloc::{format, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    AccelerationStructure, Binding, Buffer, DescriptorLayout, DescriptorSet, Hit, Image, ImageInfo,
    Pipeline, PipelineLayout, Place, RayGroups, RayPipeline, Recording, Role, Slot, Stage, vk,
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
    pub fn words(&self) -> Result<[u32; 16]> {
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

/// Triangles with an index of 32 bits for each corner. `last` is the highest
/// vertex.
pub fn triangles(
    vertices: vk::DeviceOrHostAddressConstKHR,
    stride: usize,
    last: u32,
    indices: vk::DeviceOrHostAddressConstKHR,
    opaque: bool,
) -> vk::AccelerationStructureGeometryKHR<'static> {
    let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
        .vertex_format(vk::Format::R32G32B32_SFLOAT)
        .vertex_data(vertices)
        .vertex_stride(stride as u64)
        .max_vertex(last)
        .index_type(vk::IndexType::UINT32)
        .index_data(indices);
    let flags = match opaque {
        true => vk::GeometryFlagsKHR::OPAQUE,
        false => vk::GeometryFlagsKHR::empty(),
    };
    vk::AccelerationStructureGeometryKHR::default()
        .flags(flags)
        .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
        .geometry(vk::AccelerationStructureGeometryDataKHR { triangles })
}

/// Arrange boxes, each its lowest and its highest corner. Rays that enter one ask
/// an intersection shader what is inside.
pub fn boxes(context: &Context<'_>, boxes: &[[f32; 6]]) -> Result<AccelerationStructure> {
    let good = |b: &[f32; 6]| (0..3).all(|at| b[at] <= b[at + 3] && b[at].is_finite());
    if boxes.is_empty() || !boxes.iter().all(good) {
        return Err(Error::Data("boxes for rays"));
    }
    let (_boxes, data) = input(context, gpu::bytes(boxes))?;
    let aabbs = vk::AccelerationStructureGeometryAabbsDataKHR::default()
        .data(data)
        .stride(24);
    let geometry = vk::AccelerationStructureGeometryKHR::default()
        .flags(vk::GeometryFlagsKHR::OPAQUE)
        .geometry_type(vk::GeometryTypeKHR::AABBS)
        .geometry(vk::AccelerationStructureGeometryDataKHR { aabbs });
    let count = boxes.len() as u32;
    // The buffer lives until the end of this function.
    Ok(unsafe { AccelerationStructure::build(context.device, WAIT_NS, geometry, count, &[]) }?)
}

/// Copies of shapes, as [`Copied`] writes them.
pub fn instances(
    data: vk::DeviceOrHostAddressConstKHR,
) -> vk::AccelerationStructureGeometryKHR<'static> {
    let instances = vk::AccelerationStructureGeometryInstancesDataKHR::default().data(data);
    vk::AccelerationStructureGeometryKHR::default()
        .geometry_type(vk::GeometryTypeKHR::INSTANCES)
        .geometry(vk::AccelerationStructureGeometryDataKHR { instances })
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
    let last = count as u32 - 1;
    let geometry = triangles(vertex_data, shape.stride, last, index_data, shape.opaque);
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
    let geometry = instances(data);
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
        slots: &[&DescriptorLayout],
        words: u32,
        shaders: &[Stage<'_>],
        groups: &RayGroups<'_>,
    ) -> Result<Self> {
        let range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::RAYGEN_KHR)
            .size(words * 4);
        let ranges = [range];
        let ranges = if words > 0 { &ranges[..] } else { &[] };
        let layout = PipelineLayout::new(context.device, slots, ranges)?;
        // The caller promises the rest.
        let pipeline = unsafe { RayPipeline::new(&layout, shaders, groups, 1, None) }?;
        Ok(Self { layout, pipeline })
    }

    /// Start one ray for every pixel, with the start shader at `first`.
    ///
    /// # Safety
    /// The sets and the words must match, and its images must be ready.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        sets: &[&DescriptorSet],
        words: &[u32],
        first: u32,
        extent: vk::Extent2D,
    ) -> Result<()> {
        sets.iter().for_each(|set| frame.keep(*set));
        let sets: Vec<_> = sets.iter().map(|set| set.raw()).collect();
        frame.keep(&self.pipeline);
        let (api, commands) = frame.raw();
        let point = vk::PipelineBindPoint::RAY_TRACING_KHR;
        let layout = self.layout.raw();
        unsafe {
            api.cmd_bind_pipeline(commands, point, self.pipeline.pipeline().raw());
            api.cmd_bind_descriptor_sets(commands, point, layout, 0, &sets, &[]);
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

/// One kind of surface, as `rays/world.glsl` reads it.
#[derive(Clone, Copy)]
pub struct Material {
    pub color: Vec3,
    pub kind: u32,
    pub numbers: [f32; 4],
}

/// One use of a mesh of a [`World`].
#[derive(Clone, Copy)]
pub struct Object {
    pub mesh: usize,
    pub place: Mat4,
    /// Its place in the list of materials.
    pub material: u32,
    /// For shaders to tell it from the others.
    pub id: u32,
    pub mask: u8,
    /// Where its hit shaders start in the table.
    pub record: u32,
}

/// Meshes that rays can hit and shaders can read.
pub struct World {
    shapes: Vec<AccelerationStructure>,
    /// First index and first vertex of each mesh.
    starts: Vec<[u32; 2]>,
    vertices: Buffer,
    indices: Buffer,
    materials: Buffer,
    kinds: u32,
}

/// Objects at their places in a [`World`].
pub struct Placed {
    pub scene: AccelerationStructure,
    pub things: Buffer,
}

impl World {
    pub fn new(context: &Context<'_>, models: &[Model], materials: &[Material]) -> Result<Self> {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let (mut shapes, mut starts) = (Vec::new(), Vec::new());
        for model in models {
            starts.push([indices.len() as u32, vertices.len() as u32]);
            shapes.push(shape(
                context,
                &Shape {
                    vertices: gpu::bytes(&model.vertices),
                    stride: size_of::<Vertex>(),
                    indices: &model.indices,
                    opaque: true,
                },
            )?);
            vertices.extend_from_slice(&model.vertices);
            indices.extend_from_slice(&model.indices);
        }
        let words: Vec<_> = materials
            .iter()
            .map(|kind| {
                let [r, g, b] = kind.color.to_array().map(f32::to_bits);
                let [x, y, z, w] = kind.numbers.map(f32::to_bits);
                [r, g, b, kind.kind, x, y, z, w]
            })
            .collect();
        let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
        Ok(Self {
            vertices: gpu::buffer(context, gpu::bytes(&vertices), usage)?,
            indices: gpu::buffer(context, gpu::bytes(&indices), usage)?,
            materials: gpu::buffer(context, gpu::bytes(&words), usage)?,
            kinds: materials.len() as u32,
            shapes,
            starts,
        })
    }

    /// What the shaders know of each object, and its copy of a shape. Refuses
    /// meshes and materials that do not exist, before the GPU reads them.
    pub fn list(&self, objects: &[Object]) -> Result<(Vec<[u32; 4]>, Vec<Copied<'_>>)> {
        let unknown =
            |object: &Object| object.mesh >= self.shapes.len() || object.material >= self.kinds;
        if objects.iter().any(unknown) {
            return Err(Error::Data("mesh or material of an object"));
        }
        let things = objects.iter().map(|object| {
            let [index, vertex] = self.starts[object.mesh];
            [index, vertex, object.material, object.id]
        });
        let copies = (0..).zip(objects).map(|(at, object)| Copied {
            mask: object.mask,
            record: object.record,
            ..Copied::new(&self.shapes[object.mesh], object.place, at)
        });
        Ok((things.collect(), copies.collect()))
    }

    pub fn place(&self, context: &Context<'_>, objects: &[Object]) -> Result<Placed> {
        let (things, copies) = self.list(objects)?;
        let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
        Ok(Placed {
            scene: scene(context, &copies)?,
            things: gpu::buffer(context, gpu::bytes(&things), usage)?,
        })
    }

    /// A mesh without triangles, for objects with hit shaders that know its form.
    pub fn add(&mut self, shape: AccelerationStructure) -> usize {
        self.shapes.push(shape);
        self.starts.push([0; 2]);
        self.shapes.len() - 1
    }

    /// Bytes of a mesh in the form that rays use.
    pub fn size(&self, mesh: usize) -> usize {
        self.shapes[mesh].size()
    }

    pub fn meshes(&self) -> usize {
        self.shapes.len()
    }

    /// First index and first vertex of a mesh.
    pub fn start(&self, mesh: usize) -> [u32; 2] {
        self.starts[mesh]
    }

    /// What [`Self::bindings`] has, with another scene, other vertices in the same
    /// order, and other objects.
    pub fn bindings_with<'a>(
        &'a self,
        scene: &'a AccelerationStructure,
        vertices: &'a Buffer,
        things: &'a Buffer,
    ) -> [Binding<'a>; 5] {
        [
            Binding::Scene(scene),
            Binding::Storage(vertices),
            Binding::Storage(&self.indices),
            Binding::Storage(things),
            Binding::Storage(&self.materials),
        ]
    }

    /// What `rays/world.glsl` reads, after the scene itself.
    pub fn bindings<'a>(&'a self, placed: &'a Placed) -> [Binding<'a>; 5] {
        self.bindings_in(&placed.scene, &placed.things)
    }

    /// The same with another scene and other objects.
    pub fn bindings_in<'a>(
        &'a self,
        scene: &'a AccelerationStructure,
        things: &'a Buffer,
    ) -> [Binding<'a>; 5] {
        self.bindings_with(scene, &self.vertices, things)
    }
}

/// The slots of a [`Canvases`]: the scene, the image, the camera, and as many
/// buffers.
pub fn slots(
    context: &Context<'_>,
    stages: vk::ShaderStageFlags,
    buffers: u32,
) -> Result<DescriptorLayout> {
    let mut slots = Vec::from([
        Slot::new(0, vk::DescriptorType::ACCELERATION_STRUCTURE_KHR, stages),
        Slot::new(1, vk::DescriptorType::STORAGE_IMAGE, stages),
        Slot::new(2, vk::DescriptorType::UNIFORM_BUFFER, stages),
    ]);
    let kind = vk::DescriptorType::STORAGE_BUFFER;
    slots.extend((3..3 + buffers).map(|binding| Slot::new(binding, kind, stages)));
    Ok(DescriptorLayout::new(context.device, &slots)?)
}

struct Canvas {
    image: Image,
    /// One for each scene.
    sets: Vec<DescriptorSet>,
    shown: DescriptorSet,
}

/// Pictures that rays fill and the screen shows, for each frame in flight and in
/// more than one size.
pub struct Canvases {
    sizes: Vec<vk::Extent2D>,
    slots: Vec<(Buffer, Vec<Canvas>)>,
    layout: PipelineLayout,
    show: Pipeline,
}

impl Canvases {
    /// `slots` are those of [`slots`]. Each of the scenes gives the first binding,
    /// and those after the camera, whose values have `bytes` bytes.
    pub fn new(
        context: &Context<'_>,
        sizes: &[vk::Extent2D],
        slots: &DescriptorLayout,
        bytes: usize,
        scenes: &[&[Binding<'_>]],
    ) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let show_slots = DescriptorLayout::new(device, &[Slot::new(0, kind, fragment)])?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
        let canvas = |uniform: &Buffer, &extent: &vk::Extent2D| -> Result<_> {
            let image = canvas(context, vk::Format::R8G8B8A8_UNORM, extent)?;
            let set = |scene: &&[Binding<'_>]| {
                let mut bindings = Vec::from([
                    scene[0],
                    Binding::StorageImage(&image),
                    Binding::Uniform(uniform),
                ]);
                bindings.extend_from_slice(&scene[1..]);
                Ok(DescriptorSet::new(slots, &bindings)?)
            };
            let sets = scenes.iter().map(set).collect::<Result<_>>()?;
            let shown = DescriptorSet::new(&show_slots, &[Binding::Texture(&image, &smooth)])?;
            Ok(Canvas { image, sets, shown })
        };
        let slots = gpu::uniforms(context, bytes)?.into_iter().map(|uniform| {
            let canvases = sizes.iter().map(|size| canvas(&uniform, size));
            let canvases = canvases.collect::<Result<_>>()?;
            Ok((uniform, canvases))
        });
        let slots = slots.collect::<Result<_>>()?;
        let layout = PipelineLayout::new(device, &[&show_slots], &[])?;
        let show = Look {
            shaders: &[
                Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
                Stage::new(fragment, shader!("rust/multithreadrecording/show.frag.spv")),
            ],
            colors: &[context.color],
            depth: context.depth,
            ..Look::DEFAULT
        };
        Ok(Self {
            sizes: sizes.into(),
            slots,
            // The shaders read one texture.
            show: unsafe { show.build(&layout) }?,
            layout,
        })
    }

    pub fn pass(&self, size: usize) -> Pass {
        Pass {
            name: "rays",
            extent: self.sizes[size],
        }
    }

    /// Trace one picture as a measured pass, with the camera's `values`.
    ///
    /// # Safety
    /// As for [`crate::Sample::prepare`], and the tracer must have these slots.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        slot: usize,
        [size, scene]: [usize; 2],
        tracer: &Tracer,
        values: &[f32],
    ) -> Result<()> {
        let (uniform, canvases) = &self.slots[slot];
        let canvas = &canvases[size];
        frame.keep(&canvas.image);
        // The GPU finished the last frame of this slot.
        unsafe {
            uniform.write(0, gpu::bytes(values))?;
            let (api, commands) = frame.raw();
            let image = &canvas.image;
            image.change(api, commands, Role::NEW, Role::RAY_STORAGE);
            tracer.run(frame, &[&canvas.sets[scene]], &[], 0, self.sizes[size])?;
            let (api, commands) = frame.raw();
            image.change(api, commands, Role::RAY_STORAGE, Role::FRAGMENT_TEXTURE);
            frame.mark();
        }
        Ok(())
    }

    /// Show the picture of this frame.
    ///
    /// # Safety
    /// As for [`crate::Sample::draw`], after [`Self::run`] with this size.
    pub unsafe fn draw(&self, frame: &mut Recording, slot: usize, size: usize) {
        unsafe {
            frame.bind_pipeline(&self.show, &[]);
            draw::bind(frame, &self.layout, 0, &self.slots[slot].1[size].shown);
            draw::cover(frame);
        }
    }
}

/// A hit without other shaders than the one at this place.
pub fn closest(at: usize) -> Hit {
    Hit {
        closest: Some(at),
        ..Hit::default()
    }
}

/// A size of a picture.
pub const fn size(width: u32, height: u32) -> vk::Extent2D {
    vk::Extent2D { width, height }
}

/// Trace rays with every part of a table, and compare each of them with the CPU.
pub fn check(context: &Context<'_>) -> Result<()> {
    const SIZE: [u32; 3] = [64, 48, 1];
    if !context.extras.tracing {
        let line = format_args!("rays: left out. This GPU has no ray tracing pipelines");
        context.platform.log(line);
        return Ok(());
    }
    let device = context.device;
    refusals(context)?;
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
    let groups = RayGroups {
        first: &[0, 1],
        miss: &[2, 3],
        hit: &[closest(4), closest(5)],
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

/// What does not exist never reaches the GPU.
fn refusals(context: &Context<'_>) -> Result<()> {
    let mut model = Model::empty();
    model.ball(Vec3::ZERO, 1.0, 8, Vec3::ONE);
    let material = Material {
        color: Vec3::ONE,
        kind: 0,
        numbers: [0.0; 4],
    };
    let world = World::new(context, &[model], &[material; 2])?;
    let object = Object {
        mesh: 0,
        place: Mat4::IDENTITY,
        material: 1,
        id: 0,
        mask: 1,
        record: 0,
    };
    world.place(context, &[object])?;
    let wrong = [
        Object {
            material: 2,
            ..object
        },
        Object { mesh: 1, ..object },
        Object {
            record: 1 << 24,
            ..object
        },
    ];
    for wrong in wrong {
        match world.place(context, &[object, wrong]) {
            Err(Error::Data(_)) => {}
            Err(error) => return Err(error),
            Ok(_) => return Err(Error::Data("an object that should be refused")),
        }
    }
    Ok(())
}
