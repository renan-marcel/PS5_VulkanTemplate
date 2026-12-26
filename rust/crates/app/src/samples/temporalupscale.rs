// SPDX-License-Identifier: GPL-3.0-or-later
//! A 4K picture made of many small frames, beside a stretched one and a real one.
use super::{
    Entry, Group,
    reprojection::{CAMERA, swing},
};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Look},
    gpu::{self, shader},
    history::{Key, Order, Turn, jitter},
    input::{Input, button},
    metrics::Pass,
    motion::{Film, Moment, Yard},
    occlusion::lens,
    temporal::Upscaler,
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Device, Pipeline, PipelineLayout, Recording, Sampler,
    Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "temporalupscale",
    group: Group::Graphics,
    title: "Temporal upscaling",
    about: "A 4K picture that small frames build over time",
    needs: |_| true,
    whole_pad: false,
    frames: 240,
    controls: "left stick walks, right stick looks, Cross changes between many frames, one \
               stretched frame and real 4K, Square changes the size of the frames, Triangle \
               shows the ways of everything, left and right change the sharpness, Circle resets \
               the camera",
    create,
};

/// Real 4K, one stretched frame, the ways, the first frame after a cut, the other
/// sizes, and no sharpening.
pub const VARIANTS: &[&str] = &[
    "native", "bilinear", "ways", "cut", "720", "1260", "1440", "soft",
];

/// Lines of the small frames, for a screen of 2160 lines.
const LINES: [u32; 4] = [720, 1080, 1260, 1440];
const SHARPEST: u32 = 4;
/// Frames that a picture is made of.
const MEMORY: u32 = 96;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Temporal,
    Bilinear,
    Native,
}

/// What depends on the size of the frames.
struct Films {
    films: [Film; 2],
    /// What the upscaler reads, and what the last pass does.
    add: [DescriptorSet; 2],
    show: [DescriptorSet; 2],
}

struct Upscaling {
    device: Device,
    extent: vk::Extent2D,
    yard: Yard,
    upscaler: Upscaler,
    films: Option<Films>,
    slots: DescriptorLayout,
    layout: PipelineLayout,
    show: Pipeline,
    smooth: Sampler,
    order: Order,
    turn: Turn,
    /// The last frame, and its shift.
    last: Option<(Moment, [f32; 2])>,
    camera: Camera,
    time: f32,
    /// Counts steps.
    frame: u32,
    way: Way,
    size: usize,
    sharp: u32,
    ways: bool,
    always_cut: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let slots = [0, 1, 2].map(|binding| Slot::new(binding, kind, fragment));
    let slots = DescriptorLayout::new(device, &slots)?;
    let constants = vk::PushConstantRange::default()
        .stage_flags(fragment)
        .size(12);
    let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
    let show = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
            Stage::new(fragment, shader!("rust/temporal/show.frag.spv")),
        ],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let variant = context.variant.get();
    let lines = LINES.iter().position(|lines| match variant {
        "720" => *lines == 720,
        "1260" => *lines == 1260,
        "1440" => *lines == 1440,
        _ => *lines == 1080,
    });
    Ok(Box::new(Upscaling {
        device: device.clone(),
        extent: context.extent,
        yard: Yard::new(context)?,
        upscaler: Upscaler::new(context, context.extent)?,
        films: None,
        // The shaders read this set and these constants.
        show: unsafe { show.build(&layout) }?,
        slots,
        layout,
        smooth: gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?,
        order: Order::default(),
        turn: Turn {
            write: 0,
            read: None,
        },
        last: None,
        camera: CAMERA,
        time: 0.0,
        frame: 0,
        way: match variant {
            "native" => Way::Native,
            "bilinear" => Way::Bilinear,
            _ => Way::Temporal,
        },
        size: lines.unwrap_or(1),
        sharp: if variant == "soft" { 0 } else { 2 },
        ways: variant == "ways",
        always_cut: variant == "cut",
    }))
}

impl Upscaling {
    /// The size of a frame.
    fn small(&self) -> vk::Extent2D {
        let part = |length: u32| match self.way {
            Way::Native => length,
            _ => (length * LINES[self.size] / 2160).max(1),
        };
        vk::Extent2D {
            width: part(self.extent.width),
            height: part(self.extent.height),
        }
    }

    fn films(&self) -> Result<Films> {
        let extent = self.small();
        let ratio = extent.height as f32 / self.extent.height as f32;
        let film = || -> Result<_> {
            let mut film = Film::new(&self.device, extent)?;
            // Textures as sharp as the large picture needs them.
            if self.way == Way::Temporal {
                film.detail = libm::log2f(ratio);
            }
            Ok(film)
        };
        let films = [film()?, film()?];
        let show = |at: usize| {
            let bindings = [
                Binding::Texture(&films[at].color, &self.smooth),
                Binding::Texture(&films[at].motion, &self.smooth),
                Binding::Texture(&self.upscaler.pictures[at].colors[0], &self.smooth),
            ];
            DescriptorSet::new(&self.slots, &bindings)
        };
        Ok(Films {
            add: self.upscaler.sets(&films)?,
            show: [show(0)?, show(1)?],
            films,
        })
    }
}

impl Sample for Upscaling {
    fn settings(&mut self, rows: &mut Rows) {
        let ways = [
            (Way::Temporal, "many frames"),
            (Way::Bilinear, "one stretched frame"),
            (Way::Native, "real size"),
        ];
        rows.pick("Picture", &mut self.way, &ways);
        let names = LINES.map(|lines| format!("{lines} lines"));
        rows.choice("Frames", &mut self.size, &names);
        let mut sharp = self.sharp as usize;
        let levels = ["no", "1", "2", "3", "4"];
        rows.choice("Sharpen", &mut sharp, &levels);
        self.sharp = sharp as u32;
        rows.switch("Show the ways", &mut self.ways);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            self.way = match self.way {
                Way::Temporal => Way::Bilinear,
                Way::Bilinear => Way::Native,
                Way::Native => Way::Temporal,
            };
        }
        if input.pressed(button::SQUARE) {
            self.size = (self.size + 1) % LINES.len();
        }
        self.ways ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::LEFT) {
            self.sharp = self.sharp.saturating_sub(1);
        }
        if input.pressed(button::RIGHT) {
            self.sharp = (self.sharp + 1).min(SHARPEST);
        }
        self.camera.step(input, seconds);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
            self.order.cut();
        }
        if self.always_cut {
            self.order.cut();
        }
        self.time += seconds;
        self.frame = self.frame.wrapping_add(1);
    }

    fn needs(&self) -> u32 {
        match self.way {
            // What is older hardly counts.
            Way::Temporal if !self.always_cut => MEMORY,
            _ => 3,
        }
    }

    fn mode(&self) -> &'static str {
        match (self.way, self.size) {
            (Way::Native, _) => "real 4K",
            (Way::Bilinear, 0) => "720 lines, stretched",
            (Way::Bilinear, 1) => "1080 lines, stretched",
            (Way::Bilinear, 2) => "1260 lines, stretched",
            (Way::Bilinear, _) => "1440 lines, stretched",
            (Way::Temporal, 0) => "720 lines, many frames",
            (Way::Temporal, 1) => "1080 lines, many frames",
            (Way::Temporal, 2) => "1260 lines, many frames",
            (Way::Temporal, _) => "1440 lines, many frames",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from([self.yard.moving.pass()]);
        passes.extend(self.films.iter().map(|films| films.films[0].pass()));
        if self.way == Way::Temporal {
            passes.push(self.upscaler.pass());
        }
        passes
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let films = self.films.iter().flat_map(|films| &films.films);
        let frames = films.map(Film::bytes).sum();
        [
            ("frame_bytes", frames),
            ("picture_bytes", self.upscaler.bytes()),
        ]
        .into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let small = self.small();
        let key = Key {
            size: [small.width, small.height],
            mode: self.way as u32,
        };
        self.turn = self.order.turn(key);
        let temporal = self.way == Way::Temporal;
        if self.turn.read.is_none() {
            let detail = |films: &Films| (films.films[0].extent, films.films[0].detail != 0.0);
            if self.films.as_ref().map(detail) != Some((small, temporal)) {
                // The frames that use the old ones keep them.
                let films = self.films()?;
                let (api, commands) = frame.raw();
                for film in &films.films {
                    // Nothing uses them yet.
                    unsafe { film.open(api, commands) };
                }
                self.films = Some(films);
            }
        }
        let Some(films) = &self.films else {
            return Ok(());
        };
        let now = self.yard.at(swing(self.camera, self.time), self.time);
        let (before, last) = match &self.last {
            Some((moment, shift)) if self.turn.read.is_some() => (moment, *shift),
            _ => (&now, [0.0; 2]),
        };
        let own = match temporal {
            // Eight for every pixel of the large picture.
            true => jitter(
                self.frame.wrapping_sub(1),
                8 * (2160 / LINES[self.size]).pow(2),
            ),
            false => [0.0; 2],
        };
        let film = &films.films[self.turn.write];
        // The GPU finished the last frame of this slot. The one before this one
        // comes first on the same queue, and only this frame's images change.
        unsafe {
            (self.yard.moving).run(frame, slot, film, [&now, before], own)?;
            if temporal {
                films.films[1 - self.turn.write].keep(frame);
                let lens = lens(&self.camera.projection(1.0));
                (self.upscaler).run(frame, &films.add, self.turn, lens, [own, last]);
            }
        }
        self.last = Some((now, own));
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, _: usize) -> Result<()> {
        let Some(films) = &self.films else {
            return Ok(());
        };
        let what = match self.way {
            _ if self.ways => 2,
            Way::Temporal => 1,
            _ => 0,
        };
        let sharp = self.sharp as f32 / SHARPEST as f32;
        // Everything matches the layout.
        unsafe {
            films.films[self.turn.write].keep(frame);
            frame.keep(&self.upscaler.pictures[self.turn.write].colors[0]);
            frame.bind_pipeline(&self.show, &[]);
            draw::bind(frame, &self.layout, 0, &films.show[self.turn.write]);
            let fragment = vk::ShaderStageFlags::FRAGMENT;
            draw::push(frame, &self.layout, fragment, &[what, sharp.to_bits(), 0]);
            draw::cover(frame);
        }
        Ok(())
    }
}
