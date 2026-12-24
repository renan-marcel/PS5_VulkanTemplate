// SPDX-License-Identifier: GPL-3.0-or-later
//! A textured and lit model, the smallest complete 3D scene.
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
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "starter",
    // The first frame of the original advances one second.
    frames: 359,
    controls: "left stick turns, right stick zooms, Cross spins the model, Square moves the \
               light, Triangle shows the lines, Circle resets the camera",
    create,
};

const MODEL: &str = "assets/models/lantern/Lantern.gltf";
/// Three matrices, the light and the camera.
const UNIFORM_BYTES: usize = 3 * 64 + 2 * 16;
const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.0, -3.2),
    rotation: Vec3::new(-12.0, 30.0, 0.0),
    angle: 50.0,
    near: 0.05,
    far: 64.0,
    ..Camera::ORBIT
};

/// Uniforms of one frame in flight.
struct Uniforms {
    buffer: Buffer,
    set: DescriptorSet,
}

struct Starter {
    aspect: f32,
    mesh: Mesh,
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
    model.bake();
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

    let mut uniforms = Vec::new();
    for buffer in gpu::uniforms(context, UNIFORM_BYTES)? {
        let set = DescriptorSet::new(&frame_layout, &[Binding::Uniform(&buffer)])?;
        uniforms.push(Uniforms { buffer, set });
    }

    let repeat = vk::SamplerAddressMode::MIRRORED_REPEAT;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, repeat, 8.0)?;
    model.pictures.push(Picture::white());
    let mut textures = Vec::with_capacity(model.pictures.len());
    for picture in &model.pictures {
        let image = gpu::texture(context, picture, true)?;
        let binding = [Binding::Texture(&image, &sampler)];
        textures.push(DescriptorSet::new(&texture_layout, &binding)?);
    }

    let layout = PipelineLayout::new(device, &[&frame_layout, &texture_layout], &[])?;
    // Models are often open, so both sides are drawn.
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("starter/model.vert.spv")),
            Stage::new(fragment, shader!("starter/model.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Texture],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    // The shaders read these fields and these two sets.
    let solid = unsafe { look.build(&layout) }?;
    let lines = Look {
        mode: vk::PolygonMode::LINE,
        ..look
    };
    let lines = match context.features.fill_mode_non_solid {
        vk::TRUE => Some(unsafe { lines.build(&layout) }?),
        _ => None,
    };
    Ok(Box::new(Starter {
        aspect: context.aspect(),
        mesh: Mesh::new(context, &model)?,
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
        let pipeline = match &self.lines {
            Some(lines) if self.show_lines => lines,
            _ => &self.solid,
        };
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            uniforms.buffer.write(0, gpu::bytes(&self.uniforms()))?;
            frame.bind_pipeline(pipeline, &[]);
            draw::bind(frame, &self.layout, 0, &uniforms.set);
            self.mesh.bind(frame);
            for part in &self.mesh.parts {
                let texture = part.picture.unwrap_or(self.textures.len() - 1);
                draw::bind(frame, &self.layout, 1, &self.textures[texture]);
                let (api, commands) = frame.raw();
                api.cmd_draw_indexed(commands, part.count, 1, part.first, 0, 0);
            }
        }
        Ok(())
    }
}
