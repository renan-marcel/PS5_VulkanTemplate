// SPDX-License-Identifier: GPL-3.0-or-later
//! The same squares, with their values and textures given to the shaders in
//! different ways.
//!
//! There are two questions: how to give each draw 32 bytes, and how to choose
//! one of many textures. Both draw the same picture in all of their ways.
use super::{Entry, Group};
use crate::{
    Context, Error, Extras, Result, SLOTS, Sample,
    draw::{self, Look, Target},
    gpu::{self, shader},
    input::{Input, button},
    lab::{Ask, Buttons, LEFT, Page, Preview, RIGHT},
    metrics::{Pass, Summary, Timing, milliseconds},
    model::Picture,
    random::Random,
    window::{Corner, Rows},
};
use alloc::{boxed::Box, format, vec, vec::Vec};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, DescriptorSets, Device, Image, Pipeline,
    PipelineLayout, Place, Recording, Sampler, Slot, Stage,
    ash::{self, ext::descriptor_buffer, khr::push_descriptor},
    vk,
};

pub const ENTRY: Entry = Entry {
    name: "descriptorbenchmark",
    group: Group::Tests,
    title: "Descriptors",
    about: "Seven ways to give values to a draw, and four to choose its texture",
    needs: |_| true,
    whole_pad: false,
    frames: 60,
    controls: "Cross starts or cancels, Square changes how many draws, Triangle shows the times, Up \
               writes the descriptors once or in each frame",
    create: |context| Ok(Box::new(Lab::new(context)?)),
};

/// Writes the descriptors in each frame.
pub const VARIANTS: &[&str] = &["each"];

const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;
const DEPTH: vk::Format = vk::Format::D32_SFLOAT;
const SIZE: vk::Extent2D = vk::Extent2D {
    width: 1280,
    height: 720,
};
const LOADS: [usize; 3] = [2000, 8000, 20000];
const FRAMES: u32 = 48;
const SHORT: u32 = 4;
const WARM: u32 = 2;
/// Textures. The shader has the same number.
const TILES: usize = 64;
/// Bytes of an object.
const OWN: usize = 32;

const VERTEX: vk::ShaderStageFlags = vk::ShaderStageFlags::VERTEX;
const FRAGMENT: vk::ShaderStageFlags = vk::ShaderStageFlags::FRAGMENT;
const POINT: vk::PipelineBindPoint = vk::PipelineBindPoint::GRAPHICS;

type Object = [f32; 8];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A descriptor set for each object or texture.
    Sets,
    /// One set, with an offset for each object.
    Moved,
    /// The values are in the commands.
    Constants,
    /// One set with everything, and a number for each draw.
    Numbers,
    /// The descriptor is in the commands.
    Pushed,
    /// The address of the values.
    Address,
    /// Descriptors in a buffer, and an offset for each draw.
    Table,
    Heap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Way {
    title: &'static str,
    kind: Kind,
    /// Whether it chooses a texture, instead of values.
    tiles: bool,
}

const fn way(title: &'static str, kind: Kind, tiles: bool) -> Way {
    Way { title, kind, tiles }
}

/// The first one of each question is what the others are compared with.
const WAYS: [Way; 13] = [
    way("A set for each draw", Kind::Sets, false),
    way("One set, moved by an offset", Kind::Moved, false),
    way("Push constants", Kind::Constants, false),
    way("One buffer and a number", Kind::Numbers, false),
    way("Push descriptors", Kind::Pushed, false),
    way("Buffer addresses", Kind::Address, false),
    way("A descriptor buffer", Kind::Table, false),
    way("A descriptor heap", Kind::Heap, false),
    way("A set for each texture", Kind::Sets, true),
    way("One array and a number", Kind::Numbers, true),
    way("Push descriptors", Kind::Pushed, true),
    way("A descriptor buffer", Kind::Table, true),
    way("A descriptor heap", Kind::Heap, true),
];

/// Why a way cannot run.
fn missing(way: Way, extras: &Extras) -> Option<&'static str> {
    let has = |yes: bool, what| (!yes).then_some(what);
    match way.kind {
        Kind::Sets | Kind::Moved | Kind::Constants => None,
        Kind::Numbers if !way.tiles => None,
        Kind::Numbers => has(extras.indexing, "This GPU has no descriptor indexing"),
        Kind::Pushed => has(extras.pushed, "This GPU has no push descriptors"),
        Kind::Address => has(extras.address, "This GPU has no buffer addresses"),
        Kind::Table => has(extras.tables, "This GPU has no descriptor buffers"),
        Kind::Heap => Some("The Vulkan library here does not know it yet"),
    }
}

/// Cells of a grid for this many objects.
fn grid(count: usize) -> (usize, usize) {
    let wide = libm::ceilf(libm::sqrtf(count as f32 * 16.0 / 9.0)) as usize;
    (wide, count.div_ceil(wide))
}

/// A color that belongs to this number only, for the first 2^18.
pub(super) fn color(number: usize) -> [f32; 3] {
    // Neighbors differ in all channels, and no channel is dark.
    let spread = number.wrapping_mul(0x9E37) & 0x3_ffff;
    [0, 6, 12].map(|shift| ((spread >> shift & 63) * 3 + 64) as f32 / 255.0)
}

/// Squares that turn, each in a cell of its own.
fn objects(count: usize, time: f32, out: &mut Vec<Object>) {
    let (wide, high) = grid(count);
    let half = 0.33 * 2.0 / wide as f32;
    out.clear();
    out.extend((0..count).map(|at| {
        let x = ((at % wide) as f32 + 0.5) / wide as f32 * 2.0 - 1.0;
        let y = ((at / wide) as f32 + 0.5) / high as f32 * 2.0 - 1.0;
        let [r, g, b] = color(at);
        let turn = time + at as f32 * 0.05;
        [x, y, half, turn, r, g, b, (at % TILES) as f32]
    }));
}

/// The textures. Each has one color, and a mark that only the edges show.
struct Tiles {
    images: Vec<Image>,
    sampler: Sampler,
}

fn tile(number: usize) -> [f32; 3] {
    color(number * 131 + 7)
}

impl Tiles {
    fn new(context: &Context<'_>) -> Result<Self> {
        const SIDE: u32 = 16;
        let mut random = Random::seeded(7);
        let image = |number| {
            let own = tile(number).map(|c| (c * 255.0 + 0.5) as u8);
            let mut pixels = Vec::new();
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let from = |at: u32| at.abs_diff(SIDE / 2).max((at + 1).abs_diff(SIDE / 2));
                    let middle = from(x).max(from(y)) < 5;
                    let light = if middle {
                        1.0
                    } else {
                        0.7 + 0.3 * random.unit()
                    };
                    pixels.extend(own.map(|c| (f32::from(c) * light) as u8));
                    pixels.push(255);
                }
            }
            let picture = Picture {
                width: SIDE,
                height: SIDE,
                pixels,
            };
            gpu::texture(context, &picture, false)
        };
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        Ok(Self {
            images: (0..TILES).map(image).collect::<Result<_>>()?,
            sampler: gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?,
        })
    }

    fn binding(&self, at: usize) -> Binding<'_> {
        Binding::Texture(&self.images[at], &self.sampler)
    }

    fn info(&self, at: usize) -> vk::DescriptorImageInfo {
        vk::DescriptorImageInfo {
            sampler: self.sampler.raw(),
            image_view: self.images[at].view(),
            image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        }
    }
}

/// Descriptors that the program writes itself.
struct Table {
    api: descriptor_buffer::Device,
    /// From one set to the next, and from its start to the descriptor.
    step: usize,
    first: usize,
    /// Bytes of one descriptor.
    size: usize,
    buffers: Vec<Buffer>,
    /// Kept, so writing them needs no new memory.
    bytes: Vec<u8>,
}

impl Table {
    fn new(device: &Device, layout: &DescriptorLayout, tiles: bool, count: usize) -> Result<Self> {
        let mut limits = vk::PhysicalDeviceDescriptorBufferPropertiesEXT::default();
        let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut limits);
        device.more_properties(&mut all);
        let api = device.load(descriptor_buffer::Device::new);
        let bytes = unsafe { api.get_descriptor_set_layout_size(layout.raw()) };
        let first = unsafe { api.get_descriptor_set_layout_binding_offset(layout.raw(), 0) };
        let align = limits.descriptor_buffer_offset_alignment.max(1);
        let step = bytes.next_multiple_of(align) as usize;
        let usage = vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS
            | match tiles {
                true => {
                    vk::BufferUsageFlags::RESOURCE_DESCRIPTOR_BUFFER_EXT
                        | vk::BufferUsageFlags::SAMPLER_DESCRIPTOR_BUFFER_EXT
                }
                false => vk::BufferUsageFlags::RESOURCE_DESCRIPTOR_BUFFER_EXT,
            };
        let buffer = |_| Ok(Buffer::new(device, step * count, usage, Place::Host)?);
        Ok(Self {
            api,
            step,
            first: first as usize,
            size: match tiles {
                true => limits.combined_image_sampler_descriptor_size,
                false => limits.uniform_buffer_descriptor_size,
            },
            buffers: (0..SLOTS).map(buffer).collect::<Result<_>>()?,
            bytes: vec![0; step * count],
        })
    }

    fn usage(tiles: bool) -> vk::BufferUsageFlags {
        match tiles {
            true => {
                vk::BufferUsageFlags::RESOURCE_DESCRIPTOR_BUFFER_EXT
                    | vk::BufferUsageFlags::SAMPLER_DESCRIPTOR_BUFFER_EXT
            }
            false => vk::BufferUsageFlags::RESOURCE_DESCRIPTOR_BUFFER_EXT,
        }
    }

    /// Write one descriptor. [`Table::send`] gives them to the GPU.
    fn put(&mut self, at: usize, kind: vk::DescriptorType, data: vk::DescriptorDataEXT<'_>) {
        let info = vk::DescriptorGetInfoEXT::default().ty(kind).data(data);
        let start = at * self.step + self.first;
        let place = &mut self.bytes[start..start + self.size];
        unsafe { self.api.get_descriptor(&info, place) };
    }

    /// # Safety
    /// The GPU must have finished the last frame with this slot.
    unsafe fn send(&self, slot: usize) -> Result<()> {
        Ok(unsafe { self.buffers[slot].write(0, &self.bytes) }?)
    }
}

/// Everything that one way needs.
struct Kit {
    way: Way,
    layout: PipelineLayout,
    pipeline: Pipeline,
    /// The objects of each frame in flight, and the bytes from one to the next.
    data: Vec<Buffer>,
    step: usize,
    bytes: Vec<u8>,
    sets: Vec<DescriptorSets>,
    one: Vec<DescriptorSet>,
    table: Option<Table>,
    pushed: Option<push_descriptor::Device>,
    count: usize,
}

impl Kit {
    fn new(device: &Device, way: Way, count: usize, tiles: &Tiles) -> Result<Self> {
        let (kind, stage) = match (way.tiles, way.kind) {
            (true, _) => (vk::DescriptorType::COMBINED_IMAGE_SAMPLER, FRAGMENT),
            (_, Kind::Moved) => (vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC, VERTEX),
            (_, Kind::Numbers) => (vk::DescriptorType::STORAGE_BUFFER, VERTEX),
            _ => (vk::DescriptorType::UNIFORM_BUFFER, VERTEX),
        };
        let slot = Slot {
            count: match (way.tiles, way.kind) {
                (true, Kind::Numbers) => TILES as u32,
                _ => 1,
            },
            ..Slot::new(0, kind, stage)
        };
        type Flags = vk::DescriptorSetLayoutCreateFlags;
        let flags = match way.kind {
            Kind::Pushed => Flags::PUSH_DESCRIPTOR_KHR,
            Kind::Table => Flags::DESCRIPTOR_BUFFER_EXT,
            _ => Flags::empty(),
        };
        // `missing` said that the device has what the flags need.
        let slots = unsafe { DescriptorLayout::with_flags(device, &[slot], flags) }?;
        // Textures are compared with the values in the commands.
        let words = match way.kind {
            _ if way.tiles => OWN,
            Kind::Constants => OWN,
            Kind::Numbers => 4,
            Kind::Address => 8,
            _ => 0,
        };
        let range = [vk::PushConstantRange::default()
            .stage_flags(VERTEX)
            .size(words as u32)];
        let ranges = if words > 0 { &range[..] } else { &[] };
        let bound = !matches!(way.kind, Kind::Constants | Kind::Address);
        let sets = [&slots];
        let layout = PipelineLayout::new(device, if bound { &sets } else { &[] }, ranges)?;
        let vertex: &[u32] = match way.kind {
            _ if way.tiles => shader!("rust/descriptorbenchmark/push.vert.spv"),
            Kind::Constants => shader!("rust/descriptorbenchmark/push.vert.spv"),
            Kind::Numbers => shader!("rust/descriptorbenchmark/index.vert.spv"),
            Kind::Address => shader!("rust/descriptorbenchmark/address.vert.spv"),
            _ => shader!("rust/descriptorbenchmark/set.vert.spv"),
        };
        let fragment: &[u32] = match way.kind {
            _ if !way.tiles => shader!("rust/descriptorbenchmark/plain.frag.spv"),
            Kind::Numbers => shader!("rust/descriptorbenchmark/tiles.frag.spv"),
            _ => shader!("rust/descriptorbenchmark/tile.frag.spv"),
        };
        let look = Look {
            shaders: &[Stage::new(VERTEX, vertex), Stage::new(FRAGMENT, fragment)],
            hidden: false,
            hides: false,
            colors: &[COLOR],
            depth: DEPTH,
            flags: match way.kind {
                Kind::Table => vk::PipelineCreateFlags::DESCRIPTOR_BUFFER_EXT,
                _ => vk::PipelineCreateFlags::empty(),
            },
            ..Look::DEFAULT
        };
        // The shaders read what the layout has.
        let pipeline = unsafe { look.build(&layout) }?;

        let limits = device.properties().limits;
        let step = match way.kind {
            Kind::Numbers | Kind::Address => OWN,
            _ => OWN.next_multiple_of(limits.min_uniform_buffer_offset_alignment.max(1) as usize),
        };
        let held = !way.tiles && way.kind != Kind::Constants;
        let mut data = Vec::new();
        if held {
            let usage = match way.kind {
                Kind::Numbers => vk::BufferUsageFlags::STORAGE_BUFFER,
                Kind::Address => {
                    vk::BufferUsageFlags::STORAGE_BUFFER
                        | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS
                }
                Kind::Table => {
                    vk::BufferUsageFlags::UNIFORM_BUFFER
                        | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS
                }
                _ => vk::BufferUsageFlags::UNIFORM_BUFFER,
            };
            for _ in 0..SLOTS {
                data.push(Buffer::new(device, step * count, usage, Place::Host)?);
            }
        }
        let mut kit = Self {
            way,
            layout,
            pipeline,
            step,
            bytes: vec![0; if held { step * count } else { 0 }],
            sets: Vec::new(),
            one: Vec::new(),
            table: None,
            pushed: None,
            count,
            data,
        };
        for slot in 0..SLOTS {
            match (way.kind, way.tiles) {
                (Kind::Sets, false) => {
                    let part = |at| [kit.part(slot, at)];
                    let sets = DescriptorSets::new(&slots, count as u32, part)?;
                    kit.sets.push(sets);
                }
                (Kind::Sets, true) => {
                    let tile = |at| [tiles.binding(at)];
                    kit.sets
                        .push(DescriptorSets::new(&slots, TILES as u32, tile)?);
                }
                (Kind::Moved, _) => {
                    let whole = Binding::UniformMoved(&kit.data[slot], OWN as u64);
                    kit.one.push(DescriptorSet::new(&slots, &[whole])?);
                }
                (Kind::Numbers, false) => {
                    let whole = Binding::Storage(&kit.data[slot]);
                    kit.one.push(DescriptorSet::new(&slots, &[whole])?);
                }
                (Kind::Numbers, true) => {
                    let all: Vec<_> = tiles.images.iter().map(|i| (i, &tiles.sampler)).collect();
                    let all = [Binding::Textures(&all)];
                    kit.one.push(DescriptorSet::new(&slots, &all)?);
                }
                _ => {}
            }
        }
        if way.kind == Kind::Pushed {
            kit.pushed = Some(device.load(push_descriptor::Device::new));
        }
        if way.kind == Kind::Table {
            let sets = if way.tiles { TILES } else { count };
            kit.table = Some(Table::new(device, &slots, way.tiles, sets)?);
            for slot in 0..SLOTS {
                // Nothing uses them yet.
                unsafe { kit.describe(slot, tiles) }?;
            }
        }
        Ok(kit)
    }

    fn part(&self, slot: usize, at: usize) -> Binding<'_> {
        Binding::UniformPart(&self.data[slot], (at * self.step) as u64, OWN as u64)
    }

    /// Write all descriptors again. Only for ways with one for each draw or texture.
    ///
    /// # Safety
    /// The GPU must have finished the last frame with this slot.
    unsafe fn describe(&mut self, slot: usize, tiles: &Tiles) -> Result<()> {
        if self.way.kind == Kind::Sets {
            let mut sets = self.sets.remove(slot);
            let count = sets.raw().len();
            for at in 0..count {
                let one = match self.way.tiles {
                    true => tiles.binding(at),
                    false => self.part(slot, at),
                };
                sets.update(at, &[one])?;
            }
            self.sets.insert(slot, sets);
        }
        if let Some(table) = &mut self.table {
            if self.way.tiles {
                for at in 0..TILES {
                    let info = tiles.info(at);
                    let data = vk::DescriptorDataEXT {
                        p_combined_image_sampler: &info,
                    };
                    table.put(at, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, data);
                }
            } else {
                let start = self.data[slot].address()?;
                for at in 0..self.count {
                    let info = vk::DescriptorAddressInfoEXT::default()
                        .address(start + (at * self.step) as u64)
                        .range(OWN as u64);
                    let data = vk::DescriptorDataEXT {
                        p_uniform_buffer: &info,
                    };
                    table.put(at, vk::DescriptorType::UNIFORM_BUFFER, data);
                }
            }
            unsafe { table.send(slot) }?;
        }
        Ok(())
    }

    /// Give the objects to the GPU, if they are not in the commands.
    ///
    /// # Safety
    /// As for [`Kit::describe`].
    unsafe fn fill(&mut self, slot: usize, objects: &[Object]) -> Result<()> {
        if let Some(data) = self.data.get(slot) {
            for (to, object) in self.bytes.chunks_exact_mut(self.step).zip(objects) {
                to[..OWN].copy_from_slice(gpu::bytes(object));
            }
            unsafe { data.write(0, &self.bytes) }?;
        }
        Ok(())
    }

    /// Let the frame keep everything that [`Kit::record`] uses.
    fn keep(&self, frame: &mut Recording, slot: usize, tiles: &Tiles) {
        frame.keep(&self.layout);
        frame.keep(&self.pipeline);
        if let Some(data) = self.data.get(slot) {
            frame.keep(data);
        }
        if let Some(sets) = self.sets.get(slot) {
            frame.keep(sets);
        }
        if let Some(set) = self.one.get(slot) {
            frame.keep(set);
        }
        if let Some(table) = &self.table {
            frame.keep(&table.buffers[slot]);
        }
        // The other ways have sets, which keep the textures.
        if self.way.tiles && matches!(self.way.kind, Kind::Pushed | Kind::Table) {
            frame.keep(&tiles.sampler);
            for image in &tiles.images {
                frame.keep(image);
            }
        }
    }

    /// Draw every object with a draw of its own.
    ///
    /// # Safety
    /// `commands` must be in a pass with this file's formats, after
    /// [`Kit::fill`] for this slot. The kit must live until the GPU is done.
    unsafe fn record(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        slot: usize,
        objects: &[Object],
        tiles: &Tiles,
    ) -> Result<()> {
        let layout = self.layout.raw();
        let push = |bytes: &[u8]| unsafe {
            api.cmd_push_constants(commands, layout, VERTEX, 0, bytes);
        };
        let bind = |set, offsets: &[u32]| unsafe {
            api.cmd_bind_descriptor_sets(commands, POINT, layout, 0, &[set], offsets);
        };
        let draw = || unsafe { api.cmd_draw(commands, 6, 1, 0, 0) };
        unsafe {
            draw::view(api, commands, SIZE);
            api.cmd_bind_pipeline(commands, POINT, self.pipeline.raw());
        }
        let start = match self.way.kind {
            Kind::Address => self.data[slot].address()?,
            _ => 0,
        };
        if self.way.kind == Kind::Numbers {
            bind(self.one[slot].raw(), &[]);
        }
        if let Some(table) = &self.table {
            let info = vk::DescriptorBufferBindingInfoEXT::default()
                .address(table.buffers[slot].address()?)
                .usage(Table::usage(self.way.tiles) | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS);
            unsafe { table.api.cmd_bind_descriptor_buffers(commands, &[info]) };
        }
        for (at, object) in objects.iter().enumerate() {
            // Its set, descriptor or texture.
            let own = if self.way.tiles { at % TILES } else { at };
            if self.way.tiles {
                push(gpu::bytes(object));
            }
            match self.way.kind {
                Kind::Sets => bind(self.sets[slot].raw()[own], &[]),
                Kind::Moved => bind(self.one[slot].raw(), &[(at * self.step) as u32]),
                Kind::Constants => push(gpu::bytes(object)),
                Kind::Numbers if !self.way.tiles => push(gpu::bytes(&[at as u32])),
                Kind::Address => {
                    let address = start + (at * OWN) as u64;
                    push(gpu::bytes(&[address as u32, (address >> 32) as u32]));
                }
                Kind::Pushed => {
                    let write = vk::WriteDescriptorSet::default().dst_binding(0);
                    let pushed = self.pushed.as_ref();
                    let send = |write| {
                        if let Some(pushed) = pushed {
                            unsafe {
                                pushed.cmd_push_descriptor_set(
                                    commands,
                                    POINT,
                                    layout,
                                    0,
                                    &[write],
                                );
                            }
                        }
                    };
                    if self.way.tiles {
                        let info = [tiles.info(own)];
                        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
                        send(write.descriptor_type(kind).image_info(&info));
                    } else {
                        let info = [vk::DescriptorBufferInfo {
                            buffer: self.data[slot].raw(),
                            offset: (at * self.step) as u64,
                            range: OWN as u64,
                        }];
                        let kind = vk::DescriptorType::UNIFORM_BUFFER;
                        send(write.descriptor_type(kind).buffer_info(&info));
                    }
                }
                Kind::Table => {
                    if let Some(table) = &self.table {
                        let offset = [(own * table.step) as u64];
                        unsafe {
                            table.api.cmd_set_descriptor_buffer_offsets(
                                commands,
                                POINT,
                                layout,
                                0,
                                &[0],
                                &offset,
                            );
                        }
                    }
                }
                Kind::Numbers | Kind::Heap => {}
            }
            draw();
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Series {
    update: Vec<u64>,
    record: Vec<u64>,
    gpu: Vec<u64>,
}

/// Nanoseconds, and bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    create: u64,
    bytes: u64,
    update: u64,
    record: u64,
    gpu: u64,
}

#[derive(Clone, Copy)]
enum Found {
    Times(Tally),
    Missing(&'static str),
}

struct Lab {
    page: Page,
    device: Device,
    extras: Extras,
    tiles: Tiles,
    target: Target,
    show: Preview,
    objects: Vec<Object>,
    time: f32,
    buttons: Buttons,
    asked: Option<Ask>,
    /// Write the descriptors in each frame.
    again: bool,
    /// The way that is drawn, and its frames if it is measured.
    kit: Option<Kit>,
    run: Option<(usize, u32)>,
    length: u32,
    series: Series,
    tally: Tally,
    found: [Option<Found>; WAYS.len()],
    sent: [Option<usize>; SLOTS],
    clock: Option<fn() -> u64>,
}

impl Lab {
    fn new(context: &Context<'_>) -> Result<Self> {
        let target = Target::sized(context.device, SIZE, &[COLOR], Some(DEPTH))?;
        Ok(Self {
            page: Page::new(context)?,
            device: context.device.clone(),
            extras: context.extras,
            tiles: Tiles::new(context)?,
            show: Preview::new(context, &target.colors[0])?,
            target,
            objects: Vec::new(),
            time: 0.0,
            buttons: Buttons::new(0, LOADS.len(), !context.reference),
            asked: (!context.live).then_some(Ask::Start),
            again: context.variant.get() == "each",
            kit: None,
            run: None,
            length: if context.reference { SHORT } else { FRAMES },
            series: Series::default(),
            tally: Tally::default(),
            found: [None; WAYS.len()],
            sent: [None; SLOTS],
            clock: context.platform.clock(),
        })
    }

    fn count(&self) -> usize {
        LOADS[self.buttons.load]
    }

    fn now(&self) -> u64 {
        self.clock.map_or(0, |clock| clock())
    }

    /// Make what this way needs. The frames keep what they still use of the last one.
    fn prepare_way(&mut self, way: usize) -> Result<()> {
        self.kit = None;
        let before = self.device.memory().bytes;
        let start = self.now();
        let kit = Kit::new(&self.device, WAYS[way], self.count(), &self.tiles)?;
        self.tally = Tally {
            create: self.now().saturating_sub(start),
            bytes: self.device.memory().bytes.saturating_sub(before),
            ..Tally::default()
        };
        self.kit = Some(kit);
        Ok(())
    }

    /// Go on with the next way that this GPU has.
    fn next(&mut self, mut way: usize) -> Result<()> {
        self.series = Series::default();
        self.sent = [None; SLOTS];
        self.run = None;
        while let Some(own) = WAYS.get(way) {
            match missing(*own, &self.extras) {
                Some(why) => self.found[way] = Some(Found::Missing(why)),
                None => {
                    self.prepare_way(way)?;
                    self.run = Some((way, 0));
                    break;
                }
            }
            way += 1;
        }
        Ok(())
    }

    fn write(&self) {
        let page = &self.page;
        let theme = page.theme();
        let muted = theme.text_muted;
        let state = match self.run {
            Some((way, _)) => format!("Running: {}.", WAYS[way].title),
            None if self.found[0].is_some() => "Done.".into(),
            None => "Cross starts.".into(),
        };
        let often = if self.again { "in each frame" } else { "once" };
        let count = self.count();
        page.open(
            ENTRY.title,
            &format!("{count} draws in each frame. Descriptors are written {often}. {state}"),
        );
        let columns = [
            ("Create", 640.0),
            ("Memory, KB", 780.0),
            ("Write", 890.0),
            ("Record", 1000.0),
            ("GPU", 1090.0),
        ];
        let mut y = 230.0;
        for (at, way) in WAYS.into_iter().enumerate() {
            if at == 0 || WAYS[at - 1].tiles != way.tiles {
                y += if at == 0 { 0.0 } else { 36.0 };
                let title = match way.tiles {
                    true => "One of 64 textures for each draw",
                    false => "32 bytes for each draw",
                };
                page.word(title, LEFT, y, 24.0, theme.text);
                if self.buttons.times {
                    for (title, right) in columns {
                        page.number(title, right, y, 16.0, muted);
                    }
                }
                y += 38.0;
            }
            let running = self.run.is_some_and(|(way, _)| way == at);
            let bright = self.found[at].is_some() || running;
            let color = if bright { theme.text } else { muted };
            page.word(way.title, LEFT, y, 21.0, color);
            match self.found[at] {
                None => {}
                Some(Found::Missing(why)) => page.word(why, 440.0, y, 19.0, muted),
                Some(Found::Times(_)) if !self.buttons.times => {
                    page.word("done", 440.0, y, 19.0, muted);
                }
                Some(Found::Times(t)) => {
                    let cells = [
                        Some(format!("{:.2}", milliseconds(t.create))),
                        Some(format!("{}", t.bytes >> 10)),
                        Some(format!("{:.3}", milliseconds(t.update))),
                        Some(format!("{:.3}", milliseconds(t.record))),
                        // Nobody measured it, or this GPU has no clock.
                        (t.gpu > 0).then(|| format!("{:.2}", milliseconds(t.gpu))),
                    ];
                    for (cell, (_, right)) in cells.into_iter().zip(columns) {
                        if let Some(cell) = cell {
                            page.number(&cell, right, y, 19.0, theme.text);
                        }
                    }
                }
            }
            y += 38.0;
        }
        let notes = [
            "Milliseconds, the middle of all frames. Write is what the CPU does",
            "before the commands. The memory of the driver's sets is not known.",
        ];
        for (at, note) in notes.into_iter().enumerate() {
            page.word(note, LEFT, y + 30.0 + 26.0 * at as f32, 18.0, muted);
        }
    }

    unsafe fn paint(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        objects(self.count(), self.time, &mut self.objects);
        let start = self.now();
        if let Some(kit) = &mut self.kit {
            // The caller waited for the last frame with this slot.
            unsafe {
                kit.fill(slot, &self.objects)?;
                if self.again {
                    kit.describe(slot, &self.tiles)?;
                }
            }
        }
        let update = self.now().saturating_sub(start);
        unsafe { self.target.begin(frame) };
        let start = self.now();
        if let Some(kit) = &self.kit {
            let (api, commands) = frame.raw();
            // The frame keeps the kit, below.
            unsafe { kit.record(api, commands, slot, &self.objects, &self.tiles) }?;
        }
        let record = self.now().saturating_sub(start);
        if let Some(kit) = &self.kit {
            kit.keep(frame, slot, &self.tiles);
        }
        unsafe {
            self.target.end(frame);
            frame.mark();
        }
        if let Some((way, count)) = &mut self.run {
            let counts = *count >= WARM;
            self.sent[slot] = counts.then_some(*way);
            if counts {
                self.series.update.push(update);
                self.series.record.push(record);
            }
            *count += 1;
        }
        Ok(())
    }
}

impl Sample for Lab {
    fn settings(&mut self, rows: &mut Rows) {
        let loads = LOADS.map(|count| format!("{count} draws"));
        let ask = self.buttons.settings(rows, self.run.is_some(), &loads);
        self.asked = ask.or(self.asked.take());
        let mut again = self.again;
        if self.run.is_none() && rows.switch("Write in each frame", &mut again) {
            self.again = again;
            self.found = [None; WAYS.len()];
        }
    }

    fn corner(&self) -> Corner {
        Corner::BottomRight
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.time += seconds * 0.5;
        if let Some(ask) = self.buttons.step(input, self.run.is_some()) {
            self.asked = Some(ask);
        }
        if input.pressed(button::UP) && self.run.is_none() {
            self.again = !self.again;
            self.found = [None; WAYS.len()];
        }
    }

    fn background(&self) -> [f32; 4] {
        [0.027, 0.035, 0.063, 1.0]
    }

    /// Every frame is a part of the measurement.
    fn needs(&self) -> u32 {
        u32::MAX
    }

    fn passes(&self) -> Vec<Pass> {
        Vec::from([self.target.pass("draws")])
    }

    fn measured(&mut self, slot: usize, timing: &Timing) {
        // It may belong to a way that is over.
        if self.sent[slot].take() == self.run.map(|run| run.0)
            && self.run.is_some()
            && timing.gpu.is_some()
        {
            self.series.gpu.push(timing.passes[0]);
        }
    }

    fn work(&mut self, context: &Context<'_>) -> Result<()> {
        let platform = context.platform;
        match self.asked.take() {
            Some(Ask::Start) => {
                self.found = [None; WAYS.len()];
                self.next(0)?;
            }
            Some(Ask::Cancel) => self.run = None,
            Some(Ask::Load) => {
                self.found = [None; WAYS.len()];
                self.kit = None;
            }
            None => {}
        }
        if let Some((way, count)) = self.run
            && count >= self.length
        {
            let middle = |v: &[u64]| Summary::of(v.iter().copied()).map_or(0, |s| s.p50);
            let tally = Tally {
                update: middle(&self.series.update),
                record: middle(&self.series.record),
                gpu: middle(&self.series.gpu),
                ..self.tally
            };
            platform.log(format_args!("descriptors, {:?}: {tally:?}", WAYS[way]));
            self.found[way] = Some(Found::Times(tally));
            self.next(way + 1)?;
        }
        if self.kit.is_none() {
            self.prepare_way(0)?;
        }
        self.write();
        Ok(())
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe {
            self.paint(frame, slot)?;
            self.page.prepare(frame, slot)
        }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let left = 1150.0;
        let wide = RIGHT - left;
        let high = wide * SIZE.height as f32 / SIZE.width as f32;
        unsafe {
            self.page.draw(frame, slot);
            self.show.draw(frame, [left, 210.0, wide, high]);
        }
        Ok(())
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        const NAMES: [[&str; 3]; WAYS.len()] = [
            ["sets_write_ns", "sets_record_ns", "sets_gpu_ns"],
            ["moved_write_ns", "moved_record_ns", "moved_gpu_ns"],
            [
                "constants_write_ns",
                "constants_record_ns",
                "constants_gpu_ns",
            ],
            ["numbers_write_ns", "numbers_record_ns", "numbers_gpu_ns"],
            ["pushed_write_ns", "pushed_record_ns", "pushed_gpu_ns"],
            ["address_write_ns", "address_record_ns", "address_gpu_ns"],
            ["table_write_ns", "table_record_ns", "table_gpu_ns"],
            ["heap_write_ns", "heap_record_ns", "heap_gpu_ns"],
            [
                "tile_sets_write_ns",
                "tile_sets_record_ns",
                "tile_sets_gpu_ns",
            ],
            [
                "tile_array_write_ns",
                "tile_array_record_ns",
                "tile_array_gpu_ns",
            ],
            [
                "tile_pushed_write_ns",
                "tile_pushed_record_ns",
                "tile_pushed_gpu_ns",
            ],
            [
                "tile_table_write_ns",
                "tile_table_record_ns",
                "tile_table_gpu_ns",
            ],
            [
                "tile_heap_write_ns",
                "tile_heap_record_ns",
                "tile_heap_gpu_ns",
            ],
        ];
        let mut all = Vec::from([("draws", self.count() as u64)]);
        for (names, found) in NAMES.into_iter().zip(self.found) {
            if let Some(Found::Times(t)) = found {
                all.extend(names.into_iter().zip([t.update, t.record, t.gpu]));
            }
        }
        all
    }
}

/// Every way must draw what the first one of its question does, and each object
/// must have its own color or texture.
pub fn check(context: &Context<'_>) -> Result<()> {
    let device = context.device;
    let log = |line: core::fmt::Arguments<'_>| context.platform.log(line);
    let tiles = Tiles::new(context)?;
    let mut list = Vec::new();
    // One object first, and then thousands.
    for count in [1, 3000] {
        objects(count, 0.3, &mut list);
        let mut first = Vec::new();
        for way in WAYS {
            if way.kind == Kind::Sets {
                first.clear();
            }
            if let Some(why) = missing(way, &context.extras) {
                log(format_args!("descriptors, {way:?}: left out. {why}"));
                continue;
            }
            let mut kit = Kit::new(device, way, count, &tiles)?;
            // Written once at the start, and then written again.
            for (slot, again) in [(0, false), (1, false), (0, true)] {
                let mut recorded = Ok(());
                // `read_back` waits for the GPU.
                let picture = unsafe {
                    kit.fill(slot, &list)?;
                    if again {
                        kit.describe(slot, &tiles)?;
                    }
                    let flags = vk::RenderingFlags::empty();
                    draw::read_back(
                        device,
                        SIZE,
                        (COLOR, DEPTH),
                        flags,
                        None,
                        |api, commands| {
                            recorded = kit.record(api, commands, slot, &list, &tiles);
                        },
                    )
                }?;
                recorded?;
                if first.is_empty() {
                    colors(&picture, &list, way.tiles)?;
                    first = picture;
                } else if picture != first {
                    log(format_args!(
                        "descriptors, {way:?}, {count}: another picture"
                    ));
                    return Err(Error::Data("picture of the descriptors"));
                }
            }
        }
        log(format_args!(
            "descriptors, {count} draws: the same pictures"
        ));
    }
    Ok(())
}

/// Compare the middle of each object with its number.
fn colors(picture: &[u8], objects: &[Object], tiles: bool) -> Result<()> {
    for (at, object) in objects.iter().enumerate() {
        let pixel = |part: f32, size: u32| (((part + 1.0) / 2.0) * size as f32) as usize;
        let (x, y) = (pixel(object[0], SIZE.width), pixel(object[1], SIZE.height));
        let start = (y * SIZE.width as usize + x) * 4;
        let wanted = if tiles { tile(at % TILES) } else { color(at) };
        for (found, wanted) in picture[start..start + 3].iter().zip(wanted) {
            if (f32::from(*found) - wanted * 255.0).abs() > 1.01 {
                return Err(Error::Data("color of an object"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_object_has_its_color_and_cell() {
        let mut list = Vec::new();
        objects(20_000, 0.0, &mut list);
        let mut seen: Vec<_> = list
            .iter()
            .map(|o| [o[4], o[5], o[6]].map(|c| (c * 255.0 + 0.5) as u32))
            .collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 20_000);
        for object in &list {
            assert!(object[0].abs() < 1.0 && object[1].abs() < 1.0);
        }
        assert_eq!((grid(1), grid(16 * 9)), ((2, 1), (16, 9)));
    }

    #[test]
    fn textures_have_their_own_colors() {
        let mut seen: Vec<_> = (0..TILES).map(|at| tile(at).map(f32::to_bits)).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), TILES);
    }

    #[test]
    fn a_gpu_without_extras_leaves_ways_out() {
        let left = |extras: &Extras| {
            WAYS.iter()
                .filter(|w| missing(**w, extras).is_none())
                .count()
        };
        assert_eq!(left(&Extras::default()), 5);
        let all = Extras {
            indexing: true,
            pushed: true,
            address: true,
            tables: true,
            ..Extras::default()
        };
        // All but the two heaps.
        assert_eq!(left(&all), 11);
    }
}
