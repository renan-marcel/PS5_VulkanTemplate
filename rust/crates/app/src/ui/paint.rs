// SPDX-License-Identifier: GPL-3.0-or-later
//! Draws the backdrops and lists of the interface kit.
use crate::{
    Context, Result, SLOTS,
    draw::{self, Blend, Look, Records, Target},
    gpu::{self, Plain, shader},
};
use alloc::vec::Vec;
use kit::gfx::{
    backdrop_spec::{BackdropMode, BackdropSpec},
    draw_list::{
        DrawList, FONT_HANDLE_BASE, FONT_SLOTS, Instance, MeshVertex, Rect, Run, VIRTUAL_HEIGHT,
        VIRTUAL_WIDTH, fit_viewport, is_font_handle,
    },
    font::Font,
    layer::Layer,
};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Device, Image, Pipeline, PipelineLayout,
    Place, Recording, Sampler, Slot, Stage, vk,
};

/// The name of the blurred copy in a list. It means the last [`Layer::Glass`]
/// before that list.
pub const GLASS: u32 = 0xf000_0100;
const GLASS_EXTENT: vk::Extent2D = vk::Extent2D {
    width: 480,
    height: 270,
};
/// Draws that blur a copy.
const BLURS: usize = 4;
/// Blurred copies of one frame.
const MOST_GLASS: usize = 4;
/// Format of the pictures that are drawn here.
const PICTURE: vk::Format = vk::Format::R8G8B8A8_UNORM;
const VERTEX: vk::ShaderStageFlags = vk::ShaderStageFlags::VERTEX;
const FRAGMENT: vk::ShaderStageFlags = vk::ShaderStageFlags::FRAGMENT;
/// Lists use places on a screen of this size.
const SCREEN: [f32; 2] = [VIRTUAL_WIDTH, VIRTUAL_HEIGHT];

// Both are only numbers of four bytes.
unsafe impl Plain for Instance {}
unsafe impl Plain for MeshVertex {}

/// A layer whose data is in the buffers.
enum Step {
    Backdrop(BackdropSpec, f32),
    List {
        runs: Vec<Run>,
        /// Where its instances and its corners start.
        first: [u32; 2],
        glass: Option<usize>,
    },
    Glass(usize),
}

/// What the lists of some layers have to give to the GPU.
#[derive(Default)]
struct Sheet {
    instances: Vec<Instance>,
    corners: Vec<MeshVertex>,
}

impl Sheet {
    fn note(&mut self, layers: &[Layer<'_>]) -> Vec<Step> {
        let mut glass = 0;
        let steps = layers.iter().filter_map(|layer| match layer {
            Layer::Backdrop(spec, opacity) => {
                let shown = spec.mode != BackdropMode::None && *opacity > 0.0;
                shown.then_some(Step::Backdrop(**spec, *opacity))
            }
            Layer::List(list) => {
                let list = list.recording();
                let first = [self.instances.len() as u32, self.corners.len() as u32];
                self.instances.extend(&list.instances);
                self.corners.extend(&list.mesh);
                (!list.runs.is_empty()).then(|| Step::List {
                    runs: list.runs.clone(),
                    first,
                    glass: usize::checked_sub(glass, 1),
                })
            }
            Layer::Glass => {
                glass = (glass + 1).min(MOST_GLASS);
                Some(Step::Glass(glass - 1))
            }
        });
        steps.collect()
    }
}

/// Buffers for the contents of a [`Sheet`].
struct Store {
    instances: Buffer,
    corners: Buffer,
}

impl Store {
    fn new(device: &Device, instances: usize, corners: usize) -> Result<Self> {
        let make = |size| {
            Buffer::new(
                device,
                size,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                Place::Host,
            )
        };
        Ok(Self {
            instances: make(instances * size_of::<Instance>())?,
            corners: make(corners * size_of::<MeshVertex>())?,
        })
    }

    /// Copy the sheet, into larger buffers if it does not fit.
    ///
    /// # Safety
    /// The GPU must have finished with these buffers.
    unsafe fn fill(&mut self, device: &Device, sheet: &Sheet) -> Result<()> {
        let (instances, corners) = (gpu::bytes(&sheet.instances), gpu::bytes(&sheet.corners));
        if instances.len() > self.instances.size() || corners.len() > self.corners.size() {
            let room = |count: usize| count.next_power_of_two();
            *self = Self::new(
                device,
                room(sheet.instances.len()),
                room(sheet.corners.len()),
            )?;
        }
        unsafe {
            self.instances.write(0, instances)?;
            self.corners.write(0, corners)?;
        }
        Ok(())
    }
}

/// The pipelines for one kind of pass.
struct Looks {
    backdrop: Pipeline,
    /// For backdrops over the finished picture.
    veil: Pipeline,
    shapes: Pipeline,
    mesh: Pipeline,
}

/// Where a pass draws.
struct Pass<'a> {
    looks: &'a Looks,
    store: &'a Store,
    extent: vk::Extent2D,
    /// Size of the picture in the lists.
    canvas: [f32; 2],
    /// Pictures that lists read later have their first row at the bottom.
    flip: f32,
}

/// A picture that is drawn once.
struct Fresh {
    target: Target,
    steps: Vec<Step>,
    canvas: [f32; 2],
}

/// A picture to draw once, for lists to show.
pub struct Drawing {
    pub backdrop: BackdropSpec,
    pub list: DrawList,
}

pub struct Paint {
    device: Device,
    sampler: Sampler,
    picture_slots: DescriptorLayout,
    backdrop_layout: PipelineLayout,
    batch_layout: PipelineLayout,
    blur_layout: PipelineLayout,
    screen: Looks,
    off_screen: Looks,
    blur: Pipeline,
    fonts: DescriptorSet,
    /// By their name in the lists. The first one is white, for shapes.
    pictures: Vec<DescriptorSet>,
    /// Each frame draws them before it reads them, so the frames in flight
    /// share them.
    glass: Vec<(Target, DescriptorSet)>,
    scratch: (Target, DescriptorSet),
    fresh: Option<(Store, Vec<Fresh>)>,
    slots: Vec<Store>,
    steps: Vec<Step>,
    extent: vk::Extent2D,
    /// How many draws and shapes the last frame had.
    pub counts: [usize; 2],
}

/// Turn a backdrop into the shader's values.
fn backdrop_words(spec: &BackdropSpec, opacity: f32, extent: vk::Extent2D, flip: f32) -> [u32; 26] {
    let mut words = [0; 26];
    let size = [extent.width as f32, extent.height as f32];
    let colors = spec.colors.iter().flat_map(|c| [c.r, c.g, c.b, c.a]);
    // The mode is the only whole number, between the time and the colors.
    let values = (size.into_iter().chain([spec.time, 0.0]))
        .chain(colors)
        .chain(spec.params)
        .chain([opacity, flip]);
    for (word, value) in words.iter_mut().zip(values) {
        *word = value.to_bits();
    }
    words[3] = spec.mode as u32;
    words
}

/// The part of the pass that a clip rectangle leaves.
fn scissor(clip: Option<Rect>, place: &Pass<'_>) -> vk::Rect2D {
    let vk::Extent2D { width, height } = place.extent;
    let Some(clip) = clip else {
        return place.extent.into();
    };
    let view = fit_viewport(width, height, place.canvas[0], place.canvas[1]);
    let (wide, high) = (width as f32, height as f32);
    let across = |v: f32| v * view.scale + view.offset_x;
    let down = |v: f32| v * view.scale + view.offset_y;
    let (left, right) = (
        libm::floorf(across(clip.x)),
        libm::ceilf(across(clip.x + clip.w)),
    );
    let (mut top, mut bottom) = (
        libm::floorf(down(clip.y)),
        libm::ceilf(down(clip.y + clip.h)),
    );
    if place.flip < 0.0 {
        (top, bottom) = (high - bottom, high - top);
    }
    let (left, top) = (left.clamp(0.0, wide), top.clamp(0.0, high));
    vk::Rect2D {
        offset: vk::Offset2D {
            x: left as i32,
            y: top as i32,
        },
        extent: vk::Extent2D {
            width: (right.min(wide) - left).max(0.0) as u32,
            height: (bottom.min(high) - top).max(0.0) as u32,
        },
    }
}

impl Paint {
    /// Give the format of the depth buffer behind [`Paint::draw`], and the fonts
    /// in the order of their slots. The drawings get the names
    /// after 0, in their order.
    pub fn new(
        context: &Context<'_>,
        depth: vk::Format,
        fonts: &[&Font],
        size: [u32; 2],
        drawings: &[Drawing],
    ) -> Result<Self> {
        let device = context.device;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let sampler = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
        let picture = Slot::new(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, FRAGMENT);
        let picture_slots = DescriptorLayout::new(device, &[picture])?;
        let font_slots = Slot {
            count: FONT_SLOTS,
            ..picture
        };
        let font_slots = DescriptorLayout::new(device, &[font_slots])?;

        let push = |stages, bytes| {
            [vk::PushConstantRange::default()
                .stage_flags(stages)
                .size(bytes)]
        };
        let batch_layout = PipelineLayout::new(
            device,
            &[&font_slots, &picture_slots],
            &push(VERTEX | FRAGMENT, 32),
        )?;
        let backdrop_layout = PipelineLayout::new(device, &[], &push(FRAGMENT, 104))?;
        let blur_layout = PipelineLayout::new(device, &[&picture_slots], &push(FRAGMENT, 16))?;

        let whole = shader!(kit "fullscreen.vert.spv");
        let looks = |color, depth| -> Result<Looks> {
            let colors = [color];
            let base = Look {
                colors: &colors,
                depth,
                hidden: false,
                hides: false,
                blend: Blend::Cover,
                ..Look::DEFAULT
            };
            let backdrop = [
                Stage::new(VERTEX, whole),
                Stage::new(FRAGMENT, shader!(kit "backdrop.frag.spv")),
            ];
            let veil = Look {
                shaders: &backdrop,
                ..base
            };
            let four = vk::Format::R32G32B32A32_SFLOAT;
            let shapes = Look {
                shaders: &[
                    Stage::new(VERTEX, shader!(kit "batch.vert.spv")),
                    Stage::new(FRAGMENT, shader!(kit "batch.frag.spv")),
                ],
                records: Some(Records {
                    bytes: size_of::<Instance>() as u32,
                    per_copy: true,
                    fields: &[0, 16, 32, 48, 64, 80].map(|offset| (four, offset)),
                }),
                ..base
            };
            let mesh = Look {
                shaders: &[
                    Stage::new(VERTEX, shader!(kit "mesh.vert.spv")),
                    Stage::new(FRAGMENT, shader!(kit "mesh.frag.spv")),
                ],
                records: Some(Records {
                    bytes: size_of::<MeshVertex>() as u32,
                    per_copy: false,
                    fields: &[(vk::Format::R32G32_SFLOAT, 0), (four, 8)],
                }),
                ..base
            };
            // The shaders read these records and values.
            unsafe {
                Ok(Looks {
                    backdrop: Look {
                        blend: Blend::Replace,
                        ..veil
                    }
                    .build(&backdrop_layout)?,
                    veil: veil.build(&backdrop_layout)?,
                    shapes: shapes.build(&batch_layout)?,
                    mesh: mesh.build(&batch_layout)?,
                })
            }
        };
        let blur = Look {
            shaders: &[
                Stage::new(VERTEX, whole),
                Stage::new(FRAGMENT, shader!(kit "blur.frag.spv")),
            ],
            colors: &[PICTURE],
            hidden: false,
            hides: false,
            ..Look::DEFAULT
        };

        let set = |image: &Image| {
            DescriptorSet::new(&picture_slots, &[Binding::Texture(image, &sampler)])
        };
        let one = vk::Extent2D {
            width: 1,
            height: 1,
        };
        let white = gpu::upload(context, PICTURE, one, &[255; 4], false)?;
        let mut letters = Vec::new();
        for font in fonts {
            let extent = vk::Extent2D {
                width: font.atlas_width().into(),
                height: font.atlas_height().into(),
            };
            let format = vk::Format::R8_UNORM;
            letters.push(gpu::upload(context, format, extent, font.atlas(), false)?);
        }
        let letters: Vec<_> = (0..FONT_SLOTS as usize)
            .map(|slot| (letters.get(slot).unwrap_or(&white), &sampler))
            .collect();

        let target = |extent| -> Result<(Target, DescriptorSet)> {
            let target = Target::sized(device, extent, &[PICTURE], None)?;
            let set = set(&target.colors[0])?;
            Ok((target, set))
        };
        let mut pictures = Vec::from([set(&white)?]);
        let mut sheet = Sheet::default();
        let mut fresh = Vec::new();
        let [width, height] = size;
        for drawing in drawings {
            let (target, set) = target(vk::Extent2D { width, height })?;
            pictures.push(set);
            fresh.push(Fresh {
                target,
                steps: sheet.note(&[
                    Layer::Backdrop(&drawing.backdrop, 1.0),
                    Layer::List(&drawing.list),
                ]),
                canvas: size.map(|v| v as f32),
            });
        }
        let mut store = Store::new(device, 1, 1)?;
        // Nothing uses it yet.
        unsafe { store.fill(device, &sheet) }?;
        Ok(Self {
            fonts: DescriptorSet::new(&font_slots, &[Binding::Textures(&letters)])?,
            pictures,
            glass: Vec::from([target(GLASS_EXTENT)?]),
            scratch: target(GLASS_EXTENT)?,
            fresh: Some((store, fresh)),
            slots: (0..SLOTS)
                .map(|_| Store::new(device, 1024, 1024))
                .collect::<Result<_>>()?,
            steps: Vec::new(),
            screen: looks(context.color, depth)?,
            off_screen: looks(PICTURE, vk::Format::UNDEFINED)?,
            blur: unsafe { blur.build(&blur_layout) }?,
            device: device.clone(),
            sampler,
            picture_slots,
            backdrop_layout,
            batch_layout,
            blur_layout,
            extent: context.extent,
            counts: [0; 2],
        })
    }

    /// Let the lists show an image that others draw, by the name that this returns.
    pub fn show(&mut self, image: &Image) -> Result<u32> {
        let binding = [Binding::Texture(image, &self.sampler)];
        let set = DescriptorSet::new(&self.picture_slots, &binding)?;
        self.pictures.push(set);
        Ok(self.pictures.len() as u32 - 1)
    }

    /// The name of a font's letters in the lists.
    pub fn font(slot: usize) -> u32 {
        FONT_HANDLE_BASE | (slot as u32 + 1)
    }

    /// Give the layers of a frame to the GPU, and draw what they read.
    ///
    /// # Safety
    /// As for [`crate::Sample::prepare`].
    pub unsafe fn prepare(
        &mut self,
        frame: &mut Recording,
        slot: usize,
        layers: &[Layer<'_>],
    ) -> Result<()> {
        // The GPU finished the last frame of this slot. Every step was made
        // with the sheet that is in its store.
        unsafe {
            if let Some((store, all)) = self.fresh.take() {
                for fresh in all {
                    let place = Pass {
                        looks: &self.off_screen,
                        store: &store,
                        extent: fresh.target.extent,
                        canvas: fresh.canvas,
                        flip: -1.0,
                    };
                    fresh.target.begin(frame);
                    for step in &fresh.steps {
                        self.play(frame, step, &place);
                    }
                    fresh.target.end(frame);
                }
            }
            let mut sheet = Sheet::default();
            self.steps = sheet.note(layers);
            self.slots[slot].fill(&self.device, &sheet)?;
            for (at, step) in self.steps.iter().enumerate() {
                let &Step::Glass(index) = step else { continue };
                while self.glass.len() <= index {
                    let format = &[PICTURE];
                    let target = Target::sized(&self.device, GLASS_EXTENT, format, None)?;
                    let binding = [Binding::Texture(&target.colors[0], &self.sampler)];
                    let set = DescriptorSet::new(&self.picture_slots, &binding)?;
                    self.glass.push((target, set));
                }
                self.copy(frame, &self.steps[..at], &self.slots[slot], index);
            }
            // A blurred copy draws what comes before it once more.
            let (mut shown, mut copied) = (0, 0);
            for step in &self.steps {
                match step {
                    Step::Backdrop(..) => shown += 1,
                    Step::List { runs, .. } => shown += runs.len(),
                    Step::Glass(_) => copied += shown + BLURS,
                }
            }
            self.counts = [shown + copied, sheet.instances.len()];
        }
        Ok(())
    }

    /// Draw the first steps small, and blur them.
    unsafe fn copy(&self, frame: &mut Recording, steps: &[Step], store: &Store, index: usize) {
        let glass = &self.glass[index];
        let place = Pass {
            looks: &self.off_screen,
            store,
            extent: GLASS_EXTENT,
            canvas: SCREEN,
            flip: -1.0,
        };
        unsafe {
            glass.0.begin(frame);
            for step in steps {
                self.play(frame, step, &place);
            }
            glass.0.end(frame);
            // The second round is wider.
            for step in [1.0, 2.2] {
                // The shader reads the first two.
                let across = [step / GLASS_EXTENT.width as f32, 0.0, 0.0, 0.0];
                let down = [0.0, step / GLASS_EXTENT.height as f32, 0.0, 0.0];
                for (from, to, step) in
                    [(glass, &self.scratch, across), (&self.scratch, glass, down)]
                {
                    to.0.begin(frame);
                    frame.bind_pipeline(&self.blur, &[]);
                    let words = step.map(f32::to_bits);
                    draw::push(frame, &self.blur_layout, FRAGMENT, &words);
                    draw::bind(frame, &self.blur_layout, 0, &from.1);
                    draw::cover(frame);
                    to.0.end(frame);
                }
            }
        }
    }

    /// Draw the layers of [`Paint::prepare`].
    ///
    /// # Safety
    /// As for [`crate::Sample::draw`], after [`Paint::prepare`] with the same slot.
    pub unsafe fn draw(&self, frame: &mut Recording, slot: usize) {
        let place = Pass {
            looks: &self.screen,
            store: &self.slots[slot],
            extent: self.extent,
            canvas: SCREEN,
            flip: 1.0,
        };
        for step in &self.steps {
            unsafe { self.play(frame, step, &place) };
        }
    }

    /// Draw one step in the open pass.
    unsafe fn play(&self, frame: &mut Recording, step: &Step, place: &Pass<'_>) {
        unsafe {
            draw::view_all(frame, place.extent);
            match step {
                Step::Backdrop(spec, opacity) => {
                    // Those from here on go over the finished picture.
                    let over = spec.mode as u32 >= BackdropMode::Scanlines as u32;
                    let pipeline = match over || *opacity < 1.0 {
                        true => &place.looks.veil,
                        false => &place.looks.backdrop,
                    };
                    let words = backdrop_words(spec, *opacity, place.extent, place.flip);
                    frame.bind_pipeline(pipeline, &[]);
                    draw::push(frame, &self.backdrop_layout, FRAGMENT, &words);
                    draw::cover(frame);
                }
                Step::List { runs, first, glass } => {
                    self.play_runs(frame, runs, *first, *glass, place);
                }
                Step::Glass(_) => {}
            }
        }
    }

    unsafe fn play_runs(
        &self,
        frame: &mut Recording,
        runs: &[Run],
        first: [u32; 2],
        glass: Option<usize>,
        place: &Pass<'_>,
    ) {
        let vk::Extent2D { width, height } = place.extent;
        let view = fit_viewport(width, height, place.canvas[0], place.canvas[1]);
        let (wide, high) = (width as f32, height as f32);
        let words = [
            view.scale,
            view.offset_x,
            view.offset_y,
            0.0,
            wide,
            high,
            place.flip,
            0.0,
        ];
        let words = words.map(f32::to_bits);
        let white = &self.pictures[0];
        // The kind and the picture of the last run.
        let (mut mesh, mut shown) = (None, 0);
        for run in runs {
            unsafe {
                if mesh != Some(run.mesh) {
                    let (pipeline, buffer) = match run.mesh {
                        true => (&place.looks.mesh, &place.store.corners),
                        false => (&place.looks.shapes, &place.store.instances),
                    };
                    frame.bind_pipeline(pipeline, &[]);
                    draw::push(frame, &self.batch_layout, VERTEX | FRAGMENT, &words);
                    draw::records(frame, 0, buffer);
                    if mesh.is_none() {
                        draw::bind(frame, &self.batch_layout, 0, &self.fonts);
                        draw::bind(frame, &self.batch_layout, 1, white);
                    }
                    mesh = Some(run.mesh);
                }
                // The letters are always there.
                if run.texture != 0 && run.texture != shown && !is_font_handle(run.texture) {
                    let set = match run.texture {
                        GLASS => glass.map(|index| &self.glass[index].1),
                        name => self.pictures.get(name as usize),
                    };
                    draw::bind(frame, &self.batch_layout, 1, set.unwrap_or(white));
                    shown = run.texture;
                }
                let (api, commands) = frame.raw();
                api.cmd_set_scissor(commands, 0, &[scissor(run.clip, place)]);
                match run.mesh {
                    true => api.cmd_draw(commands, run.count, 1, first[1] + run.first, 0),
                    false => api.cmd_draw(commands, 6, run.count, 0, first[0] + run.first),
                }
            }
        }
    }
}
