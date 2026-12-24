// SPDX-License-Identifier: GPL-3.0-or-later
//! Helpers that every sample shares: uploads and shader code.
use crate::{Context, Result, model::Picture, run::WAIT_NS};
use ps5_vulkan::{
    Buffer, Error, Image, ImageInfo, Place,
    vk::{self, AccessFlags as Access, ImageLayout as Layout, PipelineStageFlags as Stage},
};

/// Values without padding or invalid bits.
///
/// # Safety
/// Every byte of the type must be initialized.
pub unsafe trait Plain: Copy {}
unsafe impl Plain for f32 {}
unsafe impl Plain for u32 {}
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

/// Include a compiled shader of the repository.
macro_rules! shader {
    ($path:literal) => {{
        const FILE: &[u8] = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../shaders/glsl/",
            $path
        ));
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

/// Make a texture with all of its smaller levels.
pub fn texture(context: &Context<'_>, picture: &Picture) -> Result<Image> {
    let device = context.device;
    let format = vk::Format::R8G8B8A8_UNORM;
    let wanted = vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR
        | vk::FormatFeatureFlags::BLIT_SRC
        | vk::FormatFeatureFlags::BLIT_DST;
    if !device.format_features(format).contains(wanted) {
        return Err(Error::Unsupported("texture format").into());
    }
    let extent = vk::Extent2D {
        width: picture.width,
        height: picture.height,
    };
    let info = ImageInfo {
        format,
        extent,
        levels: ps5_vulkan::levels(extent),
        usage: vk::ImageUsageFlags::TRANSFER_DST
            | vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::SAMPLED,
        aspect: vk::ImageAspectFlags::COLOR,
    };
    let image = Image::new(device, &info)?;
    let staging = Buffer::with(device, &picture.pixels, vk::BufferUsageFlags::TRANSFER_SRC)?;
    // The picture has four bytes per pixel, and nothing else uses the objects.
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            fill(api, commands, &staging, &image);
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
