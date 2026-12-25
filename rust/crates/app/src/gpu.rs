// SPDX-License-Identifier: GPL-3.0-or-later
//! Helpers that every sample shares: uploads, samplers and shader code.
use crate::{Context, Error as Failure, Result, SLOTS, ktx::Ktx, model::Picture, run::WAIT_NS};
use alloc::vec::Vec;
use ps5_vulkan::{
    Buffer, Error, Image, ImageInfo, Place, Sampler,
    vk::{self, AccessFlags as Access, ImageLayout as Layout, PipelineStageFlags as Stage},
};

/// Values without padding or invalid bits.
///
/// # Safety
/// Every byte of the type must be initialized.
pub unsafe trait Plain: Copy {}
unsafe impl Plain for f32 {}
unsafe impl Plain for u32 {}
unsafe impl Plain for vk::DrawIndexedIndirectCommand {}
unsafe impl<T: Plain, const N: usize> Plain for [T; N] {}

pub fn bytes<T: Plain>(items: &[T]) -> &[u8] {
    unsafe { core::slice::from_raw_parts(items.as_ptr().cast(), size_of_val(items)) }
}

/// Turn a SPIR-V file into words while compiling.
pub const fn words<const N: usize>(file: &[u8]) -> [u32; N] {
    assert!(file.len() == N * 4);
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        let at = i * 4;
        out[i] = u32::from_le_bytes([file[at], file[at + 1], file[at + 2], file[at + 3]]);
        i += 1;
    }
    assert!(out[0] == 0x0723_0203);
    out
}

/// Include a compiled shader of the repository. Those of the interface kit are
/// in `rust/shaders`.
macro_rules! shader {
    (kit $path:literal) => {
        $crate::gpu::shader!(in "/../../shaders/kit/", $path)
    };
    ($path:literal) => {
        $crate::gpu::shader!(in "/../../../shaders/glsl/", $path)
    };
    (in $folder:literal, $path:literal) => {{
        const FILE: &[u8] =
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), $folder, $path));
        static WORDS: [u32; FILE.len() / 4] = $crate::gpu::words(FILE);
        &WORDS
    }};
}
pub(crate) use shader;

/// Make a buffer in the GPU's memory with these contents.
pub fn buffer(context: &Context<'_>, data: &[u8], usage: vk::BufferUsageFlags) -> Result<Buffer> {
    let device = context.device;
    let staging = Buffer::with(device, data, vk::BufferUsageFlags::TRANSFER_SRC)?;
    let usage = usage | vk::BufferUsageFlags::TRANSFER_DST;
    let buffer = Buffer::new(device, data.len(), usage, Place::Device)?;
    let region = vk::BufferCopy::default().size(data.len() as u64);
    let visible = vk::MemoryBarrier::default()
        .src_access_mask(Access::TRANSFER_WRITE)
        .dst_access_mask(Access::MEMORY_READ);
    // The two buffers have this size, and nothing else uses them yet.
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            api.cmd_copy_buffer(commands, staging.raw(), buffer.raw(), &[region]);
            api.cmd_pipeline_barrier(
                commands,
                Stage::TRANSFER,
                Stage::ALL_COMMANDS,
                vk::DependencyFlags::empty(),
                &[visible],
                &[],
                &[],
            );
        })
    }?;
    Ok(buffer)
}

/// Make one buffer per frame in flight for values that change every frame.
pub fn uniforms(context: &Context<'_>, size: usize) -> Result<Vec<Buffer>> {
    let usage = vk::BufferUsageFlags::UNIFORM_BUFFER;
    (0..SLOTS)
        .map(|_| Ok(Buffer::new(context.device, size, usage, Place::Host)?))
        .collect()
}

/// Describe a sampler over all levels. More than one sample along steep
/// surfaces is used only if the GPU can.
pub fn sampling(
    context: &Context<'_>,
    filter: vk::Filter,
    address: vk::SamplerAddressMode,
    steep: f32,
) -> vk::SamplerCreateInfo<'static> {
    let most = context.device.properties().limits.max_sampler_anisotropy;
    vk::SamplerCreateInfo::default()
        .mag_filter(filter)
        .min_filter(filter)
        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
        .address_mode_u(address)
        .address_mode_v(address)
        .address_mode_w(address)
        .anisotropy_enable(steep > 1.0 && context.features.sampler_anisotropy == vk::TRUE)
        .max_anisotropy(steep.min(most))
        .max_lod(vk::LOD_CLAMP_NONE)
}

/// Make the sampler of [`sampling`].
pub fn sampler(
    context: &Context<'_>,
    filter: vk::Filter,
    address: vk::SamplerAddressMode,
    steep: f32,
) -> Result<Sampler> {
    let info = sampling(context, filter, address, steep);
    Ok(unsafe { Sampler::new(context.device, &info) }?)
}

/// What a KTX file holds.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Flat,
    Cube,
    Array,
}

fn open(context: &Context<'_>, path: &str) -> Result<Vec<u8>> {
    let file = context.platform.read(path);
    file.ok_or_else(|| Failure::File(path.into()))
}

/// Read the first level of a KTX file, and make the others here.
pub fn reduced(context: &Context<'_>, path: &str) -> Result<Image> {
    let file = open(context, path)?;
    let ktx = Ktx::parse(&file)?;
    if (ktx.faces, ktx.layers, ktx.format) != (1, 0, vk::Format::R8G8B8A8_UNORM) {
        return Err(Failure::Data("KTX shape"));
    }
    let picture = Picture {
        width: ktx.width,
        height: ktx.height,
        pixels: ktx.levels[0].to_vec(),
    };
    texture(context, &picture, true)
}

/// Read a KTX file with its own levels.
pub fn read(context: &Context<'_>, path: &str, shape: Shape) -> Result<Image> {
    let file = open(context, path)?;
    let ktx = Ktx::parse(&file)?;
    if of(&ktx) != shape {
        return Err(Failure::Data("KTX shape"));
    }
    load(context, &ktx)
}

fn of(ktx: &Ktx<'_>) -> Shape {
    match (ktx.faces, ktx.layers) {
        (6, _) => Shape::Cube,
        (_, 0) => Shape::Flat,
        _ => Shape::Array,
    }
}

/// Bring a parsed file to the GPU. The caller knows that it can read the format.
pub fn load(context: &Context<'_>, ktx: &Ktx<'_>) -> Result<Image> {
    let layers = ktx.faces * ktx.layers.max(1);
    let info = ImageInfo {
        format: ktx.format,
        extent: vk::Extent2D {
            width: ktx.width,
            height: ktx.height,
        },
        levels: ktx.levels.len() as u32,
        samples: vk::SampleCountFlags::TYPE_1,
        usage: vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
        aspect: vk::ImageAspectFlags::COLOR,
    };
    let device = context.device;
    let image = match of(ktx) {
        Shape::Flat => Image::new(device, &info),
        Shape::Cube => Image::cube(device, &info),
        Shape::Array => Image::array(device, &info, layers),
    }?;
    let staging = Buffer::with(
        device,
        &ktx.levels.concat(),
        vk::BufferUsageFlags::TRANSFER_SRC,
    )?;
    let mut offset = 0;
    let mut regions = Vec::with_capacity(ktx.levels.len());
    for (level, bytes) in (0..).zip(&ktx.levels) {
        let region = vk::BufferImageCopy::default()
            .buffer_offset(offset)
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: info.aspect,
                mip_level: level,
                base_array_layer: 0,
                layer_count: layers,
            })
            .buffer_row_length(ktx.row(level))
            .image_extent(vk::Extent3D {
                width: ktx.size(level).0,
                height: ktx.size(level).1,
                depth: 1,
            });
        regions.push(region);
        offset += bytes.len() as u64;
    }
    let barrier = vk::ImageMemoryBarrier::default()
        .image(image.raw())
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .subresource_range(image.range());
    let target = Layout::TRANSFER_DST_OPTIMAL;
    let before = barrier
        .new_layout(target)
        .dst_access_mask(Access::TRANSFER_WRITE);
    let after = barrier
        .old_layout(target)
        .new_layout(Layout::SHADER_READ_ONLY_OPTIMAL)
        .src_access_mask(Access::TRANSFER_WRITE)
        .dst_access_mask(Access::SHADER_READ);
    let none = vk::DependencyFlags::empty();
    // The regions fill the image from bytes that the parser counted.
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            let (copy, all) = (Stage::TRANSFER, Stage::ALL_COMMANDS);
            api.cmd_pipeline_barrier(commands, copy, copy, none, &[], &[], &[before]);
            let (from, to) = (staging.raw(), image.raw());
            api.cmd_copy_buffer_to_image(commands, from, to, target, &regions);
            api.cmd_pipeline_barrier(commands, copy, all, none, &[], &[], &[after]);
        })
    }?;
    Ok(image)
}

/// Make a texture, with all of its smaller levels if `reduce` is set.
pub fn texture(context: &Context<'_>, picture: &Picture, reduce: bool) -> Result<Image> {
    let extent = vk::Extent2D {
        width: picture.width,
        height: picture.height,
    };
    let format = vk::Format::R8G8B8A8_UNORM;
    upload(context, format, extent, &picture.pixels, reduce)
}

/// Make a texture of any color format, from rows without gaps.
pub fn upload(
    context: &Context<'_>,
    format: vk::Format,
    extent: vk::Extent2D,
    pixels: &[u8],
    reduce: bool,
) -> Result<Image> {
    let usage = vk::BufferUsageFlags::TRANSFER_SRC;
    let staging = Buffer::with(context.device, pixels, usage)?;
    paint(context, format, extent, &staging, reduce)
}

/// The same from a buffer, which nothing else may use now.
pub fn paint(
    context: &Context<'_>,
    format: vk::Format,
    extent: vk::Extent2D,
    pixels: &Buffer,
    reduce: bool,
) -> Result<Image> {
    let device = context.device;
    let wanted = vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR
        | vk::FormatFeatureFlags::BLIT_SRC
        | vk::FormatFeatureFlags::BLIT_DST;
    if !device.format_features(format).contains(wanted) {
        return Err(Error::Unsupported("texture format").into());
    }
    let info = ImageInfo {
        format,
        extent,
        levels: if reduce {
            ps5_vulkan::levels(extent)
        } else {
            1
        },
        samples: vk::SampleCountFlags::TYPE_1,
        usage: vk::ImageUsageFlags::TRANSFER_DST
            | vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::SAMPLED,
        aspect: vk::ImageAspectFlags::COLOR,
    };
    let image = Image::new(device, &info)?;
    // The caller gives every pixel, and nothing else uses the objects.
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            fill(api, commands, pixels, &image);
        })
    }?;
    Ok(image)
}

/// Record the copy to the first level and the reduction to the others.
unsafe fn fill(
    api: &ps5_vulkan::ash::Device,
    commands: vk::CommandBuffer,
    from: &Buffer,
    image: &Image,
) {
    let info = image.info();
    let barrier = |first, count, old, new, source, target, stage| {
        let barrier = vk::ImageMemoryBarrier::default()
            .image(image.raw())
            .old_layout(old)
            .new_layout(new)
            .src_access_mask(source)
            .dst_access_mask(target)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(vk::ImageSubresourceRange {
                base_mip_level: first,
                level_count: count,
                ..image.range()
            });
        let none = vk::DependencyFlags::empty();
        unsafe {
            api.cmd_pipeline_barrier(commands, Stage::TRANSFER, stage, none, &[], &[], &[barrier])
        };
    };
    let layers = |level: u32| vk::ImageSubresourceLayers {
        aspect_mask: info.aspect,
        mip_level: level,
        base_array_layer: 0,
        layer_count: 1,
    };
    let corner = |level: u32| vk::Offset3D {
        x: (info.extent.width >> level).max(1) as i32,
        y: (info.extent.height >> level).max(1) as i32,
        z: 1,
    };
    let (write, read) = (Access::TRANSFER_WRITE, Access::TRANSFER_READ);
    let (target, source) = (Layout::TRANSFER_DST_OPTIMAL, Layout::TRANSFER_SRC_OPTIMAL);
    barrier(
        0,
        info.levels,
        Layout::UNDEFINED,
        target,
        Access::empty(),
        write,
        Stage::TRANSFER,
    );
    let region = vk::BufferImageCopy::default()
        .image_subresource(layers(0))
        .image_extent(info.extent.into());
    unsafe {
        api.cmd_copy_buffer_to_image(commands, from.raw(), image.raw(), target, &[region]);
    }
    for level in 1..info.levels {
        // Each level is read once, right after it was written.
        barrier(level - 1, 1, target, source, write, read, Stage::TRANSFER);
        let region = vk::ImageBlit::default()
            .src_subresource(layers(level - 1))
            .src_offsets([vk::Offset3D::default(), corner(level - 1)])
            .dst_subresource(layers(level))
            .dst_offsets([vk::Offset3D::default(), corner(level)]);
        unsafe {
            api.cmd_blit_image(
                commands,
                image.raw(),
                source,
                image.raw(),
                target,
                &[region],
                vk::Filter::LINEAR,
            );
        }
    }
    let (last, shader) = (info.levels - 1, Layout::SHADER_READ_ONLY_OPTIMAL);
    let sampled = Access::SHADER_READ;
    if last > 0 {
        barrier(0, last, source, shader, read, sampled, Stage::ALL_COMMANDS);
    }
    barrier(last, 1, target, shader, write, sampled, Stage::ALL_COMMANDS);
}
