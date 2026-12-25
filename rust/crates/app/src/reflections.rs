// SPDX-License-Identifier: GPL-3.0-or-later
//! What surfaces mirror, found in the picture itself. It has no answer for what
//! the picture does not show.
use crate::{
    Context, Result,
    draw::{self, Look, Target},
    gpu::{self, shader},
    metrics::Pass,
};
use glam::Vec4;
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

/// The color of what is mirrored, multiplied by the last number, which is how
/// sure the answer is from 0 to 1.
const FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

#[derive(Clone, Copy)]
pub struct Settings {
    /// From [`crate::occlusion::lens`].
    pub lens: Vec4,
    /// The longest ray, in the scene's units.
    pub reach: f32,
    /// How deep things are behind the side that the camera sees.
    pub thick: f32,
    /// Places where each ray looks at the picture, before it is close.
    pub steps: u32,
    /// Where the camera starts to see.
    pub near: f32,
}

pub struct Reflections {
    found: Target,
    set: DescriptorSet,
    layout: PipelineLayout,
    pipeline: Pipeline,
}

impl Reflections {
    /// The images are directions, depth and colors, as in [`crate::geometry`].
    /// `light` is the picture without reflections, as large as they are.
    pub fn new(
        context: &Context<'_>,
        extent: vk::Extent2D,
        [normals, depth, colors]: [&Image; 3],
        light: &Image,
    ) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slots = [0, 1, 2, 3].map(|binding| Slot::new(binding, kind, fragment));
        let slots = DescriptorLayout::new(device, &slots)?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
        let bindings = [
            Binding::Texture(light, &smooth),
            Binding::Texture(normals, &exact),
            Binding::Texture(depth, &exact),
            Binding::Texture(colors, &exact),
        ];
        let constants = vk::PushConstantRange::default()
            .stage_flags(fragment)
            .size(32);
        let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
        let look = Look {
            shaders: &[
                Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
                Stage::new(fragment, shader!("rust/ssr/reflect.frag.spv")),
            ],
            colors: &[FORMAT],
            ..Look::DEFAULT
        };
        Ok(Self {
            found: Target::sized(device, extent, &[FORMAT], None)?,
            set: DescriptorSet::new(&slots, &bindings)?,
            // The shaders read these images and these constants.
            pipeline: unsafe { look.build(&layout) }?,
            layout,
        })
    }

    /// Fragment shaders can read it after [`Self::run`].
    pub fn image(&self) -> &Image {
        &self.found.colors[0]
    }

    pub fn pass(&self) -> Pass {
        self.found.pass("reflections")
    }

    /// Fill the image in one measured pass.
    ///
    /// # Safety
    /// No pass may be open, and fragment shaders can read the images given to
    /// [`Self::new`].
    pub unsafe fn run(&self, frame: &mut Recording, settings: &Settings) {
        let [x, y, z, w] = settings.lens.to_array().map(f32::to_bits);
        let [reach, thick, near] =
            [settings.reach, settings.thick, settings.near].map(f32::to_bits);
        let words = [x, y, z, w, reach, thick, settings.steps, near];
        unsafe {
            self.found.begin(frame);
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, &self.set);
            draw::push(frame, &self.layout, vk::ShaderStageFlags::FRAGMENT, &words);
            draw::cover(frame);
            self.found.end(frame);
            frame.mark();
        }
    }
}
