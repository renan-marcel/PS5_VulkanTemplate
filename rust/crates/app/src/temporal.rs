// SPDX-License-Identifier: GPL-3.0-or-later
//! Makes a large picture out of many small frames, which each show other places
//! of their pixels.
use crate::{
    Context, Result,
    draw::{self, Look, Target},
    gpu::{self, shader},
    history::Turn,
    metrics::Pass,
    motion::Film,
    run::WAIT_NS,
};
use alloc::vec::Vec;
use glam::Vec4;
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Role, Sampler,
    Slot, Stage, vk,
};

const FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

pub struct Upscaler {
    /// They take turns with the films.
    pub pictures: [Target; 2],
    slots: DescriptorLayout,
    layout: PipelineLayout,
    pipeline: Pipeline,
    exact: Sampler,
    smooth: Sampler,
}

impl Upscaler {
    pub fn new(context: &Context<'_>, extent: vk::Extent2D) -> Result<Self> {
        let device = context.device;
        let fragment = vk::ShaderStageFlags::FRAGMENT;
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slots = [0, 1, 2, 3, 4, 5].map(|binding| Slot::new(binding, kind, fragment));
        let slots = DescriptorLayout::new(device, &slots)?;
        let constants = vk::PushConstantRange::default()
            .stage_flags(fragment)
            .size(36);
        let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
        let look = Look {
            shaders: &[
                Stage::new(
                    vk::ShaderStageFlags::VERTEX,
                    shader!("rust/ssao/cover.vert.spv"),
                ),
                Stage::new(fragment, shader!("rust/temporal/resolve.frag.spv")),
            ],
            colors: &[FORMAT],
            ..Look::DEFAULT
        };
        let picture = || Target::sized(device, extent, &[FORMAT], None);
        let pictures = [picture()?, picture()?];
        // The first frame knows both, but only fills one.
        unsafe {
            device.run(WAIT_NS, |api, commands| {
                for image in pictures.iter().flat_map(|picture| &picture.colors) {
                    image.change(api, commands, Role::NEW, Role::FRAGMENT_TEXTURE);
                }
            })
        }?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        Ok(Self {
            pictures,
            // The shader reads this set and these constants.
            pipeline: unsafe { look.build(&layout) }?,
            slots,
            layout,
            exact: gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?,
            smooth: gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?,
        })
    }

    /// What the turns that write the first and the second film read.
    pub fn sets(&self, films: &[Film; 2]) -> Result<[DescriptorSet; 2]> {
        let set = |now: usize| {
            let (film, last) = (&films[now], &films[1 - now]);
            let bindings = [
                Binding::Texture(&film.color, &self.smooth),
                Binding::Texture(&film.motion, &self.exact),
                Binding::Texture(&film.was, &self.exact),
                Binding::Texture(&film.depth, &self.exact),
                Binding::Texture(&last.depth, &self.exact),
                Binding::Texture(&self.pictures[1 - now].colors[0], &self.smooth),
            ];
            DescriptorSet::new(&self.slots, &bindings)
        };
        Ok([set(0)?, set(1)?])
    }

    /// Add a film. `own` is its shift, and `last` the one of the film before it.
    ///
    /// # Safety
    /// No pass may be open. Both films must be filled, or the turn has nothing to
    /// read.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        sets: &[DescriptorSet; 2],
        turn: Turn,
        lens: Vec4,
        [own, last]: [[f32; 2]; 2],
    ) {
        let [x, y] = own;
        let numbers = lens.to_array().into_iter();
        let numbers = numbers.chain([x, y, last[0] - x, last[1] - y]);
        let mut words: Vec<_> = numbers.map(f32::to_bits).collect();
        words.push(turn.read.is_some().into());
        let picture = &self.pictures[turn.write];
        frame.keep(&self.pictures[1 - turn.write].colors[0]);
        unsafe {
            picture.begin(frame);
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, &sets[turn.write]);
            draw::push(frame, &self.layout, vk::ShaderStageFlags::FRAGMENT, &words);
            draw::cover(frame);
            picture.end(frame);
            frame.mark();
        }
    }

    pub fn pass(&self) -> Pass {
        self.pictures[0].pass("add to the picture")
    }

    /// Bytes of its images.
    pub fn bytes(&self) -> u64 {
        let extent = self.pictures[0].extent;
        2 * 8 * u64::from(extent.width) * u64::from(extent.height)
    }
}
