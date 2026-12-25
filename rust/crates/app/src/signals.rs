// SPDX-License-Identifier: GPL-3.0-or-later
//! Light that a few random rays find for each pixel.
use crate::{
    Context, Result,
    gpu::{self, shader},
    hybrid::{self, Hybrid, READ, Sheet},
    metrics::Pass,
    rays::{Tracer, closest},
};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Image, RayGroups, Recording, Role, Slot, Stage, vk,
};

/// An image that a ray tracing pipeline fills in one measured pass.
pub struct Signal {
    pub sheet: Sheet,
    set: DescriptorSet,
    tracer: Tracer,
}

impl Signal {
    /// How much of the lamp reaches each place. The second flag of
    /// [`hybrid::Values`] is the number of rays, and the third one chooses them.
    pub fn shadows(context: &Context<'_>, hybrid: &Hybrid, extent: vk::Extent2D) -> Result<Self> {
        type On = vk::ShaderStageFlags;
        let sheet = Sheet::new(context, extent)?;
        let kind = vk::DescriptorType::STORAGE_IMAGE;
        let slots = DescriptorLayout::new(context.device, &[Slot::new(0, kind, On::RAYGEN_KHR)])?;
        let shaders = [
            Stage::new(
                On::RAYGEN_KHR,
                shader!("rust/raytracingsoftshadows/soft.rgen.spv"),
            ),
            Stage::new(
                On::MISS_KHR,
                shader!("rust/raytracingshadows/open.rmiss.spv"),
            ),
        ];
        let groups = RayGroups {
            first: &[0],
            miss: &[1],
            hit: &[],
            call: &[],
        };
        let all = [&hybrid.room, &hybrid.seen, &slots];
        Ok(Self {
            set: DescriptorSet::new(&slots, &[Binding::StorageImage(&sheet.image)])?,
            // The shaders read these sets.
            tracer: unsafe { Tracer::new(context, &all, 0, &shaders, &groups) }?,
            sheet,
        })
    }

    /// What shiny surfaces mirror, and how far away it is. `heaven` and `map` are
    /// the sky and the lamp's map. The words of [`Self::run`] come from
    /// [`Self::mirror_words`].
    pub fn mirrors(
        context: &Context<'_>,
        hybrid: &Hybrid,
        extent: vk::Extent2D,
        [heaven, map]: [Binding<'_>; 2],
    ) -> Result<Self> {
        type On = vk::ShaderStageFlags;
        let sheet = Sheet::new(context, extent)?;
        let texture = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slot = |binding| match binding {
            0 => Slot::new(0, vk::DescriptorType::STORAGE_IMAGE, hybrid::work()),
            _ => Slot::new(binding, texture, hybrid::work()),
        };
        let slots = DescriptorLayout::new(context.device, &[0, 1, 2, 3, 4].map(slot))?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let surfaces = Binding::Texture(hybrid.geometry.colors(), &exact);
        let bindings = [
            Binding::StorageImage(&sheet.image),
            heaven,
            map,
            surfaces,
            // Only read together with the answers of the picture, which this has not.
            surfaces,
        ];
        let shaders = [
            Stage::new(
                On::RAYGEN_KHR,
                shader!("rust/raytracingdenoiser/mirror.rgen.spv"),
            ),
            Stage::new(
                On::MISS_KHR,
                shader!("rust/raytracingreflections/nothing.rmiss.spv"),
            ),
            Stage::new(
                On::CLOSEST_HIT_KHR,
                shader!("rust/raytracingreflections/surface.rchit.spv"),
            ),
        ];
        let groups = RayGroups {
            first: &[0],
            miss: &[1],
            hit: &[closest(2)],
            call: &[],
        };
        let all = [&hybrid.room, &hybrid.seen, &slots];
        Ok(Self {
            set: DescriptorSet::new(&slots, &bindings)?,
            // The shaders read these sets and five words.
            tracer: unsafe { Tracer::new(context, &all, 5, &shaders, &groups) }?,
            sheet,
        })
    }

    /// Rays for each pixel, one turn of the light, and what chooses the rays.
    pub fn mirror_words(rays: u32, turn: u32) -> [u32; 5] {
        [rays, 1, 0, 0, turn]
    }

    pub fn image(&self) -> &Image {
        &self.sheet.image
    }

    pub fn pass(&self) -> Pass {
        self.sheet.pass("rays")
    }

    /// Fragment and compute shaders can read the image after this.
    ///
    /// # Safety
    /// No pass may be open, [`Hybrid::run`] ran in this frame, and the words must
    /// be those of the signal.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        hybrid: &Hybrid,
        slot: usize,
        words: &[u32],
    ) -> Result<()> {
        let [room, seen] = hybrid.sets(slot);
        let sheet = &self.sheet;
        // The image changes hands in this order.
        unsafe {
            sheet.change(frame, READ, Role::RAY_STORAGE);
            let sets = [room, seen, &self.set];
            self.tracer.run(frame, &sets, words, 0, sheet.extent)?;
            sheet.change(frame, Role::RAY_STORAGE, READ);
            frame.mark();
        }
        Ok(())
    }
}
