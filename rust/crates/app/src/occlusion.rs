// SPDX-License-Identifier: GPL-3.0-or-later
//! How open each visible point is, from the depth and the normals of a picture.
use crate::{
    Context, Result,
    draw::{self, Look, Target},
    gpu::{self, shader},
    metrics::Pass,
};
use alloc::vec::Vec;
use glam::{Mat4, Vec4};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

const FORMAT: vk::Format = vk::Format::R8_UNORM;

/// The four numbers of a projection that its depth needs: the scales of x and y,
/// and the two that make the depth.
pub fn lens(projection: &Mat4) -> Vec4 {
    let m = projection;
    Vec4::new(m.x_axis.x, m.y_axis.y, m.z_axis.z, m.w_axis.z)
}

#[derive(Clone, Copy)]
pub struct Settings {
    pub lens: Vec4,
    /// How far a corner darkens, in the scene's units.
    pub radius: f32,
    /// Points around each pixel.
    pub count: u32,
}

/// Two passes at a lower resolution than the picture.
pub struct Occlusion {
    raw: Target,
    soft: Target,
    /// Depth and normals, and the first pass's image for the second one.
    sets: [DescriptorSet; 2],
    layouts: [PipelineLayout; 2],
    pipelines: [Pipeline; 2],
}

impl Occlusion {
    /// `depth` has one value from 0 to 1 per pixel. `normals` has the camera's
    /// directions, folded as in `lens.glsl`, in its first two numbers.
    pub fn new(
        context: &Context<'_>,
        extent: vk::Extent2D,
        depth: &Image,
        normals: &Image,
    ) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let target = || Target::sized(device, extent, &[FORMAT], None);
        let (raw, soft) = (target()?, target()?);
        let constants = vk::PushConstantRange::default()
            .stage_flags(fragment)
            .size(24);
        let make = |images: &[&Image], code| -> Result<_> {
            let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
            let slots: Vec<_> = (0..images.len() as u32)
                .map(|binding| Slot::new(binding, kind, fragment))
                .collect();
            let slots = DescriptorLayout::new(device, &slots)?;
            let bindings: Vec<_> = (images.iter())
                .map(|image| Binding::Texture(image, &exact))
                .collect();
            let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
            let look = Look {
                shaders: &[
                    Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
                    Stage::new(fragment, code),
                ],
                colors: &[FORMAT],
                ..Look::DEFAULT
            };
            // The shaders read these images and these constants.
            let pipeline = unsafe { look.build(&layout) }?;
            Ok((DescriptorSet::new(&slots, &bindings)?, layout, pipeline))
        };
        let first = make(&[depth, normals], shader!("rust/ssao/occlusion.frag.spv"))?;
        let images = [depth, normals, &raw.colors[0]];
        let second = make(&images, shader!("rust/ssao/soften.frag.spv"))?;
        Ok(Self {
            raw,
            soft,
            sets: [first.0, second.0],
            layouts: [first.1, second.1],
            pipelines: [first.2, second.2],
        })
    }

    /// 1 where nothing is near. Fragment shaders can read it after
    /// [`Occlusion::run`].
    pub fn image(&self) -> &Image {
        &self.soft.colors[0]
    }

    pub fn passes(&self) -> [Pass; 2] {
        [
            self.raw.pass("occlusion"),
            self.soft.pass("soften the corners"),
        ]
    }

    /// Fill the image, in two measured passes.
    ///
    /// # Safety
    /// No pass may be open, and fragment shaders can read the images given to
    /// [`Occlusion::new`].
    pub unsafe fn run(&self, frame: &mut Recording, settings: &Settings) {
        let [x, y, z, w] = settings.lens.to_array().map(f32::to_bits);
        let words = [x, y, z, w, settings.radius.to_bits(), settings.count];
        let fragment = vk::ShaderStageFlags::FRAGMENT;
        for (at, target) in [&self.raw, &self.soft].into_iter().enumerate() {
            unsafe {
                target.begin(frame);
                frame.bind_pipeline(&self.pipelines[at], &[]);
                draw::bind(frame, &self.layouts[at], 0, &self.sets[at]);
                draw::push(frame, &self.layouts[at], fragment, &words);
                draw::cover(frame);
                target.end(frame);
                frame.mark();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;
    use glam::Vec3;

    /// The formulas of `lens.glsl` undo the projection.
    #[test]
    fn depth_gives_the_place_back() {
        for flip in [false, true] {
            let camera = Camera {
                flip,
                ..Camera::ORBIT
            };
            let projection = camera.projection(16.0 / 9.0);
            let lens = lens(&projection);
            for place in [Vec3::new(0.4, -0.2, -0.5), Vec3::new(-6.0, 3.0, -40.0)] {
                let seen = projection.project_point3(place);
                let z = -lens.w / (seen.z + lens.z);
                let back = Vec3::new(seen.x / lens.x * -z, seen.y / lens.y * -z, z);
                assert!((back - place).length() < 0.02 * place.length());
                let inverse = projection.inverse().project_point3(seen);
                assert!((back - inverse).length() < 0.02 * place.length());
            }
        }
    }
}
