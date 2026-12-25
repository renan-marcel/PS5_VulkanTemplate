// SPDX-License-Identifier: GPL-3.0-or-later
//! Triangles made by the GPU alone, without vertices or indices.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Look},
    gpu::{self, shader},
    input::{Input, button},
    model::floats,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot, Stage,
    ash::ext::mesh_shader, vk,
};

pub const ENTRY: Entry = Entry {
    name: "meshshader",
    group: Group::Graphics,
    title: "Mesh shader",
    about: "Geometry from task and mesh shaders, without vertices",
    needs: |extras| extras.mesh,
    whole_pad: false,
    // Nothing moves by itself.
    frames: 60,
    controls: "left stick turns, right stick zooms, Circle resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.0, -5.0),
    rotation: Vec3::new(0.0, 15.0, 0.0),
    far: 512.0,
    ..Camera::ORBIT
};

struct MeshShader {
    aspect: f32,
    functions: mesh_shader::Device,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    pipeline: Pipeline,
    camera: Camera,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (task, mesh) = (
        vk::ShaderStageFlags::TASK_EXT,
        vk::ShaderStageFlags::MESH_EXT,
    );
    let slots = [Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, mesh)];
    let slots = DescriptorLayout::new(device, &slots)?;
    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(task, shader!("meshshader/meshshader.task.spv")),
            Stage::new(mesh, shader!("meshshader/meshshader.mesh.spv")),
            Stage::new(
                vk::ShaderStageFlags::FRAGMENT,
                shader!("meshshader/meshshader.frag.spv"),
            ),
        ],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    Ok(Box::new(MeshShader {
        aspect: context.aspect(),
        functions: device.load(mesh_shader::Device::new),
        uniforms: draw::uniform_sets(context, 3 * 64, &slots, &[])?,
        // The shaders read this set.
        pipeline: unsafe { look.build(&layout) }?,
        layout,
        camera: CAMERA,
    }))
}

impl Sample for MeshShader {
    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
    }

    fn background(&self) -> [f32; 4] {
        [0.0, 0.0, 0.2, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (buffer, set) = &self.uniforms[slot];
        let projection = self.camera.projection(self.aspect);
        let values = floats(&[projection, Mat4::IDENTITY, self.camera.view()], &[]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout. The extension is enabled.
        unsafe {
            buffer.write(0, gpu::bytes(&values))?;
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, set);
            let (_, commands) = frame.raw();
            self.functions.cmd_draw_mesh_tasks(commands, 1, 1, 1);
        }
        Ok(())
    }
}
