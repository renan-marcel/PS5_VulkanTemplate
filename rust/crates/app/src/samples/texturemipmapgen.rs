// SPDX-License-Identifier: GPL-3.0-or-later
//! The smaller levels of a texture, made by the GPU while loading.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    clock::Clock,
    draw::{self, Field, Look, Mesh},
    gpu::{self, shader},
    input::{Input, button},
    model::floats,
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Sampler,
    Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "texturemipmapgen",
    group: Group::Graphics,
    title: "Mipmaps made at run time",
    about: "Smaller copies of a texture made with blits, and how filters use them",
    needs: |_| true,
    whole_pad: false,
    frames: 299,
    controls: "left stick walks, right stick looks, Cross changes the filter (none, smaller \
               levels, steep surfaces too), Triangle and Square blur more and less, Circle \
               resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(40.75, 0.0, 0.0),
    rotation: Vec3::new(0.0, 90.0, 0.0),
    far: 1024.0,
    walk: Some(2.5),
    ..Camera::ORBIT
};
const FILTERS: u32 = 3;

struct TextureMipmapGen {
    aspect: f32,
    tunnel: Mesh,
    levels: u32,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    pipeline: Pipeline,
    camera: Camera,
    clock: Clock,
    filter: u32,
    bias: f32,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let path = "assets/textures/ps5/metalplate_nomips_rgba.ktx";
    let metal = gpu::reduced(context, path)?;
    let (linear, repeat) = (vk::Filter::LINEAR, vk::SamplerAddressMode::MIRRORED_REPEAT);
    let largest_only = gpu::sampling(context, linear, repeat, 1.0).max_lod(0.0);
    let filters = [
        unsafe { Sampler::new(device, &largest_only) }?,
        gpu::sampler(context, linear, repeat, 1.0)?,
        gpu::sampler(context, linear, repeat, 16.0)?,
    ];
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment),
        Slot::new(1, vk::DescriptorType::SAMPLED_IMAGE, fragment),
        Slot {
            count: FILTERS,
            ..Slot::new(2, vk::DescriptorType::SAMPLER, fragment)
        },
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let filters = filters.each_ref();
    let others = [Binding::Image(&metal), Binding::Samplers(&filters)];
    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("texturemipmapgen/texture.vert.spv")),
            Stage::new(fragment, shader!("texturemipmapgen/texture.frag.spv")),
        ],
        fields: &[Field::Position, Field::Texture, Field::Normal],
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    Ok(Box::new(TextureMipmapGen {
        aspect: context.aspect(),
        tunnel: Mesh::read(context, "assets/models/ps5/tunnel.gltf")?,
        levels: metal.info().levels,
        // Three matrices, the camera, the bias, the filter and padding.
        uniforms: draw::uniform_sets(context, 3 * 64 + 2 * 16, &slots, &others)?,
        // The shaders read these fields and this set.
        pipeline: unsafe { look.build(&layout) }?,
        layout,
        camera: CAMERA,
        clock: Clock::new(0.0125),
        filter: FILTERS - 1,
        bias: 0.0,
    }))
}

impl Sample for TextureMipmapGen {
    fn settings(&mut self, rows: &mut Rows) {
        rows.number("LOD bias", &mut self.bias, [0.0, self.levels as f32], 1.0);
        let filters = [
            (0, "no mipmaps"),
            (1, "mipmaps"),
            (2, "mipmaps, anisotropic"),
        ];
        rows.pick("Sampler", &mut self.filter, &filters);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            self.filter = (self.filter + 1) % FILTERS;
        }
        if input.pressed(button::TRIANGLE) {
            self.bias = (self.bias + 1.0).min(self.levels as f32);
        }
        if input.pressed(button::SQUARE) {
            self.bias = (self.bias - 1.0).max(0.0);
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        self.clock.step(seconds);
    }

    fn background(&self) -> [f32; 4] {
        [0.025, 0.025, 0.025, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (buffer, set) = &self.uniforms[slot];
        let matrices = [
            self.camera.projection(self.aspect),
            self.camera.view(),
            Mat4::from_rotation_x(self.clock.angle()),
        ];
        let mut values = floats(&matrices, &[(-self.camera.position).extend(0.0)]);
        // The shader reads the second one as an integer.
        values.extend([self.bias, f32::from_bits(self.filter), 0.0, 0.0]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            buffer.write(0, gpu::bytes(&values))?;
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, set);
            self.tunnel.draw(frame, 1);
        }
        Ok(())
    }
}
