// SPDX-License-Identifier: GPL-3.0-or-later
//! Shadows of a far light in several maps: small ones near the camera, larger
//! ones behind them.
use crate::{Context, Result, camera::Camera, draw::view_all, gpu, metrics::Pass, run::WAIT_NS};
use alloc::vec::Vec;
use glam::{Mat4, Vec3};
use ps5_vulkan::{Binding, Image, ImageInfo, ImagePart, Recording, Role, Sampler, Slot, vk};

pub const MOST: usize = 4;
pub const FORMAT: vk::Format = vk::Format::D32_SFLOAT;

/// One map, for a slice of what the camera sees.
#[derive(Clone, Copy)]
pub struct Cascade {
    /// From the world to the map.
    pub from_world: Mat4,
    /// Distance from the camera where it ends, along the view.
    pub end: f32,
    /// Size of one pixel of the map in the world.
    pub texel: f32,
}

/// Where each of `count` slices ends. Most of them are near the camera.
pub fn ends(near: f32, far: f32, count: usize) -> [f32; MOST] {
    let mut out = [far; MOST];
    for (i, end) in out.iter_mut().take(count - 1).enumerate() {
        let part = (i + 1) as f32 / count as f32;
        let even = near + (far - near) * part;
        let closer = near * libm::powf(far / near, part);
        *end = even + (closer - even) * 0.75;
    }
    out
}

/// Choose the maps for a camera. `light` points to the light, `far` is where the
/// shadows end, and things up to `reach` before a slice still shadow it.
///
/// Each map covers a ball around its slice, whose size does not depend on where
/// the camera looks, and only moves by whole pixels. So shadows do not crawl.
pub fn fit(
    camera: &Camera,
    aspect: f32,
    light: Vec3,
    far: f32,
    reach: f32,
    side: u32,
    count: usize,
) -> [Cascade; MOST] {
    let up = if light.y.abs() > 0.99 {
        Vec3::X
    } else {
        Vec3::Y
    };
    let turn = Mat4::look_to_rh(Vec3::ZERO, -light, up);
    let back = camera.view().inverse();
    let (eye, front) = (back.w_axis.truncate(), -back.z_axis.truncate());
    // From the axis to the corners of the picture, at a distance of one.
    let half = libm::tanf(camera.angle.to_radians() / 2.0);
    let corner = half * half * (1.0 + aspect * aspect);
    let ends = ends(camera.near, far, count);
    let mut start = camera.near;
    ends.map(|end| {
        // The smallest ball around the slice has its middle on the axis.
        let middle = ((start + end) / 2.0 * (1.0 + corner)).min(end);
        let radius = libm::sqrtf((end - middle) * (end - middle) + end * end * corner);
        // Filters read a few pixels around, and moving by whole ones takes one.
        let radius = radius * (1.0 + 8.0 / side as f32);
        let texel = 2.0 * radius / side as f32;
        let middle = turn.transform_point3(eye + front * middle);
        let whole = |v: f32| libm::floorf(v / texel) * texel;
        let (x, y) = (whole(middle.x), whole(middle.y));
        let cover = Mat4::orthographic_rh(
            x - radius,
            x + radius,
            y - radius,
            y + radius,
            -middle.z - radius - reach,
            -middle.z + radius,
        );
        start = end;
        Cascade {
            from_world: cover * turn,
            end,
            texel,
        }
    })
}

/// The maps in the GPU's memory: layers of one image, or one image each.
pub struct Maps {
    images: Vec<Image>,
    parts: Vec<ImagePart>,
    pub extent: vk::Extent2D,
}

impl Maps {
    pub fn new(context: &Context<'_>, side: u32, count: usize, separate: bool) -> Result<Self> {
        let extent = vk::Extent2D {
            width: side,
            height: side,
        };
        let info = ImageInfo {
            format: FORMAT,
            extent,
            levels: 1,
            samples: vk::SampleCountFlags::TYPE_1,
            usage: vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            aspect: vk::ImageAspectFlags::DEPTH,
        };
        let (mut images, mut parts) = (Vec::new(), Vec::new());
        if separate {
            for _ in 0..count {
                let image = Image::new(context.device, &info)?;
                parts.push(ImagePart::new(&image, 0, 0)?);
                images.push(image);
            }
        } else {
            let image = Image::array(context.device, &info, count as u32)?;
            for layer in 0..count as u32 {
                parts.push(ImagePart::new(&image, 0, layer)?);
            }
            images.push(image);
        }
        Ok(Self {
            images,
            parts,
            extent,
        })
    }

    /// Let shaders know the maps that no frame has drawn yet.
    pub fn open(&self, context: &Context<'_>) -> Result<()> {
        // Nothing uses them.
        unsafe {
            context.device.run(WAIT_NS, |api, commands| {
                for image in &self.images {
                    image.change(api, commands, Role::NEW, Role::FRAGMENT_TEXTURE);
                }
            })
        }?;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    /// Compares the depth of a map with that of a point.
    pub fn sampler(context: &Context<'_>) -> Result<Sampler> {
        let linear = vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
        let filter = match context.device.format_features(FORMAT).contains(linear) {
            true => vk::Filter::LINEAR,
            false => vk::Filter::NEAREST,
        };
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let info = gpu::sampling(context, filter, edge, 1.0)
            .compare_enable(true)
            .compare_op(vk::CompareOp::LESS_OR_EQUAL);
        // Every device compares depths.
        Ok(unsafe { Sampler::new(context.device, &info) }?)
    }

    /// What shaders read: `sampler2DArrayShadow`, or four `sampler2DShadow` for
    /// separate maps.
    pub fn slot(binding: u32, separate: bool, stages: vk::ShaderStageFlags) -> Slot {
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        Slot {
            count: if separate { MOST as u32 } else { 1 },
            ..Slot::new(binding, kind, stages)
        }
    }

    /// Give the maps to `make` as one binding for [`Maps::slot`].
    pub fn bind<T>(&self, sampler: &Sampler, make: impl FnOnce(Binding<'_>) -> T) -> T {
        if let [image] = &self.images[..] {
            return make(Binding::Texture(image, sampler));
        }
        // The last one fills the places of those that are missing.
        let last = self.images.len() - 1;
        let list = [0, 1, 2, 3].map(|i: usize| (&self.images[i.min(last)], sampler));
        make(Binding::Textures(&list))
    }

    pub fn pass(&self, name: &'static str) -> Pass {
        Pass {
            name,
            extent: self.extent,
        }
    }

    /// Draw one map with `draw`. Fragment shaders can read it after that.
    ///
    /// # Safety
    /// No pass may be open. `draw` records only drawing, with pipelines that
    /// have no colors and this depth format.
    pub unsafe fn cast(&self, frame: &mut Recording, at: usize, draw: impl FnOnce(&mut Recording)) {
        let part = &self.parts[at];
        frame.keep(part);
        let tests = vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
            | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
        let write = vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE;
        // The previous frame may still read it. Its contents are not needed.
        let before = Role {
            layout: vk::ImageLayout::UNDEFINED,
            stages: vk::PipelineStageFlags::FRAGMENT_SHADER | tests,
            access: write,
        };
        let drawn = Role {
            layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            stages: tests,
            access: write | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ,
        };
        let far = vk::RenderingAttachmentInfo::default()
            .image_view(part.view())
            .image_layout(drawn.layout)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            });
        let info = vk::RenderingInfo::default()
            .render_area(self.extent.into())
            .layer_count(1)
            .depth_attachment(&far);
        unsafe {
            let (api, commands) = frame.raw();
            part.change(api, commands, before, drawn);
            api.cmd_begin_rendering(commands, &info);
            view_all(frame, self.extent);
            draw(frame);
            let (api, commands) = frame.raw();
            api.cmd_end_rendering(commands);
            part.change(api, commands, drawn, Role::FRAGMENT_TEXTURE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASPECT: f32 = 16.0 / 9.0;
    const FAR: f32 = 90.0;

    fn camera(turn: f32, distance: f32) -> Camera {
        Camera {
            position: Vec3::new(0.0, 0.3, -distance),
            rotation: Vec3::new(-11.0, turn, 0.0),
            flip: true,
            near: 0.5,
            ..Camera::ORBIT
        }
    }

    fn maps(camera: &Camera, count: usize) -> [Cascade; MOST] {
        let light = Vec3::new(0.5, 0.7, 0.4).normalize();
        fit(camera, ASPECT, light, FAR, 40.0, 2048, count)
    }

    #[test]
    fn slices_follow_each_other() {
        for count in 1..=MOST {
            let ends = ends(0.5, FAR, count);
            let mut before = 0.5;
            for end in &ends[..count] {
                assert!(*end > before);
                before = *end;
            }
            assert!(ends[count - 1..].iter().all(|&end| end == FAR));
        }
    }

    /// Every point that the camera sees is inside the map of its slice.
    #[test]
    fn maps_cover_their_slices() {
        // Turn while moving away slowly, over several borders between slices.
        for step in 0..200 {
            let (turn, distance) = (step as f32 * 1.8, 2.0 + step as f32 * 0.2);
            let camera = camera(turn, distance);
            let back = (camera.projection(ASPECT) * camera.view()).inverse();
            for count in [2, 4] {
                let mut start = camera.near;
                for map in &maps(&camera, count)[..count] {
                    for depth in [start, (start + map.end) / 2.0, map.end] {
                        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                            let near = back.project_point3(Vec3::new(x, y, 0.0));
                            let eye = camera.eye();
                            let point = eye + (near - eye) * (depth / camera.near);
                            let place = map.from_world.project_point3(point);
                            // Three pixels are left for the filter.
                            let most = 1.0 - 6.0 / 2048.0;
                            assert!(place.x.abs() < most && place.y.abs() < most, "{place}");
                            assert!((0.0..=1.0).contains(&place.z), "{place}");
                        }
                    }
                    start = map.end;
                }
            }
        }
    }

    /// While the camera moves and turns slowly, over two borders between slices
    /// too, a point stays at the same part of a pixel.
    #[test]
    fn shadows_do_not_crawl() {
        let point = Vec3::new(1.3, 0.4, -2.1);
        let part = |map: &Cascade| {
            let place = map.from_world.project_point3(point) * 1024.0;
            (
                place.x - libm::floorf(place.x),
                place.y - libm::floorf(place.y),
            )
        };
        let first = maps(&camera(10.0, 9.0), 4);
        for step in 1..400 {
            let step = step as f32;
            let now = maps(&camera(10.0 + step * 0.05, 9.0 + step * 0.1), 4);
            for (a, b) in first.iter().zip(&now) {
                assert_eq!(a.texel, b.texel);
                let (a, b) = (part(a), part(b));
                for (a, b) in [(a.0, b.0), (a.1, b.1)] {
                    let away = (a - b).abs();
                    assert!(away.min(1.0 - away) < 0.02, "{away}");
                }
            }
        }
    }
}
