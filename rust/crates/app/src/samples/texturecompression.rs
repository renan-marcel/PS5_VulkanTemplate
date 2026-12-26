// SPDX-License-Identifier: GPL-3.0-or-later
//! The same pictures without compression and in blocks, side by side.
//!
//! What is lost comes from an independent decoder, whose results are beside each
//! file. [`check`] compares what the GPU reads with them, texel by texel.
use super::{Entry, Group};
use crate::{
    Context, Error, Result, Sample,
    draw::{self, Look, Target},
    gpu::{self, shader},
    input::{Input, button},
    ktx::Ktx,
    lab::{LEFT, Page},
    metrics::{Pass, milliseconds},
    window::{Corner, Rows},
};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use glam::{Vec2, Vec3};
use kit::gfx::draw_list::Rect;
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "texturecompression",
    group: Group::Tests,
    title: "Texture compression",
    about: "Pictures in blocks against the originals: size, errors and time",
    needs: |_| true,
    whole_pad: false,
    frames: 30,
    controls: "left stick moves, right stick zooms, Square changes the picture, left and right its \
               level of detail, up and down the exposure, Cross measures the GPU's time, Triangle \
               shows the times, Circle resets",
    create: |context| Ok(Box::new(Compression::new(context)?)),
};

/// The other pictures, a level that is smaller than a block, and the measurement.
pub const VARIANTS: &[&str] = &["alpha", "mask", "normals", "hdr", "small", "load"];

/// One way to store a picture.
struct Way {
    title: &'static str,
    /// The end of the file's name. Empty for the original.
    file: &'static str,
    format: vk::Format,
    /// How it is stored, for people.
    unit: &'static str,
}

const fn way(
    title: &'static str,
    file: &'static str,
    format: vk::Format,
    unit: &'static str,
) -> Way {
    Way {
        title,
        file,
        format,
        unit,
    }
}

const BC1: Way = way(
    "BC1",
    ".bc1",
    vk::Format::BC1_RGBA_UNORM_BLOCK,
    "4 bits a pixel",
);
const BC3: Way = way("BC3", ".bc3", vk::Format::BC3_UNORM_BLOCK, "8 bits a pixel");
const BC4: Way = way("BC4", ".bc4", vk::Format::BC4_UNORM_BLOCK, "4 bits a pixel");
const BC5: Way = way("BC5", ".bc5", vk::Format::BC5_UNORM_BLOCK, "8 bits a pixel");
const BC6: Way = way(
    "BC6H",
    ".bc6h",
    vk::Format::BC6H_UFLOAT_BLOCK,
    "8 bits a pixel",
);
const BC7: Way = way("BC7", ".bc7", vk::Format::BC7_UNORM_BLOCK, "8 bits a pixel");
const RGBA: Way = way("RGBA8", "", vk::Format::R8G8B8A8_UNORM, "32 bits a pixel");
const RG: Way = way("RG8", "", vk::Format::R8G8_UNORM, "16 bits a pixel");
const RED: Way = way("R8", "", vk::Format::R8_UNORM, "8 bits a pixel");
const DEEP: Way = way(
    "RGBA16F",
    "",
    vk::Format::R16G16B16A16_SFLOAT,
    "64 bits a pixel",
);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Color,
    Alpha,
    Mask,
    Normals,
    Light,
}

struct Pattern {
    name: &'static str,
    title: &'static str,
    kind: Kind,
    /// The original first.
    ways: &'static [Way],
    /// Where the view starts.
    middle: Vec2,
}

const PATTERNS: [Pattern; 5] = [
    Pattern {
        name: "color",
        title: "Color",
        kind: Kind::Color,
        ways: &[RGBA, BC1, BC3, BC7],
        middle: Vec2::new(0.40, 0.45),
    },
    Pattern {
        name: "alpha",
        title: "Color with alpha",
        kind: Kind::Alpha,
        ways: &[RGBA, BC3, BC7],
        middle: Vec2::new(0.45, 0.62),
    },
    Pattern {
        name: "mask",
        title: "One value",
        kind: Kind::Mask,
        ways: &[RED, BC4],
        middle: Vec2::new(0.68, 0.36),
    },
    Pattern {
        name: "normals",
        title: "Normals",
        kind: Kind::Normals,
        ways: &[RG, BC5, BC7],
        middle: Vec2::new(0.5, 0.44),
    },
    Pattern {
        name: "hdr",
        title: "Light above 1",
        kind: Kind::Light,
        ways: &[DEEP, BC6],
        middle: Vec2::new(0.62, 0.58),
    },
];

const TILE: Vec2 = Vec2::new(410.0, 300.0);
const LOAD: u32 = 1024;
const LOAD_COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;
const ZOOM: f32 = 2.6;

/// The value of a float with 16 bits.
fn half(bits: u16) -> f32 {
    let (sign, power, part) = (bits >> 15, i32::from(bits >> 10 & 31), bits & 1023);
    let part = f32::from(part) / 1024.0;
    let size = match power {
        0 => libm::ldexpf(part, -14),
        _ => libm::ldexpf(1.0 + part, power - 15),
    };
    if sign == 1 { -size } else { size }
}

/// The pixels of a level without compression. Missing channels are 0.
fn pixels(file: &Ktx<'_>, level: u32) -> Vec<[f32; 4]> {
    let (width, height) = file.size(level);
    let (row, bytes) = (file.row(level) as usize, file.levels[level as usize]);
    let pixel = file.pixel as usize;
    let places = (0..height as usize).flat_map(|y| (0..width as usize).map(move |x| y * row + x));
    let read = |at: usize| {
        let bytes = &bytes[at * pixel..][..pixel];
        let mut out = [0.0; 4];
        if file.format == vk::Format::R16G16B16A16_SFLOAT {
            for (to, two) in out.iter_mut().zip(bytes.as_chunks().0) {
                *to = half(u16::from_le_bytes(*two));
            }
        } else {
            for (to, byte) in out.iter_mut().zip(bytes) {
                *to = f32::from(*byte);
            }
        }
        out
    };
    places.map(read).collect()
}

/// How far a picture is from the original, for each channel: the mean and the
/// largest difference. In parts of 255, or in percent for light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Loss {
    mean: [f32; 4],
    most: [f32; 4],
    /// Between normals, in degrees.
    angle: [f32; 2],
}

/// The normal with these two values, from 0 to 255.
fn normal(color: &[f32; 4]) -> Vec3 {
    let way = Vec2::new(color[0], color[1]) / 127.5 - 1.0;
    let z = libm::sqrtf((1.0 - way.length_squared()).max(0.0));
    way.extend(z).normalize()
}

fn loss(kind: Kind, original: &[[f32; 4]], found: &[[f32; 4]]) -> Loss {
    let mut out = Loss::default();
    let count = original.len().max(1) as f32;
    for (a, b) in original.iter().zip(found) {
        for at in 0..4 {
            let apart = (a[at] - b[at]).abs();
            let apart = match kind {
                // Darker values would make any difference look large.
                Kind::Light => 100.0 * apart / a[at].max(1.0 / 64.0),
                _ => apart,
            };
            out.mean[at] += apart / count;
            out.most[at] = out.most[at].max(apart);
        }
        if kind == Kind::Normals {
            let (a, b) = (normal(a), normal(b));
            let angle = libm::atan2f(a.cross(b).length(), a.dot(b)).to_degrees();
            out.angle[0] += angle / count;
            out.angle[1] = out.angle[1].max(angle);
        }
    }
    out
}

/// A picture in one format, on the GPU.
struct Stored {
    way: &'static Way,
    /// Absent if this GPU cannot read or filter the format.
    set: Option<DescriptorSet>,
    /// All levels in the file, and the memory that the image takes.
    bytes: usize,
    memory: u64,
    loss: Loss,
    /// Nanoseconds to read the file, and to bring it to the GPU.
    reading: u64,
    upload: u64,
}

struct Shown {
    size: (u32, u32),
    levels: u32,
    ways: Vec<Stored>,
}

fn path(pattern: &Pattern, end: &str) -> String {
    format!("assets/textures/blocks/{}{end}.ktx", pattern.name)
}

fn open(context: &Context<'_>, path: &str) -> Result<Vec<u8>> {
    let file = context.platform.read(path);
    file.ok_or_else(|| Error::File(path.into()))
}

/// Whether the GPU can fill, read and filter pictures of this format.
fn usable(context: &Context<'_>, format: vk::Format) -> bool {
    let wanted = vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR
        | vk::FormatFeatureFlags::TRANSFER_DST;
    let plain = [RGBA.format, RG.format, RED.format, DEEP.format].contains(&format);
    let blocks = context.features.texture_compression_bc == vk::TRUE;
    (plain || blocks) && context.device.format_features(format).contains(wanted)
}

struct Compression {
    extent: vk::Extent2D,
    page: Page,
    shown: Vec<Shown>,
    layouts: [PipelineLayout; 2],
    pipelines: [Pipeline; 2],
    target: Target,
    pattern: usize,
    middle: Vec2,
    zoom: f32,
    level: u32,
    exposure: i32,
    load: bool,
    times: bool,
}

impl Compression {
    fn new(context: &Context<'_>) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let slot = |at| Slot::new(at, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment);
        let slots = DescriptorLayout::new(device, &[slot(0), slot(1)])?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let sampler = gpu::sampler(context, vk::Filter::LINEAR, edge, 16.0)?;
        let now = || context.platform.now();
        let mut shown = Vec::new();
        for pattern in &PATTERNS {
            let mut ways = Vec::new();
            let file = open(context, &path(pattern, ""))?;
            let original = Ktx::parse(&file)?;
            let right = pixels(&original, 0);
            let first = gpu::load(context, &original)?;
            for way in pattern.ways {
                let start = now();
                let file = open(context, &path(pattern, way.file))?;
                let reading = now().saturating_sub(start);
                let ktx = Ktx::parse(&file)?;
                let mut stored = Stored {
                    way,
                    set: None,
                    bytes: ktx.levels.iter().map(|level| level.len()).sum(),
                    memory: 0,
                    loss: Loss::default(),
                    reading,
                    upload: 0,
                };
                if !way.file.is_empty() {
                    let plain = open(context, &path(pattern, &format!("{}.plain", way.file)))?;
                    stored.loss = loss(pattern.kind, &right, &pixels(&Ktx::parse(&plain)?, 0));
                }
                if usable(context, way.format) {
                    let (before, start) = (device.memory().bytes, now());
                    let image = gpu::load(context, &ktx)?;
                    stored.upload = now().saturating_sub(start);
                    stored.memory = device.memory().bytes - before;
                    let both = [&image, &first].map(|image| Binding::Texture(image, &sampler));
                    stored.set = Some(DescriptorSet::new(&slots, &both)?);
                }
                ways.push(stored);
            }
            shown.push(Shown {
                size: (original.width, original.height),
                levels: original.levels.len() as u32,
                ways,
            });
        }
        let words = vk::PushConstantRange::default()
            .stage_flags(vertex | fragment)
            .size(48);
        let layouts = [
            PipelineLayout::new(device, &[&slots], &[words])?,
            PipelineLayout::new(device, &[&slots], &[])?,
        ];
        let tile = Look {
            shaders: &[
                Stage::new(vertex, shader!("rust/texturecompression/tile.vert.spv")),
                Stage::new(fragment, shader!("rust/texturecompression/tile.frag.spv")),
            ],
            hidden: false,
            hides: false,
            colors: &[context.color],
            depth: context.depth,
            ..Look::DEFAULT
        };
        let load = Look {
            shaders: &[
                Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
                Stage::new(fragment, shader!("rust/texturecompression/load.frag.spv")),
            ],
            colors: &[LOAD_COLOR],
            ..Look::DEFAULT
        };
        // The shaders read this set and these constants.
        let pipelines = unsafe { [tile.build(&layouts[0])?, load.build(&layouts[1])?] };
        let variant = context.variant.get();
        let named = PATTERNS.iter().position(|pattern| pattern.name == variant);
        let pattern = named.unwrap_or(0);
        Ok(Self {
            extent: context.extent,
            page: Page::new(context)?,
            shown,
            layouts,
            pipelines,
            target: Target::new(context, LOAD, &[LOAD_COLOR], None)?,
            pattern,
            middle: PATTERNS[pattern].middle,
            zoom: ZOOM,
            // Three pixels by two.
            level: if variant == "small" { 6 } else { 0 },
            exposure: 0,
            load: variant == "load",
            times: !context.reference,
        })
    }

    fn reset(&mut self) {
        self.middle = PATTERNS[self.pattern].middle;
        (self.zoom, self.exposure) = (ZOOM, 0);
    }

    /// The part of the picture that a tile shows.
    fn span(&self) -> Vec2 {
        let (width, height) = self.shown[self.pattern].size;
        let shape = TILE.x / TILE.y * height as f32 / width as f32;
        Vec2::new(shape, 1.0) / self.zoom
    }

    fn place(way: usize, row: usize) -> Rect {
        let left = LEFT + way as f32 * (TILE.x + 20.0);
        let top = 232.0 + row as f32 * (TILE.y + 14.0);
        Rect::new(left, top, TILE.x, TILE.y)
    }

    fn write(&self) {
        let (page, shown) = (&self.page, &self.shown[self.pattern]);
        let (theme, kind) = (page.theme(), PATTERNS[self.pattern].kind);
        let (width, height) = shown.size;
        let (w, h) = ((width >> self.level).max(1), (height >> self.level).max(1));
        let mut state = format!(
            "{}, {width} x {height}. Level {} of {}: {w} x {h}.",
            PATTERNS[self.pattern].title,
            self.level,
            shown.levels - 1
        );
        if kind == Kind::Light {
            state += &format!(" Exposure {:+}.", self.exposure);
        }
        if self.load {
            state += " Measuring: R3 shows the GPU's time for each format.";
        }
        page.open(ENTRY.title, &state);
        for (at, stored) in shown.ways.iter().enumerate() {
            let tile = Self::place(at, 0);
            let (x, muted) = (tile.x, theme.text_muted);
            page.word(stored.way.title, x, tile.y - 14.0, 26.0, theme.text);
            page.word(stored.way.unit, x + 130.0, tile.y - 14.0, 20.0, muted);
            if stored.set.is_none() {
                page.word("not on this GPU", x + 120.0, tile.y + 150.0, 24.0, muted);
            }
            let mut y = Self::place(at, 1).y + TILE.y + 34.0;
            let mut line = |text: &str| {
                page.word(text, x, y, 20.0, theme.text);
                y += 28.0;
            };
            let kilobytes = |bytes: u64| (bytes as f64 / 1024.0) as u32;
            line(&format!(
                "File {} KB, in memory {} KB",
                kilobytes(stored.bytes as u64),
                kilobytes(stored.memory)
            ));
            let channels = match kind {
                Kind::Mask => 1,
                Kind::Normals => 2,
                Kind::Alpha => 4,
                _ => 3,
            };
            let list = |values: [f32; 4]| {
                let mut text = String::new();
                for value in &values[..channels] {
                    text += &format!(" {value:.2}");
                }
                text
            };
            if stored.way.file.is_empty() {
                line("The original");
            } else {
                let unit = if kind == Kind::Light { "%" } else { "of 255" };
                line(&format!("Mean error{} {unit}", list(stored.loss.mean)));
                line(&format!("Largest{}", list(stored.loss.most)));
                if kind == Kind::Normals {
                    let [mean, most] = stored.loss.angle;
                    line(&format!("Angle {mean:.2}, at most {most:.1} degrees"));
                }
            }
            if self.times {
                let [file, gpu] = [stored.reading, stored.upload].map(milliseconds);
                line(&format!("Read {file:.2} ms, upload {gpu:.2} ms"));
            }
        }
    }
}

impl Sample for Compression {
    fn settings(&mut self, rows: &mut Rows) {
        let names = PATTERNS.each_ref().map(|pattern| pattern.title);
        if rows.choice("Picture", &mut self.pattern, &names) {
            self.reset();
        }
        let levels = self.shown[self.pattern].levels;
        let names: Vec<_> = (0..levels).map(|level| format!("{level}")).collect();
        let mut level = self.level.min(levels - 1) as usize;
        rows.choice("Level", &mut level, &names);
        self.level = level as u32;
        let mut exposure = self.exposure as f32;
        rows.number("Exposure", &mut exposure, [-8.0, 6.0], 1.0);
        self.exposure = exposure as i32;
        rows.switch("Measure the GPU's time", &mut self.load);
        rows.switch("Show times", &mut self.times);
    }

    fn corner(&self) -> Corner {
        Corner::Hidden
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::SQUARE) {
            self.pattern = (self.pattern + 1) % PATTERNS.len();
            self.reset();
        }
        if input.pressed(button::CROSS) {
            self.load = !self.load;
        }
        if input.pressed(button::TRIANGLE) {
            self.times = !self.times;
        }
        if input.pressed(button::CIRCLE) {
            self.level = 0;
            self.reset();
        }
        if input.pressed(button::RIGHT) {
            self.level += 1;
        }
        if input.pressed(button::LEFT) {
            self.level = self.level.saturating_sub(1);
        }
        self.level = self.level.min(self.shown[self.pattern].levels - 1);
        let brighter = i32::from(input.pressed(button::UP));
        let darker = i32::from(input.pressed(button::DOWN));
        self.exposure = (self.exposure + brighter - darker).clamp(-8, 6);
        self.zoom = (self.zoom * (1.0 - input.right[1] * seconds * 1.5)).clamp(1.0, 24.0);
        let way = Vec2::from(input.left) * seconds / self.zoom;
        self.middle = (self.middle + way).clamp(Vec2::ZERO, Vec2::ONE);
        self.write();
    }

    fn background(&self) -> [f32; 4] {
        [0.027, 0.035, 0.063, 1.0]
    }

    fn passes(&self) -> Vec<Pass> {
        if !self.load {
            return Vec::new();
        }
        let ways = self.shown[self.pattern].ways.iter();
        let measured = ways.filter(|stored| stored.set.is_some());
        measured
            .map(|stored| self.target.pass(stored.way.title))
            .collect()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe {
            for stored in &self.shown[self.pattern].ways {
                let (true, Some(set)) = (self.load, &stored.set) else {
                    continue;
                };
                self.target.begin(frame);
                frame.bind_pipeline(&self.pipelines[1], &[]);
                draw::bind(frame, &self.layouts[1], 0, set);
                draw::cover(frame);
                self.target.end(frame);
                frame.mark();
            }
            self.page.prepare(frame, slot)
        }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe {
            self.page.draw(frame, slot);
            draw::view_all(frame, self.extent);
            frame.bind_pipeline(&self.pipelines[0], &[]);
        }
        let layout = &self.layouts[0];
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        let span = self.span();
        for (at, stored) in self.shown[self.pattern].ways.iter().enumerate() {
            let Some(set) = &stored.set else { continue };
            unsafe { draw::bind(frame, layout, 0, set) };
            // The original does not differ from itself.
            let rows = if stored.way.file.is_empty() { 1 } else { 2 };
            for row in 0..rows {
                let tile = Self::place(at, row);
                let (x, y) = (|x: f32| x / 960.0 - 1.0, |y: f32| y / 540.0 - 1.0);
                let area = [x(tile.x), y(tile.y), x(tile.x + tile.w), y(tile.y + tile.h)];
                let [middle, span] = [self.middle, span].map(|v| v.to_array());
                let [a, b, c, d] = area;
                let numbers = [
                    a,
                    b,
                    c,
                    d,
                    middle[0],
                    middle[1],
                    span[0],
                    span[1],
                    self.level as f32,
                    self.exposure as f32,
                ];
                let mut words = [0; 12];
                for (word, number) in words.iter_mut().zip(numbers) {
                    *word = number.to_bits();
                }
                words[10] = PATTERNS[self.pattern].kind as u32;
                words[11] = row as u32;
                unsafe {
                    draw::push(frame, layout, stages, &words);
                    let (api, commands) = frame.raw();
                    api.cmd_draw(commands, 6, 1, 0, 0);
                }
            }
        }
        Ok(())
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let ways = &self.shown[self.pattern].ways;
        let names = ["original_memory_bytes", "last_format_memory_bytes"];
        let memory = [ways.first(), ways.last()].map(|way| way.map_or(0, |way| way.memory));
        names.into_iter().zip(memory).collect()
    }
}

/// Compare every texel of every level with what the independent decoder says.
pub fn check(context: &Context<'_>) -> Result<()> {
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 16.0)?;
    for pattern in &PATTERNS {
        for way in pattern.ways {
            let name = format!("{} {}", pattern.name, way.title);
            if !usable(context, way.format) {
                context
                    .platform
                    .log(format_args!("textures: {name} is not on this GPU"));
                continue;
            }
            let file = open(context, &path(pattern, way.file))?;
            let image = gpu::load(context, &Ktx::parse(&file)?)?;
            let plain = match way.file {
                "" => file,
                end => open(context, &path(pattern, &format!("{end}.plain")))?,
            };
            let plain = Ktx::parse(&plain)?;
            let (mut most, mut sum, mut values) = (0.0_f32, 0.0_f64, 0_u32);
            for level in 0..plain.levels.len() as u32 {
                let found = crate::checks::texels(context, &image, &exact, level)?;
                let right = pixels(&plain, level);
                if found.len() != right.len() {
                    return Err(Error::Data("size of a level"));
                }
                for (a, b) in found.iter().zip(&right) {
                    let count = match plain.pixel {
                        1 => 1,
                        2 => 2,
                        _ => 3 + usize::from(pattern.kind == Kind::Alpha),
                    };
                    for (a, b) in a.iter().zip(b).take(count) {
                        let apart = match pattern.kind {
                            Kind::Light => 255.0 * (a - b).abs() / b.max(1.0 / 64.0),
                            _ => (a * 255.0 - b).abs(),
                        };
                        most = most.max(apart);
                        sum += f64::from(apart);
                        values += 1;
                    }
                }
            }
            let mean = sum / f64::from(values.max(1));
            context.platform.log(format_args!(
                "textures: {name} differs by {mean:.4} of 255, at most {most:.2}"
            ));
            // Only BC1 and the colors of BC3 leave the rounding of the two middle
            // colors to the GPU: up to 3% of the distance between the others.
            let allowed = match way.format {
                f if f == BC1.format || f == BC3.format => 8.7,
                // The decoder cuts what is after the point, up to 0.86. The GPU of a
                // PS5 mixes in parts of 64, which is up to 1.71 from the exact value.
                f if f == BC4.format || f == BC5.format => 2.6,
                // Every bit of these is defined.
                _ => 1.01,
            };
            if mean > 1.0 || most > allowed {
                return Err(Error::Data("texels of a compressed texture"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_are_read() {
        for (bits, value) in [
            (0, 0.0),
            (0x3c00, 1.0),
            (0xc000, -2.0),
            (0x7bff, 65504.0),
            (0x0001, 1.0 / 16_777_216.0),
            (0x3555, 0.333_251_95),
        ] {
            assert_eq!(half(bits), value);
        }
    }

    #[test]
    fn losses_are_measured() {
        let original = [[100.0, 50.0, 0.0, 255.0], [0.0; 4]];
        let found = [[110.0, 50.0, 0.0, 251.0], [0.0; 4]];
        let l = loss(Kind::Color, &original, &found);
        assert_eq!(
            (l.mean, l.most),
            ([5.0, 0.0, 0.0, 2.0], [10.0, 0.0, 0.0, 4.0])
        );
        // Light is compared by its own size.
        let l = loss(Kind::Light, &[[10.0; 4]], &[[11.0; 4]]);
        assert!((l.mean[0] - 10.0).abs() < 1e-4);
        // From straight ahead to 30 degrees.
        let tilted = [127.5 + 127.5 * 0.5, 127.5, 0.0, 0.0];
        let l = loss(Kind::Normals, &[[127.5, 127.5, 0.0, 0.0]], &[tilted]);
        assert!((l.angle[0] - 30.0).abs() < 1e-3 && (l.angle[1] - 30.0).abs() < 1e-3);
    }
}
