// SPDX-License-Identifier: GPL-3.0-or-later
//! The last frame, moved to where everything is now. What it did not show stays
//! pink.
use super::{Entry, Group};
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
    run::WAIT_NS,
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Vec2, Vec3};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "reprojection",
    group: Group::Graphics,
    title: "Motion and history",
    about: "The last frame, moved to where the robot and everything else is now",
    needs: |_| true,
    whole_pad: false,
    frames: 120,
    controls: "left stick walks, right stick looks, Cross changes between the last frame moved, \
               the last frame as it was, and this frame, Square stops the time, Triangle shows \
               the ways of everything, down forgets the last frame, Circle resets the camera",
    create,
};

/// This frame, the last one as it was, the ways, and the first frame after a cut.
pub const VARIANTS: &[&str] = &["now", "still", "ways", "cut"];

pub const CAMERA: Camera = Camera {
    // The opposite of where it is, except for its height.
    position: Vec3::new(0.2, 1.35, -3.6),
    rotation: Vec3::new(-7.0, 0.0, 0.0),
    angle: 55.0,
    near: 0.1,
    far: 150.0,
    flip: true,
    walk: Some(2.0),
};

/// The camera swings a little, so that everything moves.
pub fn swing(camera: Camera, time: f32) -> Camera {
    let wave = Vec2::from_angle(time * 0.7);
    Camera {
        position: camera.position + Vec3::new(wave.y * 0.35, 0.0, 0.0),
        rotation: camera.rotation + Vec3::new(0.0, wave.y * 4.0, 0.0),
        ..camera
    }
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    Now,
    Moved,
    Still,
    Ways,
}

struct Reprojection {
    yard: Yard,
    films: [Film; 2],
    /// For the turn that writes the first or the second film.
    sets: [DescriptorSet; 2],
    layout: PipelineLayout,
    show: Pipeline,
    order: Order,
    turn: Turn,
    /// The last frame, and its shift.
    last: Option<(Moment, [f32; 2])>,
    /// How much more the last frame was moved than this one.
    shift: [f32; 2],
    camera: Camera,
    time: f32,
    /// Counts steps.
    frame: u32,
    stopped: bool,
    what: What,
    ways: bool,
    always_cut: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let slots = [0, 1, 2, 3, 4].map(|binding| Slot::new(binding, kind, fragment));
    let slots = DescriptorLayout::new(device, &slots)?;
    let films = [
        Film::new(device, context.extent)?,
        Film::new(device, context.extent)?,
    ];
    // The first frame knows both, but only reads its own.
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            films.iter().for_each(|film| film.open(api, commands));
        })
    }?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
    let set = |now: &Film, last: &Film| {
        let bindings = [
            Binding::Texture(&now.color, &exact),
            Binding::Texture(&now.motion, &exact),
            Binding::Texture(&now.was, &exact),
            Binding::Texture(&last.color, &smooth),
            Binding::Texture(&last.depth, &exact),
        ];
        DescriptorSet::new(&slots, &bindings)
    };
    let constants = vk::PushConstantRange::default()
        .stage_flags(fragment)
        .size(32);
    let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
    let show = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
            Stage::new(fragment, shader!("rust/motion/show.frag.spv")),
        ],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let variant = context.variant.get();
    Ok(Box::new(Reprojection {
        yard: Yard::new(context)?,
        sets: [set(&films[0], &films[1])?, set(&films[1], &films[0])?],
        films,
        // The shaders read this set and these constants.
        show: unsafe { show.build(&layout) }?,
        layout,
        order: Order::default(),
        turn: Order::default().turn(Key {
            size: [0; 2],
            mode: 0,
        }),
        last: None,
        shift: [0.0; 2],
        camera: CAMERA,
        time: 0.0,
        frame: 0,
        stopped: false,
        what: match variant {
            "now" => What::Now,
            "still" => What::Still,
            _ => What::Moved,
        },
        ways: variant == "ways",
        always_cut: variant == "cut",
    }))
}

impl Sample for Reprojection {
    fn settings(&mut self, rows: &mut Rows) {
        let whats = [
            (What::Moved, "last frame, moved"),
            (What::Still, "last frame"),
            (What::Now, "this frame"),
        ];
        rows.pick("Show", &mut self.what, &whats);
        rows.switch("Stop the time", &mut self.stopped);
        rows.switch("Show the ways", &mut self.ways);
        if rows.action("Forget the last frame") {
            self.order.cut();
        }
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            self.what = match self.what {
                What::Moved => What::Still,
                What::Still => What::Now,
                _ => What::Moved,
            };
        }
        self.stopped ^= input.pressed(button::SQUARE);
        self.ways ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::DOWN) || self.always_cut {
            self.order.cut();
        }
        self.camera.step(input, seconds);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
            self.order.cut();
        }
        self.frame = self.frame.wrapping_add(1);
        if !self.stopped {
            self.time += seconds;
        }
    }

    fn needs(&self) -> u32 {
        3
    }

    fn mode(&self) -> &'static str {
        match self.what {
            _ if self.ways => "ways",
            What::Moved => "last frame, moved",
            What::Still => "last frame",
            _ => "this frame",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        [self.yard.moving.pass(), self.films[0].pass()].into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let now = self.yard.at(swing(self.camera, self.time), self.time);
        let extent = self.films[0].extent;
        self.turn = self.order.turn(Key {
            size: [extent.width, extent.height],
            mode: 0,
        });
        let (before, shift) = match (&self.last, self.turn.read) {
            (Some((moment, shift)), Some(_)) => (moment, *shift),
            _ => (&now, [0.0; 2]),
        };
        let own = jitter(self.frame.wrapping_sub(1), 8);
        let film = &self.films[self.turn.write];
        // The GPU finished the last frame of this slot. The one before this one
        // comes first on the same queue, and only this frame's film changes.
        unsafe { self.yard.moving.run(frame, slot, film, [&now, before], own) }?;
        self.shift = [shift[0] - own[0], shift[1] - own[1]];
        self.last = Some((now, own));
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, _: usize) -> Result<()> {
        let lens = lens(&self.camera.projection(1.0)).to_array();
        let [x, y] = self.shift;
        let what = if self.ways { What::Ways } else { self.what };
        let mut words: Vec<_> = lens.into_iter().chain([x, y]).map(f32::to_bits).collect();
        words.extend([what as u32, self.turn.read.is_some().into()]);
        // Everything matches the layout.
        unsafe {
            for film in &self.films {
                film.keep(frame);
            }
            frame.bind_pipeline(&self.show, &[]);
            draw::bind(frame, &self.layout, 0, &self.sets[self.turn.write]);
            draw::push(frame, &self.layout, vk::ShaderStageFlags::FRAGMENT, &words);
            draw::cover(frame);
        }
        Ok(())
    }
}
