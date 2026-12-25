// SPDX-License-Identifier: GPL-3.0-or-later
//! How open each visible place is, from rays.
use crate::{
    Context, Result,
    gpu::shader,
    hybrid::{self, Hybrid, Sheet},
    metrics::Pass,
    rays::Tracer,
};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Image, RayGroups, Recording, Role, Slot, Stage, vk,
};

/// One number for each pixel. Every GPU can write it.
const FORMAT: vk::Format = vk::Format::R32_SFLOAT;

#[derive(Clone, Copy)]
pub struct Settings {
    /// How far away something still darkens a place, in meters.
    pub radius: f32,
    /// For each pixel.
    pub rays: u32,
    /// The same number gives the same rays. A filter over time wants others in
    /// every frame.
    pub turn: u32,
}

pub struct Openness {
    sheet: Sheet,
    write: DescriptorSet,
    tracer: Tracer,
}

impl Openness {
    pub fn new(context: &Context<'_>, hybrid: &Hybrid, extent: vk::Extent2D) -> Result<Self> {
        type On = vk::ShaderStageFlags;
        let sheet = Sheet::of(context, FORMAT, extent)?;
        let kind = vk::DescriptorType::STORAGE_IMAGE;
        let slots = DescriptorLayout::new(context.device, &[Slot::new(0, kind, hybrid::work())])?;
        let shaders = [
            Stage::new(On::RAYGEN_KHR, shader!("rust/rays/openness.rgen.spv")),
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
            write: DescriptorSet::new(&slots, &[Binding::StorageImage(&sheet.image)])?,
            // The shaders read these sets and three words.
            tracer: unsafe { Tracer::new(context, &all, 3, &shaders, &groups) }?,
            sheet,
        })
    }

    /// 1 where nothing is near. Fragment and compute shaders can read it, also
    /// before the first [`Self::run`].
    pub fn image(&self) -> &Image {
        &self.sheet.image
    }

    pub fn pass(&self) -> Pass {
        self.sheet.pass("rays")
    }

    /// Fill the image, in one measured pass.
    ///
    /// # Safety
    /// No pass may be open, and [`Hybrid::run`] ran in this frame.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        hybrid: &Hybrid,
        slot: usize,
        settings: &Settings,
    ) -> Result<()> {
        let [room, seen] = hybrid.sets(slot);
        let words = [settings.radius.to_bits(), settings.rays, settings.turn];
        let (read, write) = (hybrid::READ, Role::RAY_STORAGE);
        // The image changes hands in this order.
        unsafe {
            self.sheet.change(frame, read, write);
            let sets = [room, seen, &self.write];
            (self.tracer).run(frame, &sets, &words, 0, self.sheet.extent)?;
            self.sheet.change(frame, write, read);
            frame.mark();
        }
        Ok(())
    }
}
