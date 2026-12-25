// SPDX-License-Identifier: GPL-3.0-or-later
//! What a flat, level surface at the height of zero shows: the world once more,
//! drawn from under it.
use crate::{Context, Result, draw::Target, metrics::Pass};
use glam::{Mat4, Vec3};
use ps5_vulkan::{Image, Recording, vk};

pub const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
/// Two resolutions, for a screen of any size.
pub const HEIGHTS: [u32; 2] = [1080, 540];

/// The size of a picture with this height in the shape of the screen, but never
/// larger.
pub fn extent(context: &Context<'_>, height: u32) -> vk::Extent2D {
    let screen = context.extent;
    let height = height.min(screen.height);
    vk::Extent2D {
        width: screen.width * height / screen.height,
        height,
    }
}

/// The same view of the world under the surface. Triangles turn the other way
/// in it, and what is under the surface must not be drawn.
pub fn under(view: Mat4) -> Mat4 {
    view * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0))
}

pub struct Mirror(Target);

impl Mirror {
    pub fn new(context: &Context<'_>, height: u32) -> Result<Self> {
        let extent = extent(context, height);
        let depth = Some(context.depth);
        Target::sized(context.device, extent, &[FORMAT], depth).map(Self)
    }

    /// A point of the surface is at the same place in both views.
    pub fn picture(&self) -> &Image {
        &self.0.colors[0]
    }

    pub fn pass(&self, name: &'static str) -> Pass {
        self.0.pass(name)
    }

    /// Draw the world under the surface.
    ///
    /// # Safety
    /// No pass may be open, and `draw` must fit [`FORMAT`] and the depth of the
    /// context.
    pub unsafe fn cast(
        &self,
        frame: &mut Recording,
        background: [f32; 4],
        draw: impl FnOnce(&mut Recording),
    ) {
        unsafe {
            self.0.begin_over(frame, background);
            draw(frame);
            self.0.end(frame);
        }
    }
}
