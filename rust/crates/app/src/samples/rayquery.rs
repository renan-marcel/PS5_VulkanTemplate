// SPDX-License-Identifier: GPL-3.0-or-later
//! Shadows from rays that the fragment shader sends to the light.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh},
    gpu::{self, shader},
    input::{Input, button},
    model::{Model, Vertex, floats},
    rays::{self, Copied, Shape},
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use core::f32::consts::TAU;
use glam::{Mat4, Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "rayquery",
    group: Group::Graphics,
    title: "Ray queries",
    about: "Shadows from rays that the fragment shader traces",
    needs: |extras| extras.rays,
    whole_pad: false,
    frames: 299,
    controls: "left stick turns, right stick zooms, Cross stops the light, Circle resets the \
               camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 3.0, -10.0),
    far: 512.0,
    ..Camera::ORBIT
};
/// Turns of the light per second.
const SPEED: f32 = 0.25 * 0.25;

struct RayQuery {
    aspect: f32,
    mesh: Mesh,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    pipeline: Pipeline,
    camera: Camera,
    turn: f32,
    stop: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let path = "assets/models/ps5/shadowscene_columns.gltf";
    let mut model = Model::read(context.platform, path)?;
    model.bake();
    model.flip();
    let shape = Shape {
        vertices: gpu::bytes(&model.vertices),
        stride: size_of::<Vertex>(),
        indices: &model.indices,
        opaque: true,
    };
    let shape = rays::shape(context, &shape)?;
    let scene = rays::scene(context, &[Copied::new(&shape, Mat4::IDENTITY, 0)])?;
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex),
        Slot::new(1, vk::DescriptorType::ACCELERATION_STRUCTURE_KHR, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("rayquery/scene.vert.spv")),
            Stage::new(fragment, shader!("rayquery/scene.frag.spv")),
        ],
        fields: &[Field::Position, Field::Texture, Field::Color, Field::Normal],
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    Ok(Box::new(RayQuery {
        aspect: context.aspect(),
        mesh: Mesh::new(context, &model)?,
        uniforms: draw::uniform_sets(context, 3 * 64 + 16, &slots, &[Binding::Scene(&scene)])?,
        // The shaders read these fields and this set.
        pipeline: unsafe { look.build(&layout) }?,
        layout,
        camera: CAMERA,
        turn: 0.0,
        stop: false,
    }))
}

impl RayQuery {
    fn light(&self) -> Vec4 {
        let around = Vec2::from_angle(self.turn * TAU);
        Vec4::new(
            around.x * 40.0,
            around.y * 20.0 - 50.0,
            around.y * 5.0 + 25.0,
            0.0,
        )
    }
}

impl Sample for RayQuery {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Stop the light", &mut self.stop);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.stop ^= input.pressed(button::CROSS);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        if !self.stop {
            self.turn = (self.turn + SPEED * seconds) % 1.0;
        }
    }

    fn background(&self) -> [f32; 4] {
        [0.0, 0.0, 0.2, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (buffer, set) = &self.uniforms[slot];
        let matrices = [
            self.camera.projection(self.aspect),
            self.camera.view(),
            Mat4::IDENTITY,
        ];
        let values = floats(&matrices, &[self.light()]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            buffer.write(0, gpu::bytes(&values))?;
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, set);
            self.mesh.draw(frame, 1);
        }
        Ok(())
    }
}
