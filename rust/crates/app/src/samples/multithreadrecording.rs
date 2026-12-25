// SPDX-License-Identifier: GPL-3.0-or-later
//! The same draws, recorded by one thread or shared between several.
//!
//! Each thread has a sheet of its own for each frame in flight. The frame plays
//! the sheets in the order of the draws, so the picture does not depend on who
//! was faster, and one queue receives everything.
use super::{Entry, Group};
use crate::{
    Context, Error, Platform, Result, SLOTS, Sample,
    crew::Crew,
    draw::{self, Look, Target},
    gpu::{self, shader},
    input::Input,
    lab::{Ask, Buttons, LEFT, Page, RIGHT},
    metrics::{Pass, Summary, Timing, milliseconds},
    random::Random,
    run::WAIT_NS,
};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::{
    cell::UnsafeCell,
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Image, ImageInfo, Pen, Pipeline,
    PipelineLayout, Place, Recording, Sheet, Slot, Stage, ash, vk,
};

pub const ENTRY: Entry = Entry {
    name: "multithreadrecording",
    group: Group::Tests,
    title: "Recording on many threads",
    about: "The same draws, recorded by one to eight threads",
    needs: |_| true,
    whole_pad: false,
    frames: 48,
    controls: "Cross starts or cancels, Square changes how many draws, Triangle shows the times",
    create: |context| Ok(Box::new(Lab::new(context, true)?)),
};

/// As if the platform had no threads to give.
pub const VARIANTS: &[&str] = &["alone"];

const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;
const DEPTH: vk::Format = vk::Format::D32_SFLOAT;
const SIZE: vk::Extent2D = vk::Extent2D {
    width: 1280,
    height: 720,
};
const LOADS: [usize; 3] = [2000, 6000, 12000];
/// Zero is the frame's own command buffer, without sheets.
const WAYS: [usize; 6] = [0, 1, 2, 4, 6, 8];
const MOST: usize = 8;
/// Frames of each way, and how many of the first do not count.
const FRAMES: u32 = 64;
const SHORT: u32 = 7;
const WARM: u32 = 4;
/// Draws with one pipeline, before the other one has its turn.
const GROUP: usize = 8;
const STAGES: vk::ShaderStageFlags = vk::ShaderStageFlags::VERTEX;
/// The matrix of all draws, and what each one has.
const VIEW: u32 = 64;
const OWN: u32 = 32;

/// Boxes in a slow spiral.
fn boxes(count: usize) -> Vec<[f32; 8]> {
    let mut random = Random::seeded(4);
    let mut next = || random.unit();
    (0..count)
        .map(|at| {
            let part = at as f32 / count as f32;
            let angle = at as f32 * 2.399_963;
            let away = 1.5 + 26.0 * libm::sqrtf(part);
            let (x, z) = (libm::cosf(angle) * away, libm::sinf(angle) * away);
            let y = libm::sinf(away * 0.55) * 2.2 + next() * 0.8;
            let tone = [0.0, 2.1, 4.2].map(|turn| 0.55 + 0.4 * libm::cosf(part * 5.0 + turn));
            let [r, g, b] = tone;
            [x, y, z, 0.16 + 0.14 * next(), r, g, b, next() * 6.0]
        })
        .collect()
}

fn view() -> Mat4 {
    let aspect = SIZE.width as f32 / SIZE.height as f32;
    let flip = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
    flip * Mat4::perspective_rh(50.0_f32.to_radians(), aspect, 0.1, 100.0)
        * Mat4::look_at_rh(
            Vec3::new(0.0, 15.0, 27.0),
            Vec3::new(0.0, -1.0, 3.0),
            Vec3::Y,
        )
}

/// Everything that a thread needs to record. Only plain values.
struct Job<'a> {
    boxes: &'a [[f32; 8]],
    pipelines: [vk::Pipeline; 2],
    layout: vk::PipelineLayout,
    view: [f32; 16],
    /// Set when the result is not wanted any more.
    stop: AtomicBool,
}

impl Job<'_> {
    /// Record some of the draws, with all the state that they need.
    ///
    /// # Safety
    /// `commands` must be open for a pass with this file's formats, and nobody
    /// else may use it.
    unsafe fn record(&self, api: &ash::Device, commands: vk::CommandBuffer, part: Range<usize>) {
        let area = vk::Viewport::default()
            .width(SIZE.width as f32)
            .height(SIZE.height as f32)
            .max_depth(1.0);
        let layout = self.layout;
        unsafe {
            api.cmd_set_viewport(commands, 0, &[area]);
            api.cmd_set_scissor(commands, 0, &[SIZE.into()]);
            api.cmd_push_constants(commands, layout, STAGES, 0, gpu::bytes(&self.view));
        }
        let mut bound = usize::MAX;
        for at in part {
            let kind = at / GROUP % 2;
            unsafe {
                if kind != bound {
                    if self.stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let point = vk::PipelineBindPoint::GRAPHICS;
                    api.cmd_bind_pipeline(commands, point, self.pipelines[kind]);
                    bound = kind;
                }
                let own = gpu::bytes(&self.boxes[at]);
                api.cmd_push_constants(commands, layout, STAGES, VIEW, own);
                api.cmd_draw(commands, 36, 1, 0, 0);
            }
        }
    }

    /// Fill a sheet with one of `count` parts.
    ///
    /// # Safety
    /// As for [`Pen::begin`].
    unsafe fn fill(&self, pen: &Pen, at: usize, count: usize) -> ps5_vulkan::Result<()> {
        let all = self.boxes.len();
        let part = all * at / count..all * (at + 1) / count;
        unsafe {
            pen.begin(&[COLOR], DEPTH, vk::SampleCountFlags::TYPE_1)?;
            let (api, commands) = pen.raw();
            self.record(api, commands, part);
            // Also after a stop: an open sheet cannot be used again.
            pen.finish()
        }
    }
}

/// One place for each thread to write to.
struct Places<T>(Vec<UnsafeCell<T>>);

// Each thread has a place of its own.
unsafe impl<T: Send> Sync for Places<T> {}

type Done = (ps5_vulkan::Result<()>, u64);

/// Fill the sheets, each on its own thread, or on this one without a crew.
/// Returns the time that each part took.
///
/// # Safety
/// As for [`Pen::begin`], for all of them.
unsafe fn share(
    job: &Job<'_>,
    pens: &[Pen],
    crew: Option<&dyn Crew>,
    clock: fn() -> u64,
) -> Result<Vec<u64>> {
    let count = pens.len();
    let fresh = || UnsafeCell::new((Ok(()), 0));
    let places: Places<Done> = Places((0..count).map(|_| fresh()).collect());
    let whole = &places;
    let part = |at: usize| {
        let start = clock();
        let done = unsafe { job.fill(&pens[at], at, count) };
        if done.is_err() {
            // The others need not go on.
            job.stop.store(true, Ordering::Relaxed);
        }
        let time = clock().saturating_sub(start);
        // Nobody else has this place, and the caller waits.
        unsafe { *whole.0[at].get() = (done, time) };
    };
    match crew {
        Some(crew) if crew.size() >= count => crew.run(count, &part),
        _ => (0..count).for_each(part),
    }
    let mut times = Vec::with_capacity(count);
    for place in places.0 {
        let (done, time) = place.into_inner();
        done?;
        times.push(time);
    }
    Ok(times)
}

/// What each way took, in nanoseconds for a frame.
#[derive(Clone, Default)]
struct Series {
    /// From the start of the recording to its end.
    record: Vec<u64>,
    /// All threads together, and the slowest one.
    work: Vec<u64>,
    slowest: Vec<u64>,
    submit: Vec<u64>,
    gpu: Vec<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    record: u64,
    work: u64,
    /// What the recording took beyond its slowest thread.
    wait: u64,
    submit: u64,
    gpu: u64,
}

impl Series {
    fn tally(&self) -> Tally {
        let middle = |values: &[u64]| Summary::of(values.iter().copied()).map_or(0, |s| s.p50);
        let [record, work, slowest, submit, gpu] = [
            &self.record,
            &self.work,
            &self.slowest,
            &self.submit,
            &self.gpu,
        ]
        .map(|values| middle(values));
        Tally {
            record,
            work,
            wait: record.saturating_sub(slowest),
            submit,
            gpu,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    Times(Tally),
    /// There are not enough threads.
    Missing,
}

struct Scene {
    layout: PipelineLayout,
    pipelines: [Pipeline; 2],
}

impl Scene {
    fn new(context: &Context<'_>) -> Result<Self> {
        let words = vk::PushConstantRange::default()
            .stage_flags(STAGES)
            .size(VIEW + OWN);
        let layout = PipelineLayout::new(context.device, &[], &[words])?;
        let make = |framed: u32| {
            let look = Look {
                shaders: &[
                    Stage::new(
                        vk::ShaderStageFlags::VERTEX,
                        shader!("rust/multithreadrecording/crate.vert.spv"),
                    ),
                    Stage {
                        constants: &[framed],
                        ..Stage::new(
                            vk::ShaderStageFlags::FRAGMENT,
                            shader!("rust/multithreadrecording/crate.frag.spv"),
                        )
                    },
                ],
                colors: &[COLOR],
                depth: DEPTH,
                ..Look::DEFAULT
            };
            // The shaders read nothing but the constants.
            unsafe { look.build(&layout) }
        };
        let pipelines = [make(0)?, make(1)?];
        Ok(Self { layout, pipelines })
    }

    fn job<'a>(&self, boxes: &'a [[f32; 8]]) -> Job<'a> {
        Job {
            boxes,
            pipelines: self.pipelines.each_ref().map(Pipeline::raw),
            layout: self.layout.raw(),
            view: view().to_cols_array(),
            stop: AtomicBool::new(false),
        }
    }
}

struct Lab {
    extent: vk::Extent2D,
    page: Page,
    scene: Scene,
    target: Target,
    show: (PipelineLayout, Pipeline, DescriptorSet),
    boxes: Vec<[f32; 8]>,
    sheets: [Vec<Sheet>; SLOTS],
    crew: Option<Box<dyn Crew>>,
    clock: Option<fn() -> u64>,
    buttons: Buttons,
    asked: Option<Ask>,
    /// The way that runs, and its frames so far.
    run: Option<(usize, u32)>,
    length: u32,
    series: Series,
    found: [Option<Found>; WAYS.len()],
    /// What each slot's last frame measured: the way, if it counts.
    sent: [Option<usize>; SLOTS],
}

impl Lab {
    fn new(context: &Context<'_>, threads: bool) -> Result<Self> {
        let device = context.device;
        let threads = threads && context.variant.get() != "alone";
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slot = Slot::new(0, kind, vk::ShaderStageFlags::FRAGMENT);
        let slots = DescriptorLayout::new(device, &[slot])?;
        let target = Target::sized(device, SIZE, &[COLOR], Some(DEPTH))?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let sampler = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
        let set = DescriptorSet::new(&slots, &[Binding::Texture(&target.colors[0], &sampler)])?;
        let area = vk::PushConstantRange::default()
            .stage_flags(STAGES)
            .size(16);
        let layout = PipelineLayout::new(device, &[&slots], &[area])?;
        let look = Look {
            shaders: &[
                Stage::new(STAGES, shader!("rust/multithreadrecording/show.vert.spv")),
                Stage::new(
                    vk::ShaderStageFlags::FRAGMENT,
                    shader!("rust/multithreadrecording/show.frag.spv"),
                ),
            ],
            hidden: false,
            hides: false,
            colors: &[context.color],
            depth: context.depth,
            ..Look::DEFAULT
        };
        // The shaders read this set and the area.
        let pipeline = unsafe { look.build(&layout) }?;
        let mut sheets: [Vec<Sheet>; SLOTS] = Default::default();
        for list in &mut sheets {
            for _ in 0..MOST {
                list.push(Sheet::new(device)?);
            }
        }
        let crew = threads.then(|| context.platform.crew(MOST)).flatten();
        if let Some(crew) = &crew {
            let size = crew.size();
            context
                .platform
                .log(format_args!("recording: {size} threads"));
        }
        Ok(Self {
            extent: context.extent,
            page: Page::new(context)?,
            scene: Scene::new(context)?,
            target,
            show: (layout, pipeline, set),
            boxes: boxes(LOADS[0]),
            sheets,
            crew,
            clock: context.platform.clock(),
            buttons: Buttons::new(0, LOADS.len(), !context.reference),
            asked: (!context.live).then_some(Ask::Start),
            run: None,
            length: if context.reference { SHORT } else { FRAMES },
            series: Series::default(),
            found: [None; WAYS.len()],
            sent: [None; SLOTS],
        })
    }

    fn threads(&self) -> usize {
        self.crew.as_ref().map_or(0, |crew| crew.size())
    }

    /// Whether this way can run as it says. One sheet needs no other thread.
    fn possible(&self, way: usize) -> bool {
        WAYS[way] <= self.threads().max(1)
    }

    /// Go on with the next way that is possible.
    fn next(&mut self, mut way: usize) {
        self.series = Series::default();
        self.sent = [None; SLOTS];
        while way < WAYS.len() && !self.possible(way) {
            self.found[way] = Some(Found::Missing);
            way += 1;
        }
        self.run = (way < WAYS.len()).then_some((way, 0));
    }

    fn write(&self) {
        let page = &self.page;
        let theme = page.theme();
        let state = match self.run {
            Some((way, _)) if WAYS[way] == 0 => "Running: one command buffer.".into(),
            Some((way, _)) => format!("Running: {} threads.", WAYS[way]),
            None if self.found[0].is_some() => "Done.".into(),
            None => "Cross starts.".into(),
        };
        let state = format!("{} draws in each frame. {state}", self.boxes.len());
        page.open(ENTRY.title, &state);
        let columns = [
            ("Record", 560.0),
            ("Work", 680.0),
            ("Wait", 800.0),
            ("Submit", 920.0),
            ("GPU", 1040.0),
        ];
        let top = 236.0;
        if self.buttons.times {
            for (title, right) in columns {
                let left = right - title.len() as f32 * 10.0;
                page.word(title, left, top, 18.0, theme.text_muted);
            }
        }
        for (at, threads) in WAYS.into_iter().enumerate() {
            let y = top + 50.0 * (at + 1) as f32;
            let running = self.run.is_some_and(|(way, _)| way == at);
            let color = match self.found[at].is_some() || running {
                true => theme.text,
                false => theme.text_muted,
            };
            let title = match threads {
                0 => "The frame's own buffer".into(),
                1 => String::from("1 thread"),
                _ => format!("{threads} threads"),
            };
            page.word(&title, LEFT, y, 24.0, color);
            match self.found[at] {
                None => {}
                Some(Found::Missing) => {
                    page.word("no threads for it", 460.0, y, 22.0, theme.text_muted);
                }
                Some(Found::Times(_)) if !self.buttons.times => {
                    page.word("done", 460.0, y, 22.0, theme.text_muted);
                }
                Some(Found::Times(t)) => {
                    let values = [t.record, t.work, t.wait, t.submit, t.gpu];
                    for (value, (_, right)) in values.into_iter().zip(columns) {
                        if value == 0 {
                            // Nobody measured it, or this GPU has no clock.
                            continue;
                        }
                        let text = format!("{:.2}", milliseconds(value));
                        page.number(&text, right, y, 22.0, theme.text);
                    }
                }
            }
        }
        let notes = [
            "Milliseconds, the middle of all frames. Work adds all threads,",
            "Wait is what the recording takes beyond its slowest thread.",
        ];
        if self.buttons.times {
            for (at, note) in notes.into_iter().enumerate() {
                let y = 640.0 + 28.0 * at as f32;
                page.word(note, LEFT, y, 20.0, theme.text_muted);
            }
        }
    }

    /// Record the draws in the way that runs, or in the simplest one.
    unsafe fn paint(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let nothing: fn() -> u64 = || 0;
        let clock = self.clock.unwrap_or(nothing);
        let threads = self.run.map_or(0, |(way, _)| WAYS[way]);
        let job = self.scene.job(&self.boxes);
        for pipeline in &self.scene.pipelines {
            frame.keep(pipeline);
        }
        let start = clock();
        let times = unsafe {
            if threads == 0 {
                self.target.begin(frame);
                let (api, commands) = frame.raw();
                job.record(api, commands, 0..self.boxes.len());
                Vec::from([clock().saturating_sub(start)])
            } else {
                let sheets = &mut self.sheets[slot][..threads];
                let pens = sheets.iter_mut().map(Sheet::pen);
                let pens = pens.collect::<ps5_vulkan::Result<Vec<_>>>()?;
                let times = share(&job, &pens, self.crew.as_deref(), clock)?;
                self.target.begin_for_sheets(frame);
                frame.play(sheets)?;
                times
            }
        };
        let record = clock().saturating_sub(start);
        unsafe {
            self.target.end(frame);
            frame.mark();
        }
        if let Some((way, count)) = &mut self.run {
            self.sent[slot] = (*count >= WARM).then_some(*way);
            if *count >= WARM {
                self.series.record.push(record);
                self.series.work.push(times.iter().sum());
                self.series
                    .slowest
                    .push(times.iter().copied().max().unwrap_or(0));
            }
            *count += 1;
        }
        Ok(())
    }
}

impl Sample for Lab {
    fn step(&mut self, input: &Input, _: f32) {
        if let Some(ask) = self.buttons.step(input, self.run.is_some()) {
            self.asked = Some(ask);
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
        if self.sent[slot].take() == self.run.map(|run| run.0) && self.run.is_some() {
            self.series.submit.push(timing.submit);
            if timing.gpu.is_some() {
                self.series.gpu.push(timing.passes[0]);
            }
        }
    }

    fn work(&mut self, platform: &dyn Platform) -> Result<()> {
        match self.asked.take() {
            Some(Ask::Start) => {
                self.found = [None; WAYS.len()];
                self.next(0);
            }
            Some(Ask::Cancel) => self.run = None,
            Some(Ask::Load) => {
                self.found = [None; WAYS.len()];
                self.boxes = boxes(LOADS[self.buttons.load]);
            }
            None => {}
        }
        if let Some((way, count)) = self.run
            && count >= self.length
        {
            let tally = self.series.tally();
            let threads = WAYS[way];
            platform.log(format_args!("recording, {threads} threads: {tally:?}"));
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
        let (layout, pipeline, set) = &self.show;
        let (left, top, wide) = (1120.0, 210.0, RIGHT - 1120.0);
        let high = wide * SIZE.height as f32 / SIZE.width as f32;
        let area = [
            left / 960.0 - 1.0,
            top / 540.0 - 1.0,
            (left + wide) / 960.0 - 1.0,
            (top + high) / 540.0 - 1.0,
        ];
        unsafe {
            self.page.draw(frame, slot);
            draw::view_all(frame, self.extent);
            frame.bind_pipeline(pipeline, &[]);
            draw::bind(frame, layout, 0, set);
            draw::push(frame, layout, STAGES, &area.map(f32::to_bits));
            let (api, commands) = frame.raw();
            api.cmd_draw(commands, 6, 1, 0, 0);
        }
        Ok(())
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let names = [
            ["primary_record_ns", "primary_wait_ns", "primary_gpu_ns"],
            ["one_record_ns", "one_wait_ns", "one_gpu_ns"],
            ["two_record_ns", "two_wait_ns", "two_gpu_ns"],
            ["four_record_ns", "four_wait_ns", "four_gpu_ns"],
            ["six_record_ns", "six_wait_ns", "six_gpu_ns"],
            ["eight_record_ns", "eight_wait_ns", "eight_gpu_ns"],
        ];
        let mut all = Vec::from([("threads", self.threads() as u64)]);
        for (names, found) in names.into_iter().zip(self.found) {
            if let Some(Found::Times(t)) = found {
                all.extend(names.into_iter().zip([t.record, t.wait, t.gpu]));
            }
        }
        all
    }
}

/// Draw the boxes with `threads` and give the pixels back.
fn picture(
    context: &Context<'_>,
    scene: &Scene,
    boxes: &[[f32; 8]],
    crew: Option<&dyn Crew>,
    sheets: &mut [Sheet],
) -> Result<Vec<u8>> {
    let device = context.device;
    let info = |format, usage, aspect| ImageInfo {
        format,
        extent: SIZE,
        levels: 1,
        samples: vk::SampleCountFlags::TYPE_1,
        usage,
        aspect,
    };
    let color = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC;
    let color = Image::new(device, &info(COLOR, color, vk::ImageAspectFlags::COLOR))?;
    let depth = vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT;
    let depth = Image::new(device, &info(DEPTH, depth, vk::ImageAspectFlags::DEPTH))?;
    let size = (SIZE.width * SIZE.height * 4) as usize;
    let usage = vk::BufferUsageFlags::TRANSFER_DST;
    let copy = Buffer::new(device, size, usage, Place::Host)?;
    let job = scene.job(boxes);
    if !sheets.is_empty() {
        let pens = sheets.iter_mut().map(Sheet::pen);
        let pens = pens.collect::<ps5_vulkan::Result<Vec<_>>>()?;
        // Every run of the queue ended.
        unsafe { share(&job, &pens, crew, || 0) }?;
    }
    let handles: Vec<_> = sheets.iter().map(Sheet::raw).collect();
    let barrier = |image: &Image| {
        vk::ImageMemoryBarrier::default()
            .image(image.raw())
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(image.range())
    };
    let write = vk::AccessFlags::COLOR_ATTACHMENT_WRITE;
    let drawing = vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL;
    let source = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
    let far = vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL;
    let begin = [
        barrier(&color).dst_access_mask(write).new_layout(drawing),
        barrier(&depth)
            .dst_access_mask(
                vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            )
            .new_layout(far),
    ];
    let end = [barrier(&color)
        .src_access_mask(write)
        .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
        .old_layout(drawing)
        .new_layout(source)];
    let attachment = |image: &Image, layout| {
        vk::RenderingAttachmentInfo::default()
            .image_view(image.view())
            .image_layout(layout)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
    };
    let colors = [attachment(&color, drawing)];
    let one = vk::ClearDepthStencilValue {
        depth: 1.0,
        stencil: 0,
    };
    let depths = attachment(&depth, far).clear_value(vk::ClearValue { depth_stencil: one });
    let mut pass = vk::RenderingInfo::default()
        .render_area(SIZE.into())
        .layer_count(1)
        .color_attachments(&colors)
        .depth_attachment(&depths);
    if !handles.is_empty() {
        pass = pass.flags(vk::RenderingFlags::CONTENTS_SECONDARY_COMMAND_BUFFERS);
    }
    let layers = vk::ImageSubresourceLayers {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        layer_count: 1,
        ..Default::default()
    };
    let region = vk::BufferImageCopy::default()
        .image_subresource(layers)
        .image_extent(SIZE.into());
    let shown = vk::MemoryBarrier::default()
        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
        .dst_access_mask(vk::AccessFlags::HOST_READ);
    let none = vk::DependencyFlags::empty();
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            type On = vk::PipelineStageFlags;
            let (first, draws) = (On::TOP_OF_PIPE, On::ALL_GRAPHICS);
            api.cmd_pipeline_barrier(commands, first, draws, none, &[], &[], &begin);
            api.cmd_begin_rendering(commands, &pass);
            if handles.is_empty() {
                job.record(api, commands, 0..boxes.len());
            } else {
                api.cmd_execute_commands(commands, &handles);
            }
            api.cmd_end_rendering(commands);
            api.cmd_pipeline_barrier(commands, draws, On::TRANSFER, none, &[], &[], &end);
            let (from, to) = (color.raw(), copy.raw());
            api.cmd_copy_image_to_buffer(commands, from, source, to, &[region]);
            let (copied, host) = (On::TRANSFER, On::HOST);
            api.cmd_pipeline_barrier(commands, copied, host, none, &[shown], &[], &[]);
        })
    }?;
    let mut bytes = alloc::vec![0; size];
    unsafe { copy.read(0, &mut bytes) }?;
    Ok(bytes)
}

/// Every way must draw the same picture, to the last bit.
pub fn check(context: &Context<'_>) -> Result<()> {
    let scene = Scene::new(context)?;
    let boxes = boxes(1500);
    let first = picture(context, &scene, &boxes, None, &mut [])?;
    let mut seen: Vec<u32> = (first.as_chunks().0.iter())
        .map(|pixel| u32::from_le_bytes(*pixel))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    if seen.len() < 1000 {
        return Err(Error::Data("colors of the boxes"));
    }
    let crew = context.platform.crew(MOST);
    let threads = crew.as_ref().map_or(0, |crew| crew.size());
    let mut sheets = Vec::new();
    for _ in 0..MOST {
        sheets.push(Sheet::new(context.device)?);
    }
    // Two threads before more of them. Without a crew this thread fills them.
    for count in [1, 2, 4, 6, 8] {
        for turn in 0..8 {
            let crew = crew.as_deref();
            if picture(context, &scene, &boxes, crew, &mut sheets[..count])? != first {
                context.platform.log(format_args!(
                    "recording, {count} sheets: turn {turn} differs"
                ));
                return Err(Error::Data("picture of the threads"));
            }
        }
        let own = if count <= threads {
            "threads"
        } else {
            "sheets, one thread"
        };
        context.platform.log(format_args!(
            "recording, {count} {own}: the same picture 8 times"
        ));
    }
    // A stop leaves sheets that can be filled again.
    let job = scene.job(&boxes);
    job.stop.store(true, Ordering::Relaxed);
    let pens = sheets.iter_mut().map(Sheet::pen);
    let pens = pens.collect::<ps5_vulkan::Result<Vec<_>>>()?;
    unsafe { share(&job, &pens, crew.as_deref(), || 0) }?;
    drop(crew);
    if picture(context, &scene, &boxes, None, &mut sheets)? != first {
        return Err(Error::Data("picture after a stop"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_is_what_the_slowest_does_not_explain() {
        let series = Series {
            record: Vec::from([90, 100, 5000]),
            work: Vec::from([150, 160, 170]),
            slowest: Vec::from([80, 85, 90]),
            submit: Vec::from([7]),
            gpu: Vec::new(),
        };
        let expected = Tally {
            record: 100,
            work: 160,
            wait: 15,
            submit: 7,
            gpu: 0,
        };
        assert_eq!(series.tally(), expected);
    }
}
