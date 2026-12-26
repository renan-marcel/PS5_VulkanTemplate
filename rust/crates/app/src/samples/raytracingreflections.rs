// SPDX-License-Identifier: GPL-3.0-or-later
//! What metal and a polished floor show, found in six ways.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    cascades::Maps,
    draw::{Look, Target},
    geometry::FIELDS,
    gpu::{self, Shape, shader},
    hybrid::{self, Composer, HALL, Hybrid, LIGHT, LIGHTS, LightMap, Painter, Part, Sheet, Values},
    input::{Input, button},
    metrics::Pass,
    mirror::{self, Mirror},
    model::Model,
    occlusion::lens,
    rays::{Tracer, closest, size},
    reflections::{Reflections, Settings},
    run::WAIT_NS,
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::Vec3;
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, RayGroups,
    Recording, Role, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "raytracingreflections",
    group: Group::Rays,
    title: "Reflections from rays",
    about: "Metal and a polished floor, with mirrors that also show what the picture does not",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 150,
    controls: "left stick turns, right stick zooms, Cross changes how reflections are found, \
               Square changes their resolution, Triangle shows them alone, up and down change \
               the rays, left and right how often light turns, Circle resets the camera",
    create,
};

/// The other ways, then the pipeline: alone, with a floor as smooth as glass, in
/// full size, with a second turn, and with the largest load.
pub const VARIANTS: &[&str] = &[
    "sky", "flat", "picture", "query", "gaps", "alone", "glass", "full", "turns", "most",
];

const PICTURE: vk::Extent2D = size(1920, 1080);
/// A quarter, a half, three quarters and all of 4K, along each side.
const SIZES: [vk::Extent2D; 4] = [
    size(960, 540),
    size(1920, 1080),
    size(2880, 1620),
    size(3840, 2160),
];
const RAYS: [u32; 4] = [1, 2, 4, 8];
/// In percent: matte, the floor, and metal.
const SHINES: [u32; 3] = [0, 55, 95];

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Sky,
    Flat,
    Picture,
    Query,
    Rays,
    Gaps,
}

const WAYS: [(Way, &str); 6] = [
    (Way::Sky, "the sky alone"),
    (Way::Flat, "a flat mirror"),
    (Way::Picture, "the picture"),
    (Way::Query, "ray queries"),
    (Way::Rays, "a ray tracing pipeline"),
    (Way::Gaps, "the picture, then rays"),
];

struct Quality {
    found: Sheet,
    write: DescriptorSet,
    read: DescriptorSet,
}

struct Mirrors {
    hybrid: Hybrid,
    map: LightMap,
    /// The picture without reflections.
    light: Target,
    lit_set: DescriptorSet,
    light_layout: PipelineLayout,
    draw_light: Pipeline,
    mirror: Mirror,
    under_layout: PipelineLayout,
    draw_under: Vec<Pipeline>,
    picture: Reflections,
    picture_set: DescriptorSet,
    qualities: Vec<Quality>,
    /// Only if the GPU has them.
    query: Option<Painter>,
    tracer: Tracer,
    composer: Composer,
    camera: Camera,
    way: Way,
    size: usize,
    rays: usize,
    turns: u32,
    alone: bool,
    sharp: bool,
}

/// The hall with metal balls, and a sign that the first picture does not show.
fn scene() -> Vec<Part> {
    let mut parts = hybrid::hall().into_iter();
    let mut out = Vec::new();
    out.extend(parts.next().map(|floor| floor.shiny(&SHINES, 1)));
    out.extend(parts);
    let mut balls = Model::empty();
    let gold = Vec3::new(1.0, 0.80, 0.45);
    balls.ball(Vec3::new(0.35, 0.6, 0.2), 0.6, 64, gold);
    balls.ball(Vec3::new(2.2, 0.4, 0.75), 0.4, 48, Vec3::splat(0.92));
    balls.close();
    out.push(Part::new(balls).shiny(&SHINES, 2));
    let mut sign = Model::empty();
    let pink = Vec3::new(0.95, 0.08, 0.62);
    sign.cuboid(Vec3::new(0.4, 0.75, 5.6), Vec3::new(1.2, 0.7, 0.1), pink);
    sign.close();
    out.push(Part::new(sign));
    out
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    type On = vk::ShaderStageFlags;
    let device = context.device;
    let hybrid = Hybrid::new(context, PICTURE, scene(), &SHINES)?;
    let map = LightMap::new(context, &hybrid, 2048)?;
    let path = "assets/textures/ps5/hdr/kloofendal_cube.ktx";
    let heaven = gpu::read(context, path, Shape::Cube)?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
    let compare = Maps::sampler(context)?;
    let texture = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;

    // The picture without mirrors, and the world under the floor.
    let slots = [0, 1].map(|binding| Slot::new(binding, texture, On::FRAGMENT));
    let lit_slots = DescriptorLayout::new(device, &slots)?;
    let lit = [
        Binding::Texture(&heaven, &smooth),
        Binding::Texture(map.image(), &compare),
    ];
    let lit_set = DescriptorSet::new(&lit_slots, &lit)?;
    let light = Target::sized(device, PICTURE, &[LIGHT], None)?;
    let sets = [&hybrid.room, &hybrid.pictures, &lit_slots];
    let light_layout = PipelineLayout::new(device, &sets, &[])?;
    let draw_light = Look {
        shaders: &[
            Stage::new(On::VERTEX, shader!("rust/ssao/cover.vert.spv")),
            Stage::new(
                On::FRAGMENT,
                shader!("rust/raytracingreflections/light.frag.spv"),
            ),
        ],
        colors: &[LIGHT],
        ..Look::DEFAULT
    };
    let sets = [&hybrid.room, &hybrid.geometry.skins, &lit_slots];
    let under_layout = PipelineLayout::new(device, &sets, &[])?;
    let draw_under = SHINES.iter().map(|&shine| {
        let look = Look {
            shaders: &[
                Stage::new(
                    On::VERTEX,
                    shader!("rust/raytracingreflections/under.vert.spv"),
                ),
                Stage {
                    constants: &[shine],
                    ..Stage::new(
                        On::FRAGMENT,
                        shader!("rust/raytracingreflections/under.frag.spv"),
                    )
                },
            ],
            fields: FIELDS,
            colors: &[mirror::FORMAT],
            depth: context.depth,
            ..Look::DEFAULT
        };
        // The shaders read these sets.
        unsafe { look.build(&under_layout) }
    });
    let draw_under = draw_under.collect::<Result<_>>()?;
    let mirror = Mirror::new(context, 1080)?;
    let geometry = &hybrid.geometry;
    let surfaces = [geometry.normals(), geometry.depth(), geometry.colors()];
    let picture = Reflections::new(context, SIZES[0], surfaces, &light.colors[0])?;
    // Each way fills only its own image, but the last pass knows them all.
    // Nothing uses them yet.
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            for image in [picture.image(), mirror.picture()] {
                image.change(api, commands, Role::NEW, Role::FRAGMENT_TEXTURE);
            }
        })
    }?;

    let slots: Vec<_> = [Slot::new(
        0,
        vk::DescriptorType::STORAGE_IMAGE,
        hybrid::work(),
    )]
    .into_iter()
    .chain((1..5).map(|binding| Slot::new(binding, texture, hybrid::work())))
    .collect();
    let slots = DescriptorLayout::new(device, &slots)?;
    let all = [&hybrid.room, &hybrid.seen, &slots];
    let shaders = [
        Stage::new(
            On::RAYGEN_KHR,
            shader!("rust/raytracingreflections/mirror.rgen.spv"),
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
    // The shaders read these sets and five words.
    let tracer = unsafe { Tracer::new(context, &all, 5, &shaders, &groups) }?;
    let query = match context.extras.rays {
        true => {
            let code = shader!("rust/raytracingreflections/mirror.comp.spv");
            Some(unsafe { Painter::new(context, &all, 5, code) }?)
        }
        false => None,
    };
    let composer = shader!("rust/raytracingreflections/compose.frag.spv");
    let composer = unsafe { Composer::new(context, &hybrid, 5, composer) }?;
    let read = |found: &Image| {
        let bindings = [
            lit[0],
            lit[1],
            Binding::Texture(&light.colors[0], &exact),
            Binding::Texture(found, &exact),
            Binding::Texture(mirror.picture(), &exact),
        ];
        DescriptorSet::new(&composer.slots, &bindings)
    };
    let qualities = SIZES.iter().map(|&extent| -> Result<_> {
        let found = Sheet::new(context, extent)?;
        let bindings = [
            Binding::StorageImage(&found.image),
            lit[0],
            lit[1],
            Binding::Texture(geometry.colors(), &exact),
            Binding::Texture(picture.image(), &exact),
        ];
        Ok(Quality {
            write: DescriptorSet::new(&slots, &bindings)?,
            read: read(&found.image)?,
            found,
        })
    });
    let qualities = qualities.collect::<Result<_>>()?;
    let variant = context.variant.get();
    Ok(Box::new(Mirrors {
        way: match variant {
            "sky" => Way::Sky,
            "flat" => Way::Flat,
            "picture" => Way::Picture,
            "query" if query.is_some() => Way::Query,
            "gaps" => Way::Gaps,
            _ => Way::Rays,
        },
        picture_set: read(picture.image())?,
        // The shaders read these sets.
        draw_light: unsafe { draw_light.build(&light_layout) }?,
        hybrid,
        map,
        light,
        lit_set,
        light_layout,
        mirror,
        under_layout,
        draw_under,
        picture,
        qualities,
        query,
        tracer,
        composer,
        camera: HALL,
        size: match variant {
            "glass" => 1,
            "full" => 3,
            _ => 0,
        },
        rays: if variant == "most" { 3 } else { 0 },
        turns: match variant {
            "turns" => 2,
            "most" => 3,
            _ => 1,
        },
        alone: variant == "alone",
        sharp: variant == "glass",
    }))
}

impl Mirrors {
    fn traces(&self) -> bool {
        matches!(self.way, Way::Query | Way::Rays | Way::Gaps)
    }
}

impl Sample for Mirrors {
    fn settings(&mut self, rows: &mut Rows) {
        let known = |way: &(Way, &str)| way.0 != Way::Query || self.query.is_some();
        let ways: Vec<_> = WAYS.into_iter().filter(known).collect();
        rows.pick("Reflections", &mut self.way, &ways);
        let names = SIZES.map(|size| format!("{} lines", size.height));
        rows.choice("Resolution", &mut self.size, &names);
        let counts = RAYS.map(|count| format!("{count}"));
        rows.choice("Rays", &mut self.rays, &counts);
        rows.pick("Turns", &mut self.turns, &[(1, "1"), (2, "2"), (3, "3")]);
        rows.switch("Show them alone", &mut self.alone);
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
            self.size = (self.size + 1) % SIZES.len();
        }
        self.alone ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::UP) {
            self.rays = (self.rays + 1).min(RAYS.len() - 1);
        }
        if input.pressed(button::DOWN) {
            self.rays = self.rays.saturating_sub(1);
        }
        if input.pressed(button::RIGHT) {
            self.turns = (self.turns + 1).min(3);
        }
        if input.pressed(button::LEFT) {
            self.turns = (self.turns - 1).max(1);
        }
        self.camera.step(input, seconds);
        hybrid::limit(&mut self.camera);
        if input.pressed(button::CIRCLE) {
            self.camera = HALL;
        }
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let (rays, turns) = match self.traces() {
            true => (RAYS[self.rays], self.turns),
            false => (0, 0),
        };
        Vec::from([
            ("rays_per_pixel", rays.into()),
            ("bounces", turns.into()),
            ("lines", SIZES[self.size].height.into()),
        ])
    }

    fn mode(&self) -> &'static str {
        let way = WAYS.iter().find(|&&(way, _)| way == self.way);
        way.map_or("", |(_, name)| name)
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from([
            self.hybrid.pass(),
            self.map.pass(),
            self.light.pass("light"),
        ]);
        match self.way {
            Way::Flat => passes.push(self.mirror.pass("mirror")),
            Way::Picture | Way::Gaps => passes.push(self.picture.pass()),
            _ => {}
        }
        if self.traces() {
            passes.push(self.qualities[self.size].found.pass("rays"));
        }
        passes
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let from = match self.way {
            Way::Sky => 0,
            Way::Flat => 1,
            _ => 2,
        };
        let values = Values {
            camera: self.camera,
            light: LIGHTS[0],
            size: 0.0,
            flags: [self.alone.into(), from, 0, 0],
            numbers: [0.0; 4],
        };
        // The sets match, and each pass waits for those that it reads.
        unsafe {
            self.hybrid.run(frame, slot, &values)?;
            self.map.run(frame, &self.hybrid, slot);
            self.light.begin(frame);
            let (layout, pipeline) = (&self.light_layout, &self.draw_light);
            (self.hybrid).cover(frame, slot, layout, pipeline, &self.lit_set);
            self.light.end(frame);
            frame.mark();
            if self.way == Way::Flat {
                // The sky behind it comes from the last pass.
                self.mirror.cast(frame, [0.0; 4], |frame| {
                    let layout = &self.under_layout;
                    let set = &self.lit_set;
                    (self.hybrid).draw(frame, slot, layout, &self.draw_under, set);
                });
                frame.mark();
            }
            if matches!(self.way, Way::Picture | Way::Gaps) {
                let settings = Settings {
                    lens: lens(&self.camera.projection(self.hybrid.aspect)),
                    reach: 12.0,
                    thick: 0.25,
                    steps: 96,
                    near: self.camera.near,
                };
                self.picture.run(frame, &settings);
            }
            if self.traces() {
                hybrid::share(frame);
                let Quality { found, write, .. } = &self.qualities[self.size];
                let [room, seen] = self.hybrid.sets(slot);
                let sets = [room, seen, write];
                let gaps = u32::from(self.way == Way::Gaps);
                let words = [RAYS[self.rays], self.turns, gaps, self.sharp.into(), 1];
                let read = Role::FRAGMENT_TEXTURE;
                match (self.way, &self.query) {
                    (Way::Query, Some(query)) => {
                        found.change(frame, read, Role::COMPUTE_STORAGE);
                        query.run(frame, &sets, &words, found.extent);
                        found.change(frame, Role::COMPUTE_STORAGE, read);
                    }
                    _ => {
                        found.change(frame, read, Role::RAY_STORAGE);
                        self.tracer.run(frame, &sets, &words, 0, found.extent)?;
                        found.change(frame, Role::RAY_STORAGE, read);
                    }
                }
                frame.mark();
            }
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let set = match self.traces() {
            true => &self.qualities[self.size].read,
            false => &self.picture_set,
        };
        unsafe { self.composer.draw(frame, &self.hybrid, slot, set) };
        Ok(())
    }
}
