// SPDX-License-Identifier: GPL-3.0-or-later
//! Corners that get less light from everywhere, found with rays or in the
//! picture.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    cascades::Maps,
    gpu::{self, shader},
    hybrid::{self, Composer, Hybrid, LightMap, Part, Values},
    input::{Input, button},
    metrics::Pass,
    model::Model,
    occlusion::{self, Occlusion, lens},
    openness::{self, Openness},
    rays::size,
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::Vec3;
use ps5_vulkan::{Binding, DescriptorSet, Recording, vk};

pub const ENTRY: Entry = Entry {
    name: "raytracingao",
    group: Group::Rays,
    title: "Dark corners from rays",
    about: "How open each place is, found in the picture or with one to sixteen rays",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 120,
    controls: "left stick turns, right stick zooms, Cross changes between nothing, the picture, \
               and 1, 4 or 16 rays, Square changes how far things darken, Triangle shows only \
               how open places are, Circle resets the camera",
    create,
};

/// The other ways, alone, and other distances. `many` is what the others come
/// close to.
pub const VARIANTS: &[&str] = &[
    "none",
    "picture",
    "one",
    "sixteen",
    "mask",
    "picturemask",
    "onemask",
    "sixteenmask",
    "manymask",
    "near",
    "farmask",
];

const SMALL: vk::Extent2D = size(960, 540);
const RADII: [f32; 3] = [0.4, 1.0, 2.0];
/// Only to compare with. No button asks for it.
const MANY: u32 = 256;
const LAMP: Vec3 = Vec3::new(2.2, 3.6, 2.4);
const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.5, -6.2),
    rotation: Vec3::new(-24.0, -38.0, 0.0),
    angle: 45.0,
    far: 60.0,
    flip: true,
    ..Camera::ORBIT
};

#[derive(Clone, Copy, PartialEq)]
enum Way {
    None,
    Picture,
    Rays(u32),
}

const WAYS: [(Way, &str); 5] = [
    (Way::None, "nothing"),
    (Way::Picture, "the picture"),
    (Way::Rays(1), "1 ray"),
    (Way::Rays(4), "4 rays"),
    (Way::Rays(16), "16 rays"),
];

struct Corners {
    hybrid: Hybrid,
    map: LightMap,
    picture: Occlusion,
    rays: Openness,
    composer: Composer,
    /// With what the picture says, and with what rays say.
    read: [DescriptorSet; 2],
    camera: Camera,
    way: Way,
    radius: usize,
    alone: bool,
}

/// Where two walls and a floor meet, with things that touch them.
fn corner() -> Vec<Part> {
    let mut walls = Model::empty();
    let paint = Vec3::new(0.80, 0.78, 0.74);
    // The floor is 6 by 6 meters, and the walls stand at its back and its left.
    walls.sheet(Vec3::ZERO, Vec3::Z * 3.0, Vec3::X * 3.0, paint);
    let up = Vec3::Y * 1.5;
    walls.sheet(Vec3::new(0.0, 1.5, -3.0), Vec3::X * 3.0, up, paint);
    walls.sheet(Vec3::new(-3.0, 1.5, 0.0), Vec3::NEG_Z * 3.0, up, paint);
    walls.close();
    let mut things = Model::empty();
    let red = Vec3::new(0.78, 0.30, 0.20);
    things.ball(Vec3::new(0.3, 0.6, -0.4), 0.6, 64, red);
    let blue = Vec3::new(0.30, 0.46, 0.66);
    for step in 0..3 {
        let high = 0.2 * (3 - step) as f32;
        let middle = Vec3::new(1.9, high / 2.0, -2.8 + 0.4 * step as f32);
        things.cuboid(middle, Vec3::new(0.9, high / 2.0, 0.2), blue);
    }
    things.cuboid(
        Vec3::new(-2.0, 0.35, 0.6),
        Vec3::new(0.35, 0.35, 0.35),
        blue,
    );
    things.close();
    [walls, things].map(Part::new).into()
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let hybrid = Hybrid::new(context, size(1920, 1080), corner(), &[0])?;
    let map = LightMap::new(context, &hybrid, 2048)?;
    let geometry = &hybrid.geometry;
    let picture = Occlusion::new(context, SMALL, geometry.depth(), geometry.normals())?;
    let rays = Openness::new(context, &hybrid, SMALL)?;
    let composer = shader!("rust/raytracingao/compose.frag.spv");
    // The shader reads the sets of the hybrid and two textures.
    let composer = unsafe { Composer::new(context, &hybrid, 2, composer) }?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let compare = Maps::sampler(context)?;
    let read = |found| {
        let bindings = [
            Binding::Texture(map.image(), &compare),
            Binding::Texture(found, &exact),
        ];
        DescriptorSet::new(&composer.slots, &bindings)
    };
    let variant = context.variant.get();
    let way = match variant.trim_end_matches("mask") {
        "none" => Way::None,
        "picture" => Way::Picture,
        "one" => Way::Rays(1),
        "sixteen" => Way::Rays(16),
        "many" => Way::Rays(MANY),
        _ => Way::Rays(4),
    };
    Ok(Box::new(Corners {
        read: [read(picture.image())?, read(rays.image())?],
        hybrid,
        map,
        picture,
        rays,
        composer,
        camera: CAMERA,
        way,
        radius: match variant {
            "near" => 0,
            "farmask" => 2,
            _ => 1,
        },
        alone: variant.ends_with("mask"),
    }))
}

impl Sample for Corners {
    fn settings(&mut self, rows: &mut Rows) {
        rows.pick("Dark corners", &mut self.way, &WAYS);
        let names = RADII.map(|radius| format!("{radius:.1} m"));
        rows.choice("Reach", &mut self.radius, &names);
        rows.switch("Show it alone", &mut self.alone);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            let at = WAYS.iter().position(|&(way, _)| way == self.way);
            self.way = WAYS[at.map_or(0, |at| (at + 1) % WAYS.len())].0;
        }
        if input.pressed(button::SQUARE) {
            self.radius = (self.radius + 1) % RADII.len();
        }
        self.alone ^= input.pressed(button::TRIANGLE);
        self.camera.step(input, seconds);
        hybrid::limit(&mut self.camera);
        // In front of both walls.
        self.camera.rotation.y = self.camera.rotation.y.clamp(-85.0, 0.0);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let rays = match self.way {
            Way::Rays(rays) => rays,
            _ => 0,
        };
        Vec::from([("rays_per_pixel", rays.into())])
    }

    fn mode(&self) -> &'static str {
        let way = WAYS.iter().find(|&&(way, _)| way == self.way);
        way.map_or("", |(_, name)| name)
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from([self.hybrid.pass(), self.map.pass()]);
        match self.way {
            Way::None => {}
            Way::Picture => passes.extend(self.picture.passes()),
            Way::Rays(_) => passes.push(self.rays.pass()),
        }
        passes
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let values = Values {
            camera: self.camera,
            light: LAMP,
            size: 0.0,
            flags: [self.alone.into(), (self.way != Way::None).into(), 0, 0],
            numbers: [0.0; 4],
        };
        let radius = RADII[self.radius];
        // Each pass follows those that it reads.
        unsafe {
            self.hybrid.run(frame, slot, &values)?;
            self.map.run(frame, &self.hybrid, slot);
            match self.way {
                Way::None => {}
                Way::Picture => {
                    let settings = occlusion::Settings {
                        lens: lens(&self.camera.projection(self.hybrid.aspect)),
                        radius,
                        count: 16,
                    };
                    self.picture.run(frame, &settings);
                }
                Way::Rays(rays) => {
                    let settings = openness::Settings {
                        radius,
                        rays,
                        // The same in every frame: nothing filters it yet.
                        turn: 0,
                    };
                    (self.rays).run(frame, &self.hybrid, slot, &settings)?;
                }
            }
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let set = &self.read[usize::from(self.way != Way::Picture)];
        unsafe { self.composer.draw(frame, &self.hybrid, slot, set) };
        Ok(())
    }
}
