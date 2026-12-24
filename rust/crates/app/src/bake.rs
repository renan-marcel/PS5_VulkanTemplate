// SPDX-License-Identifier: GPL-3.0-or-later
//! Images that the GPU draws once, while a sample loads.
use crate::{
    Context, Result,
    draw::{self, Field, Look, Mesh},
};
use core::f32::consts::{FRAC_PI_2, PI};
use glam::Mat4;
use ps5_vulkan::{
    DescriptorSet, Image, ImageInfo, Pipeline, PipelineLayout, Stage, ash,
    vk::{self, AccessFlags as Access, ImageLayout as Layout, PipelineStageFlags as Stages},
};

/// Heavy shaders take a simulated GPU seconds.
const WAIT_NS: u64 = 60_000_000_000;

fn info(format: vk::Format, side: u32, levels: u32, usage: vk::ImageUsageFlags) -> ImageInfo {
    ImageInfo {
        format,
        extent: square(side),
        levels,
        samples: vk::SampleCountFlags::TYPE_1,
        usage,
        aspect: vk::ImageAspectFlags::COLOR,
    }
}

fn square(side: u32) -> vk::Extent2D {
    vk::Extent2D {
        width: side,
        height: side,
    }
}

/// Where an image goes from and to.
type Use = (Layout, Access, Stages);

const NEW: Use = (Layout::UNDEFINED, Access::empty(), Stages::TOP_OF_PIPE);
const DRAWN: Use = (
    Layout::COLOR_ATTACHMENT_OPTIMAL,
    Access::COLOR_ATTACHMENT_WRITE,
    Stages::COLOR_ATTACHMENT_OUTPUT,
);
const COPIED: Use = (
    Layout::TRANSFER_SRC_OPTIMAL,
    Access::TRANSFER_READ,
    Stages::TRANSFER,
);
const FILLED: Use = (
    Layout::TRANSFER_DST_OPTIMAL,
    Access::TRANSFER_WRITE,
    Stages::TRANSFER,
);
const READ: Use = (
    Layout::SHADER_READ_ONLY_OPTIMAL,
    Access::SHADER_READ,
    Stages::ALL_COMMANDS,
);

/// Commands of [`ps5_vulkan::Device::run`].
#[derive(Clone, Copy)]
struct Work<'a> {
    api: &'a ash::Device,
    commands: vk::CommandBuffer,
}

impl Work<'_> {
    /// Change how all of an image is used.
    unsafe fn change(self, image: &Image, from: Use, to: Use) {
        let barrier = [vk::ImageMemoryBarrier::default()
            .image(image.raw())
            .old_layout(from.0)
            .new_layout(to.0)
            .src_access_mask(from.1)
            .dst_access_mask(to.1)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(image.range())];
        let none = vk::DependencyFlags::empty();
        unsafe {
            let (from, to) = (from.2, to.2);
            (self.api).cmd_pipeline_barrier(self.commands, from, to, none, &[], &[], &barrier);
        }
    }

    /// Open a pass over the corner of an image that was used as `before`.
    unsafe fn open(self, image: &Image, before: Use, side: u32, pipeline: &Pipeline) {
        let (api, commands) = (self.api, self.commands);
        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(image.view())
            .image_layout(DRAWN.0)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)];
        let info = vk::RenderingInfo::default()
            .render_area(square(side).into())
            .layer_count(1)
            .color_attachments(&color);
        unsafe {
            // The old contents are not needed.
            self.change(image, (Layout::UNDEFINED, before.1, before.2), DRAWN);
            api.cmd_begin_rendering(commands, &info);
            draw::view(api, commands, square(side));
            api.cmd_bind_pipeline(commands, vk::PipelineBindPoint::GRAPHICS, pipeline.raw());
        }
    }
}

/// Draw a square picture with shaders that need no input.
///
/// # Safety
/// The shaders must match each other and the format, and make one triangle.
pub unsafe fn flat(
    context: &Context<'_>,
    format: vk::Format,
    side: u32,
    shaders: &[Stage<'_>],
) -> Result<Image> {
    let device = context.device;
    let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED;
    let image = Image::new(device, &info(format, side, 1, usage))?;
    let look = Look {
        shaders,
        colors: &[format],
        ..Look::DEFAULT
    };
    let layout = PipelineLayout::new(device, &[], &[])?;
    // Nothing else uses these objects, and `run` waits for the GPU.
    unsafe {
        let pipeline = look.build(&layout)?;
        device.run(WAIT_NS, |api, commands| {
            let work = Work { api, commands };
            work.open(&image, NEW, side, &pipeline);
            api.cmd_draw(commands, 3, 1, 0, 0);
            api.cmd_end_rendering(commands);
            work.change(&image, DRAWN, READ);
        })
    }?;
    Ok(image)
}

/// How to turn the light of an environment into a cube with all of its levels.
pub struct Filter<'a> {
    pub format: vk::Format,
    pub side: u32,
    /// The vertex shader gets a matrix, and the fragment shader the two words
    /// after it.
    pub shaders: &'a [Stage<'a>],
    /// Those words, for a level of so many.
    pub words: fn(u32, u32) -> [u32; 2],
}

/// Matrix and two words.
const CONSTANTS: usize = 16 + 2;

impl Filter<'_> {
    /// Draw the cube, seen from its middle to each side. `environment` is the
    /// set of the shaders, and `layout` is the layout of that set and
    /// [`push`].
    ///
    /// # Safety
    /// The shaders must match the layout and the format.
    pub unsafe fn cube(
        &self,
        context: &Context<'_>,
        around: &Mesh,
        layout: &PipelineLayout,
        environment: &DescriptorSet,
    ) -> Result<Image> {
        let (device, side) = (context.device, self.side);
        let levels = ps5_vulkan::levels(square(side));
        let usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;
        let cube = Image::cube(device, &info(self.format, side, levels, usage))?;
        let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC;
        let canvas = Image::new(device, &info(self.format, side, 1, usage))?;
        let look = Look {
            shaders: self.shaders,
            fields: &[Field::Position],
            colors: &[self.format],
            ..Look::DEFAULT
        };
        let pipeline = unsafe { look.build(layout) }?;
        for level in 0..levels {
            let part = side >> level;
            let words = (self.words)(level, levels);
            for (face, matrix) in (0..).zip(faces()) {
                let mut constants = [0; CONSTANTS * 4];
                let matrix = matrix.to_cols_array().map(f32::to_bits);
                let places = constants.chunks_exact_mut(4);
                for (place, word) in places.zip(matrix.iter().chain(&words)) {
                    place.copy_from_slice(&word.to_le_bytes());
                }
                let layers = |mip_level, base_array_layer| vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level,
                    base_array_layer,
                    layer_count: 1,
                };
                let region = [vk::ImageCopy::default()
                    .src_subresource(layers(0, 0))
                    .dst_subresource(layers(level, face))
                    .extent(square(part).into())];
                // Nothing else uses these objects, and `run` waits for the GPU.
                unsafe {
                    device.run(WAIT_NS, |api, commands| {
                        let work = Work { api, commands };
                        if (level, face) == (0, 0) {
                            work.change(&cube, NEW, FILLED);
                        }
                        work.open(&canvas, COPIED, part, &pipeline);
                        let point = vk::PipelineBindPoint::GRAPHICS;
                        let (raw, sets) = (layout.raw(), [environment.raw()]);
                        api.cmd_bind_descriptor_sets(commands, point, raw, 0, &sets, &[]);
                        let stages = push().stage_flags;
                        api.cmd_push_constants(commands, raw, stages, 0, &constants);
                        around.draw_raw(api, commands);
                        api.cmd_end_rendering(commands);
                        work.change(&canvas, DRAWN, COPIED);
                        let (from, to) = (canvas.raw(), cube.raw());
                        api.cmd_copy_image(commands, from, COPIED.0, to, FILLED.0, &region);
                        if (level, face) == (levels - 1, 5) {
                            work.change(&cube, FILLED, READ);
                        }
                    })
                }?;
            }
        }
        Ok(cube)
    }
}

/// The constants of [`Filter::cube`]'s shaders.
pub fn push() -> vk::PushConstantRange {
    vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
        .size((CONSTANTS * 4) as u32)
}

/// What is seen from the middle of a cube to each side, in the order of the
/// layers.
fn faces() -> [Mat4; 6] {
    let over = Mat4::from_rotation_x(PI);
    let sides = [
        Mat4::from_rotation_y(FRAC_PI_2) * over,
        Mat4::from_rotation_y(-FRAC_PI_2) * over,
        Mat4::from_rotation_x(-FRAC_PI_2),
        Mat4::from_rotation_x(FRAC_PI_2),
        over,
        Mat4::from_rotation_z(PI),
    ];
    let projection = Mat4::perspective_rh(FRAC_PI_2, 1.0, 0.1, 512.0);
    sides.map(|side| projection * side)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn faces_look_to_their_sides() {
        // The middle of each picture is the direction of the Vulkan face.
        let sides = [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z];
        for (matrix, side) in faces().iter().zip(sides) {
            let seen = *matrix * side.extend(1.0);
            assert!(seen.w > 0.9, "{side}");
            assert!((seen.x / seen.w).abs() < 1e-5 && (seen.y / seen.w).abs() < 1e-5);
        }
    }
}
