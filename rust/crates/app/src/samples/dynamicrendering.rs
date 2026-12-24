// SPDX-License-Identifier: GPL-3.0-or-later
//! A pass without render pass objects. Every sample here works this way. This
//! one is the smallest of them.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh, Skins},
    gpu::{self, shader},
    input::{Input, button},
    model::{Model, floats},
};
use alloc::{boxed::Box, vec::Vec};
use glam::Vec3;
use ps5_vulkan::{
    Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "dynamicrendering",
    group: Group::Graphics,
    title: "Dynamic rendering",
    about: "Rendering without render pass and framebuffer objects",
    needs: |_| true,
    whole_pad: false,
    // Nothing moves by itself.
    frames: 60,
    controls: "left stick turns, right stick zooms, Circle resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.0, -10.0),
    rotation: Vec3::new(-7.5, 72.0, 0.0),
    ..Camera::ORBIT
};

struct DynamicRendering {
    aspect: f32,
    mesh: Mesh,
    skins: Skins,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    pipeline: Pipeline,
    camera: Camera,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let path = "assets/models/ps5/lantern/lantern_dynamicrendering.gltf";
    let mut model = Model::read(context.platform, path)?;
    model.bake();
    model.flip();
    let uniform = Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex);
    let scene = DescriptorLayout::new(device, &[uniform])?;
    let picture = Slot::new(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment);
    let texture = DescriptorLayout::new(device, &[picture])?;
    let repeat = vk::SamplerAddressMode::MIRRORED_REPEAT;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, repeat, 8.0)?;
    let layout = PipelineLayout::new(device, &[&scene, &texture], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("dynamicrendering/texture.vert.spv")),
            Stage::new(fragment, shader!("dynamicrendering/texture.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Texture],
        // The pipeline names the formats, instead of a render pass.
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    Ok(Box::new(DynamicRendering {
        aspect: context.aspect(),
        mesh: Mesh::new(context, &model)?,
        skins: Skins::new(context, &texture, &model.pictures, &sampler, true)?,
        uniforms: draw::uniform_sets(context, 2 * 64 + 16, &scene, &[])?,
        // The shaders read these fields and these sets.
        pipeline: unsafe { look.build(&layout) }?,
        layout,
        camera: CAMERA,
    }))
}

impl Sample for DynamicRendering {
    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (buffer, set) = &self.uniforms[slot];
        let matrices = [self.camera.projection(self.aspect), self.camera.view()];
        let values = floats(&matrices, &[self.camera.seen_from()]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            buffer.write(0, gpu::bytes(&values))?;
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, set);
            self.mesh.draw_parts(frame, &self.layout, &self.skins);
        }
        Ok(())
    }
}
