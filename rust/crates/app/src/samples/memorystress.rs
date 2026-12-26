// SPDX-License-Identifier: GPL-3.0-or-later
//! Buffers and images with an allocation each, against places in large blocks.
//!
//! Both ways do the same: grow in small batches up to a limit, check that nothing
//! wrote over another object, free half in a fixed order, grow again, and free
//! everything. What the arena still holds then is kept on purpose. What is left
//! after the arena is gone too would be a leak.
use super::{Entry, Group};
use crate::{
    Context, Result, SLOTS, Sample,
    arena::{Arena, FULL, Ticket, heap},
    input::Input,
    lab::{Ask, Buttons, LEFT, Page, RIGHT},
    metrics::milliseconds,
    random::Random,
    window::{Corner, Rows},
};
use alloc::{boxed::Box, format, string::String, vec, vec::Vec};
use kit::gfx::draw_list::{Color, Rect};
use ps5_vulkan::{
    Buffer, Device, Error, Image, ImageInfo, Memory, Place, Recording, Role, ash, vk,
};

pub const ENTRY: Entry = Entry {
    name: "memorystress",
    group: Group::Tests,
    title: "Memory stress",
    about: "One allocation for each object, or large blocks that they share",
    needs: |_| true,
    whole_pad: false,
    frames: 420,
    controls: "Cross starts or cancels, Square changes the limit, Triangle shows the times",
    create: |context| Ok(Box::new(MemoryStress::new(context)?)),
};

/// Stops with half of the objects gone, and a failure in the middle of a batch.
pub const VARIANTS: &[&str] = &["half", "fail"];

const MB: u64 = 1 << 20;
/// The most memory of a run. All of them leave most of the console's free.
const LOADS: [u64; 3] = [96 * MB, 192 * MB, 384 * MB];
/// Whatever the load, a run leaves this part of the heap to the title: 3 of 4.
const SHARE: u64 = 4;
const BLOCK: u64 = 32 * MB;
/// Objects that a frame creates at most, and frees.
const BATCH: usize = 4;
const AWAY: usize = 8;
/// Drivers only promise 4096 allocations.
const MOST: usize = 2000;
/// The object that a simulated failure hits, inside a batch.
const VICTIM: u32 = 42;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// An allocation for each object.
    Own,
    /// Places in an [`Arena`].
    Shared,
}

impl Way {
    pub const ALL: [Self; 2] = [Self::Own, Self::Shared];

    fn title(self) -> &'static str {
        match self {
            Self::Own => "One allocation each",
            Self::Shared => "Shared blocks",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Create objects until the limit.
    Grow,
    /// The GPU reads the ends of every object back.
    Look,
    /// Free half of them.
    Halve,
    Empty,
    /// Give the blocks back.
    Settle,
    Done,
}

const PLAN: [Phase; 8] = [
    Phase::Grow,
    Phase::Look,
    Phase::Halve,
    Phase::Grow,
    Phase::Look,
    Phase::Empty,
    Phase::Settle,
    Phase::Done,
];
const HALVE: usize = 2;
const EMPTY: usize = 5;

impl Phase {
    fn title(self) -> &'static str {
        match self {
            Self::Grow => "creating objects",
            Self::Look => "checking what the GPU wrote",
            Self::Halve => "freeing half of them",
            Self::Empty => "freeing everything",
            Self::Settle => "giving the blocks back",
            Self::Done => "done",
        }
    }
}

enum Thing {
    Buffer(Buffer),
    Image(Image),
}

/// One object, filled with its own number.
struct Item {
    thing: Thing,
    ticket: Option<Ticket>,
    bytes: u64,
    mark: u32,
}

/// What a run found, in bytes and nanoseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub made: u32,
    /// The most objects at once, and their bytes.
    pub live: u32,
    pub live_bytes: u64,
    /// The most memory and allocations at once.
    pub peak: u64,
    pub allocations: u32,
    /// With half of the objects gone: all memory, and the largest place that is
    /// free in the blocks.
    pub half: u64,
    pub largest: u64,
    /// Without any object, but with the blocks.
    pub kept: u64,
    /// After everything is gone.
    pub left: u64,
    /// Values that the GPU read, and those that were another object's.
    pub seen: u32,
    pub wrong: u32,
    pub making: u64,
    pub slowest: u64,
    pub freeing: u64,
    pub freed: u32,
    /// Ended before the plan did.
    pub failed: bool,
    pub canceled: bool,
}

/// Part of a map: the row, the start and the size in it, and whether it is an
/// image.
type Mark = (usize, u64, u64, bool);

/// One way through the plan. Each frame needs [`Stress::work`] and then
/// [`Stress::record`].
pub struct Stress {
    device: Device,
    pub way: Way,
    limit: u64,
    random: Random,
    live: Vec<Item>,
    /// Waiting until the GPU is done, with the frame they were freed in.
    gone: Vec<(u32, Item)>,
    arena: Option<Arena>,
    /// The first object that the GPU has not filled yet.
    fresh: usize,
    /// The first and the last value of each object.
    ends: Buffer,
    /// What they should be.
    expected: Vec<u32>,
    at: usize,
    /// Frames in this phase, and in all.
    since: u32,
    frame: u32,
    count: u32,
    victim: Option<u32>,
    /// Bytes and allocations of this run, before the work of this frame.
    held: (u64, u32),
    /// Those of the whole program at that moment.
    before: Memory,
    pub tally: Tally,
}

impl Stress {
    /// `fail` simulates that the memory runs out in the middle of a batch.
    pub fn new(device: &Device, way: Way, limit: u64, fail: bool) -> Result<Self> {
        let ends = Buffer::new(
            device,
            MOST * 8,
            vk::BufferUsageFlags::TRANSFER_DST,
            Place::Host,
        )?;
        let limit = limit.min(heap(device) / SHARE);
        Ok(Self {
            device: device.clone(),
            way,
            limit,
            random: Random::seeded(22),
            live: Vec::new(),
            gone: Vec::new(),
            arena: (way == Way::Shared).then(|| Arena::new(device, BLOCK)),
            fresh: 0,
            ends,
            expected: Vec::new(),
            at: 0,
            since: 0,
            frame: 0,
            count: 0,
            victim: fail.then_some(VICTIM),
            held: (0, 0),
            before: device.memory(),
            tally: Tally::default(),
        })
    }

    pub fn done(&self) -> bool {
        PLAN[self.at] == Phase::Done
    }

    /// Bytes and allocations that this run holds. Others only change theirs
    /// between two calls of [`Stress::work`].
    fn used(&self) -> (u64, u32) {
        let now = self.device.memory();
        (
            self.held.0 + now.bytes - self.before.bytes,
            self.held.1 + now.allocations - self.before.allocations,
        )
    }

    /// Free everything, once the GPU is done with it.
    pub fn cancel(&mut self) {
        if self.at < EMPTY {
            self.tally.canceled = true;
            self.go(EMPTY);
        }
    }

    fn go(&mut self, at: usize) {
        self.at = at;
        self.since = 0;
    }

    /// Create the next object. `None` if the limit is reached.
    fn make(&mut self, now: &dyn Fn() -> u64) -> Result<Option<Item>> {
        let picture = self.random.up_to(3) == 0;
        let (size, side) = if picture {
            let side = 64 << self.random.up_to(4);
            (u64::from(side * side * 4), side)
        } else {
            let base = 4096 << self.random.up_to(8);
            (u64::from(base + self.random.up_to(base / 4 - 1) * 4), 0)
        };
        if self.live.len() == MOST {
            return Ok(None);
        }
        let fails = self.victim == Some(self.count);
        let room = self.limit.saturating_sub(self.used().0);
        let (device, arena) = (&self.device, &mut self.arena);
        let (mut bytes, mut ticket) = (0, None);
        let mut find = |needs: &_| {
            let ps5_vulkan::Needs { size, .. } = *needs;
            bytes = size;
            if fails {
                return Err(Error::Vulkan {
                    call: "vkAllocateMemory",
                    result: vk::Result::ERROR_OUT_OF_DEVICE_MEMORY,
                });
            }
            let found = match arena {
                Some(arena) => arena.find(device, needs, room)?,
                None => None,
            };
            if found.is_none() && size > room {
                return Err(FULL);
            }
            Ok(found.map(|(block, place)| {
                ticket = Some(place);
                (block, place.start)
            }))
        };
        let start = now();
        // The arena gives a place again only after `Stress::work` dropped its
        // object, which happens when no frame uses it.
        let thing = unsafe {
            if picture {
                let info = ImageInfo {
                    format: vk::Format::R8G8B8A8_UNORM,
                    extent: vk::Extent2D {
                        width: side,
                        height: side,
                    },
                    levels: 1,
                    samples: vk::SampleCountFlags::TYPE_1,
                    usage: vk::ImageUsageFlags::TRANSFER_DST
                        | vk::ImageUsageFlags::TRANSFER_SRC
                        | vk::ImageUsageFlags::SAMPLED,
                    aspect: vk::ImageAspectFlags::COLOR,
                };
                Image::placed(device, &info, &mut find).map(Thing::Image)
            } else {
                let usage = vk::BufferUsageFlags::TRANSFER_DST
                    | vk::BufferUsageFlags::TRANSFER_SRC
                    | vk::BufferUsageFlags::STORAGE_BUFFER;
                Buffer::placed(device, size as usize, usage, Place::Device, &mut find)
                    .map(Thing::Buffer)
            }
        };
        let took = now().saturating_sub(start);
        let thing = match thing {
            Err(error) if error == FULL => return Ok(None),
            other => other?,
        };
        self.tally.making += took;
        self.tally.slowest = self.tally.slowest.max(took);
        self.tally.made += 1;
        self.count += 1;
        Ok(Some(Item {
            thing,
            ticket,
            bytes,
            // Every byte differs from that of the last objects.
            mark: self.count.wrapping_mul(0x9e37_79b1),
        }))
    }

    /// Free objects in a fixed, mixed order until `left` are there. Returns
    /// whether the GPU is done with all of them.
    fn shrink(&mut self, left: usize) -> bool {
        for _ in 0..AWAY.min(self.live.len().saturating_sub(left)) {
            let at = self.random.up_to(self.live.len() as u32 - 1) as usize;
            self.gone.push((self.frame, self.live.swap_remove(at)));
        }
        self.live.len() <= left && self.gone.is_empty()
    }

    /// Release what no frame uses anymore.
    fn sweep(&mut self, now: &dyn Fn() -> u64) {
        let frame = self.frame;
        for (_, item) in (self.gone).extract_if(.., |(at, _)| *at + SLOTS as u32 <= frame) {
            let start = now();
            drop(item.thing);
            if let (Some(arena), Some(ticket)) = (&mut self.arena, item.ticket) {
                arena.give(ticket);
            }
            self.tally.freeing += now().saturating_sub(start);
            self.tally.freed += 1;
        }
    }

    /// Create and free the objects of one frame. The frame before the last one
    /// must be complete.
    pub fn work(&mut self, now: &dyn Fn() -> u64) -> Result<()> {
        self.frame += 1;
        self.before = self.device.memory();
        self.sweep(now);
        self.fresh = self.live.len();
        let next = match PLAN[self.at] {
            Phase::Grow => self.grow(now)?,
            Phase::Look => {
                self.since == SLOTS as u32 && {
                    self.compare()?;
                    true
                }
            }
            Phase::Halve => {
                if self.since == 0 {
                    self.expected.clear();
                }
                let half = self.tally.live as usize / 2;
                self.shrink(half) && {
                    self.tally.half = self.used().0;
                    self.tally.largest = self.arena.as_ref().map_or(0, Arena::largest);
                    true
                }
            }
            Phase::Empty => {
                self.shrink(0) && {
                    self.tally.kept = self.used().0;
                    true
                }
            }
            Phase::Settle => {
                self.arena = None;
                self.tally.left = self.used().0;
                true
            }
            Phase::Done => return Ok(()),
        };
        self.held = self.used();
        self.before = self.device.memory();
        let tally = &mut self.tally;
        tally.peak = tally.peak.max(self.held.0);
        tally.allocations = tally.allocations.max(self.held.1);
        self.since += 1;
        if next {
            self.go(self.at + 1);
        }
        Ok(())
    }

    /// Create a batch. Returns whether the limit is reached.
    fn grow(&mut self, now: &dyn Fn() -> u64) -> Result<bool> {
        for _ in 0..BATCH {
            match self.make(now) {
                Ok(Some(item)) => self.live.push(item),
                Ok(None) => return Ok(true),
                // Only the simulated one is handled. It must leave nothing behind.
                Err(_) if self.victim == Some(self.count) => {
                    self.tally.failed = true;
                    self.go(EMPTY - 1);
                    return Ok(true);
                }
                Err(error) => return Err(error),
            }
            let bytes = self.live.iter().map(|item| item.bytes).sum();
            self.tally.live_bytes = self.tally.live_bytes.max(bytes);
            self.tally.live = self.tally.live.max(self.live.len() as u32);
        }
        Ok(false)
    }

    /// Count the ends that are not those of their object.
    fn compare(&mut self) -> Result<()> {
        let mut bytes = vec![0; self.expected.len() * 4];
        // The frame that wrote them is complete, and had a barrier for this.
        unsafe { self.ends.read(0, &mut bytes) }?;
        let words = bytes
            .as_chunks()
            .0
            .iter()
            .map(|word| u32::from_ne_bytes(*word));
        let wrong = words.zip(&self.expected).filter(|(a, b)| a != *b).count();
        self.tally.wrong += wrong as u32;
        self.tally.seen += self.expected.len() as u32;
        Ok(())
    }

    /// Fill the new objects, or read the ends of all.
    ///
    /// # Safety
    /// Right after [`Stress::work`], outside a render pass. The commands must run
    /// before those of the next call, and both on the only queue.
    pub unsafe fn record(&mut self, api: &ash::Device, commands: vk::CommandBuffer) {
        let written = Role {
            layout: vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            stages: vk::PipelineStageFlags::TRANSFER,
            access: vk::AccessFlags::TRANSFER_WRITE,
        };
        for item in self.live.get(self.fresh..).unwrap_or_default() {
            match &item.thing {
                Thing::Buffer(buffer) => unsafe {
                    api.cmd_fill_buffer(commands, buffer.raw(), 0, vk::WHOLE_SIZE, item.mark);
                },
                Thing::Image(image) => unsafe {
                    let color = vk::ClearColorValue {
                        float32: item.mark.to_ne_bytes().map(|byte| f32::from(byte) / 255.0),
                    };
                    image.change(api, commands, Role::NEW, written);
                    let all = [image.range()];
                    let (raw, layout) = (image.raw(), written.layout);
                    api.cmd_clear_color_image(commands, raw, layout, &color, &all);
                    image.change(api, commands, written, Role::COPY_SOURCE);
                },
            }
        }
        if PLAN[self.at] == Phase::Look && self.since == 0 && self.expected.is_empty() {
            unsafe { self.look(api, commands) };
        }
    }

    unsafe fn look(&mut self, api: &ash::Device, commands: vk::CommandBuffer) {
        let (copy, host) = (
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::HOST,
        );
        let none = vk::DependencyFlags::empty();
        let wait = |from, to| {
            [vk::MemoryBarrier::default()
                .src_access_mask(from)
                .dst_access_mask(to)]
        };
        let write = vk::AccessFlags::TRANSFER_WRITE;
        let filled = wait(write, vk::AccessFlags::TRANSFER_READ);
        let read = wait(write, vk::AccessFlags::HOST_READ);
        let ends = self.ends.raw();
        unsafe {
            api.cmd_pipeline_barrier(commands, copy, copy, none, &filled, &[], &[]);
            for (item, to) in self.live.iter().zip((0..).step_by(8)) {
                self.expected.extend([item.mark; 2]);
                match &item.thing {
                    Thing::Buffer(buffer) => {
                        let last = buffer.size() as u64 - 4;
                        let parts = [(0, to), (last, to + 4)].map(|(from, to)| vk::BufferCopy {
                            src_offset: from,
                            dst_offset: to,
                            size: 4,
                        });
                        api.cmd_copy_buffer(commands, buffer.raw(), ends, &parts);
                    }
                    Thing::Image(image) => {
                        let last = image.info().extent.width as i32 - 1;
                        let parts = [(0, to), (last, to + 4)].map(|(at, to)| {
                            vk::BufferImageCopy::default()
                                .buffer_offset(to)
                                .image_subresource(vk::ImageSubresourceLayers {
                                    aspect_mask: vk::ImageAspectFlags::COLOR,
                                    layer_count: 1,
                                    ..Default::default()
                                })
                                .image_offset(vk::Offset3D { x: at, y: at, z: 0 })
                                .image_extent(vk::Extent3D {
                                    width: 1,
                                    height: 1,
                                    depth: 1,
                                })
                        });
                        let layout = Role::COPY_SOURCE.layout;
                        api.cmd_copy_image_to_buffer(commands, image.raw(), layout, ends, &parts);
                    }
                }
            }
            api.cmd_pipeline_barrier(commands, copy, host, none, &read, &[], &[]);
        }
    }

    /// Where everything is, in rows of [`BLOCK`] bytes. Objects outside the
    /// blocks follow each other.
    fn map(&self) -> Vec<Mark> {
        let blocks = self.arena.as_ref().map_or(0, |a| a.reserved() / BLOCK);
        let mut next = blocks * BLOCK;
        let mut marks = Vec::with_capacity(self.live.len());
        for item in &self.live {
            let image = matches!(item.thing, Thing::Image(_));
            if let Some(ticket) = item.ticket {
                marks.push((ticket.block, ticket.start, item.bytes, image));
                continue;
            }
            // Go on in the next row.
            let mut size = item.bytes;
            while size > 0 {
                let start = next % BLOCK;
                let part = size.min(BLOCK - start);
                marks.push(((next / BLOCK) as usize, start, part, image));
                next += part;
                size -= part;
            }
        }
        marks
    }
}

struct MemoryStress {
    device: Device,
    page: Page,
    buttons: Buttons,
    run: Option<Stress>,
    /// What each way found, and where its objects were at the end of the first
    /// growth.
    found: [Option<Tally>; 2],
    maps: [Vec<Mark>; 2],
    fail: bool,
    /// Stop here to look at the holes.
    half: bool,
    asked: Option<Ask>,
}

impl MemoryStress {
    fn new(context: &Context<'_>) -> Result<Self> {
        let variant = context.variant.get();
        let sample = Self {
            device: context.device.clone(),
            page: Page::new(context)?,
            buttons: Buttons::new(0, LOADS.len(), !context.reference),
            run: None,
            found: [None; 2],
            maps: Default::default(),
            fail: variant == "fail",
            half: variant == "half",
            asked: (!context.live).then_some(Ask::Start),
        };
        sample.write();
        Ok(sample)
    }

    fn begin(&mut self, way: Way) -> Result<()> {
        let load = LOADS[self.buttons.load];
        self.run = Some(Stress::new(&self.device, way, load, self.fail)?);
        Ok(())
    }

    /// Whether the run waits with half of the objects.
    fn waits(&self) -> bool {
        let there = |run: &Stress| run.way == Way::Shared && run.at == HALVE + 1;
        self.half && self.run.as_ref().is_some_and(there)
    }

    fn write(&self) {
        let page = &self.page;
        let theme = page.theme();
        let load = LOADS[self.buttons.load] / MB;
        let state = match &self.run {
            Some(run) if self.waits() => format!("{}: waiting with half of them", run.way.title()),
            Some(run) => format!("{}: {}", run.way.title(), PLAN[run.at].title()),
            None if self.found[1].is_some() => String::from("Done"),
            None => String::from("Press Cross to start"),
        };
        page.open(ENTRY.title, &state);
        for (at, line) in [
            "Cross: start or cancel",
            &format!("Square: limit of {load} MB"),
            "Triangle: times",
        ]
        .into_iter()
        .enumerate()
        {
            page.word(
                line,
                1400.0,
                260.0 + 40.0 * at as f32,
                24.0,
                theme.text_muted,
            );
        }
        let now = |at: usize| match &self.run {
            Some(run) if run.way == Way::ALL[at] => Some(run.tally),
            _ => self.found[at],
        };
        let columns = [860.0, 1260.0];
        for (way, right) in Way::ALL.into_iter().zip(columns) {
            let width = 24.0;
            page.number(way.title(), right, 222.0, width - 4.0, theme.text_muted);
        }
        let mean = |total: u64, count: u32| milliseconds(total) * 1000.0 / f64::from(count.max(1));
        let megabytes = |bytes: u64| format!("{:.1} MB", bytes as f64 / MB as f64);
        type Show<'a> = &'a dyn Fn(&Tally) -> String;
        let rows: [(&str, Show<'_>); 11] = [
            ("Objects at once", &|t| format!("{}", t.live)),
            ("Their size", &|t| megabytes(t.live_bytes)),
            ("Memory taken for them", &|t| megabytes(t.peak)),
            ("Allocations", &|t| format!("{}", t.allocations)),
            ("Taken with half of them gone", &|t| megabytes(t.half)),
            ("Largest free place in the blocks", &|t| match t.largest {
                0 => String::from("-"),
                largest => megabytes(largest),
            }),
            ("Kept without objects", &|t| megabytes(t.kept)),
            ("Left at the end", &|t| format!("{} bytes", t.left)),
            ("Values of another object", &|t| {
                format!("{} of {}", t.wrong, t.seen)
            }),
            ("Create one: mean, slowest", &|t| {
                let slowest = mean(t.slowest, 1);
                format!("{:.1}, {slowest:.0} us", mean(t.making, t.made))
            }),
            ("Free one: mean", &|t| {
                format!("{:.1} us", mean(t.freeing, t.freed))
            }),
        ];
        let shown = if self.buttons.times { 11 } else { 9 };
        for (at, (name, show)) in rows.into_iter().enumerate().take(shown) {
            let y = 262.0 + 34.0 * at as f32;
            page.word(name, LEFT, y, 23.0, theme.text);
            for (way, right) in columns.into_iter().enumerate() {
                if let Some(tally) = now(way) {
                    let bad = (at == 7 && tally.left > 0) || (at == 8 && tally.wrong > 0);
                    let color = if bad { theme.danger } else { theme.text };
                    page.number(&show(&tally), right, y, 23.0, color);
                }
            }
        }
        for (at, side) in [LEFT, 980.0].into_iter().enumerate() {
            let note = match now(at) {
                Some(tally) if tally.failed => "memory ran out here on purpose, and all was freed",
                Some(tally) if tally.canceled => "canceled, and all was freed",
                _ => "",
            };
            let title = format!("{}  {note}", Way::ALL[at].title());
            page.word(&title, side, 680.0, 20.0, theme.text_muted);
            self.draw_map(at, side);
        }
        let kinds = [("buffers", BUFFERS), ("images", IMAGES)];
        for (at, (name, color)) in kinds.into_iter().enumerate() {
            let x = 1400.0 + 160.0 * at as f32;
            page.list
                .rounded_rect(Rect::new(x, 392.0, 18.0, 18.0), 4.0, color);
            page.word(name, x + 28.0, 409.0, 22.0, theme.text_muted);
        }
        let row = format!("Each row is {} MB", BLOCK / MB);
        page.word(&row, 1400.0, 450.0, 22.0, theme.text_muted);
    }

    /// The memory of one way: now, or when it was full.
    fn draw_map(&self, at: usize, left: f32) {
        const TALL: f32 = 24.0;
        let width = RIGHT - 980.0;
        let rows = (LOADS[self.buttons.load] / BLOCK) as usize;
        let area = |row: usize, start: f32, size: f32| {
            Rect::new(
                left + start * width,
                700.0 + row as f32 * TALL,
                size * width,
                TALL - 5.0,
            )
        };
        for row in 0..rows {
            let empty = Color::rgb(0xff_ff_ff, 0.06);
            self.page.list.rounded_rect(area(row, 0.0, 1.0), 3.0, empty);
        }
        let live = match &self.run {
            Some(run) if run.way == Way::ALL[at] => Some(run.map()),
            _ => None,
        };
        for &(row, start, size, image) in live.as_ref().unwrap_or(&self.maps[at]) {
            let part = |bytes: u64| bytes as f32 / BLOCK as f32;
            let mut mark = area(row, part(start), part(size));
            // A line between neighbors, while there is room for it.
            mark.w = (mark.w - 1.0).max(0.5);
            let color = if image { IMAGES } else { BUFFERS };
            self.page.list.rounded_rect(mark, 0.0, color);
        }
    }
}

const BUFFERS: Color = Color::rgb(0x4c_9a_ff, 0.95);
const IMAGES: Color = Color::rgb(0xff_b0_3a, 0.95);

impl Sample for MemoryStress {
    fn settings(&mut self, rows: &mut Rows) {
        let loads = LOADS.map(|bytes| format!("limit of {} MB", bytes / MB));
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
            Some(Ask::Start) => {
                self.found = [None; 2];
                self.maps = Default::default();
                self.begin(Way::Own)?;
            }
            Some(Ask::Cancel) => {
                if let Some(run) = &mut self.run {
                    run.cancel();
                }
            }
            Some(Ask::Load) => {
                self.found = [None; 2];
                self.maps = Default::default();
            }
            None => {}
        }
        if !self.waits()
            && let Some(run) = &mut self.run
        {
            let at = Way::ALL.iter().position(|way| *way == run.way).unwrap_or(0);
            run.work(&|| platform.now())?;
            if run.at == 1 {
                self.maps[at] = run.map();
            }
            if run.done() {
                let tally = run.tally;
                platform.log(format_args!("memory, {}: {tally:?}", run.way.title()));
                self.found[at] = Some(tally);
                self.run = None;
                if at == 0 && !tally.canceled {
                    self.begin(Way::Shared)?;
                }
            }
        }
        self.write();
        Ok(())
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe {
            if let Some(run) = &mut self.run {
                let (api, commands) = frame.raw();
                run.record(api, commands);
            }
            self.page.prepare(frame, slot)
        }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.page.draw(frame, slot) };
        Ok(())
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let names = [
            [
                "own_peak_bytes",
                "own_allocations",
                "own_left_bytes",
                "own_create_ns",
            ],
            [
                "shared_peak_bytes",
                "shared_allocations",
                "shared_left_bytes",
                "shared_create_ns",
            ],
        ];
        let mut all = Vec::new();
        for (names, tally) in names.into_iter().zip(self.found) {
            let Some(t) = tally else { continue };
            let mean = t.making / u64::from(t.made.max(1));
            all.extend(
                names
                    .into_iter()
                    .zip([t.peak, t.allocations.into(), t.left, mean]),
            );
        }
        all
    }
}

/// Run both ways without a screen, and once with a failure in the middle.
pub fn check(context: &Context<'_>) -> Result<()> {
    let start = context.device.memory();
    for (way, fail) in [
        (Way::Own, false),
        (Way::Shared, false),
        (Way::Own, true),
        (Way::Shared, true),
    ] {
        let mut run = Stress::new(context.device, way, LOADS[0], fail)?;
        let mut frames = 0;
        while !run.done() && frames < 2000 {
            run.work(&|| context.platform.now())?;
            // It waits for the GPU, so no frame is left.
            unsafe {
                context.device.run(crate::run::WAIT_NS, |api, commands| {
                    run.record(api, commands);
                })
            }?;
            frames += 1;
        }
        let t = run.tally;
        let kept = way == Way::Shared;
        let good = run.done()
            && (t.left, t.wrong, t.failed) == (0, 0, fail)
            && (t.kept > 0) == kept
            && (t.seen > 0) != fail
            && t.freed == t.made
            && t.peak <= LOADS[0]
            && (!kept || t.allocations < t.live);
        context.platform.log(format_args!("memory {way:?}: {t:?}"));
        if !good {
            return Err(crate::Error::Data("memory of the objects"));
        }
    }
    let end = context.device.memory();
    match (end.bytes, end.allocations) == (start.bytes, start.allocations) {
        true => Ok(()),
        false => Err(crate::Error::Data("memory is left")),
    }
}
