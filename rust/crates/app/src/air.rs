// SPDX-License-Identifier: GPL-3.0-or-later
//! The light that dusty air sends to the camera, and what it leaves of the
//! scene. It comes from rays at a lower resolution than the picture.
use crate::{
    Context, Result,
    cascades::{self, Maps},
    draw::{self, Look, Target},
    gpu::{self, shader},
    metrics::Pass,
    model::floats,
    run::WAIT_NS,
};
use alloc::vec::Vec;
use glam::{Mat4, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, Recording,
    Role, Slot, Stage, vk,
};

const FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
/// Five matrices, seven vectors and four numbers.
const UNIFORM: usize = (5 * 16 + 7 * 4 + 4) * 4;

#[derive(Clone, Copy)]
pub struct Settings {
    pub view: Mat4,
    /// From the world to each shadow map, from the closest one, and how many
    /// there are.
    pub maps: [Mat4; cascades::MOST],
    pub count: u32,
    /// From [`crate::occlusion::lens`].
    pub lens: Vec4,
    pub eye: Vec3,
    /// To the sun, with a length of one.
    pub light: Vec3,
    /// How much of the light goes on, and does not come back, from 0 to 1.
    pub ahead: f32,
    /// Colors of the sun, and of the light that comes from everywhere.
    pub sun: Vec3,
    pub around: Vec3,
    /// The corners of the box that has dust.
    pub dusty: [Vec3; 2],
    /// Light that a meter of air catches.
    pub density: f32,
    /// The longest ray, in meters.
    pub reach: f32,
    pub steps: u32,
}

pub struct Air {
    rays: Target,
    soft: Target,
    /// The uniform of each slot, and the sets of both passes.
    slots: Vec<(Buffer, [DescriptorSet; 2])>,
    layouts: [PipelineLayout; 2],
    pipelines: [Pipeline; 2],
}

impl Air {
    pub fn new(
        context: &Context<'_>,
        extent: vk::Extent2D,
        depth: &Image,
        maps: &Maps,
    ) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let picture = |binding| {
            let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
            Slot::new(binding, kind, fragment)
        };
        let all = [
            Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, fragment),
            Maps::slot(1, false, fragment),
            picture(2),
            picture(3),
        ];
        let sets = [
            DescriptorLayout::new(device, &all[..3])?,
            DescriptorLayout::new(device, &all)?,
        ];
        let target = || Target::sized(device, extent, &[FORMAT], None);
        let (rays, soft) = (target()?, target()?);
        // Without dust nothing fills it, but later passes know it.
        unsafe {
            device.run(WAIT_NS, |api, commands| {
                let image = &soft.colors[0];
                image.change(api, commands, Role::NEW, Role::FRAGMENT_TEXTURE);
            })
        }?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let compare = Maps::sampler(context)?;
        let slots = gpu::uniforms(context, UNIFORM)?.into_iter().map(|uniform| {
            let own = maps.bind(&compare, |map| -> Result<_> {
                let bindings = [
                    Binding::Uniform(&uniform),
                    map,
                    Binding::Texture(depth, &exact),
                    Binding::Texture(&rays.colors[0], &exact),
                ];
                Ok([
                    DescriptorSet::new(&sets[0], &bindings[..3])?,
                    DescriptorSet::new(&sets[1], &bindings)?,
                ])
            })?;
            Ok((uniform, own))
        });
        let slots = slots.collect::<Result<_>>()?;
        let layouts = [
            PipelineLayout::new(device, &[&sets[0]], &[])?,
            PipelineLayout::new(device, &[&sets[1]], &[])?,
        ];
        let build = |layout, code| {
            let look = Look {
                shaders: &[
                    Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
                    Stage::new(fragment, code),
                ],
                colors: &[FORMAT],
                ..Look::DEFAULT
            };
            // The shaders read these sets.
            unsafe { look.build(layout) }
        };
        let pipelines = [
            build(&layouts[0], shader!("rust/air/rays.frag.spv"))?,
            build(&layouts[1], shader!("rust/air/soften.frag.spv"))?,
        ];
        Ok(Self {
            rays,
            soft,
            slots,
            layouts,
            pipelines,
        })
    }

    /// Light, and in alpha the part of the scene that is left. Fragment shaders
    /// can read it, with `air_at` of `air.glsl`.
    pub fn image(&self) -> &Image {
        &self.soft.colors[0]
    }

    pub fn passes(&self) -> [Pass; 2] {
        [
            self.rays.pass("dusty air"),
            self.soft.pass("soften the air"),
        ]
    }

    /// Fill the image in two measured passes.
    ///
    /// # Safety
    /// No pass may be open, fragment shaders can read the images given to
    /// [`Self::new`], and the GPU finished the last frame with this slot.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        slot: usize,
        settings: &Settings,
    ) -> Result<()> {
        let s = settings;
        let [a, b, c, d] = s.maps;
        let vectors = [
            s.lens,
            s.eye.extend(1.0),
            s.light.extend(s.ahead),
            s.sun.extend(0.0),
            s.around.extend(0.0),
            s.dusty[0].extend(0.0),
            s.dusty[1].extend(0.0),
        ];
        let mut values = floats(&[s.view, a, b, c, d], &vectors);
        values.extend([s.density, s.reach]);
        // The shaders read these as integers.
        values.extend([s.steps, s.count].map(f32::from_bits));
        let (uniform, sets) = &self.slots[slot];
        unsafe {
            uniform.write(0, gpu::bytes(&values))?;
            for (at, target) in [&self.rays, &self.soft].into_iter().enumerate() {
                target.begin(frame);
                frame.bind_pipeline(&self.pipelines[at], &[]);
                draw::bind(frame, &self.layouts[at], 0, &sets[at]);
                draw::cover(frame);
                target.end(frame);
                frame.mark();
            }
        }
        Ok(())
    }
}
