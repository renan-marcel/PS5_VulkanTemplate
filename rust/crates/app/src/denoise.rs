// SPDX-License-Identifier: GPL-3.0-or-later
//! Makes something smooth of a few random rays for each pixel, with other frames
//! and with the pixels around it.
use crate::{
    Context, Result,
    gpu::{self, shader},
    history::{Key, Order, Turn},
    hybrid::{Hybrid, LIGHT, Painter, READ, Sheet},
    metrics::Pass,
};
use alloc::vec::Vec;
use glam::Mat4;
use ps5_vulkan::{Binding, DescriptorLayout, DescriptorSet, Image, Recording, Role, Slot, vk};

/// Every GPU can write it. The lowest precision that keeps a depth.
const GUIDE: vk::Format = vk::Format::R32G32B32A32_SFLOAT;
const REASON: vk::Format = vk::Format::R32_SFLOAT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    /// By distance alone, to compare with.
    Gauss,
    /// Neighbors on the same surface with a similar value.
    Bilateral,
    /// The same with holes that grow, this many times.
    Holes(u32),
}

/// What a filter over neighbors starts from, and where its result goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Path {
    /// The rays of this frame, to [`Denoiser::space`].
    Rays,
    /// Those of all frames, to [`Denoiser::both`].
    Frames,
}

/// The filters of one signal. Each has a history of its own.
pub struct Denoiser {
    extent: vk::Extent2D,
    mirrored: bool,
    order: Order,
    turn: Turn,
    /// From the world to the last picture.
    last: Mat4,
    times: [Sheet; 2],
    guides: [Sheet; 2],
    reasons: Sheet,
    /// The two results, and one between them.
    spaces: [Sheet; 3],
    over_time: Painter,
    /// For each image that a turn writes.
    time_sets: [DescriptorSet; 2],
    over_space: Painter,
    /// `[write][read]`, and none that does both. The first inputs are the rays and
    /// the two histories.
    space_sets: Vec<Vec<Option<DescriptorSet>>>,
}

impl Denoiser {
    /// The signal must stay in [`READ`] outside of the pass that fills it.
    /// `mirrored` signals have a distance in the last number, others are light on
    /// surfaces.
    pub fn new(
        context: &Context<'_>,
        hybrid: &Hybrid,
        signal: &Image,
        extent: vk::Extent2D,
        mirrored: bool,
    ) -> Result<Self> {
        let device = context.device;
        let compute = vk::ShaderStageFlags::COMPUTE;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let read = |image| Binding::Texture(image, &exact);
        let slots = |write: u32, all: u32| {
            let slot = |at| match at < write {
                true => Slot::new(at, vk::DescriptorType::STORAGE_IMAGE, compute),
                false => Slot::new(at, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, compute),
            };
            DescriptorLayout::new(device, &(0..all).map(slot).collect::<Vec<_>>())
        };
        let light = || Sheet::of(context, LIGHT, extent);
        let guide = || Sheet::of(context, GUIDE, extent);
        let times = [light()?, light()?];
        let guides = [guide()?, guide()?];
        let reasons = Sheet::of(context, REASON, extent)?;
        let spaces = [light()?, light()?, light()?];
        let surfaces = hybrid.geometry.colors();

        let time_slots = slots(3, 7)?;
        let time_set = |now: usize| {
            let bindings = [
                Binding::StorageImage(&times[now].image),
                Binding::StorageImage(&guides[now].image),
                Binding::StorageImage(&reasons.image),
                read(signal),
                read(&times[1 - now].image),
                read(&guides[1 - now].image),
                read(surfaces),
            ];
            DescriptorSet::new(&time_slots, &bindings)
        };
        let space_slots = slots(1, 4)?;
        let inputs = [signal, &times[0].image, &times[1].image];
        let inputs = inputs.into_iter().chain(spaces.iter().map(|s| &s.image));
        let inputs: Vec<_> = inputs.collect();
        let space_sets = (0..spaces.len()).map(|write| {
            let sets = inputs.iter().enumerate().map(|(at, input)| {
                if at == write + 3 {
                    return Ok(None);
                }
                let bindings = [
                    Binding::StorageImage(&spaces[write].image),
                    read(input),
                    read(signal),
                    read(surfaces),
                ];
                Ok(Some(DescriptorSet::new(&space_slots, &bindings)?))
            });
            sets.collect::<Result<Vec<_>>>()
        });
        let space_sets = space_sets.collect::<Result<_>>()?;
        let all = |own| [&hybrid.room, &hybrid.seen, own];
        // The shaders read these sets and this many words.
        let (over_time, over_space) = unsafe {
            (
                Painter::new(
                    context,
                    &all(&time_slots),
                    19,
                    shader!("rust/denoise/time.comp.spv"),
                )?,
                Painter::new(
                    context,
                    &all(&space_slots),
                    3,
                    shader!("rust/denoise/space.comp.spv"),
                )?,
            )
        };
        Ok(Self {
            extent,
            mirrored,
            order: Order::default(),
            turn: Turn {
                write: 0,
                read: None,
            },
            last: Mat4::IDENTITY,
            time_sets: [time_set(0)?, time_set(1)?],
            times,
            guides,
            reasons,
            spaces,
            over_time,
            over_space,
            space_sets,
        })
    }

    /// The next frame shows something else.
    pub fn cut(&mut self) {
        self.order.cut();
    }

    /// Which of [`Self::times`] has the last frame.
    pub fn now(&self) -> usize {
        self.turn.write
    }

    /// Filtered over time, by turns.
    pub fn times(&self) -> [&Image; 2] {
        self.times.each_ref().map(|sheet| &sheet.image)
    }

    /// Filtered over neighbors.
    pub fn space(&self) -> &Image {
        &self.spaces[0].image
    }

    /// Filtered over time, and then over neighbors.
    pub fn both(&self) -> &Image {
        &self.spaces[1].image
    }

    /// Why the last frame was no help, as `denoise/time.comp` says it.
    pub fn reasons(&self) -> &Image {
        &self.reasons.image
    }

    pub fn time_pass(&self) -> Pass {
        self.times[0].pass("over time")
    }

    pub fn space_pass(&self, path: Path) -> Pass {
        self.spaces[0].pass(match path {
            Path::Rays => "rays over space",
            Path::Frames => "frames over space",
        })
    }

    /// Mix the signal with the frames before it, up to `most`, in one measured
    /// pass. `map` goes from the world to this picture.
    ///
    /// # Safety
    /// No pass may be open, and [`Hybrid::run`] and the signal's pass ran in this
    /// frame.
    pub unsafe fn over_time(
        &mut self,
        frame: &mut Recording,
        hybrid: &Hybrid,
        slot: usize,
        map: Mat4,
        most: u32,
    ) {
        self.turn = self.order.turn(Key {
            size: [self.extent.width, self.extent.height],
            mode: 0,
        });
        let mut words: Vec<_> = (self.last.to_cols_array().iter())
            .map(|number| number.to_bits())
            .collect();
        words.extend([
            self.turn.read.is_some().into(),
            self.mirrored.into(),
            (most as f32).to_bits(),
        ]);
        self.last = map;
        let now = self.turn.write;
        let [room, seen] = hybrid.sets(slot);
        let written = [&self.times[now], &self.guides[now], &self.reasons];
        // The sets match, and the images change hands in this order.
        unsafe {
            for sheet in written {
                sheet.change(frame, READ, Role::COMPUTE_STORAGE);
            }
            let sets = [room, seen, &self.time_sets[now]];
            self.over_time.run(frame, &sets, &words, self.extent);
            for sheet in written {
                sheet.change(frame, Role::COMPUTE_STORAGE, READ);
            }
            frame.mark();
        }
    }

    /// Mix each pixel with its neighbors, in one measured pass.
    ///
    /// # Safety
    /// As for [`Self::over_time`], which must have run for [`Path::Frames`].
    pub unsafe fn over_space(
        &self,
        frame: &mut Recording,
        hybrid: &Hybrid,
        slot: usize,
        path: Path,
        kernel: Kernel,
    ) {
        let [room, seen] = hybrid.sets(slot);
        let (kind, spacing, times) = match kernel {
            Kernel::Gauss => (0, 2, 1),
            Kernel::Bilateral => (1, 2, 1),
            Kernel::Holes(times) => (2, 1, times.max(1)),
        };
        let (mut input, goal) = match path {
            Path::Rays => (0, 0),
            Path::Frames => (1 + self.turn.write, 1),
        };
        for at in 0..times {
            // The last one writes the result.
            let write = if (times - 1 - at).is_multiple_of(2) {
                goal
            } else {
                2
            };
            let Some(set) = &self.space_sets[write][input] else {
                continue;
            };
            let words = [kind, spacing << at, self.mirrored.into()];
            let sheet = &self.spaces[write];
            // The sets match, and the images change hands in this order.
            unsafe {
                sheet.change(frame, READ, Role::COMPUTE_STORAGE);
                let sets = [room, seen, set];
                self.over_space.run(frame, &sets, &words, self.extent);
                sheet.change(frame, Role::COMPUTE_STORAGE, READ);
            }
            input = 3 + write;
        }
        unsafe { frame.mark() };
    }
}
