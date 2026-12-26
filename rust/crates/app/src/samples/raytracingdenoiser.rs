// SPDX-License-Identifier: GPL-3.0-or-later
//! One random ray for each pixel, and what filters make of it.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    cascades::Maps,
    denoise::{Denoiser, Kernel, Path},
    gpu::{self, Shape, shader},
    hybrid::{self, Composer, HALL, Hybrid, LIGHTS, LightMap, Part, Values},
    input::{Input, button},
    metrics::Pass,
    model::Model,
    openness::{self, Openness},
    rays::size,
    signals::Signal,
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::Vec3;
use ps5_vulkan::{Binding, DescriptorSet, Image, Recording, vk};

pub const ENTRY: Entry = Entry {
    name: "raytracingdenoiser",
    group: Group::Rays,
    title: "Clean light from one ray",
    about: "Shadows, dark corners and reflections of one ray, mixed with neighbors and frames",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 180,
    controls: "sticks move the camera, Cross changes the signal, Square the filter, Triangle \
               shows where old frames were no help, left and right choose one of four pictures, \
               up and down change the steps, Circle resets everything",
    create,
};

/// Other signals, what they all come close to, other filters, and rejections.
pub const VARIANTS: &[&str] = &[
    "open",
    "mirrors",
    "clean",
    "cleanopen",
    "cleanmirrors",
    "gauss",
    "bilateral",
    "why",
];

const SMALL: vk::Extent2D = size(960, 540);
/// In percent: matte, the floor, and metal.
const SHINES: [u32; 3] = [0, 55, 95];
/// Rays of the pictures to compare with.
const MANY: u32 = 256;
/// Frames that are mixed for each signal. Near its edges, a rough mirror shows
/// things that move in different ways, so old frames soon are wrong.
const FRAMES: [u32; 3] = [32, 32, 10];
/// Every so many steps, another place shows up from one frame to the next one.
const CUT: u32 = 240;
const NAMES: [&str; 3] = ["shadows", "dark corners", "reflections"];

struct Clean {
    hybrid: Hybrid,
    map: LightMap,
    shadows: Signal,
    open: Openness,
    mirrors: Signal,
    denoisers: [Denoiser; 3],
    composer: Composer,
    /// For each signal, one for each image that a turn writes.
    read: Vec<[DescriptorSet; 2]>,
    camera: Camera,
    steps: u32,
    time: f32,
    signal: usize,
    kernel: Kernel,
    /// One of the four pictures, or all.
    shown: u32,
    why: bool,
    /// Many rays in the end, and no filter.
    clean: bool,
}

/// The hall with a polished floor and metal balls.
fn scene() -> Vec<Part> {
    let mut parts = hybrid::hall().into_iter();
    let mut out = Vec::new();
    out.extend(parts.next().map(|floor| floor.shiny(&SHINES, 1)));
    out.extend(parts);
    let mut balls = Model::empty();
    let gold = Vec3::new(1.0, 0.80, 0.45);
    balls.ball(Vec3::new(0.35, 0.6, 0.2), 0.6, 64, gold);
    balls.close();
    out.push(Part::new(balls).shiny(&SHINES, 2));
    out
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let hybrid = Hybrid::new(context, size(1920, 1080), scene(), &SHINES)?;
    let map = LightMap::new(context, &hybrid, 2048)?;
    let path = "assets/textures/ps5/hdr/kloofendal_cube.ktx";
    let heaven = gpu::read(context, path, Shape::Cube)?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
    let compare = Maps::sampler(context)?;
    let lit = [
        Binding::Texture(&heaven, &smooth),
        Binding::Texture(map.image(), &compare),
    ];
    let shadows = Signal::shadows(context, &hybrid, SMALL)?;
    let open = Openness::new(context, &hybrid, SMALL)?;
    let mirrors = Signal::mirrors(context, &hybrid, SMALL, lit)?;
    let signals = [shadows.image(), open.image(), mirrors.image()];
    let (layouts, surfaces) = ([&hybrid.room, &hybrid.seen], hybrid.geometry.colors());
    let denoiser =
        |at: usize| Denoiser::new(context, layouts, surfaces, signals[at], SMALL, at == 2);
    let denoisers = [denoiser(0)?, denoiser(1)?, denoiser(2)?];
    let composer = shader!("rust/raytracingdenoiser/compose.frag.spv");
    // The shader reads the sets of the hybrid and seven textures.
    let composer = unsafe { Composer::new(context, &hybrid, 7, composer) }?;
    let set = |signal: &Image, denoiser: &Denoiser, now: usize| {
        let read = |image| Binding::Texture(image, &exact);
        let bindings = [
            lit[0],
            lit[1],
            read(signal),
            read(denoiser.space()),
            read(denoiser.times()[now]),
            read(denoiser.both()),
            read(denoiser.reasons()),
        ];
        DescriptorSet::new(&composer.slots, &bindings)
    };
    let both = signals.iter().zip(&denoisers);
    let read = both.map(|(signal, denoiser)| -> Result<_> {
        Ok([set(signal, denoiser, 0)?, set(signal, denoiser, 1)?])
    });
    let read = read.collect::<Result<_>>()?;
    let variant = context.variant.get();
    Ok(Box::new(Clean {
        read,
        hybrid,
        map,
        shadows,
        open,
        mirrors,
        denoisers,
        composer,
        camera: HALL,
        steps: 0,
        time: 0.0,
        signal: match variant.trim_start_matches("clean") {
            "open" => 1,
            "mirrors" => 2,
            _ => 0,
        },
        kernel: match variant {
            "gauss" => Kernel::Gauss,
            "bilateral" => Kernel::Bilateral,
            _ => HOLES,
        },
        shown: 4,
        why: variant == "why",
        clean: variant.starts_with("clean"),
    }))
}

const HOLES: Kernel = Kernel::Holes(3);

impl Clean {
    /// The camera of the sticks, on a path of its own that has cuts.
    fn view(&self) -> Camera {
        let other = (self.steps + CUT / 2) / CUT % 2 == 1;
        let mut camera = self.camera;
        camera.rotation.y += 14.0 * libm::sinf(self.time * 0.8);
        if other {
            camera.rotation += Vec3::new(-8.0, 40.0, 0.0);
            camera.position.z += 1.2;
        }
        hybrid::limit(&mut camera);
        camera
    }

    fn cut(&mut self) {
        self.denoisers.iter_mut().for_each(Denoiser::cut);
    }

    /// Whether the pictures on the screen need the filter over time, and those
    /// over neighbors.
    fn uses(&self) -> [bool; 3] {
        let shows = |at| !self.clean && (self.shown == 4 || self.shown == at);
        [shows(2) || shows(3), shows(1), shows(3)]
    }
}

impl Sample for Clean {
    fn settings(&mut self, rows: &mut Rows) {
        let mut cut = rows.choice("Signal", &mut self.signal, &NAMES);
        let mut kernel = match self.kernel {
            Kernel::Gauss => 0,
            Kernel::Bilateral => 1,
            Kernel::Holes(_) => 2,
        };
        let names = ["distance alone", "edges stay", "growing holes"];
        if rows.choice("Filter", &mut kernel, &names) {
            self.kernel = [Kernel::Gauss, Kernel::Bilateral, HOLES][kernel];
        }
        if let Kernel::Holes(times) = &mut self.kernel {
            let steps = [(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5")];
            rows.pick("Steps", times, &steps);
        }
        let pictures = [
            (4, "all four"),
            (0, "one frame"),
            (1, "many frames"),
            (2, "filtered"),
            (3, "difference"),
        ];
        cut |= rows.pick("Show", &mut self.shown, &pictures);
        rows.switch("Where old frames were no help", &mut self.why);
        if cut {
            self.cut();
        }
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            self.signal = (self.signal + 1) % NAMES.len();
            // Its last frame is an old one.
            self.cut();
        }
        if input.pressed(button::SQUARE) {
            self.kernel = match self.kernel {
                Kernel::Gauss => Kernel::Bilateral,
                Kernel::Bilateral => HOLES,
                Kernel::Holes(_) => Kernel::Gauss,
            };
        }
        self.why ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::RIGHT) || input.pressed(button::LEFT) {
            let step = if input.pressed(button::LEFT) { 4 } else { 1 };
            self.shown = (self.shown + step) % 5;
            self.cut();
        }
        if let Kernel::Holes(times) = &mut self.kernel {
            if input.pressed(button::UP) {
                *times = (*times + 1).min(5);
            }
            if input.pressed(button::DOWN) {
                *times = (*times - 1).max(1);
            }
        }
        self.camera.step(input, seconds);
        hybrid::limit(&mut self.camera);
        self.steps += 1;
        self.time += seconds;
        if self.steps % CUT == CUT / 2 {
            self.cut();
        }
        if input.pressed(button::CIRCLE) {
            self.camera = HALL;
            self.cut();
        }
    }

    fn needs(&self) -> u32 {
        // All that follow the cut.
        if self.clean { 1 } else { 61 }
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        Vec::from([("rays_per_pixel", 1), ("signals", 3)])
    }

    fn mode(&self) -> &'static str {
        NAMES[self.signal]
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from([self.hybrid.pass(), self.map.pass()]);
        passes.push(match self.signal {
            0 => self.shadows.pass(),
            1 => self.open.pass(),
            _ => self.mirrors.pass(),
        });
        let denoiser = &self.denoisers[self.signal];
        let [time, rays, frames] = self.uses();
        if time {
            passes.push(denoiser.time_pass());
        }
        if rays {
            passes.push(denoiser.space_pass(Path::Rays));
        }
        if frames {
            passes.push(denoiser.space_pass(Path::Frames));
        }
        passes
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let camera = self.view();
        // Only the picture that is kept is worth the wait.
        let last = self.steps >= ENTRY.frames;
        let rays = if self.clean && last { MANY } else { 1 };
        let turn = self.steps;
        let flags = self.signal as u32 | u32::from(self.why) << 3 | self.shown << 4;
        let values = Values {
            camera,
            light: LIGHTS[0],
            size: 0.3,
            flags: [flags, rays, turn, self.clean.into()],
            numbers: [0.0; 4],
        };
        let [time, alone, frames] = self.uses();
        let (kernel, hybrid) = (self.kernel, &self.hybrid);
        // Each pass follows those that it reads.
        unsafe {
            hybrid.run(frame, slot, &values)?;
            self.map.run(frame, hybrid, slot);
            match self.signal {
                0 => self.shadows.run(frame, hybrid, slot, &[])?,
                1 => {
                    let settings = openness::Settings {
                        radius: 1.0,
                        rays,
                        turn,
                    };
                    self.open.run(frame, hybrid, slot, &settings)?;
                }
                _ => {
                    let words = Signal::mirror_words(rays, turn);
                    self.mirrors.run(frame, hybrid, slot, &words)?;
                }
            }
            let denoiser = &mut self.denoisers[self.signal];
            if time {
                let map = camera.projection(hybrid.aspect) * camera.view();
                denoiser.over_time(frame, hybrid.sets(slot), map, FRAMES[self.signal]);
            }
            if alone {
                denoiser.over_space(frame, hybrid.sets(slot), Path::Rays, kernel);
            }
            if frames {
                denoiser.over_space(frame, hybrid.sets(slot), Path::Frames, kernel);
            }
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let now = self.denoisers[self.signal].now();
        let set = &self.read[self.signal][now];
        unsafe { self.composer.draw(frame, &self.hybrid, slot, set) };
        Ok(())
    }
}
