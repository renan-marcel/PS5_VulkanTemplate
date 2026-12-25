// SPDX-License-Identifier: GPL-3.0-or-later
//! What the samples draw with: pipelines, meshes and passes off the screen.
use crate::{
    Context, Result, gpu,
    metrics::Pass,
    model::{Model, Part, Picture, Vertex},
    run::WAIT_NS,
};
use alloc::vec::Vec;
use ps5_vulkan::{
    Binding, Buffer, Counters, DescriptorLayout, DescriptorSet, Device, Image, ImageInfo, Pipeline,
    PipelineCache, PipelineLayout, Place, Recording, Sampler, Stage, ash,
    vk::{self, AccessFlags as Access, ImageLayout as Layout, PipelineStageFlags as Stages},
};

/// A part of the [`Vertex`].
#[derive(Clone, Copy)]
pub enum Field {
    Position,
    Normal,
    Texture,
    Color,
    Tangent,
}

impl Field {
    /// Position in the vertex, and number of floats.
    fn place(self) -> (u32, vk::Format) {
        match self {
            Self::Position => (0, vk::Format::R32G32B32_SFLOAT),
            Self::Normal => (3, vk::Format::R32G32B32_SFLOAT),
            Self::Texture => (6, vk::Format::R32G32_SFLOAT),
            Self::Color => (8, vk::Format::R32G32B32_SFLOAT),
            Self::Tangent => (11, vk::Format::R32G32B32_SFLOAT),
        }
    }
}

/// Records of another buffer, for what a [`Vertex`] does not have.
#[derive(Clone, Copy)]
pub struct Records<'a> {
    pub bytes: u32,
    /// One per copy of the mesh instead of one per vertex.
    pub per_copy: bool,
    /// Format and first byte. The locations follow those of the fields.
    pub fields: &'a [(vk::Format, u32)],
}

/// What happens to the picture where a pipeline draws.
#[derive(Clone, Copy, PartialEq)]
pub enum Blend {
    Replace,
    Add,
    /// Cover it as much as the alpha says.
    Cover,
}

/// A graphics pipeline.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub shaders: &'a [Stage<'a>],
    /// In the order of the shader's locations. Empty without a mesh.
    pub fields: &'a [Field],
    /// Bound at 1, or at 0 without fields.
    pub records: Option<Records<'a>>,
    pub shape: vk::PrimitiveTopology,
    pub mode: vk::PolygonMode,
    /// Corners of each patch, for tessellation.
    pub points: u32,
    pub cull: vk::CullModeFlags,
    /// Whether what came before can hide it.
    pub hidden: bool,
    /// Whether what it draws hides what comes later.
    pub hides: bool,
    /// Constant and slope of the depth bias.
    pub bias: Option<[f32; 2]>,
    pub blend: Blend,
    pub colors: &'a [vk::Format],
    /// `UNDEFINED` without a depth buffer.
    pub depth: vk::Format,
    pub samples: vk::SampleCountFlags,
    /// Run the fragment shader for at least this part of the samples.
    pub per_sample: Option<f32>,
    pub flags: vk::PipelineCreateFlags,
}

impl Look<'_> {
    pub const DEFAULT: Self = Self {
        shaders: &[],
        fields: &[],
        records: None,
        shape: vk::PrimitiveTopology::TRIANGLE_LIST,
        mode: vk::PolygonMode::FILL,
        points: 0,
        cull: vk::CullModeFlags::NONE,
        hidden: true,
        hides: true,
        bias: None,
        blend: Blend::Replace,
        colors: &[],
        depth: vk::Format::UNDEFINED,
        samples: vk::SampleCountFlags::TYPE_1,
        per_sample: None,
        flags: vk::PipelineCreateFlags::empty(),
    };

    /// Compile it.
    ///
    /// # Safety
    /// The shaders must match each other, the layout, the fields and the
    /// formats.
    pub unsafe fn build(&self, layout: &PipelineLayout) -> Result<Pipeline> {
        unsafe { self.build_with(layout, None) }
    }

    /// Compile it, or take it from a cache.
    ///
    /// # Safety
    /// As for [`Look::build`].
    pub unsafe fn build_with(
        &self,
        layout: &PipelineLayout,
        cache: Option<&PipelineCache>,
    ) -> Result<Pipeline> {
        let mut bindings = Vec::new();
        if !self.fields.is_empty() {
            let stride = size_of::<Vertex>() as u32;
            bindings.push(vk::VertexInputBindingDescription::default().stride(stride));
        }
        let mut attributes: Vec<_> = (self.fields.iter().zip(0..))
            .map(|(field, location)| {
                let (first, format) = field.place();
                vk::VertexInputAttributeDescription {
                    location,
                    binding: 0,
                    format,
                    offset: first * 4,
                }
            })
            .collect();
        if let Some(records) = self.records {
            let binding = bindings.len() as u32;
            let first = attributes.len() as u32;
            bindings.push(vk::VertexInputBindingDescription {
                binding,
                stride: records.bytes,
                input_rate: match records.per_copy {
                    true => vk::VertexInputRate::INSTANCE,
                    false => vk::VertexInputRate::VERTEX,
                },
            });
            let fields = records.fields.iter().zip(first..);
            attributes.extend(fields.map(|(&(format, offset), location)| {
                vk::VertexInputAttributeDescription {
                    location,
                    binding,
                    format,
                    offset,
                }
            }));
        }
        let input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(self.shape);
        let patches =
            vk::PipelineTessellationStateCreateInfo::default().patch_control_points(self.points);
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let [constant, slope] = self.bias.unwrap_or_default();
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(self.mode)
            .cull_mode(self.cull)
            .depth_bias_enable(self.bias.is_some())
            .depth_bias_constant_factor(constant)
            .depth_bias_slope_factor(slope)
            .line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(self.samples)
            .sample_shading_enable(self.per_sample.is_some())
            .min_sample_shading(self.per_sample.unwrap_or_default());
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(self.hidden)
            .depth_write_enable(self.hides)
            .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
        let blend = vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)
            .blend_enable(self.blend != Blend::Replace);
        let blend = match self.blend {
            Blend::Replace | Blend::Add => blend
                .src_color_blend_factor(vk::BlendFactor::ONE)
                .dst_color_blend_factor(vk::BlendFactor::ONE)
                .src_alpha_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_alpha_blend_factor(vk::BlendFactor::DST_ALPHA),
            Blend::Cover => blend
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .src_alpha_blend_factor(vk::BlendFactor::ONE)
                .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA),
        };
        let blends: Vec<_> = self.colors.iter().map(|_| blend).collect();
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blends);
        let dynamic = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic);
        let mut rendering = vk::PipelineRenderingCreateInfo::default()
            .color_attachment_formats(self.colors)
            .depth_attachment_format(self.depth);
        let mut info = vk::GraphicsPipelineCreateInfo::default()
            .flags(self.flags)
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic)
            .push_next(&mut rendering);
        if self.points > 0 {
            info = info.tessellation_state(&patches);
        }
        let pipeline = unsafe { Pipeline::cached(layout, self.shaders, info, cache) }?;
        crate::watch::one_more();
        Ok(pipeline)
    }
}

/// Give small values to the shaders of these stages.
///
/// # Safety
/// As for [`bind`]. The stages and the size must match the layout.
pub unsafe fn push(
    frame: &Recording,
    layout: &PipelineLayout,
    stages: vk::ShaderStageFlags,
    words: &[u32],
) {
    let (api, commands) = frame.raw();
    unsafe { api.cmd_push_constants(commands, layout.raw(), stages, 0, gpu::bytes(words)) };
}

/// Bind a set of resources, and keep it.
///
/// # Safety
/// The set must match its place in the layout.
pub unsafe fn bind(
    frame: &mut Recording,
    layout: &PipelineLayout,
    index: u32,
    set: &DescriptorSet,
) {
    frame.keep(set);
    let (api, commands) = frame.raw();
    let point = vk::PipelineBindPoint::GRAPHICS;
    unsafe {
        api.cmd_bind_descriptor_sets(commands, point, layout.raw(), index, &[set.raw()], &[]);
    }
}

/// Bind a buffer of [`Records`], and keep it.
///
/// # Safety
/// The pipeline must read it as it is.
pub unsafe fn records(frame: &mut Recording, binding: u32, buffer: &Buffer) {
    frame.keep(buffer);
    let (api, commands) = frame.raw();
    unsafe { api.cmd_bind_vertex_buffers(commands, binding, &[buffer.raw()], &[0]) };
}

/// Make one uniform buffer per frame in flight, each with a set that starts
/// with it and goes on with `others`.
pub fn uniform_sets(
    context: &Context<'_>,
    size: usize,
    layout: &DescriptorLayout,
    others: &[Binding<'_>],
) -> Result<Vec<(Buffer, DescriptorSet)>> {
    let sets = gpu::uniforms(context, size)?.into_iter().map(|buffer| {
        let mut bindings = Vec::from([Binding::Uniform(&buffer)]);
        bindings.extend(others);
        let set = DescriptorSet::new(layout, &bindings)?;
        Ok((buffer, set))
    });
    sets.collect()
}

/// The pictures of a model as sets with one texture each.
pub struct Skins(Vec<DescriptorSet>);

impl Skins {
    /// `reduce` makes the smaller levels.
    pub fn new(
        context: &Context<'_>,
        layout: &DescriptorLayout,
        pictures: &[Picture],
        sampler: &Sampler,
        reduce: bool,
    ) -> Result<Self> {
        // The last one is for parts without a picture.
        let white = Picture::white();
        let sets = pictures.iter().chain([&white]).map(|picture| {
            let image = gpu::texture(context, picture, reduce)?;
            let binding = [Binding::Texture(&image, sampler)];
            Ok(DescriptorSet::new(layout, &binding)?)
        });
        Ok(Self(sets.collect::<Result<_>>()?))
    }

    pub fn of(&self, part: &Part) -> &DescriptorSet {
        &self.0[part.picture.unwrap_or(self.0.len() - 1)]
    }
}

/// Draw one triangle over the whole pass, made by the vertex shader.
///
/// # Safety
/// The bound pipeline must have no fields and have all of its sets.
pub unsafe fn cover(frame: &mut Recording) {
    let (api, commands) = frame.raw();
    unsafe { api.cmd_draw(commands, 3, 1, 0, 0) };
}

/// A model in the GPU's memory.
pub struct Mesh {
    vertices: Buffer,
    indices: Buffer,
    count: u32,
    pub parts: Vec<Part>,
}

impl Mesh {
    pub fn new(context: &Context<'_>, model: &Model) -> Result<Self> {
        let vertices = gpu::bytes(&model.vertices);
        let indices = gpu::bytes(&model.indices);
        Ok(Self {
            vertices: gpu::buffer(context, vertices, vk::BufferUsageFlags::VERTEX_BUFFER)?,
            indices: gpu::buffer(context, indices, vk::BufferUsageFlags::INDEX_BUFFER)?,
            count: model.indices.len() as u32,
            parts: model.parts.clone(),
        })
    }

    /// Read a model whose Y axis points up, and turn it for these samples.
    pub fn read(context: &Context<'_>, path: &str) -> Result<Self> {
        let mut model = Model::read(context.platform, path)?;
        model.bake();
        model.flip();
        Self::new(context, &model)
    }

    /// Bind the vertices and indices, and keep them.
    ///
    /// # Safety
    /// Only pipelines with fields may read them.
    pub unsafe fn bind(&self, frame: &mut Recording) {
        frame.keep(&self.vertices);
        frame.keep(&self.indices);
        let (api, commands) = frame.raw();
        unsafe { self.attach(api, commands) };
    }

    unsafe fn attach(&self, api: &ash::Device, commands: vk::CommandBuffer) {
        unsafe {
            api.cmd_bind_vertex_buffers(commands, 0, &[self.vertices.raw()], &[0]);
            api.cmd_bind_index_buffer(commands, self.indices.raw(), 0, vk::IndexType::UINT32);
        }
    }

    /// Bind and draw each part with its picture as set 1.
    ///
    /// # Safety
    /// The bound pipeline must have fields, `layout` and its other sets.
    pub unsafe fn draw_parts(&self, frame: &mut Recording, layout: &PipelineLayout, skins: &Skins) {
        unsafe {
            self.bind(frame);
            for part in &self.parts {
                bind(frame, layout, 1, skins.of(part));
                let (api, commands) = frame.raw();
                api.cmd_draw_indexed(commands, part.count, 1, part.first, 0, 0);
            }
        }
    }

    /// Bind and draw everything once, outside of a frame.
    ///
    /// # Safety
    /// As for [`Mesh::draw`]. The mesh must live until the GPU is done.
    pub unsafe fn draw_raw(&self, api: &ash::Device, commands: vk::CommandBuffer) {
        unsafe {
            self.attach(api, commands);
            api.cmd_draw_indexed(commands, self.count, 1, 0, 0, 0);
        }
    }

    /// Bind and draw everything at once.
    ///
    /// # Safety
    /// The bound pipeline must have fields and have all of its sets.
    pub unsafe fn draw(&self, frame: &mut Recording, copies: u32) {
        unsafe {
            self.bind(frame);
            let (api, commands) = frame.raw();
            api.cmd_draw_indexed(commands, self.count, copies, 0, 0, 0);
        }
    }
}

/// What a view of a depth buffer shows.
pub fn depth_aspect(format: vk::Format) -> vk::ImageAspectFlags {
    match format {
        vk::Format::D32_SFLOAT_S8_UINT => {
            vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL
        }
        _ => vk::ImageAspectFlags::DEPTH,
    }
}

/// Images that a pass draws to and later passes read.
pub struct Target {
    pub colors: Vec<Image>,
    pub depth: Option<Image>,
    pub extent: vk::Extent2D,
    /// Later passes read the depth too.
    keep_depth: bool,
}

impl Target {
    /// How a pass over the whole target is measured.
    pub fn pass(&self, name: &'static str) -> Pass {
        Pass {
            name,
            extent: self.extent,
        }
    }

    /// Make a square target. Without colors, the depth can be read.
    pub fn new(
        context: &Context<'_>,
        side: u32,
        colors: &[vk::Format],
        depth: Option<vk::Format>,
    ) -> Result<Self> {
        let extent = vk::Extent2D {
            width: side,
            height: side,
        };
        Self::sized(context.device, extent, colors, depth)
    }

    /// Make a target of any shape.
    pub fn sized(
        device: &Device,
        extent: vk::Extent2D,
        colors: &[vk::Format],
        depth: Option<vk::Format>,
    ) -> Result<Self> {
        Self::make(device, extent, colors, depth, colors.is_empty())
    }

    /// Make a target whose colors and depth can be read. The depth's format must
    /// not have a stencil.
    pub fn with_depth(
        device: &Device,
        extent: vk::Extent2D,
        colors: &[vk::Format],
        depth: vk::Format,
    ) -> Result<Self> {
        Self::make(device, extent, colors, Some(depth), true)
    }

    fn make(
        device: &Device,
        extent: vk::Extent2D,
        colors: &[vk::Format],
        depth: Option<vk::Format>,
        keep_depth: bool,
    ) -> Result<Self> {
        let image = |format, usage, aspect| {
            let info = ImageInfo {
                format,
                extent,
                levels: 1,
                samples: vk::SampleCountFlags::TYPE_1,
                usage,
                aspect,
            };
            Image::new(device, &info)
        };
        let sampled = vk::ImageUsageFlags::SAMPLED;
        let mut depth_usage = vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT;
        if keep_depth {
            depth_usage |= sampled;
        }
        let color_usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | sampled;
        Ok(Self {
            colors: (colors.iter())
                .map(|&format| image(format, color_usage, vk::ImageAspectFlags::COLOR))
                .collect::<ps5_vulkan::Result<_>>()?,
            depth: match depth {
                Some(format) => Some(image(format, depth_usage, depth_aspect(format))?),
                None => None,
            },
            extent,
            keep_depth,
        })
    }

    fn barriers(
        &self,
        frame: &Recording,
        color: vk::ImageMemoryBarrier<'static>,
        depth: vk::ImageMemoryBarrier<'static>,
        (from, to): (Stages, Stages),
    ) {
        let on = |barrier: vk::ImageMemoryBarrier<'static>, image: &Image| {
            barrier
                .image(image.raw())
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .subresource_range(image.range())
        };
        let mut all: Vec<_> = self.colors.iter().map(|i| on(color, i)).collect();
        all.extend(self.depth.iter().map(|i| on(depth, i)));
        let (api, commands) = frame.raw();
        let none = vk::DependencyFlags::empty();
        unsafe { api.cmd_pipeline_barrier(commands, from, to, none, &[], &[], &all) };
    }

    /// Open a pass over the whole target, cleared to zero and the far depth.
    ///
    /// # Safety
    /// No other pass may be open. Close it with [`Target::end`].
    pub unsafe fn begin(&self, frame: &mut Recording) {
        unsafe { self.begin_over(frame, [0.0; 4]) };
    }

    /// The same, with a color behind the scene.
    ///
    /// # Safety
    /// As for [`Target::begin`].
    pub unsafe fn begin_over(&self, frame: &mut Recording, background: [f32; 4]) {
        unsafe {
            self.open(frame, background, vk::RenderingFlags::empty());
            view_all(frame, self.extent);
        }
    }

    /// Open a pass that only takes the draws of [`Recording::play`].
    ///
    /// # Safety
    /// As for [`Target::begin`].
    pub unsafe fn begin_for_sheets(&self, frame: &mut Recording) {
        let flags = vk::RenderingFlags::CONTENTS_SECONDARY_COMMAND_BUFFERS;
        unsafe { self.open(frame, [0.0; 4], flags) };
    }

    unsafe fn open(&self, frame: &mut Recording, background: [f32; 4], flags: vk::RenderingFlags) {
        for image in self.colors.iter().chain(&self.depth) {
            frame.keep(image);
        }
        let depth_stages = Stages::EARLY_FRAGMENT_TESTS | Stages::LATE_FRAGMENT_TESTS;
        let work = depth_stages | Stages::COLOR_ATTACHMENT_OUTPUT;
        // The previous frame may still read or draw. Its contents are not needed.
        self.barriers(
            frame,
            vk::ImageMemoryBarrier::default()
                .new_layout(Layout::COLOR_ATTACHMENT_OPTIMAL)
                .src_access_mask(Access::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(Access::COLOR_ATTACHMENT_WRITE | Access::COLOR_ATTACHMENT_READ),
            vk::ImageMemoryBarrier::default()
                .new_layout(Layout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
                .src_access_mask(Access::DEPTH_STENCIL_ATTACHMENT_WRITE)
                .dst_access_mask(
                    Access::DEPTH_STENCIL_ATTACHMENT_WRITE | Access::DEPTH_STENCIL_ATTACHMENT_READ,
                ),
            (work | Stages::FRAGMENT_SHADER, work),
        );
        let attachment = |image: &Image, layout| {
            vk::RenderingAttachmentInfo::default()
                .image_view(image.view())
                .image_layout(layout)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
        };
        let background = vk::ClearValue {
            color: vk::ClearColorValue {
                float32: background,
            },
        };
        let colors: Vec<_> = (self.colors.iter())
            .map(|image| {
                attachment(image, Layout::COLOR_ATTACHMENT_OPTIMAL).clear_value(background)
            })
            .collect();
        let mut info = vk::RenderingInfo::default()
            .flags(flags)
            .render_area(self.extent.into())
            .layer_count(1)
            .color_attachments(&colors);
        let far = vk::ClearValue {
            depth_stencil: vk::ClearDepthStencilValue {
                depth: 1.0,
                stencil: 0,
            },
        };
        let depth = self.depth.as_ref().map(|image| {
            attachment(image, Layout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL).clear_value(far)
        });
        if let Some(depth) = &depth {
            info = info.depth_attachment(depth);
        }
        let (api, commands) = frame.raw();
        unsafe { api.cmd_begin_rendering(commands, &info) };
    }

    /// Close the pass. Fragment shaders can read the images that were made
    /// for it.
    ///
    /// # Safety
    /// The pass of [`Target::begin`] must be open.
    pub unsafe fn end(&self, frame: &mut Recording) {
        let (api, commands) = frame.raw();
        unsafe { api.cmd_end_rendering(commands) };
        let shown = vk::ImageMemoryBarrier::default()
            .new_layout(Layout::SHADER_READ_ONLY_OPTIMAL)
            .dst_access_mask(Access::SHADER_READ);
        let depth = match self.keep_depth {
            true => shown
                .old_layout(Layout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
                .src_access_mask(Access::DEPTH_STENCIL_ATTACHMENT_WRITE),
            // Nobody reads it.
            false => vk::ImageMemoryBarrier::default()
                .old_layout(Layout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
                .new_layout(Layout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
                .src_access_mask(Access::DEPTH_STENCIL_ATTACHMENT_WRITE),
        };
        self.barriers(
            frame,
            shown
                .old_layout(Layout::COLOR_ATTACHMENT_OPTIMAL)
                .src_access_mask(Access::COLOR_ATTACHMENT_WRITE),
            depth,
            (
                Stages::LATE_FRAGMENT_TESTS | Stages::COLOR_ATTACHMENT_OUTPUT,
                Stages::FRAGMENT_SHADER,
            ),
        );
    }
}

/// Draw into a color and a depth image, and give the colors back. `draw` records
/// into an open pass, which the counters see. The color has four bytes per pixel.
///
/// # Safety
/// `draw` must record valid commands for these formats and `flags`.
pub unsafe fn read_back(
    device: &Device,
    extent: vk::Extent2D,
    formats: (vk::Format, vk::Format),
    flags: vk::RenderingFlags,
    counters: Option<&Counters>,
    draw: impl FnOnce(&ash::Device, vk::CommandBuffer),
) -> Result<Vec<u8>> {
    let info = |format, usage, aspect| ImageInfo {
        format,
        extent,
        levels: 1,
        samples: vk::SampleCountFlags::TYPE_1,
        usage,
        aspect,
    };
    let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC;
    let color = Image::new(device, &info(formats.0, usage, vk::ImageAspectFlags::COLOR))?;
    let usage = vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT;
    let depth = Image::new(device, &info(formats.1, usage, depth_aspect(formats.1)))?;
    let size = (extent.width * extent.height * 4) as usize;
    let usage = vk::BufferUsageFlags::TRANSFER_DST;
    let copy = Buffer::new(device, size, usage, Place::Host)?;
    let barrier = |image: &Image| {
        vk::ImageMemoryBarrier::default()
            .image(image.raw())
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(image.range())
    };
    let write = Access::COLOR_ATTACHMENT_WRITE;
    let drawing = Layout::COLOR_ATTACHMENT_OPTIMAL;
    let source = Layout::TRANSFER_SRC_OPTIMAL;
    let far = Layout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL;
    let begin = [
        barrier(&color).dst_access_mask(write).new_layout(drawing),
        barrier(&depth)
            .dst_access_mask(
                Access::DEPTH_STENCIL_ATTACHMENT_READ | Access::DEPTH_STENCIL_ATTACHMENT_WRITE,
            )
            .new_layout(far),
    ];
    let end = [barrier(&color)
        .src_access_mask(write)
        .dst_access_mask(Access::TRANSFER_READ)
        .old_layout(drawing)
        .new_layout(source)];
    let attachment = |image: &Image, layout| {
        vk::RenderingAttachmentInfo::default()
            .image_view(image.view())
            .image_layout(layout)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
    };
    let colors = [attachment(&color, drawing)];
    let one = vk::ClearDepthStencilValue {
        depth: 1.0,
        stencil: 0,
    };
    let depths = attachment(&depth, far).clear_value(vk::ClearValue { depth_stencil: one });
    let pass = vk::RenderingInfo::default()
        .flags(flags)
        .render_area(extent.into())
        .layer_count(1)
        .color_attachments(&colors)
        .depth_attachment(&depths);
    let layers = vk::ImageSubresourceLayers {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        layer_count: 1,
        ..Default::default()
    };
    let region = vk::BufferImageCopy::default()
        .image_subresource(layers)
        .image_extent(extent.into());
    let shown = vk::MemoryBarrier::default()
        .src_access_mask(Access::TRANSFER_WRITE)
        .dst_access_mask(Access::HOST_READ);
    let none = vk::DependencyFlags::empty();
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            type On = Stages;
            let (first, draws) = (On::TOP_OF_PIPE, On::ALL_GRAPHICS);
            api.cmd_pipeline_barrier(commands, first, draws, none, &[], &[], &begin);
            if let Some(counters) = counters {
                counters.begin(api, commands);
            }
            api.cmd_begin_rendering(commands, &pass);
            draw(api, commands);
            api.cmd_end_rendering(commands);
            if let Some(counters) = counters {
                counters.end(api, commands);
            }
            api.cmd_pipeline_barrier(commands, draws, On::TRANSFER, none, &[], &[], &end);
            let (from, to) = (color.raw(), copy.raw());
            api.cmd_copy_image_to_buffer(commands, from, source, to, &[region]);
            let (copied, host) = (On::TRANSFER, On::HOST);
            api.cmd_pipeline_barrier(commands, copied, host, none, &[shown], &[], &[]);
        })
    }?;
    let mut bytes = alloc::vec![0; size];
    unsafe { copy.read(0, &mut bytes) }?;
    Ok(bytes)
}

/// Set the viewport and the scissor to the whole pass.
///
/// # Safety
/// `frame` must be recording.
pub unsafe fn view_all(frame: &Recording, extent: vk::Extent2D) {
    let (api, commands) = frame.raw();
    unsafe { view(api, commands, extent) };
}

/// Set the viewport and the scissor to the corner of a pass.
///
/// # Safety
/// `commands` must be recording.
pub unsafe fn view(api: &ash::Device, commands: vk::CommandBuffer, extent: vk::Extent2D) {
    let viewport = vk::Viewport::default()
        .width(extent.width as f32)
        .height(extent.height as f32)
        .max_depth(1.0);
    unsafe {
        api.cmd_set_viewport(commands, 0, &[viewport]);
        api.cmd_set_scissor(commands, 0, &[extent.into()]);
    }
}
