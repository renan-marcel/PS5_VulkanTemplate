// SPDX-License-Identifier: GPL-3.0-or-later
//! Smooth edges from several samples per pixel.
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
use glam::{Vec3, Vec4};
use ps5_vulkan::{
    Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "multisampling",
    group: Group::Graphics,
    title: "Multisampling",
    about: "Smooth edges from several samples per pixel",
    needs: |_| true,
    whole_pad: false,
    // Nothing moves by itself.
    frames: 60,
    controls: "left stick turns, right stick zooms, Cross also smooths the inside of the \
               surfaces, Circle resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(2.5, 2.5, -7.5),
    rotation: Vec3::new(0.0, -90.0, 0.0),
    ..Camera::ORBIT
};

struct Multisampling {
    aspect: f32,
    samples: vk::SampleCountFlags,
    mesh: Mesh,
    skins: Skins,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    edges: Pipeline,
    /// If the GPU can.
    everything: Option<Pipeline>,
    camera: Camera,
    smooth_all: bool,
}

/// The most samples, up to 8. More would not fit in memory at 3840x2160.
fn most_samples(limits: &vk::PhysicalDeviceLimits) -> vk::SampleCountFlags {
    let both = limits.framebuffer_color_sample_counts & limits.framebuffer_depth_sample_counts;
    [
        vk::SampleCountFlags::TYPE_8,
        vk::SampleCountFlags::TYPE_4,
        vk::SampleCountFlags::TYPE_2,
    ]
    .into_iter()
    .find(|&count| both.contains(count))
    .unwrap_or(vk::SampleCountFlags::TYPE_1)
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let path = "assets/models/ps5/lantern/lantern_multisampling.gltf";
    let mut model = Model::read(context.platform, path)?;
    model.bake();
    model.flip();
    let samples = most_samples(&device.properties().limits);
    let count = samples.as_raw();
    (context.platform).log(format_args!("{count} samples per pixel"));

    let uniform = Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex);
    let scene = DescriptorLayout::new(device, &[uniform])?;
    let picture = Slot::new(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment);
    let texture = DescriptorLayout::new(device, &[picture])?;
    let repeat = vk::SamplerAddressMode::MIRRORED_REPEAT;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, repeat, 8.0)?;
    let layout = PipelineLayout::new(device, &[&scene, &texture], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("multisampling/mesh.vert.spv")),
            Stage::new(fragment, shader!("multisampling/mesh.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Texture, Field::Color],
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        samples,
        ..Look::DEFAULT
    };
    let everything = Look {
        per_sample: Some(0.25),
        ..look
    };
    Ok(Box::new(Multisampling {
        aspect: context.aspect(),
        samples,
        mesh: Mesh::new(context, &model)?,
        skins: Skins::new(context, &texture, &model.pictures, &sampler, true)?,
        uniforms: draw::uniform_sets(context, 2 * 64 + 16, &scene, &[])?,
        // The shaders read these fields and these sets.
        edges: unsafe { look.build(&layout) }?,
        everything: match context.features.sample_rate_shading {
            vk::TRUE => Some(unsafe { everything.build(&layout) }?),
            _ => None,
        },
        layout,
        camera: CAMERA,
        smooth_all: false,
    }))
}

impl Sample for Multisampling {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Sample rate shading", &mut self.smooth_all);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.smooth_all ^= input.pressed(button::CROSS);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
    }

    fn background(&self) -> [f32; 4] {
        [1.0; 4]
    }

    fn samples(&self) -> vk::SampleCountFlags {
        self.samples
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (buffer, set) = &self.uniforms[slot];
        let matrices = [self.camera.projection(self.aspect), self.camera.view()];
        let values = floats(&matrices, &[Vec4::new(5.0, -5.0, 5.0, 1.0)]);
        let pipeline = match &self.everything {
            Some(everything) if self.smooth_all => everything,
            _ => &self.edges,
        };
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            buffer.write(0, gpu::bytes(&values))?;
            frame.bind_pipeline(pipeline, &[]);
            draw::bind(frame, &self.layout, 0, set);
            self.mesh.draw_parts(frame, &self.layout, &self.skins);
        }
        Ok(())
    }
}
