// SPDX-License-Identifier: GPL-3.0-or-later
//! A lamp with a size, whose shadows get softer with the distance.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    gpu::shader,
    hybrid::{self, Composer, HALL, Hybrid, LIGHTS, Sheet, Values},
    input::{Input, button},
    metrics::Pass,
    rays::{Tracer, size},
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, RayGroups, Recording, Role, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "raytracingsoftshadows",
    group: Group::Rays,
    title: "Soft shadows from rays",
    about: "A lamp with a size, and one to eight rays to random parts of it",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 120,
    controls: "left stick turns, right stick zooms, Cross changes between a point and a lamp with \
               a size, Square changes the rays of each pixel, Triangle changes the size of the \
               lamp, left and right show or hide the picture, Circle resets the camera",
    create,
};

/// A point, more rays, other sizes, and shadows alone. `many` is what the others
/// come close to.
pub const VARIANTS: &[&str] = &[
    "hard",
    "hardmask",
    "eight",
    "many",
    "manymask",
    "small",
    "large",
    "mask",
    "eightmask",
];

const RAYS: [u32; 4] = [1, 2, 4, 8];
/// Only to compare with. No button asks for it.
const MANY: u32 = 64;
/// Half of the lamp's width.
const LAMPS: [f32; 3] = [0.15, 0.3, 0.6];

struct Soft {
    hybrid: Hybrid,
    mask: Sheet,
    write: DescriptorSet,
    read: DescriptorSet,
    tracer: Tracer,
    composer: Composer,
    camera: Camera,
    soft: bool,
    rays: usize,
    lamp: usize,
    alone: bool,
    many: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    type On = vk::ShaderStageFlags;
    let device = context.device;
    let hybrid = Hybrid::new(context, size(1920, 1080), hybrid::hall(), &[0])?;
    let mask = Sheet::new(context, size(960, 540))?;
    let kind = vk::DescriptorType::STORAGE_IMAGE;
    let slots = DescriptorLayout::new(device, &[Slot::new(0, kind, hybrid::work())])?;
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
    // The shaders read these sets.
    let tracer = unsafe { Tracer::new(context, &all, 0, &shaders, &groups) }?;
    let composer = shader!("rust/raytracingshadows/compose.frag.spv");
    let composer = unsafe { Composer::new(context, &hybrid, 1, composer) }?;
    let variant = context.variant.get();
    Ok(Box::new(Soft {
        write: DescriptorSet::new(&slots, &[Binding::StorageImage(&mask.image)])?,
        read: composer.set(context, &[&mask.image])?,
        hybrid,
        mask,
        tracer,
        composer,
        camera: HALL,
        soft: !variant.starts_with("hard"),
        rays: if variant.starts_with("eight") { 3 } else { 0 },
        lamp: match variant {
            "small" => 0,
            "large" => 2,
            _ => 1,
        },
        alone: variant.ends_with("mask"),
        many: variant.starts_with("many"),
    }))
}

impl Sample for Soft {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("A lamp with a size", &mut self.soft);
        let counts = RAYS.map(|count| format!("{count}"));
        rows.choice("Rays", &mut self.rays, &counts);
        let sizes = LAMPS.map(|size| format!("{size:.2} m"));
        rows.choice("Size", &mut self.lamp, &sizes);
        rows.switch("Show shadows alone", &mut self.alone);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.soft ^= input.pressed(button::CROSS);
        if input.pressed(button::SQUARE) {
            self.rays = (self.rays + 1) % RAYS.len();
        }
        if input.pressed(button::TRIANGLE) {
            self.lamp = (self.lamp + 1) % LAMPS.len();
        }
        if input.pressed(button::LEFT) || input.pressed(button::RIGHT) {
            self.alone = input.pressed(button::LEFT);
        }
        self.camera.step(input, seconds);
        hybrid::limit(&mut self.camera);
        if input.pressed(button::CIRCLE) {
            self.camera = HALL;
        }
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let rays = if self.soft { RAYS[self.rays] } else { 1 };
        Vec::from([("rays_per_pixel", rays.into())])
    }

    fn mode(&self) -> &'static str {
        match self.soft {
            true => ["1 ray", "2 rays", "4 rays", "8 rays"][self.rays],
            false => "a point",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        Vec::from([self.hybrid.pass(), self.mask.pass("shadows")])
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let rays = match (self.soft, self.many) {
            // All rays to a point are the same.
            (false, _) => 1,
            (true, true) => MANY,
            (true, false) => RAYS[self.rays],
        };
        let values = Values {
            camera: self.camera,
            light: LIGHTS[0],
            size: if self.soft { LAMPS[self.lamp] } else { 0.0 },
            flags: [self.alone.into(), rays, 0, 0],
            numbers: [0.0; 4],
        };
        let [room, seen] = self.hybrid.sets(slot);
        let sets = [room, seen, &self.write];
        let (read, write) = (Role::FRAGMENT_TEXTURE, Role::RAY_STORAGE);
        // The sets match, and the image changes hands in this order.
        unsafe {
            self.hybrid.run(frame, slot, &values)?;
            self.mask.change(frame, read, write);
            self.tracer.run(frame, &sets, &[], 0, self.mask.extent)?;
            self.mask.change(frame, write, read);
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { (self.composer).draw(frame, &self.hybrid, slot, &self.read) };
        Ok(())
    }
}
