// SPDX-License-Identifier: GPL-3.0-or-later
//! The display, the frames and the life of one sample.
use crate::{
    Error, Platform, Result, SLOTS, Settings, bench, checks,
    draw::{depth_aspect, view_all},
    input::{Input, PadSample, button},
    metrics::{Hud, Meter, Pass, Timing},
    picture, samples,
    scenarios::{self, Scenario},
    title::Title,
    watch::{Step, Verdict, Watch},
    window::{Corner, Rows, Window},
};
use alloc::{format, rc::Rc, string::ToString, vec::Vec};
use core::cell::Cell;
use ps5_vulkan::{
    Device, DisplayMode, Frame, Image, ImageInfo, ImageUse, ImageView, Instance, Output, Pending,
    RayLimits, RayTable, Recording, Surface, Swapchain, SwapchainInfo, ash, vk,
};

const FORMAT: vk::SurfaceFormatKHR = vk::SurfaceFormatKHR {
    format: vk::Format::B8G8R8A8_UNORM,
    color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
};
/// Sizes of the picture without a display.
const HEADLESS: [vk::Extent2D; 2] = [
    vk::Extent2D {
        width: 1920,
        height: 1080,
    },
    vk::Extent2D {
        width: 3840,
        height: 2160,
    },
];
/// Brief runs draw one frame of this many.
const BRIEF: u64 = 10;
/// How long the GPU may take before it counts as stuck.
///
/// Only the console has a real GPU for sure. A PC may simulate one, which can take
/// more than a minute for a frame while others share its processor.
pub(crate) const WAIT_NS: u64 = match cfg!(target_os = "freebsd") {
    true => 5_000_000_000,
    false => 300_000_000_000,
};
/// Time step of counted runs, which must draw the same every time.
const STEP: f32 = 1.0 / 60.0;
/// A controller that nobody touches.
const STILL: Input = Input {
    held: 0,
    pressed: 0,
    left: [0.0; 2],
    right: [0.0; 2],
    sticks: [0; 4],
    triggers: [0; 2],
    connected: true,
};
/// A pause of the system must not make the scene jump.
const LONGEST_STEP: f32 = 0.1;
/// Frames that the measurements on the screen are made of.
const MEASURED: usize = 240;
const REPORT_NS: u64 = 10_000_000_000;

/// What a sample can use while it is created.
pub struct Context<'a> {
    /// The GPU.
    pub device: &'a Device,
    /// Files and log.
    pub platform: &'a dyn Platform,
    /// Size of the screen.
    pub extent: vk::Extent2D,
    /// Format of the screen.
    pub color: vk::Format,
    /// Format of the depth buffer.
    pub depth: vk::Format,
    /// Enabled optional features.
    pub features: vk::PhysicalDeviceFeatures,
    /// Enabled extensions.
    pub extras: Extras,
    /// The display's mode, if there is a display.
    pub screen: Option<Mode>,
    /// All modes that the display offers.
    pub modes: &'a [Mode],
    /// The journal of the frames.
    pub watch: Rc<Watch>,
    /// Whether the picture must be the one of the original demo.
    pub reference: bool,
    /// Whether a user has the controller, so there are sounds and saved settings.
    pub live: bool,
    /// The samples that this GPU can run.
    pub choices: &'a [&'static samples::Entry],
    /// Place of the last one that ran.
    pub last: Cell<Option<usize>>,
    /// The screen that the menu opens on.
    pub place: Rc<Cell<samples::menu::Place>>,
    /// What the user chose for the whole title.
    pub title: Rc<Cell<Title>>,
    /// What the sample shows, if it has a choice.
    pub variant: Cell<&'static str>,
}

/// Size and refresh rate of a display.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub extent: vk::Extent2D,
    /// In millihertz.
    pub refresh: u32,
}

impl From<&DisplayMode> for Mode {
    fn from(mode: &DisplayMode) -> Self {
        Self {
            extent: mode.extent,
            refresh: mode.refresh,
        }
    }
}

impl Context<'_> {
    /// Width of the screen over its height.
    pub fn aspect(&self) -> f32 {
        self.extent.width as f32 / self.extent.height as f32
    }
}

/// One scene.
pub trait Sample {
    /// Move the scene forward.
    fn step(&mut self, input: &Input, seconds: f32);

    /// Do what the last step asked for beside the picture: sounds, the light and
    /// the motors of the controller, files. Only runs with a user call it.
    fn act(&mut self, _: &dyn Platform) {}

    /// The place of the sample that the user chose, if this is the menu.
    fn opened(&self) -> Option<usize> {
        None
    }

    /// Describe the settings for the window over the sample. They may change at
    /// once, right before [`Sample::step`]. Only runs with a window call it.
    fn settings(&mut self, _: &mut Rows) {}

    /// Where that window covers nothing important.
    fn corner(&self) -> Corner {
        Corner::TopLeft
    }

    /// Whether the user left a sample that has the whole controller.
    fn left(&self) -> bool {
        false
    }

    /// The color behind the scene.
    fn background(&self) -> [f32; 4] {
        [0.0; 4]
    }

    /// Samples per pixel of the screen's pass.
    fn samples(&self) -> vk::SampleCountFlags {
        vk::SampleCountFlags::TYPE_1
    }

    /// How many frames in a row a picture is made of. Runs that leave frames out
    /// draw at least the last ones. `u32::MAX` leaves none out, for scenes that
    /// the GPU moves.
    fn needs(&self) -> u32 {
        1
    }

    /// The passes that the last [`Sample::prepare`] recorded, each with a
    /// `Recording::mark` at its end, in that order.
    fn passes(&self) -> Vec<Pass> {
        Vec::new()
    }

    /// What really runs, if the sample had to choose or offers more than one way.
    fn mode(&self) -> &'static str {
        ""
    }

    /// What a benchmark also notes at its end, with the unit in each name.
    fn counters(&self) -> Vec<(&'static str, u64)> {
        Vec::new()
    }

    /// Do the CPU's part of a frame that may fail or needs the clock, right before
    /// [`Sample::prepare`]. The GPU has finished the previous frame with its slot.
    fn work(&mut self, _: &Context<'_>) -> Result<()> {
        Ok(())
    }

    /// Take the times of the last frame with this slot, if somebody measures them.
    fn measured(&mut self, _slot: usize, _: &Timing) {}

    /// The program stopped, or goes on after a stop.
    fn news(&mut self, _: &Verdict) {}

    /// Record passes of its own, before the one of the screen.
    ///
    /// # Safety
    /// No pass may be open in `frame`, and the GPU must have finished the
    /// previous frame with the same `slot`, which is below [`SLOTS`].
    unsafe fn prepare(&mut self, _: &mut Recording, _: usize) -> Result<()> {
        Ok(())
    }

    /// Record the scene, right after [`Sample::prepare`].
    ///
    /// # Safety
    /// `frame` must be inside a dynamic rendering pass over the whole screen,
    /// with the formats of the [`Context`], one color and one depth attachment,
    /// both cleared. `slot` must be the one of [`Sample::prepare`].
    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()>;
}

/// The validated sizes at about 60 Hz. The larger one wins.
fn choose(modes: &[DisplayMode]) -> Option<&DisplayMode> {
    modes
        .iter()
        .filter(|m| {
            let size = (m.extent.width, m.extent.height);
            matches!(size, (1920, 1080) | (3840, 2160)) && (59_000..=61_000).contains(&m.refresh)
        })
        .max_by_key(|m| (m.extent.width, m.refresh))
}

/// What only some GPUs can do. A sample names what it needs.
#[derive(Clone, Copy, Default)]
pub struct Extras {
    /// Choose a texture of an array per pixel.
    pub indexing: bool,
    /// Make geometry with task and mesh shaders.
    pub mesh: bool,
    /// Trace rays from any shader.
    pub rays: bool,
    /// Trace rays with shaders of their own, over a whole 4K picture.
    pub tracing: bool,
    /// Read buffers by their address.
    pub address: bool,
    /// Put descriptors into the commands.
    pub pushed: bool,
    /// Put descriptors into buffers.
    pub tables: bool,
}

impl Extras {
    /// What this GPU lacks, for the log.
    pub fn missing(&self) -> Vec<&'static str> {
        self.named(false)
    }

    /// What this GPU has.
    pub fn present(&self) -> Vec<&'static str> {
        self.named(true)
    }

    fn named(&self, wanted: bool) -> Vec<&'static str> {
        [
            (self.indexing, "descriptor indexing"),
            (self.mesh, "mesh shaders"),
            (self.rays, "ray queries"),
            (self.tracing, "ray tracing pipelines"),
            (self.address, "buffer addresses"),
            (self.pushed, "push descriptors"),
            (self.tables, "descriptor buffers"),
        ]
        .into_iter()
        .filter_map(|(has, name)| (has == wanted).then_some(name))
        .collect()
    }
}

fn open_device(instance: &Instance) -> Result<(Device, vk::PhysicalDeviceFeatures, Extras)> {
    let gpu = instance.physical_device()?;
    // The driver leaves the features of extensions that it lacks as they are.
    let mut newest = vk::PhysicalDeviceVulkan13Features::default();
    let mut newer = vk::PhysicalDeviceVulkan12Features::default();
    let mut mesh = vk::PhysicalDeviceMeshShaderFeaturesEXT::default();
    let mut structures = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default();
    let mut rays = vk::PhysicalDeviceRayQueryFeaturesKHR::default();
    let mut tracing = vk::PhysicalDeviceRayTracingPipelineFeaturesKHR::default();
    let mut tables = vk::PhysicalDeviceDescriptorBufferFeaturesEXT::default();
    let mut found = vk::PhysicalDeviceFeatures2::default()
        .push_next(&mut newest)
        .push_next(&mut newer)
        .push_next(&mut mesh)
        .push_next(&mut structures)
        .push_next(&mut rays)
        .push_next(&mut tracing)
        .push_next(&mut tables);
    gpu.features(&mut found);
    // This extension has no feature. Without it the limit stays zero.
    let mut pushed = vk::PhysicalDevicePushDescriptorPropertiesKHR::default();
    gpu.more_properties(&mut vk::PhysicalDeviceProperties2::default().push_next(&mut pushed));
    let found = found.features;
    if newest.dynamic_rendering == vk::FALSE {
        return Err(ps5_vulkan::Error::Unsupported("dynamic rendering").into());
    }
    let all = |list: &[vk::Bool32]| list.iter().all(|&f| f == vk::TRUE);
    // Both ways of tracing need these.
    let scenes = all(&[
        newer.buffer_device_address,
        structures.acceleration_structure,
    ]);
    let limits = RayLimits::of(&gpu);
    let canvas = gpu.format_features(vk::Format::R16G16B16A16_SFLOAT);
    let extras = Extras {
        indexing: all(&[
            newer.runtime_descriptor_array,
            newer.shader_sampled_image_array_non_uniform_indexing,
        ]),
        mesh: all(&[mesh.mesh_shader, mesh.task_shader]),
        rays: scenes && rays.ray_query == vk::TRUE,
        tracing: scenes
            && tracing.ray_tracing_pipeline == vk::TRUE
            && limits.depth > 0
            && limits.allows([3840, 2160, 1])
            && RayTable::new(&limits, [1; 4]).is_ok()
            && canvas.contains(vk::FormatFeatureFlags::STORAGE_IMAGE),
        address: newer.buffer_device_address == vk::TRUE,
        pushed: pushed.max_push_descriptors > 0,
        tables: all(&[newer.buffer_device_address, tables.descriptor_buffer]),
    };
    let features = vk::PhysicalDeviceFeatures {
        sampler_anisotropy: found.sampler_anisotropy,
        fill_mode_non_solid: found.fill_mode_non_solid,
        multi_draw_indirect: found.multi_draw_indirect,
        draw_indirect_first_instance: found.draw_indirect_first_instance,
        sample_rate_shading: found.sample_rate_shading,
        large_points: found.large_points,
        tessellation_shader: found.tessellation_shader,
        geometry_shader: found.geometry_shader,
        pipeline_statistics_query: found.pipeline_statistics_query,
        texture_compression_bc: found.texture_compression_bc,
        ..Default::default()
    };
    let mut newest = vk::PhysicalDeviceVulkan13Features::default().dynamic_rendering(true);
    let mut newer = vk::PhysicalDeviceVulkan12Features::default()
        .runtime_descriptor_array(extras.indexing)
        .shader_sampled_image_array_non_uniform_indexing(extras.indexing)
        .buffer_device_address(extras.address);
    let mut mesh = vk::PhysicalDeviceMeshShaderFeaturesEXT::default()
        .mesh_shader(true)
        .task_shader(true);
    let mut structures =
        vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default().acceleration_structure(true);
    let mut rays = vk::PhysicalDeviceRayQueryFeaturesKHR::default().ray_query(true);
    let mut wanted = vk::PhysicalDeviceFeatures2::default()
        .features(features)
        .push_next(&mut newest)
        .push_next(&mut newer);
    let mut names = Vec::new();
    if extras.mesh {
        names.push(ash::ext::mesh_shader::NAME);
        wanted = wanted.push_next(&mut mesh);
    }
    let mut tracing =
        vk::PhysicalDeviceRayTracingPipelineFeaturesKHR::default().ray_tracing_pipeline(true);
    if extras.rays || extras.tracing {
        names.extend([
            ash::khr::deferred_host_operations::NAME,
            ash::khr::acceleration_structure::NAME,
        ]);
        wanted = wanted.push_next(&mut structures);
    }
    if extras.rays {
        names.push(ash::khr::ray_query::NAME);
        wanted = wanted.push_next(&mut rays);
    }
    if extras.tracing {
        names.push(ash::khr::ray_tracing_pipeline::NAME);
        wanted = wanted.push_next(&mut tracing);
    }
    let mut tables =
        vk::PhysicalDeviceDescriptorBufferFeaturesEXT::default().descriptor_buffer(true);
    if extras.pushed {
        names.push(ash::khr::push_descriptor::NAME);
    }
    if extras.tables {
        names.push(ash::ext::descriptor_buffer::NAME);
        wanted = wanted.push_next(&mut tables);
    }
    let device = Device::with_features(&gpu, &names, &mut wanted)?;
    Ok((device, features, extras))
}

fn depth_format(device: &Device) -> Result<vk::Format> {
    [vk::Format::D32_SFLOAT_S8_UINT, vk::Format::D32_SFLOAT]
        .into_iter()
        .find(|&format| {
            let wanted = vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT;
            device.format_features(format).contains(wanted)
        })
        .ok_or(ps5_vulkan::Error::Unsupported("depth format").into())
}

/// Images with several samples per pixel, drawn before the screen's own.
struct Smooth {
    color: Image,
    depth: Image,
}

impl Smooth {
    /// `None` for one sample.
    fn new(context: &Context<'_>, samples: vk::SampleCountFlags) -> Result<Option<Self>> {
        if samples == vk::SampleCountFlags::TYPE_1 {
            return Ok(None);
        }
        let image = |format, usage, aspect| {
            let info = ImageInfo {
                format,
                extent: context.extent,
                levels: 1,
                samples,
                usage,
                aspect,
            };
            Image::new(context.device, &info)
        };
        Ok(Some(Self {
            color: image(
                context.color,
                vk::ImageUsageFlags::COLOR_ATTACHMENT,
                vk::ImageAspectFlags::COLOR,
            )?,
            depth: image(
                context.depth,
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
                depth_aspect(context.depth),
            )?,
        }))
    }
}

struct Screen {
    chain: Swapchain,
    views: Vec<ImageView>,
    depth: Image,
    extent: vk::Extent2D,
    mode: Option<Mode>,
    modes: Vec<Mode>,
}

impl Screen {
    fn open(platform: &dyn Platform, device: &Device, output: Output, large: bool) -> Result<Self> {
        let (mut chosen, mut offered) = (None, Vec::new());
        let (surface, extent) = match output {
            Output::Headless => (Surface::headless(device)?, HEADLESS[usize::from(large)]),
            Output::Display => {
                let modes = device.display_modes()?;
                for m in &modes {
                    let vk::Extent2D { width, height } = m.extent;
                    platform.log(format_args!("mode {width}x{height} at {} mHz", m.refresh));
                }
                let mode = choose(&modes).ok_or(ps5_vulkan::Error::Unsupported("display modes"))?;
                chosen = Some(Mode::from(mode));
                offered = modes.iter().map(Mode::from).collect();
                (Surface::display(mode)?, mode.extent)
            }
        };
        let info = SwapchainInfo {
            format: FORMAT,
            extent,
            usage: vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
            images: 3,
        };
        let chain = Swapchain::new(device, &surface, &info)?;
        let views = (0..chain.len())
            .filter_map(|i| chain.image(i))
            .map(|image| ImageView::new(&image))
            .collect::<ps5_vulkan::Result<_>>()?;
        let format = depth_format(device)?;
        let depth = ImageInfo {
            format,
            extent,
            levels: 1,
            samples: vk::SampleCountFlags::TYPE_1,
            usage: vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
            aspect: depth_aspect(format),
        };
        let depth = Image::new(device, &depth)?;
        let vk::Extent2D { width, height } = extent;
        platform.log(format_args!(
            "screen {width}x{height}, {} images",
            chain.len()
        ));
        Ok(Self {
            chain,
            views,
            depth,
            extent,
            mode: chosen,
            modes: offered,
        })
    }

    /// Open the pass that [`Sample::draw`] expects.
    ///
    /// # Safety
    /// `frame` is new, and `index` is its image.
    unsafe fn begin(
        &self,
        frame: &mut Recording,
        index: usize,
        background: [f32; 4],
        smooth: Option<&Smooth>,
    ) {
        let depth_image = smooth.map_or(&self.depth, |s| &s.depth);
        let view = &self.views[index];
        frame.keep(view);
        frame.keep(depth_image);
        unsafe { frame.transition(ImageUse::Discard, ImageUse::Color) };
        let stages = vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
            | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS
            | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT;
        // Both frames in flight use these images, one after the other.
        let shared = vk::ImageMemoryBarrier::default()
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
        let mut barriers = Vec::from([shared
            .image(depth_image.raw())
            .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(
                vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            )
            .new_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
            .subresource_range(depth_image.range())]);
        let mut color = vk::RenderingAttachmentInfo::default()
            .image_view(view.raw())
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: background,
                },
            });
        if let Some(smooth) = smooth {
            frame.keep(&smooth.color);
            let write = vk::AccessFlags::COLOR_ATTACHMENT_WRITE;
            barriers.push(
                shared
                    .image(smooth.color.raw())
                    .src_access_mask(write)
                    .dst_access_mask(write | vk::AccessFlags::COLOR_ATTACHMENT_READ)
                    .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                    .subresource_range(smooth.color.range()),
            );
            color = color
                .image_view(smooth.color.view())
                .store_op(vk::AttachmentStoreOp::DONT_CARE)
                .resolve_mode(vk::ResolveModeFlags::AVERAGE)
                .resolve_image_view(view.raw())
                .resolve_image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
        }
        let color = [color];
        let far = vk::RenderingAttachmentInfo::default()
            .image_view(depth_image.view())
            .image_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .clear_value(vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            });
        let info = vk::RenderingInfo::default()
            .render_area(self.extent.into())
            .layer_count(1)
            .color_attachments(&color)
            .depth_attachment(&far);
        let (api, commands) = frame.raw();
        unsafe {
            api.cmd_pipeline_barrier(
                commands,
                stages,
                stages,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &barriers,
            );
            api.cmd_begin_rendering(commands, &info);
            view_all(frame, self.extent);
        }
    }

    /// Draw the measurements and the window over the finished picture.
    fn cover(
        &self,
        frame: &mut Recording,
        index: usize,
        slot: usize,
        hud: Option<&Hud>,
        window: Option<&Window>,
    ) {
        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(self.views[index].raw())
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE)];
        let info = vk::RenderingInfo::default()
            .render_area(self.extent.into())
            .layer_count(1)
            .color_attachments(&color);
        // The frame keeps the view since its first pass.
        unsafe {
            frame.transition(ImageUse::Color, ImageUse::Color);
            let (api, commands) = frame.raw();
            api.cmd_begin_rendering(commands, &info);
            view_all(frame, self.extent);
            if let Some(hud) = hud {
                hud.draw(frame, slot);
            }
            if let Some(window) = window {
                window.draw(frame, slot);
            }
            let (api, commands) = frame.raw();
            api.cmd_end_rendering(commands);
        }
    }

    /// Draw and show one frame. `copy` also reads the picture back. Without
    /// `draw`, only the background is shown.
    #[allow(clippy::too_many_arguments)]
    fn show(
        &self,
        frame: Frame,
        sample: &mut dyn Sample,
        smooth: Option<&Smooth>,
        slot: usize,
        draw: bool,
        copy: bool,
        context: &Context<'_>,
        meter: Option<&mut Meter>,
        mut hud: Option<&mut Hud>,
        window: Option<&mut Window>,
    ) -> Result<Pending> {
        let now = || context.platform.now();
        let watch = &context.watch;
        watch.step(Step::Work);
        sample.work(context)?;
        watch.step(Step::Acquire);
        let before = now();
        let acquired = frame.acquire(&self.chain, WAIT_NS)?;
        let waited = now().saturating_sub(before);
        let index = acquired.index();
        watch.step(Step::Record);
        let mut frame = acquired.begin()?;
        // One pass over the frame's own image. The caller waited for `slot`.
        unsafe {
            if let Some(clock) = meter.as_ref().and_then(|m| m.clock(slot)) {
                frame.start_clock(clock);
            }
            sample.prepare(&mut frame, slot)?;
            self.begin(&mut frame, index, sample.background(), smooth);
            if draw {
                sample.draw(&mut frame, slot)?;
            }
            let (api, commands) = frame.raw();
            api.cmd_end_rendering(commands);
            frame.mark();
            if let (Some(hud), Some(meter)) = (&mut hud, &meter) {
                hud.prepare(&mut frame, slot, context, meter)?;
            }
            let title = context.title.get();
            let mut window = window.filter(|window| window.visible(&title));
            if let Some(window) = &mut window {
                window.prepare(&mut frame, slot, &title)?;
            }
            let hud = hud.as_deref().filter(|_| meter.is_some());
            if hud.is_some() || window.is_some() {
                self.cover(&mut frame, index, slot, hud, window.as_deref());
            }
            if copy {
                let region = vk::BufferImageCopy::default()
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        layer_count: 1,
                        ..Default::default()
                    })
                    .image_extent(self.extent.into());
                frame.transition(ImageUse::Color, ImageUse::CopySource);
                frame.copy_to_readback(&[region]);
                frame.transition(ImageUse::CopySource, ImageUse::Present);
            } else {
                frame.transition(ImageUse::Color, ImageUse::Present);
            }
        }
        let recorded = frame.finish()?;
        watch.step(Step::Recorded);
        watch.made(context.device.memory().bytes);
        watch.step(Step::Submit);
        let start = now();
        let mut pending = recorded.submit()?;
        watch.step(Step::Submitted);
        let before = now();
        watch.step(Step::Present);
        pending.present()?;
        watch.step(Step::Presented);
        if let Some(meter) = meter {
            let now = now();
            meter.waited(waited);
            meter.submitted(before.saturating_sub(start));
            meter.presented(now.saturating_sub(before));
            let screen = Pass {
                name: "screen",
                extent: self.extent,
            };
            meter.name(sample.passes().into_iter().chain([screen]).collect());
            meter.end(slot, now);
        }
        Ok(pending)
    }
}

/// A frame at rest or on the GPU.
enum Slot {
    Rest(Frame),
    Busy(Pending),
}

impl Slot {
    fn rest(self) -> Result<Frame> {
        match self {
            Self::Rest(frame) => Ok(frame),
            Self::Busy(pending) => Ok(pending.wait(WAIT_NS)?),
        }
    }
}

/// Wait for the GPU's end of a frame.
fn rest(watch: &Watch, slot: Slot) -> Result<Frame> {
    if matches!(slot, Slot::Rest(_)) {
        return slot.rest();
    }
    watch.step(Step::Fence);
    let frame = slot.rest()?;
    watch.step(Step::Finished);
    Ok(frame)
}

/// Why a sample ended.
enum End {
    Counted,
    /// The user wants the sample this many places ahead.
    Move(usize),
    /// The user chose the sample at this place.
    Open(usize),
    Leave,
}

/// Ends the sounds and the vibration of a sample, however it ends.
struct Quiet<'a>(&'a dyn Platform);

impl Drop for Quiet<'_> {
    fn drop(&mut self) {
        self.0.quiet();
    }
}

/// Run one sample to its end, and release it.
fn play(
    context: &Context<'_>,
    screen: &Screen,
    entry: &samples::Entry,
    settings: &Settings,
    document: Option<&mut bench::Document>,
    window: &mut Option<Window>,
) -> Result<End> {
    let (device, platform) = (context.device, context.platform);
    let name = samples::full_name(entry, context.variant.get());
    platform.log(format_args!("sample {name}: {}", entry.controls));
    let (limit, screenshot) = match settings.benchmark {
        Some(protocol) => (Some(protocol.length()), false),
        None if settings.reference => (Some(entry.frames), true),
        None => (settings.frames, settings.screenshot),
    };
    let created = platform.now();
    let watch = &context.watch;
    watch.at(0, 0);
    watch.step(Step::Load);
    let _quiet = Quiet(platform);
    let mut sample = (entry.create)(context)?;
    let smooth = Smooth::new(context, sample.samples())?;
    let smooth = smooth.as_ref();
    let mut slots = Vec::with_capacity(SLOTS);
    for _ in 0..SLOTS {
        slots.push(Some(Slot::Rest(Frame::new(device, 1)?)));
    }

    let mut meter = match (context.live, settings.measure || document.is_some()) {
        (true, _) => Some(Meter::new(device, MEASURED)?),
        // A picture has a frame of its own, which is not measured.
        (_, true) => Some(Meter::new(device, limit.unwrap_or(0) as usize)?),
        _ => None,
    };
    let mut hud = match settings.overlay {
        true => Some(Hud::new(context)?),
        false => None,
    };
    let mut shown = hud.is_some();
    if window.is_none() && (context.live || settings.window.is_some()) {
        *window = Some(Window::new(context)?);
    }
    let mut window = window.as_mut();
    if let Some(window) = &mut window {
        let corner = (!entry.whole_pad).then(|| sample.corner());
        window.open(entry.title, corner, &context.title.get());
    }

    let start = platform.now();
    let loading = start.saturating_sub(created) / 1_000_000;
    platform.log(format_args!("loaded in {loading} ms"));
    let (mut last, mut report, mut reported) = (start, start, 0);
    let mut input = Input::default();
    let mut pad = [PadSample::default(); 64];
    // The press that opened the sample is not for it.
    let count = platform.pad(&mut pad).min(pad.len());
    input.update(&pad[..count]);
    // The picture is the last frame, drawn with a frame of its own.
    let normal = limit.map(|n| u64::from(n) - u64::from(screenshot));
    // Only brief runs have steps without a frame.
    let (mut steps, mut frames) = (0, 0_u32);
    let mut end = End::Counted;
    while normal.is_none_or(|n| steps < n) {
        let count = platform.pad(&mut pad).min(pad.len());
        input.update(&pad[..count]);
        if input.pressed != 0 {
            platform.log(format_args!("pressed {:#x}", input.pressed));
        }
        // Counted runs draw the same with any controller, but Options ends them.
        let owned = limit.is_none() && entry.whole_pad;
        if !owned && input.pressed(button::OPTIONS) {
            platform.log(format_args!("the user leaves"));
            end = End::Leave;
            break;
        }
        if limit.is_none() && !owned && input.pressed(button::L1 | button::R1) {
            end = End::Move(match input.pressed(button::R1) {
                true => 1,
                false => context.choices.len() - 1,
            });
            break;
        }
        if limit.is_none() && !owned && input.pressed(button::R3) {
            shown = !shown;
            if hud.is_none() {
                hud = Some(Hud::new(context)?);
            }
        }
        let slot = frames as usize % SLOTS;
        let Some(frame) = slots[slot].take() else {
            return Err(Error::Data("frame slot"));
        };
        let before = platform.now();
        // The slot has an older frame.
        watch.at((frames + 1).saturating_sub(SLOTS as u32), slot);
        let frame = rest(watch, frame)?;
        watch.at(frames + 1, slot);
        let now = platform.now();
        while let Some(verdict) = watch.news() {
            verdict.tell(platform);
            sample.news(&verdict);
        }
        if let Some(meter) = &mut meter {
            if let Some(timing) = meter.finish(slot, &frame)? {
                sample.measured(slot, &timing);
            }
            meter.begin(before);
            meter.waited(now.saturating_sub(before));
        }
        let passed = (now.saturating_sub(last) as f32 / 1e9).min(LONGEST_STEP);
        last = now;
        let (mut own, passed) = match limit {
            Some(_) => (STILL, STEP),
            None => (input, passed),
        };
        if let Some(window) = &mut window {
            let mut title = context.title.get();
            own = window.step(&own, passed, &mut *sample, &mut title);
            if title != context.title.replace(title) {
                title.save(platform);
            }
        }
        sample.step(&own, passed);
        if limit.is_none() {
            sample.act(platform);
        }
        if sample.left() {
            platform.log(format_args!("the user leaves"));
            slots[slot] = Some(Slot::Rest(frame));
            end = End::Leave;
            break;
        }
        if let Some(at) = sample.opened() {
            slots[slot] = Some(Slot::Rest(frame));
            end = End::Open(at);
            break;
        }
        let draw = !settings.brief || steps.is_multiple_of(BRIEF);
        let left = limit.map_or(u64::MAX, u64::from) - steps;
        steps += 1;
        if !draw && left > sample.needs().into() {
            slots[slot] = Some(Slot::Rest(frame));
            continue;
        }
        let hud = hud.as_mut().filter(|_| shown);
        let pending = screen.show(
            frame,
            &mut *sample,
            smooth,
            slot,
            draw,
            false,
            context,
            meter.as_mut(),
            hud,
            window.as_deref_mut(),
        )?;
        slots[slot] = Some(Slot::Busy(pending));
        frames += 1;
        if now.saturating_sub(report) >= REPORT_NS {
            let fps = (frames - reported) as f64 * 1e9 / (now - report) as f64;
            platform.log(format_args!("{fps:.1} fps"));
            (report, reported) = (now, frames);
        }
    }
    // The oldest one first.
    for at in frames as usize..frames as usize + SLOTS {
        let slot = at % SLOTS;
        if let Some(frame) = slots[slot].take() {
            watch.at((at as u32 + 1).saturating_sub(SLOTS as u32), slot);
            let frame = rest(watch, frame)?;
            if let Some(meter) = &mut meter {
                meter.finish(slot, &frame)?;
            }
        }
    }
    if let Some(meter) = meter.as_ref().filter(|_| settings.measure) {
        meter.report(context, platform);
    }
    // An unfinished series would look like a short one.
    let whole = normal == Some(steps);
    if let (Some(meter), Some(document), true) = (&meter, document, whole) {
        let creating = start.saturating_sub(created);
        document.add(context, meter, creating, sample.mode(), sample.counters());
    }
    if screenshot && normal == Some(steps) {
        let vk::Extent2D { width, height } = screen.extent;
        let (width, height) = (width as usize, height as usize);
        let frame = Frame::new(device, width * height)?;
        let slot = frames as usize % SLOTS;
        watch.at(frames + 1, slot);
        sample.step(&STILL, STEP);
        let frame = screen
            .show(
                frame,
                &mut *sample,
                smooth,
                slot,
                true,
                true,
                context,
                // Only for the numbers: nobody reads this frame's times.
                meter.as_mut().filter(|_| settings.overlay),
                hud.as_mut(),
                window.filter(|_| settings.window.is_some()),
            )?
            .wait(WAIT_NS)
            .map_err(Error::from)?;
        frames += 1;
        let path = format!("screenshots/{name}.ppm");
        if !platform.write(&path, &picture::ppm(frame.readback(), width, height)) {
            return Err(Error::File(path));
        }
        platform.log(format_args!("saved {path}"));
    }
    let seconds = platform.now().saturating_sub(start) as f64 / 1e9;
    device.wait_idle()?;
    drop((sample, hud));
    platform.log(format_args!(
        "sample {name}: ok, {frames} frames in {seconds:.1} s, {:.1} fps",
        frames as f64 / seconds.max(1e-9)
    ));
    Ok(end)
}

/// Measure one sample, and save the results. Returns how the last run ended.
fn benchmark(
    context: &Context<'_>,
    screen: &Screen,
    entry: &samples::Entry,
    settings: &Settings,
    protocol: bench::Protocol,
) -> Result<End> {
    let settings = &Settings {
        benchmark: Some(protocol),
        ..settings.clone()
    };
    let (load, console) = (context.variant.get(), settings.console.as_ref());
    let mut document = bench::Document::new(context, protocol, entry, load, console);
    // After a crash, this is what is left.
    document.fail(Some("it did not come to its end".into()));
    document.save(context)?;
    let mut end = Ok(End::Counted);
    for _ in 0..protocol.repeats {
        end = play(
            context,
            screen,
            entry,
            settings,
            Some(&mut document),
            &mut None,
        );
        if !matches!(end, Ok(End::Counted)) {
            break;
        }
    }
    document.fail(match &end {
        Ok(End::Counted) => None,
        Ok(_) => Some("the user left".into()),
        Err(error) => Some(error.to_string()),
    });
    // The first error says more than one about this file.
    let saved = document.save(context);
    let end = end?;
    saved?;
    Ok(end)
}

/// Run the samples that the settings name.
///
/// # Safety
/// `lookup` must be the `vkGetInstanceProcAddr` of a Vulkan implementation that
/// stays loaded until the process ends.
pub unsafe fn run(
    lookup: vk::PFN_vkGetInstanceProcAddr,
    output: Output,
    platform: &dyn Platform,
    settings: &Settings,
) -> Result<()> {
    let all = settings.sample.as_deref() == Some("all");
    let instance = unsafe { Instance::new(lookup, c"Vulkan Rust Samples", output) }?;
    let (device, features, extras) = open_device(&instance)?;
    let list = samples::usable(&extras);
    // Nothing is the menu.
    let measured = |entry: &samples::Entry, variant: &str| {
        let path = bench::path(entry.name, variant, "json");
        settings.resume && platform.stored(&path).is_some()
    };
    let scenarios = match settings.sample.as_deref() {
        Some(scenarios::NAME) => scenarios::all(),
        _ => Vec::new(),
    };
    // A benchmark also says what it could not run.
    let left_out: Vec<_> = match scenarios.is_empty() {
        true => (samples::ALL.iter())
            .filter(|entry| settings.benchmark.is_some() && !(entry.needs)(&extras))
            .filter(|entry| all || settings.sample.as_deref() == Some(entry.name))
            .map(|entry| (entry, ""))
            .collect(),
        false => (scenarios.iter())
            .filter(|s| !s.usable(&extras))
            .map(|s| (s.entry, s.variant))
            .collect(),
    };
    let plan: Vec<_> = match settings.sample.as_deref() {
        _ if !scenarios.is_empty() => (scenarios.iter())
            .filter(|s| s.usable(&extras))
            .map(|s| samples::find(&list, &samples::full_name(s.entry, s.variant)))
            .collect::<Result<_>>()?,
        Some(_) if !all && !left_out.is_empty() => Vec::new(),
        _ if all => samples::choices(&list).collect(),
        Some(name) if samples::menu_screen(name).is_none() => [samples::find(&list, name)?].into(),
        _ => Vec::new(),
    };
    let mut plan = (plan.into_iter()).filter(|&(at, variant)| !measured(list[at], variant));
    let mut now = plan.next();
    let gpu = device.properties();
    if let Ok(name) = gpu.device_name_as_c_str() {
        platform.log(format_args!("GPU {}", name.to_string_lossy()));
    }
    let missing = extras.missing();
    if !missing.is_empty() {
        platform.log(format_args!("this GPU has no {}", missing.join(", ")));
    }
    let screen = Screen::open(platform, &device, output, settings.large)?;
    let context = Context {
        device: &device,
        platform,
        extent: screen.extent,
        color: FORMAT.format,
        depth: screen.depth.info().format,
        features,
        extras,
        screen: screen.mode,
        modes: &screen.modes,
        watch: Rc::new(Watch::new(
            platform,
            settings.patience().map(|s| u64::from(s) * 1_000_000_000),
        )),
        reference: settings.reference,
        live: !settings.counted(),
        choices: &list,
        last: Cell::new(None),
        place: Rc::default(),
        title: Rc::new(Cell::new(match settings.counted() {
            true => Title::default(),
            false => Title::load(platform),
        })),
        variant: Cell::new(""),
    };
    platform.log(format_args!(
        "L1 and R1 change the sample, Options opens the menu and leaves it"
    ));
    for &(entry, variant) in &left_out {
        if let Some(protocol) = settings.benchmark {
            let console = settings.console.as_ref();
            let mut document = bench::Document::new(&context, protocol, entry, variant, console);
            document.omit("the GPU lacks what the sample needs");
            document.save(&context)?;
        }
    }
    if settings.check {
        checks::run(&context)?;
    }
    if let Some(theme) = &settings.window {
        context.title.set(Title::shown(theme));
    }
    // The screen of the menu that a test run names. It is only the first one.
    let first = settings.sample.as_deref().and_then(samples::menu_screen);
    let mut first = first.unwrap_or("");
    let mut window = None;
    // Checks and benchmarks do not end in the menu.
    let menu = settings.benchmark.is_none() && !settings.check;
    while menu || now.is_some() {
        let screen_name = core::mem::take(&mut first);
        let menu = (&samples::menu::ENTRY, screen_name);
        let (entry, variant) = now.map_or(menu, |(at, v)| (list[at], v));
        let last = now.map(|(at, _)| at);
        context.last.set(last.or(context.last.get()));
        context.variant.set(variant);
        let end = match settings.benchmark {
            Some(usual) => {
                let own = |s: &&Scenario| s.entry.name == entry.name && s.variant == variant;
                let protocol = scenarios
                    .iter()
                    .find(own)
                    .map_or(usual, |s| s.protocol(usual));
                benchmark(&context, &screen, entry, settings, protocol)
            }
            None => play(&context, &screen, entry, settings, None, &mut window),
        };
        // What did the program do when a wait took too long?
        let end = end.inspect_err(|error| {
            if matches!(error, Error::Vulkan(ps5_vulkan::Error::Timeout(_))) {
                context.watch.tell(platform);
            }
        })?;
        now = match (end, now) {
            (End::Open(next), _) => Some((next, "")),
            (End::Move(places), Some((at, _))) => Some(((at + places) % list.len(), "")),
            (End::Counted, _) => match plan.next() {
                None => break,
                next => next,
            },
            (End::Leave, Some(_)) if !settings.counted() => None,
            _ => break,
        };
    }
    drop((window, screen));
    // Releasing the swapchain waits for the GPU again, and cannot fail aloud.
    if device.retained() {
        return Err(Error::Data("the GPU did not finish"));
    }
    if !device.close() || !instance.close() {
        return Err(Error::Data("objects left behind"));
    }
    platform.log(format_args!("everything was released"));
    Ok(())
}
