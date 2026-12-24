// SPDX-License-Identifier: GPL-3.0-or-later
//! The display, the frames and the life of one sample.
use crate::{
    Error, Platform, Result, SLOTS, Settings,
    input::{Input, PadSample, button},
    picture, samples,
};
use alloc::{format, vec::Vec};
use ps5_vulkan::{
    Device, DisplayMode, Frame, Image, ImageInfo, ImageUse, ImageView, Instance, Output, Pending,
    Recording, Surface, Swapchain, SwapchainInfo, vk,
};

const FORMAT: vk::SurfaceFormatKHR = vk::SurfaceFormatKHR {
    format: vk::Format::B8G8R8A8_UNORM,
    color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
};
/// Size of the picture without a display.
const HEADLESS: vk::Extent2D = vk::Extent2D {
    width: 1920,
    height: 1080,
};
pub(crate) const WAIT_NS: u64 = 5_000_000_000;
/// Time step of counted runs, which must draw the same every time.
const STEP: f32 = 1.0 / 60.0;
/// A pause of the system must not make the scene jump.
const LONGEST_STEP: f32 = 0.1;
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
}

/// One scene.
pub trait Sample {
    /// Move the scene forward.
    fn step(&mut self, input: &Input, seconds: f32);

    /// Record the scene.
    ///
    /// # Safety
    /// `frame` must be inside a dynamic rendering pass over the whole screen,
    /// with the formats of the [`Context`], one color and one depth attachment,
    /// both cleared. The GPU must have finished the previous frame with the
    /// same `slot`, which is below [`SLOTS`].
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

fn open_device(instance: &Instance) -> Result<(Device, vk::PhysicalDeviceFeatures)> {
    let gpu = instance.physical_device()?;
    let mut modern = vk::PhysicalDeviceVulkan13Features::default();
    let mut found = vk::PhysicalDeviceFeatures2::default().push_next(&mut modern);
    gpu.features(&mut found);
    let found = found.features;
    if modern.dynamic_rendering == vk::FALSE {
        return Err(ps5_vulkan::Error::Unsupported("dynamic rendering").into());
    }
    let features = vk::PhysicalDeviceFeatures {
        sampler_anisotropy: found.sampler_anisotropy,
        fill_mode_non_solid: found.fill_mode_non_solid,
        ..Default::default()
    };
    let mut modern = vk::PhysicalDeviceVulkan13Features::default().dynamic_rendering(true);
    let mut wanted = vk::PhysicalDeviceFeatures2::default()
        .features(features)
        .push_next(&mut modern);
    let device = Device::with_features(&gpu, &[], &mut wanted)?;
    Ok((device, features))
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

struct Screen {
    chain: Swapchain,
    views: Vec<ImageView>,
    depth: Image,
    extent: vk::Extent2D,
}

impl Screen {
    fn open(platform: &dyn Platform, device: &Device, output: Output) -> Result<Self> {
        let (surface, extent) = match output {
            Output::Headless => (Surface::headless(device)?, HEADLESS),
            Output::Display => {
                let modes = device.display_modes()?;
                for m in &modes {
                    let vk::Extent2D { width, height } = m.extent;
                    platform.log(format_args!("mode {width}x{height} at {} mHz", m.refresh));
                }
                let mode = choose(&modes).ok_or(ps5_vulkan::Error::Unsupported("display modes"))?;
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
        let mut aspect = vk::ImageAspectFlags::DEPTH;
        if format == vk::Format::D32_SFLOAT_S8_UINT {
            aspect |= vk::ImageAspectFlags::STENCIL;
        }
        let depth = ImageInfo {
            format,
            extent,
            levels: 1,
            usage: vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
            aspect,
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
        })
    }

    /// Open the pass that [`Sample::draw`] expects.
    ///
    /// # Safety
    /// `frame` is new, and `index` is its image.
    unsafe fn begin(&self, frame: &mut Recording, index: usize) {
        let view = &self.views[index];
        frame.keep(view);
        frame.keep(&self.depth);
        unsafe { frame.transition(ImageUse::Discard, ImageUse::Color) };
        let stages = vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
            | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
        // Both frames in flight use this image, one after the other.
        let depth = vk::ImageMemoryBarrier::default()
            .image(self.depth.raw())
            .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(
                vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            )
            .new_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(self.depth.range());
        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(view.raw())
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)];
        let far = vk::RenderingAttachmentInfo::default()
            .image_view(self.depth.view())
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
        let viewport = vk::Viewport::default()
            .width(self.extent.width as f32)
            .height(self.extent.height as f32)
            .max_depth(1.0);
        let (api, commands) = frame.raw();
        unsafe {
            api.cmd_pipeline_barrier(
                commands,
                stages,
                stages,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[depth],
            );
            api.cmd_begin_rendering(commands, &info);
            api.cmd_set_viewport(commands, 0, &[viewport]);
            api.cmd_set_scissor(commands, 0, &[self.extent.into()]);
        }
    }

    /// Draw and show one frame. `copy` also reads the picture back.
    fn show(
        &self,
        frame: Frame,
        sample: &mut dyn Sample,
        slot: usize,
        copy: bool,
    ) -> Result<Pending> {
        let acquired = frame.acquire(&self.chain, WAIT_NS)?;
        let index = acquired.index();
        let mut frame = acquired.begin()?;
        // One pass over the frame's own image. The caller waited for `slot`.
        unsafe {
            self.begin(&mut frame, index);
            sample.draw(&mut frame, slot)?;
            let (api, commands) = frame.raw();
            api.cmd_end_rendering(commands);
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
        let mut pending = frame.finish()?.submit()?;
        pending.present()?;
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

/// Run one sample to its end.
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
    let entry = samples::find(settings.sample.as_deref())?;
    platform.log(format_args!("sample {}: {}", entry.name, entry.controls));
    platform.log(format_args!("Options leaves"));
    let instance = unsafe { Instance::new(lookup, c"Vulkan Rust Samples", output) }?;
    let (device, features) = open_device(&instance)?;
    let gpu = device.properties();
    if let Ok(name) = gpu.device_name_as_c_str() {
        platform.log(format_args!("GPU {}", name.to_string_lossy()));
    }
    let screen = Screen::open(platform, &device, output)?;
    let mut sample = (entry.create)(&Context {
        device: &device,
        platform,
        extent: screen.extent,
        color: FORMAT.format,
        depth: screen.depth.info().format,
        features,
    })?;
    let mut slots = Vec::with_capacity(SLOTS);
    for _ in 0..SLOTS {
        slots.push(Some(Slot::Rest(Frame::new(&device, 1)?)));
    }

    let start = platform.now();
    let (mut last, mut report, mut reported) = (start, start, 0);
    let mut input = Input::default();
    let mut pad = [PadSample::default(); 64];
    // The press that opened the title is not for the sample.
    let count = platform.pad(&mut pad).min(pad.len());
    input.update(&pad[..count]);
    // The picture is the last frame, drawn with a frame of its own.
    let normal = settings
        .frames
        .map(|n| u64::from(n) - u64::from(settings.screenshot));
    let mut frames = 0;
    while normal.is_none_or(|n| frames < n) {
        let count = platform.pad(&mut pad).min(pad.len());
        input.update(&pad[..count]);
        if input.pressed != 0 {
            platform.log(format_args!("pressed {:#x}", input.pressed));
        }
        if input.pressed(button::OPTIONS) {
            platform.log(format_args!("the user leaves"));
            break;
        }
        let slot = frames as usize % SLOTS;
        let Some(frame) = slots[slot].take() else {
            return Err(Error::Data("frame slot"));
        };
        let frame = frame.rest()?;
        let now = platform.now();
        let passed = (now.saturating_sub(last) as f32 / 1e9).min(LONGEST_STEP);
        last = now;
        // Counted runs draw the same with any controller.
        match settings.frames {
            Some(_) => sample.step(&Input::default(), STEP),
            None => sample.step(&input, passed),
        }
        slots[slot] = Some(Slot::Busy(screen.show(frame, &mut *sample, slot, false)?));
        frames += 1;
        if now.saturating_sub(report) >= REPORT_NS {
            let fps = (frames - reported) as f64 * 1e9 / (now - report) as f64;
            platform.log(format_args!("{fps:.1} fps"));
            (report, reported) = (now, frames);
        }
    }
    for slot in slots.into_iter().flatten() {
        slot.rest()?;
    }
    if settings.screenshot && normal == Some(frames) {
        let vk::Extent2D { width, height } = screen.extent;
        let (width, height) = (width as usize, height as usize);
        let frame = Frame::new(&device, width * height)?;
        sample.step(&Input::default(), STEP);
        let frame = screen
            .show(frame, &mut *sample, 0, true)?
            .wait(WAIT_NS)
            .map_err(Error::from)?;
        frames += 1;
        let path = format!("screenshots/{}.ppm", entry.name);
        if !platform.write(&path, &picture::ppm(frame.readback(), width, height)) {
            return Err(Error::File(path));
        }
        platform.log(format_args!("saved {path}"));
    }
    let seconds = platform.now().saturating_sub(start) as f64 / 1e9;
    device.wait_idle()?;
    drop((sample, screen));
    // Releasing the swapchain waits for the GPU again, and cannot fail aloud.
    if device.retained() {
        return Err(Error::Data("the GPU did not finish"));
    }
    if !device.close() || !instance.close() {
        return Err(Error::Data("objects left behind"));
    }
    platform.log(format_args!(
        "sample {}: ok, {frames} frames in {seconds:.1} s, {:.1} fps",
        entry.name,
        frames as f64 / seconds.max(1e-9)
    ));
    Ok(())
}
