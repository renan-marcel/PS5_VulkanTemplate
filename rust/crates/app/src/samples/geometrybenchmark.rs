// SPDX-License-Identifier: GPL-3.0-or-later
//! The same field of domes, with its triangles made in different ways.
//!
//! With fixed work, every way draws all domes with the same triangles. When
//! something chooses, every way leaves out the same domes and gives the others
//! the same number of cells. Which triangles cut a cell may differ, but cells
//! are flat, so the picture does not.
use super::{Entry, Group, descriptorbenchmark::color};
use crate::{
    Context, Error, Result, SLOTS, Sample,
    camera::Camera,
    culling::{Culling, LODS, Object, View},
    draw::{self, Look, Records, Target},
    gpu::{self, shader},
    input::{Input, button},
    lab::{Ask, Buttons, LEFT, Page, Preview, RIGHT},
    metrics::{Pass, Summary, Timing, milliseconds},
    run::WAIT_NS,
    window::{Corner, Rows},
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::Vec3;
use ps5_vulkan::{
    Binding, Buffer, Counters, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Place,
    Recording, Slot, Stage,
    ash::{self, ext::mesh_shader},
    vk,
};

pub const ENTRY: Entry = Entry {
    name: "geometrybenchmark",
    group: Group::Tests,
    title: "Geometry",
    about: "The same triangles from vertex, mesh, tessellation and geometry shaders",
    needs: |_| true,
    whole_pad: false,
    frames: 60,
    controls: "Cross starts or cancels, Square changes how many domes, Triangle shows the times, \
               left stick turns, right stick zooms, Circle resets the camera",
    create: |context| Ok(Box::new(Lab::new(context)?)),
};

/// Starts with more domes.
pub const VARIANTS: &[&str] = &["many"];

const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;
const DEPTH: vk::Format = vk::Format::D32_SFLOAT;
const SIZE: vk::Extent2D = vk::Extent2D {
    width: 1280,
    height: 720,
};
const LOADS: [usize; 3] = [400, 4096, 16384];
const FRAMES: u32 = 48;
const SHORT: u32 = 5;
/// Frames that count triangles, and give no times.
const WARM: u32 = 2;
/// Cells along each side of a dome, for each level. The shaders have the same.
const CELLS: [u32; LODS] = [8, 6, 4, 2, 1];
/// Domes of a task group.
const GROUP: u32 = 32;
/// From one dome to the next, in radii.
const STEP: f32 = 1.3;

const VERTEX: vk::ShaderStageFlags = vk::ShaderStageFlags::VERTEX;
const FRAGMENT: vk::ShaderStageFlags = vk::ShaderStageFlags::FRAGMENT;
const POINT: vk::PipelineBindPoint = vk::PipelineBindPoint::GRAPHICS;
type Counted = vk::QueryPipelineStatisticFlags;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A draw for each dome.
    Draws,
    /// One draw with a copy for each dome. If it adapts, the CPU chooses.
    Copies,
    /// One call, with a draw for each dome in a buffer.
    Buffer,
    /// A compute shader chooses.
    Compute,
    /// Task and mesh shaders.
    Tasks,
    /// Tessellation of one patch for each dome.
    Patches,
    /// A geometry shader makes a dome from a point.
    Points,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Way {
    title: &'static str,
    kind: Kind,
    /// Leaves out what the camera does not see, and uses fewer cells far away.
    adapts: bool,
}

const fn way(title: &'static str, kind: Kind, adapts: bool) -> Way {
    Way {
        title,
        kind,
        adapts,
    }
}

/// The first one of each part is what the others are compared with.
const WAYS: [Way; 11] = [
    way("A draw for each", Kind::Draws, false),
    way("One draw with copies", Kind::Copies, false),
    way("Draws from a buffer", Kind::Buffer, false),
    way("Mesh shaders", Kind::Tasks, false),
    way("Tessellation", Kind::Patches, false),
    way("Geometry shader", Kind::Points, false),
    way("The CPU", Kind::Copies, true),
    way("A compute shader", Kind::Compute, true),
    way("Task shaders", Kind::Tasks, true),
    way("Tessellation", Kind::Patches, true),
    way("Geometry shader", Kind::Points, true),
];

/// Why a way cannot run.
fn missing(way: Way, context: &Context<'_>) -> Option<&'static str> {
    let has = |yes: bool, what| (!yes).then_some(what);
    let features = &context.features;
    let limits = context.device.properties().limits;
    match way.kind {
        Kind::Draws | Kind::Copies | Kind::Compute => None,
        Kind::Buffer => has(
            features.multi_draw_indirect == vk::TRUE
                && features.draw_indirect_first_instance == vk::TRUE
                && limits.max_draw_indirect_count as usize >= LOADS[LOADS.len() - 1],
            "This GPU has no such draws",
        ),
        Kind::Tasks => has(context.extras.mesh, "This GPU has no mesh shaders"),
        Kind::Patches => has(
            features.tessellation_shader == vk::TRUE,
            "This GPU has no tessellation",
        ),
        Kind::Points => has(
            features.geometry_shader == vk::TRUE,
            "This GPU has no geometry shaders",
        ),
    }
}

/// The domes on a square, each with its own color.
fn domes(count: usize) -> Vec<Object> {
    let side = libm::ceilf(libm::sqrtf(count as f32)) as usize;
    let middle = (side as f32 - 1.0) / 2.0;
    (0..count)
        .map(|at| {
            let x = ((at % side) as f32 - middle) * STEP;
            let z = ((at / side) as f32 - middle) * STEP;
            let [r, g, b] = color(at);
            [x, 0.0, z, 1.0, r, g, b, 1.0]
        })
        .collect()
}

/// How far the camera is from the middle.
fn away(count: usize) -> f32 {
    0.55 * STEP * libm::sqrtf(count as f32).max(2.0)
}

fn camera(count: usize) -> Camera {
    let away = away(count);
    Camera {
        position: Vec3::new(0.0, 0.0, -away),
        rotation: Vec3::new(-40.0, 25.0, 0.0),
        near: away * 0.05,
        far: away * 6.0,
        flip: true,
        ..Camera::ORBIT
    }
}

fn view(camera: &Camera, count: usize) -> View {
    let aspect = SIZE.width as f32 / SIZE.height as f32;
    let limits = [0.7, 0.9, 1.15, 1.5].map(|part| part * away(count));
    View::new(camera, aspect, limits, count as u32)
}

/// What a way should draw, worked out by the CPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Plan {
    draws: u32,
    domes: u32,
    triangles: u32,
}

fn plan(way: Way, view: &View, domes: &[Object]) -> Plan {
    let mut levels = [0; LODS];
    match way.adapts {
        true => levels = sort(view, domes).map(|list| list.len() as u32),
        false => levels[0] = domes.len() as u32,
    }
    let used = levels.iter().filter(|&&count| count > 0).count() as u32;
    Plan {
        draws: match way.kind {
            Kind::Draws | Kind::Buffer => domes.len() as u32,
            Kind::Copies if way.adapts => used,
            Kind::Compute => LODS as u32,
            _ => 1,
        },
        domes: levels.iter().sum(),
        triangles: levels.iter().zip(CELLS).map(|(n, c)| n * c * c * 2).sum(),
    }
}

/// The numbers of the domes of each level.
fn sort(view: &View, domes: &[Object]) -> [Vec<u32>; LODS] {
    let mut out = [const { Vec::new() }; LODS];
    for (at, dome) in domes.iter().enumerate() {
        let ball = glam::Vec4::new(dome[0], dome[1], dome[2], dome[3]);
        if let Some(level) = view.choose(ball) {
            out[level].push(at as u32);
        }
    }
    out
}

/// The indices of all levels, and the first one and the number of each.
fn indices() -> (Vec<u32>, [[u32; 2]; LODS]) {
    let mut out = Vec::new();
    let levels = core::array::from_fn(|level| {
        let first = out.len() as u32;
        for y in 0..CELLS[level] {
            for x in 0..CELLS[level] {
                let corner = |x: u32, y: u32| (level as u32) << 8 | y << 4 | x;
                let (a, b) = (corner(x, y), corner(x + 1, y));
                let (c, d) = (corner(x, y + 1), corner(x + 1, y + 1));
                out.extend([a, b, c, c, b, d]);
            }
        }
        [first, out.len() as u32 - first]
    });
    (out, levels)
}

/// What does not change with the number of domes.
struct Tools {
    slots: DescriptorLayout,
    layout: PipelineLayout,
    pipelines: Vec<core::result::Result<Pipeline, &'static str>>,
    mesh: Option<mesh_shader::Device>,
    indices: Buffer,
    levels: [[u32; 2]; LODS],
}

impl Tools {
    fn new(context: &Context<'_>) -> Result<Self> {
        let device = context.device;
        type On = vk::ShaderStageFlags;
        let mut stages = VERTEX;
        if context.extras.mesh {
            stages |= On::TASK_EXT | On::MESH_EXT;
        }
        if context.features.tessellation_shader == vk::TRUE {
            stages |= On::TESSELLATION_CONTROL | On::TESSELLATION_EVALUATION;
        }
        if context.features.geometry_shader == vk::TRUE {
            stages |= On::GEOMETRY;
        }
        let slots = [
            Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, stages),
            Slot::new(1, vk::DescriptorType::STORAGE_BUFFER, stages),
        ];
        let slots = DescriptorLayout::new(device, &slots)?;
        let layout = PipelineLayout::new(device, &[&slots], &[])?;
        let build = |way: Way| -> Result<_> {
            if let Some(why) = missing(way, context) {
                return Ok(Err(why));
            }
            let adapts = [u32::from(way.adapts)];
            let own = |stage, code| Stage {
                constants: &adapts,
                ..Stage::new(stage, code)
            };
            let point = Stage::new(VERTEX, shader!("rust/geometrybenchmark/point.vert.spv"));
            let paint = Stage::new(FRAGMENT, shader!("rust/geometrybenchmark/dome.frag.spv"));
            let shaders = match way.kind {
                Kind::Tasks => Vec::from([
                    own(
                        On::TASK_EXT,
                        shader!("rust/geometrybenchmark/dome.task.spv"),
                    ),
                    Stage::new(
                        On::MESH_EXT,
                        shader!("rust/geometrybenchmark/dome.mesh.spv"),
                    ),
                    paint,
                ]),
                Kind::Patches => Vec::from([
                    point,
                    own(
                        On::TESSELLATION_CONTROL,
                        shader!("rust/geometrybenchmark/dome.tesc.spv"),
                    ),
                    Stage::new(
                        On::TESSELLATION_EVALUATION,
                        shader!("rust/geometrybenchmark/dome.tese.spv"),
                    ),
                    paint,
                ]),
                Kind::Points => Vec::from([
                    point,
                    own(
                        On::GEOMETRY,
                        shader!("rust/geometrybenchmark/dome.geom.spv"),
                    ),
                    paint,
                ]),
                _ => Vec::from([
                    Stage::new(VERTEX, shader!("rust/geometrybenchmark/dome.vert.spv")),
                    paint,
                ]),
            };
            let numbers = Records {
                bytes: 4,
                per_copy: true,
                fields: &[(vk::Format::R32_UINT, 0)],
            };
            let made = matches!(way.kind, Kind::Tasks | Kind::Patches | Kind::Points);
            let look = Look {
                shaders: &shaders,
                records: (!made).then_some(numbers),
                shape: match way.kind {
                    Kind::Patches => vk::PrimitiveTopology::PATCH_LIST,
                    Kind::Points => vk::PrimitiveTopology::POINT_LIST,
                    _ => vk::PrimitiveTopology::TRIANGLE_LIST,
                },
                points: u32::from(way.kind == Kind::Patches),
                colors: &[COLOR],
                depth: DEPTH,
                ..Look::DEFAULT
            };
            // All of them read this set.
            Ok(Ok(unsafe { look.build(&layout) }?))
        };
        let pipelines = WAYS.into_iter().map(build).collect::<Result<_>>()?;
        let (list, levels) = indices();
        let usage = vk::BufferUsageFlags::INDEX_BUFFER;
        Ok(Self {
            pipelines,
            mesh: (context.extras.mesh).then(|| device.load(mesh_shader::Device::new)),
            indices: gpu::buffer(context, gpu::bytes(&list), usage)?,
            levels,
            slots,
            layout,
        })
    }
}

/// The domes, and what the frames need to draw them.
struct Field {
    domes: Vec<Object>,
    views: Vec<(Buffer, DescriptorSet)>,
    /// The number of each dome, in order.
    numbers: Buffer,
    /// A draw for each dome.
    draws: Buffer,
    culling: Culling,
    /// What the CPU chose, for each slot.
    chosen: Vec<(Buffer, [u32; LODS])>,
}

impl Field {
    fn new(context: &Context<'_>, tools: &Tools, count: usize) -> Result<Self> {
        let device = context.device;
        type Use = vk::BufferUsageFlags;
        let domes = domes(count);
        let objects = gpu::buffer(context, gpu::bytes(&domes), Use::STORAGE_BUFFER)?;
        let numbers: Vec<_> = (0..count as u32).collect();
        let [first, indices] = tools.levels[0];
        let draws: Vec<_> = (numbers.iter())
            .flat_map(|&at| [indices, 1, first, 0, at])
            .collect();
        let mut views = Vec::new();
        for view in gpu::uniforms(context, 52 * 4)? {
            let bindings = [Binding::Uniform(&view), Binding::Storage(&objects)];
            let set = DescriptorSet::new(&tools.slots, &bindings)?;
            views.push((view, set));
        }
        let own = |_| -> Result<_> {
            let buffer = Buffer::new(device, count * 4, Use::VERTEX_BUFFER, Place::Host)?;
            Ok((buffer, [0; LODS]))
        };
        let room = count as u32;
        Ok(Self {
            culling: Culling::new(context, &objects, tools.levels, room, Place::Device, None)?,
            numbers: gpu::buffer(context, gpu::bytes(&numbers), Use::VERTEX_BUFFER)?,
            draws: gpu::buffer(context, gpu::bytes(&draws), Use::INDIRECT_BUFFER)?,
            chosen: (0..SLOTS).map(own).collect::<Result<_>>()?,
            views,
            domes,
        })
    }

    /// Give the view to the shaders, and choose if the CPU does it.
    ///
    /// # Safety
    /// The GPU must have finished the last frame with this slot.
    unsafe fn fill(&mut self, slot: usize, way: Way, view: &View) -> Result<()> {
        unsafe { self.views[slot].0.write(0, gpu::bytes(&view.words(0))) }?;
        if way.adapts && way.kind == Kind::Copies {
            let levels = sort(view, &self.domes);
            let (buffer, counts) = &mut self.chosen[slot];
            *counts = core::array::from_fn(|level| levels[level].len() as u32);
            let all = levels.concat();
            if !all.is_empty() {
                unsafe { buffer.write(0, gpu::bytes(&all)) }?;
            }
        }
        Ok(())
    }

    fn keep(&self, frame: &mut Recording, tools: &Tools, slot: usize, way: usize) {
        for buffer in [
            &self.numbers,
            &self.draws,
            &self.chosen[slot].0,
            &tools.indices,
        ] {
            frame.keep(buffer);
        }
        frame.keep(&self.views[slot].1);
        frame.keep(&tools.layout);
        if let Ok(pipeline) = &tools.pipelines[way] {
            frame.keep(pipeline);
        }
    }

    /// Draw the field into an open pass.
    ///
    /// # Safety
    /// `commands` must be in a pass with this file's formats, after
    /// [`Field::fill`] for this slot, and after the culling if that chooses.
    /// Everything must live until the GPU is done.
    unsafe fn record(
        &self,
        tools: &Tools,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        slot: usize,
        at: usize,
    ) {
        let (way, Ok(pipeline)) = (WAYS[at], &tools.pipelines[at]) else {
            return;
        };
        let count = self.domes.len() as u32;
        let [first, indices] = tools.levels[0];
        unsafe {
            draw::view(api, commands, SIZE);
            api.cmd_bind_pipeline(commands, POINT, pipeline.raw());
            let sets = [self.views[slot].1.raw()];
            api.cmd_bind_descriptor_sets(commands, POINT, tools.layout.raw(), 0, &sets, &[]);
            let kind = vk::IndexType::UINT32;
            api.cmd_bind_index_buffer(commands, tools.indices.raw(), 0, kind);
            let numbers = |buffer: &Buffer| {
                api.cmd_bind_vertex_buffers(commands, 0, &[buffer.raw()], &[0]);
            };
            match way.kind {
                Kind::Draws => {
                    numbers(&self.numbers);
                    for own in 0..count {
                        api.cmd_draw_indexed(commands, indices, 1, first, 0, own);
                    }
                }
                Kind::Copies if way.adapts => {
                    let (buffer, counts) = &self.chosen[slot];
                    numbers(buffer);
                    let mut start = 0;
                    for ([first, indices], &copies) in tools.levels.into_iter().zip(counts) {
                        if copies > 0 {
                            api.cmd_draw_indexed(commands, indices, copies, first, 0, start);
                        }
                        start += copies;
                    }
                }
                Kind::Copies => {
                    numbers(&self.numbers);
                    api.cmd_draw_indexed(commands, indices, count, first, 0, 0);
                }
                Kind::Buffer => {
                    numbers(&self.numbers);
                    let stride = size_of::<vk::DrawIndexedIndirectCommand>() as u32;
                    api.cmd_draw_indexed_indirect(commands, self.draws.raw(), 0, count, stride);
                }
                Kind::Compute => {
                    for level in 0..LODS {
                        self.culling.draw_at(api, commands, slot, level, 0);
                    }
                }
                Kind::Tasks => {
                    if let Some(mesh) = &tools.mesh {
                        mesh.cmd_draw_mesh_tasks(commands, count.div_ceil(GROUP), 1, 1);
                    }
                }
                Kind::Patches | Kind::Points => api.cmd_draw(commands, count, 1, 0, 0),
            }
        }
    }
}

#[derive(Clone, Default)]
struct Series {
    cpu: Vec<u64>,
    choose: Vec<u64>,
    draw: Vec<u64>,
}

/// Nanoseconds, and what the GPU counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    plan: Plan,
    counted: Option<u64>,
    cpu: u64,
    choose: u64,
    draw: u64,
}

#[derive(Clone, Copy)]
enum Found {
    Times(Tally),
    Missing(&'static str),
}

struct Lab {
    page: Page,
    tools: Tools,
    /// One for each load.
    fields: Vec<Field>,
    target: Target,
    show: Preview,
    camera: Camera,
    buttons: Buttons,
    asked: Option<Ask>,
    /// The way in the picture.
    shown: usize,
    run: Option<(usize, u32)>,
    length: u32,
    series: Series,
    counters: Vec<Counters>,
    /// Slots whose last frame counted for the way that runs.
    counting: [bool; SLOTS],
    counted: Option<u64>,
    found: [Option<Found>; WAYS.len()],
    sent: [Option<usize>; SLOTS],
    clock: Option<fn() -> u64>,
}

impl Lab {
    fn new(context: &Context<'_>) -> Result<Self> {
        let target = Target::sized(context.device, SIZE, &[COLOR], Some(DEPTH))?;
        let tools = Tools::new(context)?;
        let load = usize::from(context.variant.get() == "many");
        Ok(Self {
            page: Page::new(context)?,
            fields: (LOADS.iter())
                .map(|&count| Field::new(context, &tools, count))
                .collect::<Result<_>>()?,
            tools,
            show: Preview::new(context, &target.colors[0])?,
            target,
            camera: camera(LOADS[load]),
            buttons: Buttons::new(load, LOADS.len(), !context.reference),
            asked: (!context.live).then_some(Ask::Start),
            shown: 0,
            run: None,
            length: if context.reference { SHORT } else { FRAMES },
            series: Series::default(),
            counters: counters(context)?,
            counting: [false; SLOTS],
            counted: None,
            found: [None; WAYS.len()],
            sent: [None; SLOTS],
            clock: context.platform.clock(),
        })
    }

    fn field(&self) -> &Field {
        &self.fields[self.buttons.load]
    }

    fn view(&self) -> View {
        view(&self.camera, self.field().domes.len())
    }

    fn now(&self) -> u64 {
        self.clock.map_or(0, |clock| clock())
    }

    /// Go on with the next way that this GPU has.
    fn next(&mut self, mut way: usize) {
        self.series = Series::default();
        self.sent = [None; SLOTS];
        self.counting = [false; SLOTS];
        self.counted = None;
        self.run = None;
        while let Some(pipeline) = self.tools.pipelines.get(way) {
            if let Err(why) = pipeline {
                self.found[way] = Some(Found::Missing(why));
                way += 1;
                continue;
            }
            self.shown = way;
            self.run = Some((way, 0));
            break;
        }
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
        let count = self.field().domes.len();
        page.open(ENTRY.title, &format!("{count} domes. {state}"));
        let columns = [
            ("Draws", 470.0, false),
            ("Domes", 565.0, false),
            ("Triangles", 685.0, false),
            ("Counted", 800.0, true),
            ("CPU", 890.0, true),
            ("Choose", 985.0, true),
            ("Draw", 1080.0, true),
        ];
        let mut y = 230.0;
        for (at, way) in WAYS.into_iter().enumerate() {
            if at == 0 || WAYS[at - 1].adapts != way.adapts {
                y += if at == 0 { 0.0 } else { 36.0 };
                let title = match way.adapts {
                    true => "Who chooses",
                    false => "Fixed work",
                };
                page.word(title, LEFT, y, 24.0, theme.text);
                for (title, right, own) in columns {
                    if self.buttons.times || !own {
                        page.number(title, right, y, 16.0, muted);
                    }
                }
                y += 38.0;
            }
            let running = self.run.is_some_and(|(way, _)| way == at);
            let bright = self.found[at].is_some() || running;
            page.word(
                way.title,
                LEFT,
                y,
                21.0,
                if bright { theme.text } else { muted },
            );
            match self.found[at] {
                None => {}
                Some(Found::Missing(why)) => page.word(why, 420.0, y, 19.0, muted),
                Some(Found::Times(t)) => {
                    // Nobody measured it, or this GPU cannot.
                    let time = |ns: u64| (ns > 0).then(|| format!("{:.2}", milliseconds(ns)));
                    let cells = [
                        Some(format!("{}", t.plan.draws)),
                        Some(format!("{}", t.plan.domes)),
                        Some(format!("{}", t.plan.triangles)),
                        (t.counted.filter(|&count| count > 0)).map(|count| format!("{count}")),
                        Some(format!("{:.3}", milliseconds(t.cpu))),
                        (way.kind == Kind::Compute)
                            .then(|| time(t.choose))
                            .flatten(),
                        time(t.draw),
                    ];
                    for (cell, (_, right, own)) in cells.into_iter().zip(columns) {
                        if let Some(cell) = cell.filter(|_| self.buttons.times || !own) {
                            page.number(&cell, right, y, 19.0, theme.text);
                        }
                    }
                }
            }
            y += 38.0;
        }
        let notes = [
            "Draws, domes and triangles are calculated. Counted is what the GPU says that it had to clip,",
            "if it can. Times are milliseconds. Only the compute shader chooses before the draws.",
        ];
        for (at, note) in notes.into_iter().enumerate() {
            page.word(note, LEFT, y + 30.0 + 26.0 * at as f32, 18.0, muted);
        }
    }

    unsafe fn paint(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // The caller waited for the last frame with this slot.
        if core::mem::take(&mut self.counting[slot]) {
            self.counted = unsafe { self.counters[slot].read() }?.first().copied();
        }
        let (view, at) = (self.view(), self.shown);
        let counts = self.run.is_some_and(|(_, count)| count < WARM);
        let counter = self.counters.get(slot).filter(|_| counts);
        let start = self.now();
        unsafe { self.fields[self.buttons.load].fill(slot, WAYS[at], &view) }?;
        let mut cpu = self.now().saturating_sub(start);
        unsafe {
            if WAYS[at].kind == Kind::Compute {
                self.field().culling.run(frame, slot, &view)?;
            }
            frame.mark();
            if let Some(counter) = counter {
                frame.keep(counter);
                let (api, commands) = frame.raw();
                counter.begin(api, commands);
            }
            self.target.begin(frame);
            let start = self.now();
            let (api, commands) = frame.raw();
            self.field().record(&self.tools, api, commands, slot, at);
            cpu += self.now().saturating_sub(start);
            self.field().keep(frame, &self.tools, slot, at);
            self.target.end(frame);
            if let Some(counter) = counter {
                let (api, commands) = frame.raw();
                counter.end(api, commands);
            }
            frame.mark();
        }
        self.counting[slot] = counter.is_some();
        if let Some((way, count)) = &mut self.run {
            let timed = *count >= WARM;
            self.sent[slot] = timed.then_some(*way);
            if timed {
                self.series.cpu.push(cpu);
            }
            *count += 1;
        }
        Ok(())
    }
}

/// One for each slot, or none if the GPU cannot count.
fn counters(context: &Context<'_>) -> Result<Vec<Counters>> {
    if context.features.pipeline_statistics_query != vk::TRUE {
        return Ok(Vec::new());
    }
    // Mesh shaders forbid the counters of the other stages.
    let what = Counted::CLIPPING_INVOCATIONS | Counted::FRAGMENT_SHADER_INVOCATIONS;
    (0..SLOTS)
        .map(|_| Ok(unsafe { Counters::new(context.device, what) }?))
        .collect()
}

impl Sample for Lab {
    fn settings(&mut self, rows: &mut Rows) {
        let loads = LOADS.map(|count| format!("{count} domes"));
        let ask = self.buttons.settings(rows, self.run.is_some(), &loads);
        self.asked = ask.or(self.asked.take());
    }

    fn corner(&self) -> Corner {
        Corner::BottomRight
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if let Some(ask) = self.buttons.step(input, self.run.is_some()) {
            self.asked = Some(ask);
        }
        // All ways must see the same.
        if self.run.is_none() {
            if input.pressed(button::CIRCLE) {
                self.camera = camera(self.field().domes.len());
            }
            self.camera.step(input, seconds);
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
        Vec::from([
            self.field().culling.pass("choose"),
            self.target.pass("draws"),
        ])
    }

    fn measured(&mut self, slot: usize, timing: &Timing) {
        // It may belong to a way that is over.
        if self.sent[slot].take() == self.run.map(|run| run.0)
            && self.run.is_some()
            && timing.gpu.is_some()
        {
            self.series.choose.push(timing.passes[0]);
            self.series.draw.push(timing.passes[1]);
        }
    }

    fn work(&mut self, context: &Context<'_>) -> Result<()> {
        let platform = context.platform;
        match self.asked.take() {
            Some(Ask::Start) => {
                self.found = [None; WAYS.len()];
                self.next(0);
            }
            Some(Ask::Cancel) => self.run = None,
            Some(Ask::Load) => {
                self.found = [None; WAYS.len()];
                self.camera = camera(LOADS[self.buttons.load]);
            }
            None => {}
        }
        if let Some((way, count)) = self.run
            && count >= self.length
        {
            let middle = |v: &[u64]| Summary::of(v.iter().copied()).map_or(0, |s| s.p50);
            let tally = Tally {
                plan: plan(WAYS[way], &self.view(), &self.field().domes),
                counted: self.counted,
                cpu: middle(&self.series.cpu),
                choose: middle(&self.series.choose),
                draw: middle(&self.series.draw),
            };
            platform.log(format_args!("geometry, {:?}: {tally:?}", WAYS[way]));
            self.found[way] = Some(Found::Times(tally));
            self.next(way + 1);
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
        let left = 1130.0;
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
            ["draws_cpu_ns", "draws_gpu_ns", "draws_triangles"],
            ["copies_cpu_ns", "copies_gpu_ns", "copies_triangles"],
            ["buffer_cpu_ns", "buffer_gpu_ns", "buffer_triangles"],
            ["mesh_cpu_ns", "mesh_gpu_ns", "mesh_triangles"],
            ["patches_cpu_ns", "patches_gpu_ns", "patches_triangles"],
            ["points_cpu_ns", "points_gpu_ns", "points_triangles"],
            [
                "cpu_chooses_cpu_ns",
                "cpu_chooses_gpu_ns",
                "cpu_chooses_triangles",
            ],
            [
                "compute_chooses_cpu_ns",
                "compute_chooses_gpu_ns",
                "compute_chooses_triangles",
            ],
            [
                "task_chooses_cpu_ns",
                "task_chooses_gpu_ns",
                "task_chooses_triangles",
            ],
            [
                "patches_choose_cpu_ns",
                "patches_choose_gpu_ns",
                "patches_choose_triangles",
            ],
            [
                "points_choose_cpu_ns",
                "points_choose_gpu_ns",
                "points_choose_triangles",
            ],
        ];
        let mut all = Vec::from([("domes", self.field().domes.len() as u64)]);
        for (names, found) in NAMES.into_iter().zip(self.found) {
            if let Some(Found::Times(t)) = found {
                let triangles = u64::from(t.plan.triangles);
                let values = [t.cpu, t.choose + t.draw, triangles];
                all.extend(names.into_iter().zip(values));
            }
        }
        all
    }
}

/// Every way must draw what the first one of its part does, and each dome must
/// have its own color.
pub fn check(context: &Context<'_>) -> Result<()> {
    let device = context.device;
    let log = |line: core::fmt::Arguments<'_>| context.platform.log(line);
    let tools = Tools::new(context)?;
    let counters = counters(context)?;
    let counter = counters.first();
    for count in [1, 144] {
        let mut field = Field::new(context, &tools, count)?;
        let view = view(&camera(count), count);
        let mut first = Vec::new();
        for (at, way) in WAYS.into_iter().enumerate() {
            if at == 0 || WAYS[at - 1].adapts != way.adapts {
                first.clear();
            }
            if let Err(why) = tools.pipelines[at] {
                log(format_args!("geometry, {way:?}: left out. {why}"));
                continue;
            }
            let flags = vk::RenderingFlags::empty();
            let run = |field: &Field| -> Result<_> {
                unsafe {
                    draw::read_back(
                        device,
                        SIZE,
                        (COLOR, DEPTH),
                        flags,
                        counter,
                        |api, commands| {
                            field.record(&tools, api, commands, 0, at);
                        },
                    )
                }
            };
            unsafe { field.fill(0, way, &view) }?;
            if way.kind == Kind::Compute {
                let mut recorded = Ok(());
                unsafe {
                    device.run(WAIT_NS, |api, commands| {
                        recorded = field.culling.record(api, commands, 0, &view);
                    })
                }?;
                recorded?;
            }
            let picture = run(&field)?;
            if let Some(counter) = counter {
                // `read_back` waited. Mesh shaders may be counted or not.
                let counted = unsafe { counter.read() }?[0];
                log(format_args!("geometry, {way:?}: the GPU clipped {counted}"));
            }
            let plan = plan(way, &view, &field.domes);
            if first.is_empty() {
                colors(&picture, &view, &field.domes, way.adapts)?;
                first = picture;
                log(format_args!("geometry, {way:?}: {plan:?}"));
                continue;
            }
            let far = (picture.chunks_exact(4).zip(first.chunks_exact(4)))
                .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 2))
                .count();
            log(format_args!(
                "geometry, {way:?}: {plan:?}, {far} other pixels"
            ));
            // A last bit may move the edge of a dome.
            if far > picture.len() / 4 / 2000 {
                return Err(Error::Data("picture of the domes"));
            }
        }
    }
    Ok(())
}

/// Compare the top of each dome with its color. The camera looks from so high
/// that none hides another.
fn colors(picture: &[u8], view: &View, domes: &[Object], adapts: bool) -> Result<()> {
    let light = 0.3 + 0.7 * Vec3::new(0.4, 0.8, 0.45).normalize().y;
    let mut seen = 0;
    for (at, dome) in domes.iter().enumerate() {
        let ball = glam::Vec4::new(dome[0], dome[1], dome[2], dome[3]);
        // Far away, a pixel has more than the top.
        if view.choose(ball).is_none_or(|level| adapts && level > 2) {
            continue;
        }
        let top = view.all * Vec3::new(dome[0], dome[1] + 0.25, dome[2]).extend(1.0);
        let (x, y) = ((top.x / top.w + 1.0) / 2.0, (top.y / top.w + 1.0) / 2.0);
        if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
            continue;
        }
        let column = (x * SIZE.width as f32) as usize;
        let row = (y * SIZE.height as f32) as usize;
        let start = (row * SIZE.width as usize + column) * 4;
        for (found, wanted) in picture[start..start + 3].iter().zip(color(at)) {
            // The middle of the pixel may be a little beside the top.
            if (f32::from(*found) - wanted * light * 255.0).abs() > 6.0 {
                return Err(Error::Data("color of a dome"));
            }
        }
        seen += 1;
    }
    match seen {
        0 => Err(Error::Data("no dome in the picture")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices_name_corners() {
        let (list, levels) = indices();
        for (level, [first, count]) in levels.into_iter().enumerate() {
            assert_eq!(count, CELLS[level] * CELLS[level] * 6);
            for &index in &list[first as usize..(first + count) as usize] {
                assert_eq!(index >> 8, level as u32);
                assert!(index & 15 <= CELLS[level] && index >> 4 & 15 <= CELLS[level]);
            }
        }
    }

    /// The camera leaves some domes out, and uses every level.
    #[test]
    fn each_load_has_something_to_choose() {
        for count in LOADS {
            let domes = domes(count);
            let view = view(&camera(count), count);
            let levels = sort(&view, &domes).map(|list| list.len());
            assert!(levels.iter().all(|&n| n > 0), "{count}: {levels:?}");
            let kept: usize = levels.iter().sum();
            assert!(kept < count * 9 / 10, "{count}: {kept}");
            let fixed = plan(WAYS[1], &view, &domes);
            assert_eq!((fixed.draws, fixed.triangles), (1, count as u32 * 128));
            let less = plan(WAYS[6], &view, &domes);
            assert_eq!((less.draws, less.domes), (5, kept as u32));
            assert!(less.triangles < fixed.triangles / 2);
        }
    }
}
