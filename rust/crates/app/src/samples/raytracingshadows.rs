// SPDX-License-Identifier: GPL-3.0-or-later
//! The shadows of a lamp, found in five ways.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    cascades::Maps,
    gpu::shader,
    hybrid::{self, Composer, HALL, Hybrid, LIGHTS, LightMap, Painter, Sheet, Values},
    input::{Input, button},
    metrics::Pass,
    rays::{Tracer, size},
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, RayGroups, Recording, Role, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "raytracingshadows",
    group: Group::Rays,
    title: "Shadows from rays",
    about: "The same lamp with a shadow map and with rays",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 120,
    controls: "left stick turns, right stick zooms, Cross changes between no shadows, a shadow \
               map, the same made soft, ray queries and a ray tracing pipeline, Square moves the \
               lamp, Triangle shows only the shadows, left and right change their resolution, \
               Circle resets the camera",
    create,
};

/// The other ways, each alone with its shadows, lamps, and less rays.
pub const VARIANTS: &[&str] = &[
    "none",
    "map",
    "soft",
    "query",
    "mapmask",
    "querymask",
    "mask",
    "lowmask",
    "low",
    "under",
    "undermask",
    "side",
];

const PICTURE: vk::Extent2D = size(1920, 1080);
const SIZES: [vk::Extent2D; 2] = [PICTURE, size(960, 540)];

#[derive(Clone, Copy, PartialEq)]
enum Way {
    None,
    Map,
    Soft,
    Query,
    Rays,
}

const WAYS: [(Way, &str); 5] = [
    (Way::None, "no shadows"),
    (Way::Map, "a shadow map"),
    (Way::Soft, "a soft shadow map"),
    (Way::Query, "ray queries"),
    (Way::Rays, "a ray tracing pipeline"),
];

/// A size of the shadows, with its sets for who writes and who reads.
struct Quality {
    mask: Sheet,
    write: DescriptorSet,
    read: DescriptorSet,
}

struct Shadows {
    hybrid: Hybrid,
    map: LightMap,
    qualities: Vec<Quality>,
    from_map: Painter,
    /// Only if the GPU has them.
    query: Option<Painter>,
    tracer: Tracer,
    composer: Composer,
    camera: Camera,
    way: Way,
    lamp: usize,
    low: bool,
    alone: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    type On = vk::ShaderStageFlags;
    let device = context.device;
    let hybrid = Hybrid::new(context, PICTURE, hybrid::hall(), &[0])?;
    let map = LightMap::new(context, &hybrid, 2048)?;
    let slots = [
        Slot::new(0, vk::DescriptorType::STORAGE_IMAGE, hybrid::work()),
        Slot::new(1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, On::COMPUTE),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let all = [&hybrid.room, &hybrid.seen, &slots];
    // Their shaders read these sets.
    let composer = shader!("rust/raytracingshadows/compose.frag.spv");
    let composer = unsafe { Composer::new(context, &hybrid, 1, composer) }?;
    let from_map = shader!("rust/raytracingshadows/map.comp.spv");
    let from_map = unsafe { Painter::new(context, &all, 1, from_map) }?;
    let query = match context.extras.rays {
        true => {
            let code = shader!("rust/raytracingshadows/query.comp.spv");
            Some(unsafe { Painter::new(context, &all, 0, code) }?)
        }
        false => None,
    };
    let shaders = [
        Stage::new(
            On::RAYGEN_KHR,
            shader!("rust/raytracingshadows/shadow.rgen.spv"),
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
    let tracer = unsafe { Tracer::new(context, &all, 0, &shaders, &groups) }?;
    let compare = Maps::sampler(context)?;
    let qualities = SIZES.iter().map(|&extent| -> Result<_> {
        let mask = Sheet::new(context, extent)?;
        let bindings = [
            Binding::StorageImage(&mask.image),
            Binding::Texture(map.image(), &compare),
        ];
        Ok(Quality {
            write: DescriptorSet::new(&slots, &bindings)?,
            read: composer.set(context, &[&mask.image])?,
            mask,
        })
    });
    let qualities = qualities.collect::<Result<_>>()?;
    let variant = context.variant.get();
    let way = match variant.trim_end_matches("mask") {
        "none" => Way::None,
        "map" => Way::Map,
        "soft" => Way::Soft,
        "query" if query.is_some() => Way::Query,
        _ => Way::Rays,
    };
    Ok(Box::new(Shadows {
        hybrid,
        map,
        qualities,
        from_map,
        query,
        tracer,
        composer,
        camera: HALL,
        way,
        lamp: match variant.trim_end_matches("mask") {
            "under" => 1,
            "side" => 2,
            _ => 0,
        },
        low: variant.starts_with("low"),
        alone: variant.ends_with("mask"),
    }))
}

impl Shadows {
    fn quality(&self) -> &Quality {
        &self.qualities[usize::from(self.low)]
    }

    fn mapped(&self) -> bool {
        matches!(self.way, Way::Map | Way::Soft)
    }
}

impl Sample for Shadows {
    fn settings(&mut self, rows: &mut Rows) {
        let known = |way: &(Way, &str)| way.0 != Way::Query || self.query.is_some();
        let ways: Vec<_> = WAYS.into_iter().filter(known).collect();
        rows.pick("Shadows", &mut self.way, &ways);
        let lamps = ["high", "low", "at the side"];
        rows.choice("Lamp", &mut self.lamp, &lamps);
        rows.switch("Show them alone", &mut self.alone);
        rows.switch("Half resolution", &mut self.low);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            let at = WAYS.iter().position(|&(way, _)| way == self.way);
            let next = |at: usize| WAYS[at % WAYS.len()].0;
            let at = at.unwrap_or(0) + 1;
            self.way = match next(at) {
                Way::Query if self.query.is_none() => next(at + 1),
                way => way,
            };
        }
        if input.pressed(button::SQUARE) {
            self.lamp = (self.lamp + 1) % LIGHTS.len();
        }
        self.alone ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::LEFT) || input.pressed(button::RIGHT) {
            self.low = input.pressed(button::LEFT);
        }
        self.camera.step(input, seconds);
        hybrid::limit(&mut self.camera);
        if input.pressed(button::CIRCLE) {
            self.camera = HALL;
        }
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let traces = matches!(self.way, Way::Query | Way::Rays);
        Vec::from([("rays_per_pixel", traces.into())])
    }

    fn mode(&self) -> &'static str {
        let way = WAYS.iter().find(|&&(way, _)| way == self.way);
        way.map_or("", |(_, name)| name)
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from([self.hybrid.pass()]);
        if self.mapped() {
            passes.push(self.map.pass());
        }
        passes.push(self.quality().mask.pass("shadows"));
        passes
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let values = Values {
            camera: self.camera,
            light: LIGHTS[self.lamp],
            size: 0.0,
            flags: [self.alone.into(), 0, 0, 0],
            numbers: [0.0; 4],
        };
        let Quality { mask, write, .. } = self.quality();
        let [room, seen] = self.hybrid.sets(slot);
        let sets = [room, seen, write];
        let read = Role::FRAGMENT_TEXTURE;
        // The sets match, and the images change hands in this order.
        unsafe {
            self.hybrid.run(frame, slot, &values)?;
            if self.mapped() {
                self.map.run(frame, &self.hybrid, slot);
            }
            let role = match self.way {
                Way::Rays => Role::RAY_STORAGE,
                _ => Role::COMPUTE_STORAGE,
            };
            mask.change(frame, read, role);
            match (self.way, &self.query) {
                (Way::Rays, _) => self.tracer.run(frame, &sets, &[], 0, mask.extent)?,
                (Way::Query, Some(query)) => query.run(frame, &sets, &[], mask.extent),
                (way, _) => {
                    let way = match way {
                        Way::Map => 1,
                        Way::Soft => 2,
                        _ => 0,
                    };
                    self.from_map.run(frame, &sets, &[way], mask.extent);
                }
            }
            mask.change(frame, role, read);
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let set = &self.quality().read;
        unsafe { self.composer.draw(frame, &self.hybrid, slot, set) };
        Ok(())
    }
}
