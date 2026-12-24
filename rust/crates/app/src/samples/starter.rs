// SPDX-License-Identifier: GPL-3.0-or-later
//! A textured and lit model, the smallest complete 3D scene.
use super::Entry;
use crate::{
    Context, Result, SLOTS, Sample,
    camera::Camera,
    gpu::{self, shader},
    input::{Input, button},
    model::{Model, Part, Picture, Vertex, floats},
};
use alloc::{boxed::Box, vec, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Place, Recording,
    Sampler, Slot, vk,
};

pub const ENTRY: Entry = Entry {
    name: "starter",
    controls: "left stick turns, right stick zooms, Cross spins the model, Square moves the \
               light, Triangle shows the lines, Circle resets the camera",
    create,
};

const MODEL: &str = "assets/lantern/Lantern.gltf";
/// Three matrices, the light and the camera.
const UNIFORM_BYTES: usize = 3 * 64 + 2 * 16;
const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.0, -3.2),
    rotation: Vec3::new(-12.0, 30.0, 0.0),
    angle: 50.0,
    near: 0.05,
    far: 64.0,
};

/// Uniforms of one frame in flight.
struct Uniforms {
    buffer: Buffer,
    set: DescriptorSet,
}

struct Starter {
    aspect: f32,
    vertices: Buffer,
    indices: Buffer,
    parts: Vec<Part>,
    /// One per picture, and a white one at the end.
    textures: Vec<DescriptorSet>,
    uniforms: Vec<Uniforms>,
    layout: PipelineLayout,
    solid: Pipeline,
    lines: Option<Pipeline>,
    camera: Camera,
    model_angle: f32,
    light_angle: f32,
    spin: bool,
    move_light: bool,
    show_lines: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let mut model = Model::read(context.platform, MODEL)?;
    model.fit(1.6)?;
    model.flip();
    context.platform.log(format_args!(
        "model: {} vertices, {} triangles, {} pictures",
        model.vertices.len(),
        model.indices.len() / 3,
        model.pictures.len()
    ));

    let slot = |kind, stages| {
        [Slot {
            binding: 0,
            kind,
            stages,
        }]
    };
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let frame_slots = slot(vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment);
    let frame_layout = DescriptorLayout::new(device, &frame_slots)?;
    let texture_slots = slot(vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment);
    let texture_layout = DescriptorLayout::new(device, &texture_slots)?;

    let mut uniforms = Vec::with_capacity(SLOTS);
    for _ in 0..SLOTS {
        let usage = vk::BufferUsageFlags::UNIFORM_BUFFER;
        let buffer = Buffer::new(device, UNIFORM_BYTES, usage, Place::Host)?;
        let set = DescriptorSet::new(&frame_layout, &[Binding::Uniform(&buffer)])?;
        uniforms.push(Uniforms { buffer, set });
    }

    let repeat = vk::SamplerAddressMode::MIRRORED_REPEAT;
    let sampler = vk::SamplerCreateInfo::default()
        .mag_filter(vk::Filter::LINEAR)
        .min_filter(vk::Filter::LINEAR)
        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
        .address_mode_u(repeat)
        .address_mode_v(repeat)
        .address_mode_w(repeat)
        .anisotropy_enable(context.features.sampler_anisotropy == vk::TRUE)
        .max_anisotropy(device.properties().limits.max_sampler_anisotropy.min(8.0))
        .max_lod(vk::LOD_CLAMP_NONE);
    let sampler = unsafe { Sampler::new(device, &sampler) }?;
    model.pictures.push(Picture {
        width: 1,
        height: 1,
        pixels: vec![255; 4],
    });
    let mut textures = Vec::with_capacity(model.pictures.len());
    for picture in &model.pictures {
        let image = gpu::texture(context, picture)?;
        let binding = [Binding::Texture(&image, &sampler)];
        textures.push(DescriptorSet::new(&texture_layout, &binding)?);
    }

    let layout = PipelineLayout::new(device, &[&frame_layout, &texture_layout], &[])?;
    let solid = pipeline(context, &layout, vk::PolygonMode::FILL)?;
    let lines = match context.features.fill_mode_non_solid {
        vk::TRUE => Some(pipeline(context, &layout, vk::PolygonMode::LINE)?),
        _ => None,
    };
    let (vertices, indices) = (gpu::bytes(&model.vertices), gpu::bytes(&model.indices));
    Ok(Box::new(Starter {
        aspect: context.extent.width as f32 / context.extent.height as f32,
        vertices: gpu::buffer(context, vertices, vk::BufferUsageFlags::VERTEX_BUFFER)?,
        indices: gpu::buffer(context, indices, vk::BufferUsageFlags::INDEX_BUFFER)?,
        parts: model.parts,
        textures,
        uniforms,
        layout,
        solid,
        lines,
        camera: CAMERA,
        model_angle: 0.0,
        light_angle: 0.0,
        spin: true,
        move_light: false,
        show_lines: false,
    }))
}

fn pipeline(
    context: &Context<'_>,
    layout: &PipelineLayout,
    mode: vk::PolygonMode,
) -> Result<Pipeline> {
    let shaders: [(_, &[u32]); 2] = [
        (
            vk::ShaderStageFlags::VERTEX,
            shader!("starter/model.vert.spv"),
        ),
        (
            vk::ShaderStageFlags::FRAGMENT,
            shader!("starter/model.frag.spv"),
        ),
    ];
    let bindings =
        [vk::VertexInputBindingDescription::default().stride(size_of::<Vertex>() as u32)];
    let attribute = |location, format, offset| vk::VertexInputAttributeDescription {
        location,
        binding: 0,
        format,
        offset,
    };
    let attributes = [
        attribute(0, vk::Format::R32G32B32_SFLOAT, 0),
        attribute(1, vk::Format::R32G32B32_SFLOAT, 12),
        attribute(2, vk::Format::R32G32_SFLOAT, 24),
    ];
    let input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attributes);
    let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    // Models are often open, and the shader lights both sides.
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(mode)
        .cull_mode(vk::CullModeFlags::NONE)
        .line_width(1.0);
    let samples = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
    let blends = [vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blends);
    let dynamic = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic);
    let colors = [context.color];
    let mut rendering = vk::PipelineRenderingCreateInfo::default()
        .color_attachment_formats(&colors)
        .depth_attachment_format(context.depth);
    let info = vk::GraphicsPipelineCreateInfo::default()
        .vertex_input_state(&input)
        .input_assembly_state(&assembly)
        .viewport_state(&viewport)
        .rasterization_state(&raster)
        .multisample_state(&samples)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic)
        .push_next(&mut rendering);
    // The shaders of the repository read this vertex and these two sets.
    Ok(unsafe { Pipeline::graphics(layout, &shaders, info) }?)
}

impl Starter {
    fn uniforms(&self) -> Vec<f32> {
        let view = self.camera.view();
        // From above, the left and the front.
        let light = Vec3::new(-0.45, 0.75, -0.5).normalize();
        let light = Mat4::from_rotation_y(self.light_angle) * light.extend(0.0);
        let matrices = [
            self.camera.projection(self.aspect),
            view,
            Mat4::from_rotation_y(self.model_angle),
        ];
        floats(&matrices, &[light, view.inverse().w_axis])
    }
}

impl Sample for Starter {
    fn step(&mut self, input: &Input, seconds: f32) {
        self.spin ^= input.pressed(button::CROSS);
        self.move_light ^= input.pressed(button::SQUARE);
        self.show_lines ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        if self.spin {
            self.model_angle += 0.4 * seconds;
        }
        if self.move_light {
            self.light_angle += 0.8 * seconds;
        }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let uniforms = &self.uniforms[slot];
        // The GPU finished the last frame of this slot.
        unsafe { uniforms.buffer.write(0, gpu::bytes(&self.uniforms())) }?;
        frame.keep(&self.vertices);
        frame.keep(&self.indices);
        frame.keep(&uniforms.set);
        for set in &self.textures {
            frame.keep(set);
        }
        let pipeline = match &self.lines {
            Some(lines) if self.show_lines => lines,
            _ => &self.solid,
        };
        let point = vk::PipelineBindPoint::GRAPHICS;
        let layout = self.layout.raw();
        // Everything matches the layout, and the indices are inside the model.
        unsafe {
            frame.bind_pipeline(pipeline, &[]);
            let (api, commands) = frame.raw();
            let set = [uniforms.set.raw()];
            api.cmd_bind_descriptor_sets(commands, point, layout, 0, &set, &[]);
            api.cmd_bind_vertex_buffers(commands, 0, &[self.vertices.raw()], &[0]);
            api.cmd_bind_index_buffer(commands, self.indices.raw(), 0, vk::IndexType::UINT32);
            for part in &self.parts {
                let texture = part.picture.unwrap_or(self.textures.len() - 1);
                let set = [self.textures[texture].raw()];
                api.cmd_bind_descriptor_sets(commands, point, layout, 1, &set, &[]);
                api.cmd_draw_indexed(commands, part.count, 1, part.first, 0, 0);
            }
        }
        Ok(())
    }
}
