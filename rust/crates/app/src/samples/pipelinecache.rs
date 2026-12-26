// SPDX-License-Identifier: GPL-3.0-or-later
//! The time to create the same pipelines, with and without code from before.
//!
//! This is the only sample that creates pipelines while it is measured.
use super::{Entry, Group};
use crate::{
    Context, Error, Platform, Result, Sample,
    draw::{self, Look},
    gpu::shader,
    input::Input,
    lab::{Ask, Buttons, LEFT, Page, RIGHT},
    metrics::{Summary, milliseconds},
    shelf::{Fault, SUM, Shelf, pack, sum},
    window::{Corner, Rows},
};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering};
use ps5_vulkan::{
    Device, PhysicalDevice, Pipeline, PipelineCache, PipelineLayout, Recording, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "pipelinecache",
    group: Group::Tests,
    title: "Pipeline cache",
    about: "Creating pipelines from nothing, from memory and from storage",
    needs: |_| true,
    whole_pad: false,
    frames: 64,
    controls: "Cross starts or cancels, Square changes how many pipelines, Triangle shows the \
               times",
    create: |context| Ok(Box::new(Lab::new(context)?)),
};

/// Pipelines of a run.
const LOADS: [usize; 3] = [24, 48, 96];

const VERTEX: &[u32] = shader!("rust/pipelinecache/variant.vert.spv");
const FRAGMENT: &[u32] = shader!("rust/pipelinecache/variant.frag.spv");

/// Whether this start of the program wrote a file, over that of an earlier one.
static WRITTEN: AtomicBool = AtomicBool::new(false);

/// The constants of a pipeline. The list is always the same.
fn variant(at: usize) -> [u32; 4] {
    let at = at as u32;
    // Pattern, layers, numbers and color.
    [at % 4, 3 + at / 4 % 5, 1 + at, at / 4 % 4]
}

/// What the code depends on, besides the driver's own identity.
fn build(gpu: &vk::PhysicalDeviceProperties) -> u64 {
    let version = env!("CARGO_PKG_VERSION").as_bytes();
    let mut all = sum(SUM, version);
    for word in VERTEX.iter().chain(FRAGMENT).chain([&gpu.driver_version]) {
        all = sum(all, &word.to_le_bytes());
    }
    all
}

/// Makes the pipelines, one by one.
struct Factory {
    layout: PipelineLayout,
    color: vk::Format,
    depth: vk::Format,
}

impl Factory {
    fn new(context: &Context<'_>) -> Result<Self> {
        let area = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX)
            .size(16);
        Ok(Self {
            layout: PipelineLayout::new(context.device, &[], &[area])?,
            color: context.color,
            depth: context.depth,
        })
    }

    fn make(&self, at: usize, cache: &PipelineCache) -> Result<Pipeline> {
        let look = Look {
            shaders: &[
                Stage::new(vk::ShaderStageFlags::VERTEX, VERTEX),
                Stage {
                    constants: &variant(at),
                    ..Stage::new(vk::ShaderStageFlags::FRAGMENT, FRAGMENT)
                },
            ],
            hidden: false,
            hides: false,
            colors: &[self.color],
            depth: self.depth,
            ..Look::DEFAULT
        };
        // The shaders read nothing but the area.
        unsafe { look.build_with(&self.layout, Some(cache)) }
    }

    /// Make many, and note the time of each one.
    fn all(
        &self,
        count: usize,
        cache: &PipelineCache,
        now: &dyn Fn() -> u64,
    ) -> Result<(Vec<Pipeline>, Vec<u64>)> {
        let mut times = Vec::with_capacity(count);
        let mut made = Vec::with_capacity(count);
        for at in 0..count {
            let start = now();
            made.push(self.make(at, cache)?);
            times.push(now().saturating_sub(start));
        }
        Ok((made, times))
    }
}

/// One way to get the pipelines, in the order of a run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Empty,
    Again,
    Warm,
    Stored,
    Restart,
    Demand,
    Ready,
}

impl Way {
    const ALL: [Self; 7] = [
        Self::Empty,
        Self::Again,
        Self::Warm,
        Self::Stored,
        Self::Restart,
        Self::Demand,
        Self::Ready,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Empty => "Empty cache",
            Self::Again => "Another empty cache",
            Self::Warm => "The same cache, in memory",
            Self::Stored => "Written and read back",
            Self::Restart => "From an earlier start of the program",
            Self::Demand => "On demand, one in each frame",
            Self::Ready => "Made before the first frame",
        }
    }
}

/// What one way took.
#[derive(Clone, Default)]
struct Tally {
    /// The driver, for each pipeline.
    making: Option<Summary>,
    total: u64,
    /// Reading and checking the file, and writing it.
    reading: u64,
    writing: u64,
    bytes: usize,
    /// Between frames, for the two last ways. The first one is apart.
    first: u64,
    frames: Option<Summary>,
    /// Instead of the times.
    note: &'static str,
}

fn tally(times: &[u64]) -> Tally {
    Tally {
        making: Summary::of(times.iter().copied()),
        total: times.iter().sum(),
        ..Tally::default()
    }
}

struct Run {
    at: usize,
    cache: PipelineCache,
    /// Frames of this way so far, and when the last one began.
    frame: usize,
    last: u64,
    times: Vec<u64>,
    gaps: Vec<u64>,
}

struct Lab {
    device: Device,
    build: u64,
    page: Page,
    factory: Factory,
    buttons: Buttons,
    asked: Option<Ask>,
    run: Option<Run>,
    found: [Option<Tally>; 7],
    shown: Vec<Pipeline>,
    /// What an earlier start of the program left.
    earlier: Option<Shelf>,
    extent: vk::Extent2D,
}

impl Lab {
    fn new(context: &Context<'_>) -> Result<Self> {
        let gpu: &PhysicalDevice = context.device;
        let build = build(&gpu.properties());
        let fits = |data: &[u8]| PipelineCache::fits(gpu, data);
        Ok(Self {
            device: context.device.clone(),
            build,
            page: Page::new(context)?,
            factory: Factory::new(context)?,
            buttons: Buttons::new(0, LOADS.len(), !context.reference),
            asked: (!context.live).then_some(Ask::Start),
            run: None,
            found: Default::default(),
            shown: Vec::new(),
            earlier: (!WRITTEN.load(Ordering::Relaxed))
                .then(|| Shelf::open(context.platform, build, &fits)),
            extent: context.extent,
        })
    }

    fn count(&self) -> usize {
        LOADS[self.buttons.load]
    }

    fn begin(&mut self) -> Result<()> {
        self.found = Default::default();
        self.shown.clear();
        self.run = Some(Run {
            at: 0,
            cache: PipelineCache::new(&self.device)?,
            frame: 0,
            last: 0,
            times: Vec::new(),
            gaps: Vec::new(),
        });
        Ok(())
    }

    /// Do one step of a run. Returns whether it goes on.
    fn step_run(&mut self, run: &mut Run, platform: &dyn Platform) -> Result<bool> {
        let count = self.count();
        let now = || platform.now();
        let way = Way::ALL[run.at];
        let done = match way {
            Way::Empty | Way::Again | Way::Warm => {
                if way == Way::Again {
                    // The driver may keep code where no cache shows it.
                    run.cache = PipelineCache::new(&self.device)?;
                }
                let (made, times) = self.factory.all(count, &run.cache, &now)?;
                self.shown = made;
                tally(&times)
            }
            Way::Stored => self.stored(run, platform)?,
            Way::Restart => match &self.earlier {
                None => Tally {
                    note: "this start replaced the file: start the program again",
                    ..Tally::default()
                },
                Some(Shelf {
                    data: None, faults, ..
                }) => Tally {
                    // A damaged file says more than a missing one.
                    note: (faults.iter().flatten())
                        .find(|fault| **fault != Fault::Missing)
                        .unwrap_or(&Fault::Missing)
                        .text(),
                    ..Tally::default()
                },
                Some(Shelf {
                    data: Some(data), ..
                }) => {
                    let start = now();
                    // The shelf compared the checksum.
                    let cache = unsafe { PipelineCache::load(&self.device, data) }?;
                    let reading = now().saturating_sub(start);
                    let (made, times) = self.factory.all(count, &cache, &now)?;
                    self.shown = made;
                    Tally {
                        reading,
                        bytes: data.len(),
                        ..tally(&times)
                    }
                }
            },
            Way::Demand | Way::Ready => {
                let time = now();
                if run.frame == 0 {
                    self.shown.clear();
                    run.times.clear();
                    run.gaps.clear();
                    if way == Way::Demand {
                        run.cache = PipelineCache::new(&self.device)?;
                    } else {
                        let cache = PipelineCache::new(&self.device)?;
                        (self.shown, run.times) = self.factory.all(count, &cache, &now)?;
                    }
                } else {
                    // The first one has all that came before it.
                    run.gaps.push(time.saturating_sub(run.last));
                }
                run.last = time;
                if run.frame < count {
                    if way == Way::Demand {
                        let start = now();
                        self.shown.push(self.factory.make(run.frame, &run.cache)?);
                        run.times.push(now().saturating_sub(start));
                    }
                    run.frame += 1;
                    return Ok(true);
                }
                run.frame = 0;
                Tally {
                    first: run.gaps.first().copied().unwrap_or_default(),
                    frames: Summary::of(run.gaps.iter().skip(1).copied()),
                    ..tally(&run.times)
                }
            }
        };
        if let Some(making) = &done.making {
            platform.log(format_args!(
                "pipelines, {}: {count} in {:.2} ms, middle {:.3}, longest {:.3}, file {} bytes, read {:.2}, write {:.2}, first frame {:.2}",
                way.title(),
                milliseconds(done.total),
                milliseconds(making.p50),
                milliseconds(making.most),
                done.bytes,
                milliseconds(done.reading),
                milliseconds(done.writing),
                milliseconds(done.first),
            ));
        } else {
            platform.log(format_args!("pipelines, {}: {}", way.title(), done.note));
        }
        self.found[run.at] = Some(done);
        run.at += 1;
        Ok(run.at < Way::ALL.len())
    }

    /// Write the cache, read it back, and start with it.
    fn stored(&mut self, run: &Run, platform: &dyn Platform) -> Result<Tally> {
        let gpu: &PhysicalDevice = &self.device;
        let fits = |data: &[u8]| PipelineCache::fits(gpu, data);
        let now = || platform.now();
        let data = run.cache.data()?;
        let shelf = Shelf::open(platform, self.build, &fits);
        let start = now();
        let written = shelf.save(platform, self.build, &data);
        let writing = now().saturating_sub(start);
        WRITTEN.store(true, Ordering::Relaxed);
        let start = now();
        let back = Shelf::open(platform, self.build, &fits).data;
        let Some(back) = back.filter(|back| written && *back == data) else {
            return Ok(Tally {
                note: "the storage did not keep the file",
                ..Tally::default()
            });
        };
        let cache = unsafe { PipelineCache::load(&self.device, &back) }?;
        let reading = now().saturating_sub(start);
        let (made, times) = self.factory.all(self.count(), &cache, &now)?;
        self.shown = made;
        Ok(Tally {
            reading,
            writing,
            bytes: data.len(),
            ..tally(&times)
        })
    }

    /// Whether the driver was much faster with a second empty cache.
    fn hidden(&self) -> Option<bool> {
        let [Some(first), Some(again), ..] = &self.found else {
            return None;
        };
        Some(again.total * 2 < first.total)
    }

    fn write(&self) {
        let page = &self.page;
        let theme = page.theme();
        let state = match &self.run {
            Some(run) => format!("Running: {}. Cross cancels.", Way::ALL[run.at].title()),
            None if self.found.iter().all(Option::is_some) => "Done.".into(),
            None => "Cross starts.".into(),
        };
        let state = format!("{} pipelines of one shader. {state}", self.count());
        page.open(ENTRY.title, &state);
        let columns = [
            ("All, ms", 900.0),
            ("Longest", 1050.0),
            ("Read, ms", 1200.0),
            ("Write", 1340.0),
            ("First frame", 1510.0),
            ("Next, p99", 1660.0),
            ("Longest", RIGHT),
        ];
        let y = 540.0;
        if self.buttons.times {
            for (title, right) in columns {
                // Titles end about where their numbers do.
                let left = right - title.len() as f32 * 9.5;
                page.word(title, left, y, 18.0, theme.text_muted);
            }
        }
        for (at, way) in Way::ALL.into_iter().enumerate() {
            let y = y + 48.0 * (at + 1) as f32;
            let found = &self.found[at];
            let running = self.run.as_ref().is_some_and(|run| run.at == at);
            let color = match found.is_some() || running {
                true => theme.text,
                false => theme.text_muted,
            };
            page.word(way.title(), LEFT, y, 24.0, color);
            let Some(tally) = found else { continue };
            if !self.buttons.times {
                page.word("done", 700.0, y, 22.0, theme.text_muted);
                continue;
            }
            let Some(making) = &tally.making else {
                page.word(tally.note, 780.0, y, 22.0, theme.text_muted);
                continue;
            };
            let frames = tally.frames.as_ref();
            let values = [
                Some(tally.total),
                Some(making.most),
                (tally.reading > 0).then_some(tally.reading),
                (tally.writing > 0).then_some(tally.writing),
                frames.map(|_| tally.first),
                frames.map(|frames| frames.p99),
                frames.map(|frames| frames.most),
            ];
            for (value, (_, right)) in values.into_iter().zip(columns) {
                if let Some(value) = value {
                    let text = format!("{:.2}", milliseconds(value));
                    page.number(&text, right, y, 22.0, theme.text);
                }
            }
        }
        if self.buttons.times {
            let mut text = String::from(
                "The shaders became SPIR-V when the program was built. These times are the driver's.",
            );
            // Nothing but the header.
            let bare = |tally: &Tally| (1..=32).contains(&tally.bytes);
            if self.found[3].as_ref().is_some_and(bare) {
                text += " It keeps nothing in the cache.";
            }
            match self.hidden() {
                Some(true) => {
                    text += " It keeps code of its own, which these numbers cannot separate.";
                }
                Some(false) => text += " A second empty cache is not faster.",
                None => {}
            }
            page.word(&text, LEFT, 960.0, 20.0, theme.text_muted);
        }
    }
}

impl Sample for Lab {
    fn settings(&mut self, rows: &mut Rows) {
        let loads = LOADS.map(|count| format!("{count} pipelines"));
        let ask = self.buttons.settings(rows, self.run.is_some(), &loads);
        self.asked = ask.or(self.asked.take());
    }

    fn corner(&self) -> Corner {
        Corner::BottomRight
    }

    fn step(&mut self, input: &Input, _: f32) {
        if let Some(ask) = self.buttons.step(input, self.run.is_some()) {
            self.asked = Some(ask);
        }
    }

    fn background(&self) -> [f32; 4] {
        [0.027, 0.035, 0.063, 1.0]
    }

    /// Every frame does a part of the work.
    fn needs(&self) -> u32 {
        u32::MAX
    }

    fn work(&mut self, context: &Context<'_>) -> Result<()> {
        let platform = context.platform;
        match self.asked.take() {
            Some(Ask::Start) => self.begin()?,
            Some(Ask::Cancel) => self.run = None,
            Some(Ask::Load) => {
                self.found = Default::default();
                self.shown.clear();
            }
            None => {}
        }
        if let Some(mut run) = self.run.take()
            && self.step_run(&mut run, platform)?
        {
            self.run = Some(run);
        }
        self.write();
        Ok(())
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.page.prepare(frame, slot) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe {
            self.page.draw(frame, slot);
            draw::view_all(frame, self.extent);
        }
        // Two rows of 12, three of 16, or four of 24.
        let rows = 2 + self.buttons.load;
        let columns = self.count() / rows;
        let size = [(RIGHT - LEFT) / columns as f32, 290.0 / rows as f32];
        for (at, pipeline) in self.shown.iter().enumerate() {
            let left = LEFT + (at % columns) as f32 * size[0];
            let top = 200.0 + (at / columns) as f32 * size[1];
            let area = [
                left / 960.0 - 1.0,
                top / 540.0 - 1.0,
                (left + size[0] - 6.0) / 960.0 - 1.0,
                (top + size[1] - 6.0) / 540.0 - 1.0,
            ];
            // The frame keeps the pipeline until the GPU is done with it.
            unsafe {
                frame.bind_pipeline(pipeline, &[]);
                let words = area.map(f32::to_bits);
                let layout = &self.factory.layout;
                draw::push(frame, layout, vk::ShaderStageFlags::VERTEX, &words);
                let (api, commands) = frame.raw();
                api.cmd_draw(commands, 6, 1, 0, 0);
            }
        }
        Ok(())
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let names = [
            "empty_ns",
            "again_ns",
            "warm_ns",
            "stored_ns",
            "restart_ns",
            "demand_ns",
            "ready_ns",
        ];
        let found = names.into_iter().zip(&self.found);
        let mut all: Vec<_> = found
            .filter_map(|(name, tally)| {
                let tally = tally.as_ref()?;
                tally.making.as_ref().map(|_| (name, tally.total))
            })
            .collect();
        if let [_, _, _, Some(stored), _, Some(demand), Some(ready)] = &self.found {
            all.extend([
                ("file_bytes", stored.bytes as u64),
                ("file_read_ns", stored.reading),
                ("file_write_ns", stored.writing),
                ("demand_first_frame_ns", demand.first),
                ("ready_first_frame_ns", ready.first),
            ]);
            for (name, tally) in [("demand_p99_ns", demand), ("ready_p99_ns", ready)] {
                all.extend(tally.frames.as_ref().map(|frames| (name, frames.p99)));
            }
        }
        all
    }
}

/// Storage in memory that can lose or change what it keeps.
struct Weak<'a> {
    real: &'a dyn Platform,
    file: Option<Vec<u8>>,
}

impl Platform for Weak<'_> {
    fn log(&self, line: core::fmt::Arguments<'_>) {
        self.real.log(line);
    }

    fn now(&self) -> u64 {
        self.real.now()
    }

    fn read(&self, _: &str) -> Option<Vec<u8>> {
        self.file.clone()
    }

    fn write(&self, _: &str, _: &[u8]) -> bool {
        false
    }

    fn pad(&self, _: &mut [crate::input::PadSample]) -> usize {
        0
    }
}

/// Whatever the storage has, the pipelines must come out.
pub fn check(context: &Context<'_>) -> Result<()> {
    let factory = Factory::new(context)?;
    let gpu: &PhysicalDevice = context.device;
    let build = build(&gpu.properties());
    let fits = |data: &[u8]| PipelineCache::fits(gpu, data);
    let now = || context.platform.now();
    let cache = PipelineCache::new(context.device)?;
    factory.all(4, &cache, &now)?;
    let data = cache.data()?;
    let whole = pack(build, 1, &data);
    let changed = |at: usize| {
        let mut file = whole.clone();
        file[at] ^= 4;
        Some(file)
    };
    let mut other = data.clone();
    // In the identity of the driver.
    if let Some(byte) = other.get_mut(20) {
        *byte ^= 1;
    }
    let cases = [
        ("whole", Some(whole.clone()), None),
        ("no storage", None, Some(Fault::Missing)),
        ("empty", Some(Vec::new()), Some(Fault::Size)),
        (
            "cut in half",
            Some(whole[..whole.len() / 2].to_vec()),
            Some(Fault::Size),
        ),
        ("damaged", changed(whole.len() - 1), Some(Fault::Sum)),
        ("another kind", changed(0), Some(Fault::Kind)),
        (
            "another build",
            Some(pack(build ^ 1, 1, &data)),
            Some(Fault::Build),
        ),
        (
            "another driver",
            Some(pack(build, 1, &other)),
            Some(Fault::Driver),
        ),
    ];
    for (name, file, fault) in cases {
        let disk = Weak {
            real: context.platform,
            file,
        };
        let shelf = Shelf::open(&disk, build, &fits);
        if shelf.faults != [fault; 2] || shelf.data.is_some() != fault.is_none() {
            return Err(Error::Data("what the storage has"));
        }
        let cache = match &shelf.data {
            // The shelf compared the checksum.
            Some(data) => unsafe { PipelineCache::load(context.device, data) }?,
            None => PipelineCache::new(context.device)?,
        };
        let (made, times) = factory.all(4, &cache, &now)?;
        if made.len() != 4 || shelf.save(&disk, build, &data) {
            return Err(Error::Data("pipelines without storage"));
        }
        context.platform.log(format_args!(
            "pipelines, {name}: 4 in {:.2} ms",
            milliseconds(times.iter().sum())
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn no_two_pipelines_are_the_same() {
        let all: HashSet<_> = (0..LOADS[2]).map(variant).collect();
        assert_eq!(all.len(), LOADS[2]);
    }
}
