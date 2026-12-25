// SPDX-License-Identifier: GPL-3.0-or-later
//! How long the frames take, on the CPU, on the GPU and in each pass.
//!
//! The GPU's times come one round of the slots later, when its frame is done, so
//! nothing waits for them. Without a clock they are absent, never zero.
mod hud;

use crate::{Context, Platform, Result, SLOTS};
use alloc::{format, string::String, vec::Vec};
use ps5_vulkan::{Device, Frame, Timestamps, vk};

pub use hud::Hud;

/// A pass that a sample recorded, and timed with `Recording::mark`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Pass {
    /// Name for people.
    pub name: &'static str,
    /// Size of what it draws. Nothing if it only computes.
    pub extent: vk::Extent2D,
}

/// Points of the GPU's clock. The first one is the start of the frame.
const POINTS: u32 = 24;
/// The most passes that are timed.
pub const PASSES: usize = POINTS as usize - 1;

/// One frame, in nanoseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timing {
    /// Frames of the series before this one.
    pub index: u32,
    /// Since the start of the frame before. Absent for the first one.
    pub interval: Option<u64>,
    /// Work of the CPU: moving, recording and submitting.
    pub cpu: u64,
    /// The CPU waited for the GPU or for an image of the display.
    pub wait: u64,
    /// The CPU handed the picture to the display.
    pub present: u64,
    /// The part of `cpu` that handed the commands to the GPU.
    pub submit: u64,
    /// The clock when the display had accepted the picture.
    pub end: u64,
    /// From the start of the commands to the end of the screen's pass.
    pub gpu: Option<u64>,
    /// Each pass, with the screen's last. Only as many as there are names.
    pub passes: [u64; PASSES],
}

/// Middle, slow and slowest frames of a series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub p50: u64,
    pub p95: u64,
    pub p99: u64,
    pub most: u64,
}

impl Summary {
    /// `None` without values.
    pub fn of(values: impl Iterator<Item = u64>) -> Option<Self> {
        let mut sorted: Vec<_> = values.collect();
        sorted.sort_unstable();
        let most = *sorted.last()?;
        // The smallest value that is not below this part of all.
        let rank = |percent: usize| sorted[(sorted.len() * percent).div_ceil(100) - 1];
        Some(Self {
            p50: rank(50),
            p95: rank(95),
            p99: rank(99),
            most,
        })
    }
}

/// The last frames, oldest first.
#[derive(Default)]
pub struct Series {
    frames: Vec<Timing>,
    room: usize,
    /// Place of the oldest one, once the room is full.
    oldest: usize,
}

impl Series {
    fn new(room: usize) -> Self {
        Self {
            frames: Vec::with_capacity(room),
            room,
            oldest: 0,
        }
    }

    fn push(&mut self, timing: Timing) {
        if self.frames.len() < self.room {
            self.frames.push(timing);
        } else if let Some(oldest) = self.frames.get_mut(self.oldest) {
            *oldest = timing;
            self.oldest = (self.oldest + 1) % self.room;
        }
    }

    fn clear(&mut self) {
        self.frames.clear();
        self.oldest = 0;
    }

    pub fn iter(&self) -> impl Iterator<Item = &Timing> {
        let (new, old) = self.frames.split_at(self.oldest);
        old.iter().chain(new)
    }
}

/// Measures the frames of one sample.
pub struct Meter {
    /// One per slot, unless the queue has no clock.
    clocks: Option<Vec<Timestamps>>,
    /// Frames whose GPU part is not known yet.
    open: [Option<Timing>; SLOTS],
    now: Timing,
    start: u64,
    /// Start of the last frame that was submitted.
    last: Option<u64>,
    points: Vec<u64>,
    count: u32,
    /// What the times in `Timing::passes` are of.
    pub passes: Vec<Pass>,
    pub series: Series,
}

impl Meter {
    /// Keep the last `room` frames.
    pub fn new(device: &Device, room: usize) -> Result<Self> {
        let clock = |_| Timestamps::with(device, POINTS);
        let clocks = match (0..SLOTS).map(clock).collect() {
            Ok(clocks) => Some(clocks),
            Err(ps5_vulkan::Error::Unsupported(_)) => None,
            Err(error) => return Err(error.into()),
        };
        Ok(Self {
            clocks,
            open: [None; SLOTS],
            now: Timing::default(),
            start: 0,
            last: None,
            points: Vec::with_capacity(PASSES),
            count: 0,
            passes: Vec::new(),
            series: Series::new(room),
        })
    }

    /// The clock for the next frame of a slot.
    pub fn clock(&self, slot: usize) -> Option<&Timestamps> {
        self.clocks.as_ref().map(|clocks| &clocks[slot])
    }

    /// A frame starts now, unless this step has none.
    pub fn begin(&mut self, now: u64) {
        self.now = Timing {
            interval: self.last.map(|last| now.saturating_sub(last)),
            ..Timing::default()
        };
        self.start = now;
    }

    /// Take the time that the CPU did not work for the frame.
    pub fn waited(&mut self, nanoseconds: u64) {
        self.now.wait += nanoseconds;
    }

    /// Take the time that the queue took to accept the commands.
    pub fn submitted(&mut self, nanoseconds: u64) {
        self.now.submit += nanoseconds;
    }

    /// Take the time that the display took to accept the frame.
    pub fn presented(&mut self, nanoseconds: u64) {
        self.now.present += nanoseconds;
    }

    /// Note what the next times are of. Other passes start a new series.
    pub fn name(&mut self, passes: Vec<Pass>) {
        if self.passes != passes {
            self.passes = passes;
            self.series.clear();
            self.count = 0;
            self.open = [None; SLOTS];
        }
    }

    /// The frame was submitted.
    pub fn end(&mut self, slot: usize, now: u64) {
        let total = now.saturating_sub(self.start);
        self.last = Some(self.start);
        self.now.cpu = total.saturating_sub(self.now.wait + self.now.present);
        self.now.index = self.count;
        self.now.end = now;
        self.count += 1;
        self.open[slot] = Some(self.now);
    }

    /// The GPU finished the last frame of this slot. Returns what is known of it.
    pub fn finish(&mut self, slot: usize, frame: &Frame) -> Result<Option<Timing>> {
        let Some(mut timing) = self.open[slot].take() else {
            return Ok(None);
        };
        if let Some(clocks) = &self.clocks {
            clocks[slot].read_points(frame, &mut self.points)?;
            timing.gpu = self.points.last().copied();
            let mut before = 0;
            for (pass, &end) in timing.passes.iter_mut().zip(&self.points) {
                *pass = end.saturating_sub(before);
                before = end;
            }
        }
        self.series.push(timing);
        Ok(Some(timing))
    }

    /// Each measured thing by name, without the first frames.
    pub fn summaries(&self, skip: u32) -> Vec<(&'static str, Option<Summary>)> {
        let frames = || self.series.iter().filter(move |t| t.index >= skip);
        let of = |value: fn(&Timing) -> Option<u64>| {
            let values = frames().filter_map(value);
            Summary::of(values)
        };
        let mut all = Vec::from([
            ("frame", of(|t| t.interval)),
            ("CPU", of(|t| Some(t.cpu))),
            ("waiting", of(|t| Some(t.wait))),
            ("present", of(|t| Some(t.present))),
            ("GPU", of(|t| t.gpu)),
        ]);
        for (at, pass) in self.passes.iter().enumerate().take(PASSES) {
            let timed = frames().filter(|t| t.gpu.is_some());
            all.push((pass.name, Summary::of(timed.map(|t| t.passes[at]))));
        }
        all
    }

    /// Write the summaries to the log.
    pub fn report(&self, context: &Context<'_>, platform: &dyn Platform) {
        for (name, summary) in self.summaries(0) {
            platform.log(format_args!("{name}: {}", words(summary)));
        }
        let memory = context.device.memory();
        platform.log(format_args!(
            "memory: {} MB in {} allocations, {} MB at most",
            megabytes(memory.bytes),
            memory.allocations,
            megabytes(memory.peak)
        ));
    }
}

pub fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1 << 20)
}

/// Nanoseconds as milliseconds.
pub fn milliseconds(nanoseconds: u64) -> f64 {
    nanoseconds as f64 / 1e6
}

fn words(summary: Option<Summary>) -> String {
    let Some(summary) = summary else {
        return "unavailable".into();
    };
    let [p50, p95, p99, most] =
        [summary.p50, summary.p95, summary.p99, summary.most].map(milliseconds);
    format!("{p50:.3} ms, p95 {p95:.3}, p99 {p99:.3}, most {most:.3}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries_use_the_nearest_rank() {
        let all = Summary::of((1..=200).rev());
        let expected = Summary {
            p50: 100,
            p95: 190,
            p99: 198,
            most: 200,
        };
        assert_eq!(all, Some(expected));
        let one = Summary::of([7].into_iter()).unwrap();
        assert_eq!([one.p50, one.p95, one.p99, one.most], [7; 4]);
        assert_eq!(Summary::of([].into_iter()), None);
        assert_eq!(words(None), "unavailable");
        assert_eq!(
            words(Some(expected)),
            "0.000 ms, p95 0.000, p99 0.000, most 0.000"
        );
        assert_eq!(milliseconds(16_666_667), 16.666_667);
        assert_eq!([0, 1, 1 << 20, (1 << 20) + 1].map(megabytes), [0, 1, 1, 2]);
    }

    #[test]
    fn a_series_keeps_the_last_frames() {
        let mut series = Series::new(3);
        for cpu in 0..5 {
            series.push(Timing {
                cpu,
                ..Timing::default()
            });
        }
        let kept: Vec<_> = series.iter().map(|t| t.cpu).collect();
        assert_eq!(kept, [2, 3, 4]);
        series.clear();
        assert_eq!(series.iter().count(), 0);
    }
}
