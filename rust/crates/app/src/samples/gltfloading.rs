// SPDX-License-Identifier: GPL-3.0-or-later
//! A glTF scene as its file describes it: each part keeps its own matrix, and
//! the vertex shader puts it in place.
use super::Entry;
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh},
    gpu::{self, shader},
    input::{Input, button},
    model::{Model, Picture, floats},
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "gltfloading",
    frames: 299,
    controls: "left stick turns, right stick zooms, Triangle shows the lines, Circle resets the \
               camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, -0.1, -1.0),
    rotation: Vec3::new(0.0, 45.0, 0.0),
    flip: true,
    ..Camera::ORBIT
};

struct GltfLoading {
    aspect: f32,
    mesh: Mesh,
    /// One per picture, and a white one at the end.
    textures: Vec<DescriptorSet>,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    solid: Pipeline,
    lines: Option<Pipeline>,
    camera: Camera,
    show_lines: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let path = "assets/models/FlightHelmet/glTF/FlightHelmet.gltf";
    let mut model = Model::read(context.platform, path)?;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let scene = DescriptorLayout::new(
        device,
        &[Slot {
            binding: 0,
            kind: vk::DescriptorType::UNIFORM_BUFFER,
            stages: vertex,
        }],
    )?;
    let texture = DescriptorLayout::new(
        device,
        &[Slot {
            binding: 0,
            kind: vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            stages: fragment,
        }],
    )?;
    let mut uniforms = Vec::new();
    for buffer in gpu::uniforms(context, 2 * 64 + 2 * 16)? {
        let set = DescriptorSet::new(&scene, &[Binding::Uniform(&buffer)])?;
        uniforms.push((buffer, set));
    }
    let repeat = vk::SamplerAddressMode::REPEAT;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, repeat, 1.0)?;
    model.pictures.push(Picture::white());
    let mut textures = Vec::new();
    for picture in &model.pictures {
        let image = gpu::texture(context, picture, false)?;
        let binding = [Binding::Texture(&image, &sampler)];
        textures.push(DescriptorSet::new(&texture, &binding)?);
    }
    let constants = vk::PushConstantRange::default()
        .stage_flags(vertex)
        .size(64);
    let layout = PipelineLayout::new(device, &[&scene, &texture], &[constants])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("gltfloading/mesh.vert.spv")),
            Stage::new(fragment, shader!("gltfloading/mesh.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Texture, Field::Color],
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    // The shaders read these fields, two sets and one matrix.
    let solid = unsafe { look.build(&layout) }?;
    let lines = Look {
        mode: vk::PolygonMode::LINE,
        ..look
    };
    let lines = match context.features.fill_mode_non_solid {
        vk::TRUE => Some(unsafe { lines.build(&layout) }?),
        _ => None,
    };
    Ok(Box::new(GltfLoading {
        aspect: context.aspect(),
        mesh: Mesh::new(context, &model)?,
        textures,
        uniforms,
        layout,
        solid,
        lines,
        camera: CAMERA,
        show_lines: false,
    }))
}

impl Sample for GltfLoading {
    fn step(&mut self, input: &Input, seconds: f32) {
        self.show_lines ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
    }

    fn background(&self) -> [f32; 4] {
        [0.25, 0.25, 0.25, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (buffer, set) = &self.uniforms[slot];
        let matrices = [self.camera.projection(self.aspect), self.camera.view()];
        let light = Vec4::new(5.0, 5.0, -5.0, 1.0);
        let values = floats(&matrices, &[light, self.camera.seen_from()]);
        let pipeline = match &self.lines {
            Some(lines) if self.show_lines => lines,
            _ => &self.solid,
        };
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            buffer.write(0, gpu::bytes(&values))?;
            frame.bind_pipeline(pipeline, &[]);
            draw::bind(frame, &self.layout, 0, set);
            self.mesh.bind(frame);
            for part in &self.mesh.parts {
                let texture = part.picture.unwrap_or(self.textures.len() - 1);
                draw::bind(frame, &self.layout, 1, &self.textures[texture]);
                let place = [part.place.to_cols_array()];
                let vertex = vk::ShaderStageFlags::VERTEX;
                let (api, commands) = frame.raw();
                let layout = self.layout.raw();
                api.cmd_push_constants(commands, layout, vertex, 0, gpu::bytes(&place));
                api.cmd_draw_indexed(commands, part.count, 1, part.first, 0, 0);
            }
        }
        Ok(())
    }
}
