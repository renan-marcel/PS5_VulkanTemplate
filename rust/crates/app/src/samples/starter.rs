// SPDX-License-Identifier: GPL-3.0-or-later
//! A textured and lit model, the smallest complete 3D scene.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh, Skins},
    gpu::{self, shader},
    input::{Input, button},
    model::{Model, floats},
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "starter",
    group: Group::Graphics,
    title: "Starter",
    about: "A textured, lit glTF model: the program that a new title grows from",
    needs: |_| true,
    whole_pad: false,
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

/// The lantern with its light and camera. Another sample draws an interface
/// over it.
pub struct Scene {
    aspect: f32,
    mesh: Mesh,
    skins: Skins,
    uniforms: Vec<Uniforms>,
    layout: PipelineLayout,
    solid: Pipeline,
    lines: Option<Pipeline>,
    pub camera: Camera,
    /// Around the vertical axis.
    pub model_angle: f32,
    light_angle: f32,
}

struct Starter {
    scene: Scene,
    spin: bool,
    move_light: bool,
    show_lines: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    Ok(Box::new(Starter {
        scene: Scene::new(context, context.color)?,
        spin: true,
        move_light: false,
        show_lines: false,
    }))
}

impl Scene {
    /// Load it, for passes with this color format and the usual depth.
    pub fn new(context: &Context<'_>, color: vk::Format) -> Result<Self> {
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

        let slot = |kind, stages| [Slot::new(0, kind, stages)];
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
        let skins = Skins::new(context, &texture_layout, &model.pictures, &sampler, true)?;

        let layout = PipelineLayout::new(device, &[&frame_layout, &texture_layout], &[])?;
        // Models are often open, so both sides are drawn.
        let look = Look {
            shaders: &[
                Stage::new(vertex, shader!("starter/model.vert.spv")),
                Stage::new(fragment, shader!("starter/model.frag.spv")),
            ],
            fields: &[Field::Position, Field::Normal, Field::Texture],
            colors: &[color],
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
        Ok(Self {
            aspect: context.aspect(),
            mesh: Mesh::new(context, &model)?,
            skins,
            uniforms,
            layout,
            solid,
            lines,
            camera: CAMERA,
            model_angle: 0.0,
            light_angle: 0.0,
        })
    }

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

    /// Draw it in an open pass.
    ///
    /// # Safety
    /// As for [`Sample::draw`].
    pub unsafe fn draw(&self, frame: &mut Recording, slot: usize, show_lines: bool) -> Result<()> {
        let uniforms = &self.uniforms[slot];
        let pipeline = match &self.lines {
            Some(lines) if show_lines => lines,
            _ => &self.solid,
        };
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            uniforms.buffer.write(0, gpu::bytes(&self.uniforms()))?;
            frame.bind_pipeline(pipeline, &[]);
            draw::bind(frame, &self.layout, 0, &uniforms.set);
            self.mesh.draw_parts(frame, &self.layout, &self.skins);
        }
        Ok(())
    }
}

impl Sample for Starter {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Spin the model", &mut self.spin);
        rows.switch("Move the light", &mut self.move_light);
        rows.switch("Wireframe", &mut self.show_lines);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.spin ^= input.pressed(button::CROSS);
        self.move_light ^= input.pressed(button::SQUARE);
        self.show_lines ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::CIRCLE) {
            self.scene.camera = CAMERA;
        }
        self.scene.camera.step(input, seconds);
        if self.spin {
            self.scene.model_angle += 0.4 * seconds;
        }
        if self.move_light {
            self.scene.light_angle += 0.8 * seconds;
        }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.scene.draw(frame, slot, self.show_lines) }
    }
}
