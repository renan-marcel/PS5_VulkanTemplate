// SPDX-License-Identifier: GPL-3.0-or-later
//! Light from a square lamp, straight and by way of other surfaces, found with
//! random rays.
use crate::{
    Context, Result,
    denoise::{Denoiser, Kernel, Path},
    gpu::shader,
    hybrid::{Hybrid, READ, Sheet},
    metrics::Pass,
    rays::{Tracer, closest},
};
use alloc::vec::Vec;
use glam::Mat4;
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Image, RayGroups, Recording, Role, Slot, Stage, vk,
};

/// Frames that the filter mixes.
const FRAMES: u32 = 32;

/// What makes a picture out of the noise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// The rays of one frame.
    Raw,
    /// Mixed with other frames and with neighbors.
    Filter,
    /// All frames since the last change.
    Sum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub way: Way,
    /// For each pixel.
    pub paths: u32,
    /// How often light may leave other surfaces on its way.
    pub bounces: u32,
    /// Another number gives other rays.
    pub seed: u32,
}

/// Straight light or the rest of it.
struct Half {
    names: [&'static str; 3],
    sheet: Sheet,
    /// Not divided by the number of frames yet.
    sum: Sheet,
    set: DescriptorSet,
    denoiser: Denoiser,
}

/// The numbers of [`crate::hybrid::Values`] are the strengths of the lamp and of
/// the light from outside. The lamp must be a part that shines to 100 percent.
pub struct Radiance {
    halves: [Half; 2],
    tracer: Tracer,
    /// Frames in the sums.
    kept: u32,
    /// What the sums belong to.
    key: Option<Mat4>,
}

impl Radiance {
    /// With the sizes of the straight light and of the rest.
    pub fn new(context: &Context<'_>, hybrid: &Hybrid, extents: [vk::Extent2D; 2]) -> Result<Self> {
        type On = vk::ShaderStageFlags;
        let kind = vk::DescriptorType::STORAGE_IMAGE;
        let slots = [0, 1].map(|at| Slot::new(at, kind, On::RAYGEN_KHR));
        let slots = DescriptorLayout::new(context.device, &slots)?;
        let (layouts, surfaces) = ([&hybrid.room, &hybrid.seen], hybrid.geometry.colors());
        let half = |extent, names| -> Result<_> {
            let sheet = Sheet::new(context, extent)?;
            let sum = Sheet::of(context, vk::Format::R32G32B32A32_SFLOAT, extent)?;
            let images = [&sheet.image, &sum.image].map(Binding::StorageImage);
            Ok(Half {
                names,
                set: DescriptorSet::new(&slots, &images)?,
                denoiser: Denoiser::new(context, layouts, surfaces, &sheet.image, extent, false)?,
                sheet,
                sum,
            })
        };
        let shaders = [
            Stage::new(On::RAYGEN_KHR, shader!("rust/raytracinggi/direct.rgen.spv")),
            Stage::new(
                On::RAYGEN_KHR,
                shader!("rust/raytracinggi/bounced.rgen.spv"),
            ),
            Stage::new(
                On::MISS_KHR,
                shader!("rust/raytracingreflections/nothing.rmiss.spv"),
            ),
            Stage::new(
                On::MISS_KHR,
                shader!("rust/raytracingshadows/open.rmiss.spv"),
            ),
            Stage::new(
                On::CLOSEST_HIT_KHR,
                shader!("rust/raytracingreflections/surface.rchit.spv"),
            ),
        ];
        let groups = RayGroups {
            first: &[0, 1],
            miss: &[2, 3],
            hit: &[closest(4)],
            call: &[],
        };
        let all = [&hybrid.room, &hybrid.seen, &slots];
        Ok(Self {
            halves: [
                half(
                    extents[0],
                    [
                        "straight light",
                        "straight, over time",
                        "straight, over space",
                    ],
                )?,
                half(
                    extents[1],
                    ["bounced light", "bounced, over time", "bounced, over space"],
                )?,
            ],
            // The shaders read these sets and four words.
            tracer: unsafe { Tracer::new(context, &all, 4, &shaders, &groups) }?,
            kept: 0,
            key: None,
        })
    }

    /// Something other than the camera changed.
    pub fn reset(&mut self) {
        self.key = None;
        self.halves.iter_mut().for_each(|half| half.denoiser.cut());
    }

    /// The straight light and the rest, for surfaces that are white.
    pub fn images(&self, way: Way) -> [&Image; 2] {
        self.halves.each_ref().map(|half| match way {
            Way::Filter => half.denoiser.both(),
            _ => &half.sheet.image,
        })
    }

    pub fn passes(&self, way: Way) -> Vec<Pass> {
        let passes = self.halves.iter().flat_map(|half| {
            let filters = half.names[1..].iter().filter(move |_| way == Way::Filter);
            [&half.names[0]]
                .into_iter()
                .chain(filters)
                .map(|name| half.sheet.pass(name))
        });
        passes.collect()
    }

    /// Fill the images. `map` goes from the world to this picture.
    ///
    /// # Safety
    /// No pass may be open, and [`Hybrid::run`] ran in this frame.
    pub unsafe fn run(
        &mut self,
        frame: &mut Recording,
        hybrid: &Hybrid,
        slot: usize,
        map: Mat4,
        settings: &Settings,
    ) -> Result<()> {
        // A sum is only right for one place of the camera.
        self.kept = match settings.way {
            Way::Sum if self.key == Some(map) => self.kept + 1,
            _ => 0,
        };
        self.key = (settings.way == Way::Sum).then_some(map);
        let words = [settings.paths, settings.bounces, self.kept, settings.seed];
        let [room, seen] = hybrid.sets(slot);
        for (first, half) in (0..).zip(&mut self.halves) {
            let sheet = &half.sheet;
            // The images change hands in this order.
            unsafe {
                sheet.change(frame, READ, Role::RAY_STORAGE);
                half.sum.change(frame, READ, Role::RAY_STORAGE);
                let sets = [room, seen, &half.set];
                (self.tracer).run(frame, &sets, &words, first, sheet.extent)?;
                sheet.change(frame, Role::RAY_STORAGE, READ);
                half.sum.change(frame, Role::RAY_STORAGE, READ);
                frame.mark();
                if settings.way == Way::Filter {
                    (half.denoiser).over_time(frame, [room, seen], map, FRAMES);
                    let kernel = Kernel::Holes(3);
                    (half.denoiser).over_space(frame, [room, seen], Path::Frames, kernel);
                }
            }
        }
        Ok(())
    }
}
