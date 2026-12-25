// SPDX-License-Identifier: GPL-3.0-or-later
//! What the GPU really does, compared with what the CPU expects. For the parts
//! that have no picture. A test run with `check` runs all of them.
use crate::{
    Context, Error, Result,
    camera::Camera,
    cloth::{Cloth, STEP, at_rest, stretch},
    culling::{Culling, LODS, View},
    draw::{self, Look},
    gpu::{self, shader},
    model::moved,
    run::WAIT_NS,
    samples::{
        computecloth::forces,
        computecullandlod::scatter,
        gltfskinning::{self, BEFORE_JOINTS, UNIFORM},
        terraintessellation::{TEXELS, height, heights},
    },
};
use alloc::{format, vec, vec::Vec};
use core::f32::consts::FRAC_PI_2;
use glam::{Quat, Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Image, ImageInfo, ImagePart, Pipeline,
    PipelineLayout, Place, Role, Slot, Stage, ash, levels, vk,
};

type Check = fn(&Context<'_>) -> Result<()>;

const ALL: &[(&str, Check)] = &[
    ("storage images", storage_images),
    ("image parts", image_parts),
    ("skins", skins),
    ("culling", culling),
    ("cloth", cloth),
    ("land", land),
    ("patches", patches),
];

/// Run every check. The log has one line for each, and the first one that fails
/// ends the program.
pub fn run(context: &Context<'_>) -> Result<()> {
    for (name, check) in ALL {
        match check(context) {
            Ok(()) => context.platform.log(format_args!("check {name}: ok")),
            Err(error) => {
                context.platform.log(format_args!("check {name}: {error}"));
                return Err(error);
            }
        }
    }
    Ok(())
}

const COMPUTE: vk::ShaderStageFlags = vk::ShaderStageFlags::COMPUTE;
const CANVAS: vk::Format = vk::Format::R8G8B8A8_UNORM;

/// A compute shader with one set of resources.
struct Work {
    set: DescriptorSet,
    layout: PipelineLayout,
    pipeline: Pipeline,
}

impl Work {
    fn new(
        context: &Context<'_>,
        code: &[u32],
        resources: &[(vk::DescriptorType, Binding<'_>)],
    ) -> Result<Self> {
        let slots: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, (kind, _))| Slot::new(binding, *kind, COMPUTE))
            .collect();
        let slots = DescriptorLayout::new(context.device, &slots)?;
        let bindings: Vec<_> = resources.iter().map(|(_, binding)| *binding).collect();
        let set = DescriptorSet::new(&slots, &bindings)?;
        let words = vk::PushConstantRange::default()
            .stage_flags(COMPUTE)
            .size(4);
        let layout = PipelineLayout::new(context.device, &[&slots], &[words])?;
        // The checks' shaders have these resources and at most this constant.
        let pipeline = unsafe { Pipeline::compute(&layout, &Stage::new(COMPUTE, code)) }?;
        Ok(Self {
            set,
            layout,
            pipeline,
        })
    }

    /// Run it once for every pixel, in groups of 8x8.
    ///
    /// # Safety
    /// The images must be in the layouts of their bindings.
    unsafe fn record(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        word: u32,
        size: vk::Extent2D,
    ) {
        let point = vk::PipelineBindPoint::COMPUTE;
        let (layout, sets) = (self.layout.raw(), [self.set.raw()]);
        unsafe {
            api.cmd_bind_pipeline(commands, point, self.pipeline.raw());
            api.cmd_bind_descriptor_sets(commands, point, layout, 0, &sets, &[]);
            api.cmd_push_constants(commands, layout, COMPUTE, 0, &word.to_ne_bytes());
            api.cmd_dispatch(commands, size.width.div_ceil(8), size.height.div_ceil(8), 1);
        }
    }
}

/// Let the CPU read what these stages wrote to buffers.
unsafe fn show(api: &ash::Device, commands: vk::CommandBuffer) {
    let shown = vk::MemoryBarrier::default()
        .src_access_mask(vk::AccessFlags::SHADER_WRITE | vk::AccessFlags::TRANSFER_WRITE)
        .dst_access_mask(vk::AccessFlags::HOST_READ);
    unsafe {
        api.cmd_pipeline_barrier(
            commands,
            vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::HOST,
            vk::DependencyFlags::empty(),
            &[shown],
            &[],
            &[],
        );
    }
}

/// Memory for one word per pixel, all wrong until something writes it.
fn paper(context: &Context<'_>, size: vk::Extent2D) -> Result<Buffer> {
    let words = vec![0xdead_beef_u32; (size.width * size.height) as usize];
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST;
    Ok(Buffer::with(context.device, gpu::bytes(&words), usage)?)
}

/// The words of a buffer that the GPU finished.
fn words(buffer: &Buffer) -> Result<Vec<u32>> {
    let mut bytes = vec![0; buffer.size()];
    unsafe { buffer.read(0, &mut bytes) }?;
    let words = bytes.chunks_exact(4);
    Ok(words
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}

/// Every pixel must be `color(x, y)`.
fn compare(
    context: &Context<'_>,
    what: &str,
    found: &[u32],
    width: u32,
    color: impl Fn(u32, u32) -> u32,
) -> Result<()> {
    let wrong = |(at, &word): (u32, &u32)| {
        let (x, y) = (at % width, at / width);
        (word != color(x, y)).then_some((x, y, word))
    };
    let mut wrong = (0..).zip(found).filter_map(wrong);
    let Some((x, y, word)) = wrong.next() else {
        return Ok(());
    };
    let (expected, more) = (color(x, y), wrong.count());
    context.platform.log(format_args!(
        "{what}: {word:#010x} at {x},{y} instead of {expected:#010x}, and {more} more"
    ));
    Err(Error::Data("what the GPU wrote"))
}

/// What `paint.comp` writes.
fn color(seed: u32) -> impl Fn(u32, u32) -> u32 {
    move |x, y| (x & 255) | (y & 255) << 8 | (x >> 8 | (y >> 8) << 4) << 16 | (seed & 255) << 24
}

/// Paint two images in turn. Copies and shaders must find the same colors.
fn storage_images(context: &Context<'_>) -> Result<()> {
    let device = context.device;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    for (width, height) in [(256, 256), (257, 259)] {
        let extent = vk::Extent2D { width, height };
        let info = ImageInfo {
            format: CANVAS,
            extent,
            levels: 1,
            samples: vk::SampleCountFlags::TYPE_1,
            usage: vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC,
            aspect: vk::ImageAspectFlags::COLOR,
        };
        // One for each frame in flight.
        let mut slots = Vec::new();
        for _ in 0..crate::SLOTS {
            let image = Image::new(device, &info)?;
            let (copied, seen) = (paper(context, extent)?, paper(context, extent)?);
            let kind = vk::DescriptorType::STORAGE_IMAGE;
            let resources = [(kind, Binding::StorageImage(&image))];
            let paint = Work::new(context, shader!("rust/checks/paint.comp.spv"), &resources)?;
            let resources = [
                (
                    vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
                    Binding::Texture(&image, &exact),
                ),
                (vk::DescriptorType::STORAGE_BUFFER, Binding::Storage(&seen)),
            ];
            let look = Work::new(context, shader!("rust/checks/look.comp.spv"), &resources)?;
            slots.push((image, copied, seen, paint, look));
        }
        let mut painted = [0; crate::SLOTS];
        for seed in 1..=4 {
            let slot = seed as usize % crate::SLOTS;
            let (image, copied, _, paint, look) = &slots[slot];
            let region = vk::BufferImageCopy::default()
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    layer_count: 1,
                    ..Default::default()
                })
                .image_extent(extent.into());
            // Each run ends before the next one starts.
            unsafe {
                device.run(WAIT_NS, |api, commands| {
                    image.change(api, commands, Role::NEW, Role::COMPUTE_STORAGE);
                    paint.record(api, commands, seed * 40, extent);
                    let (painted, read) = (Role::COMPUTE_STORAGE, Role::COMPUTE_TEXTURE);
                    image.change(api, commands, painted, read);
                    look.record(api, commands, 0, extent);
                    image.change(api, commands, read, Role::COPY_SOURCE);
                    let layout = Role::COPY_SOURCE.layout;
                    let (from, to) = (image.raw(), copied.raw());
                    api.cmd_copy_image_to_buffer(commands, from, layout, to, &[region]);
                    show(api, commands);
                })
            }?;
            painted[slot] = seed * 40;
            // The other image must still have its own colors.
            for ((_, copied, seen, ..), seed) in slots.iter().zip(painted) {
                if seed == 0 {
                    continue;
                }
                for (how, buffer) in [("copied", copied), ("read", seen)] {
                    let what = format!("{how} {width}x{height}");
                    compare(context, &what, &words(buffer)?, width, color(seed))?;
                }
            }
        }
    }
    // The driver says which formats work, and the others are refused.
    let format = vk::Format::R8G8B8A8_SRGB;
    let can = device.format_features(format);
    let can = can.contains(vk::FormatFeatureFlags::STORAGE_IMAGE);
    let info = ImageInfo {
        format,
        extent: vk::Extent2D {
            width: 8,
            height: 8,
        },
        levels: 1,
        samples: vk::SampleCountFlags::TYPE_1,
        usage: vk::ImageUsageFlags::STORAGE,
        aspect: vk::ImageAspectFlags::COLOR,
    };
    if Image::new(device, &info).is_ok() != can {
        return Err(Error::Data("storage image of another format"));
    }
    Ok(())
}

/// Paint every level of every layer on its own, then one of them again.
fn image_parts(context: &Context<'_>) -> Result<()> {
    const LAYERS: u32 = 4;
    let device = context.device;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let extent = vk::Extent2D {
        width: 37,
        height: 21,
    };
    let info = ImageInfo {
        format: CANVAS,
        extent,
        levels: levels(extent),
        samples: vk::SampleCountFlags::TYPE_1,
        usage: vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED,
        aspect: vk::ImageAspectFlags::COLOR,
    };
    let image = Image::array(device, &info, LAYERS)?;
    let mut parts = Vec::new();
    for layer in 0..LAYERS {
        for level in 0..info.levels {
            let part = ImagePart::new(&image, level, layer)?;
            let seen = paper(context, part.extent())?;
            let kind = vk::DescriptorType::STORAGE_IMAGE;
            let resources = [(kind, Binding::StoragePart(&part))];
            let paint = Work::new(context, shader!("rust/checks/paint.comp.spv"), &resources)?;
            let resources = [
                (
                    vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
                    Binding::TexturePart(&part, &exact),
                ),
                (vk::DescriptorType::STORAGE_BUFFER, Binding::Storage(&seen)),
            ];
            let look = Work::new(context, shader!("rust/checks/look.comp.spv"), &resources)?;
            parts.push((part, seen, paint, look, layer * 32 + level + 1));
        }
    }
    // From now on only the parts keep the image.
    drop(image);
    let again = info.levels as usize + 1;
    let (painted, read) = (Role::COMPUTE_STORAGE, Role::COMPUTE_TEXTURE);
    for round in 0..2 {
        if round == 1 {
            parts[again].4 = 200;
        }
        // Each run ends before the next one starts.
        unsafe {
            device.run(WAIT_NS, |api, commands| {
                for (at, (part, _, paint, _, seed)) in parts.iter().enumerate() {
                    // The second time, the others stay as they are.
                    if round == 0 || at == again {
                        part.change(api, commands, Role::NEW, painted);
                        paint.record(api, commands, *seed, part.extent());
                        part.change(api, commands, painted, read);
                    }
                }
                for (part, _, _, look, _) in &parts {
                    look.record(api, commands, 0, part.extent());
                }
                show(api, commands);
            })
        }?;
        for (part, seen, _, _, seed) in &parts {
            let range = part.range();
            let what = format!(
                "level {} of layer {}",
                range.base_mip_level, range.base_array_layer
            );
            let width = part.extent().width;
            compare(context, &what, &words(seen)?, width, color(*seed))?;
        }
    }
    Ok(())
}

/// Move every vertex of the robot, and do the same on the CPU.
fn skins(context: &Context<'_>) -> Result<()> {
    let (model, rig) = gltfskinning::robot(context)?;
    let bones: Vec<_> = model.bones.iter().map(|b| b.words()).collect();
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
    let vertices = gpu::buffer(context, gpu::bytes(&model.vertices), usage)?;
    let bones = gpu::buffer(context, gpu::bytes(&bones), usage)?;
    let usage = vk::BufferUsageFlags::UNIFORM_BUFFER;
    let joints = Buffer::with(context.device, &vec![0; UNIFORM], usage)?;
    let count = model.vertices.len() as u32;
    let size = |width| vk::Extent2D { width, height: 1 };
    let seen = paper(context, size(count * 6))?;
    let storage = vk::DescriptorType::STORAGE_BUFFER;
    let resources = [
        (
            vk::DescriptorType::UNIFORM_BUFFER,
            Binding::Uniform(&joints),
        ),
        (storage, Binding::Storage(&vertices)),
        (storage, Binding::Storage(&bones)),
        (storage, Binding::Storage(&seen)),
    ];
    let skin = Work::new(context, shader!("rust/checks/skin.comp.spv"), &resources)?;

    // At rest, with an elbow and the other knee at a right angle, and in the
    // middle of every movement.
    let mut bent = rig.rest();
    for joint in [6, 16] {
        if let Some(pose) = bent.get_mut(joint) {
            pose.turn = Quat::from_rotation_x(FRAC_PI_2);
        }
    }
    let mut poses = vec![rig.rest(), bent];
    for (at, clip) in rig.clips.iter().enumerate() {
        poses.extend([0.13, 0.4, 0.77].map(|part| rig.pose(at, clip.length * part)));
    }
    for (at, pose) in poses.iter().enumerate() {
        let palette = rig.palette(pose);
        let values: Vec<_> = palette.iter().map(|m| m.to_cols_array()).collect();
        // Each run ends before the next one starts.
        unsafe {
            joints.write(BEFORE_JOINTS * 4, gpu::bytes(&values))?;
            context.device.run(WAIT_NS, |api, commands| {
                skin.record(api, commands, count, size(count));
                show(api, commands);
            })
        }?;
        let found = words(&seen)?;
        let mut most = 0.0_f32;
        let all = found.chunks_exact(6).zip(&model.vertices);
        for ((found, vertex), bones) in all.zip(&model.bones) {
            let (place, normal) = moved(vertex, bones, &palette);
            let expected = place.to_array().into_iter().chain(normal.to_array());
            for (&found, expected) in found.iter().zip(expected) {
                let away = (f32::from_bits(found) - expected).abs();
                // Not a number is wrong too.
                most = most.max(if away.is_nan() { f32::INFINITY } else { away });
            }
        }
        if most > 1e-5 {
            let what = format_args!("pose {at}: a vertex is {most} away");
            context.platform.log(what);
            return Err(Error::Data("what the GPU wrote"));
        }
    }
    Ok(())
}

/// Choose among 1024 objects, and do the same on the CPU. The order of the
/// objects that the GPU found does not matter.
fn culling(context: &Context<'_>) -> Result<()> {
    const COUNT: usize = 1024;
    let camera = Camera {
        position: Vec3::new(0.0, 3.0, -70.0),
        rotation: Vec3::new(-7.0, 20.0, 0.0),
        near: 0.5,
        far: 300.0,
        flip: true,
        ..Camera::ORBIT
    };
    let limits = [9.0, 22.0, 62.0, 208.0];
    let seen = View::new(&camera, 16.0 / 9.0, limits, COUNT as u32);
    let open = [Vec4::W; 6];
    let with = |first: Vec4| {
        let mut planes = open;
        planes[3] = first;
        planes
    };
    // Balls that touch a plane, or miss it by very little, and balls at the end
    // of a level. All of these numbers are exact.
    let mut edges = scatter(COUNT as u32);
    for (at, object) in edges.iter_mut().enumerate() {
        let small = if at % 2 == 0 { 0.0 } else { 1.0 / 1024.0 };
        let far = [9.0, 22.0, 62.0, 208.0][at / 2 % 4] - small;
        let place = match at % 16 < 8 {
            true => [3.0 - small, 0.0, 0.0, 1.0],
            false => [0.0, far * 0.5, 0.0, 0.5],
        };
        object[..4].copy_from_slice(&place);
    }
    let exact = |planes| View {
        planes,
        eye: Vec3::ZERO,
        ..seen.clone()
    };
    let field = scatter(COUNT as u32);
    let all = COUNT as u32;
    let views = [
        ("a camera", &field, all, seen.clone(), true),
        (
            "no test",
            &field,
            all,
            View {
                test: false,
                ..seen.clone()
            },
            true,
        ),
        ("all seen", &field, all, exact(open), true),
        (
            "none seen",
            &field,
            all,
            exact(with(Vec4::NEG_W * 1000.0)),
            false,
        ),
        (
            "edges",
            &edges,
            all,
            exact(with(Vec4::new(1.0, 0.0, 0.0, -4.0))),
            false,
        ),
        (
            "half of them",
            &field,
            all,
            View {
                count: 500,
                ..seen.clone()
            },
            true,
        ),
        (
            "nothing",
            &field,
            all,
            View {
                count: 0,
                ..seen.clone()
            },
            true,
        ),
        (
            "no room",
            &field,
            16,
            View {
                test: false,
                ..seen.clone()
            },
            true,
        ),
    ];
    for (what, objects, capacity, view, rounded) in views {
        let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
        let buffer = gpu::buffer(context, gpu::bytes(objects), usage)?;
        let culling = Culling::new(context, &buffer, [[0, 3]; LODS], capacity, Place::Host)?;
        let mut done = Ok(());
        // The run ends before the next one starts.
        let (found, ids) = unsafe {
            context.device.run(WAIT_NS, |api, commands| {
                done = culling.record(api, commands, 0, &view);
            })?;
            (culling.found(0)?, culling.ids(0)?)
        };
        done?;
        let mut levels = vec![None; COUNT];
        let mut twice = 0;
        for (level, ids) in ids.iter().enumerate() {
            for &id in ids {
                let own = levels.get_mut(id as usize);
                let own = own.ok_or(Error::Data("what the GPU wrote"))?;
                twice += u32::from(own.replace(level).is_some());
            }
        }
        let (mut wrong, mut unsure, mut expected) = (0, 0, [0; LODS]);
        for (at, object) in objects.iter().enumerate() {
            let ball = Vec4::new(object[0], object[1], object[2], object[3]);
            let level = view.choose(ball).filter(|_| (at as u32) < view.count);
            if let Some(level) = level {
                expected[level] += 1;
            }
            let missing = levels[at].is_none() && capacity < all;
            if levels[at] != level && !missing {
                // The last bits of a sum may differ where it matters.
                let near = |size: f32| {
                    let ball = ball.truncate().extend(ball.w * size);
                    view.choose(ball) == levels[at]
                };
                match rounded && (near(0.9999) || near(1.0001)) {
                    true => unsure += 1,
                    false => wrong += 1,
                }
            }
        }
        let sum = |levels: [u32; LODS]| levels.iter().sum::<u32>();
        let fits = found.levels.iter().zip(&expected);
        let fits = fits.map(|(&found, &all)| found.abs_diff(all.min(capacity)));
        let full = fits.sum::<u32>() <= unsure;
        let kept = sum(found.levels) + found.dropped;
        if wrong + twice > 0 || !full || kept.abs_diff(sum(expected)) > unsure || unsure > 2 {
            context.platform.log(format_args!(
                "{what}: {wrong} wrong, {twice} twice, {unsure} unsure, {found:?} instead of \
                 {expected:?}"
            ));
            return Err(Error::Data("what the GPU wrote"));
        }
    }
    Ok(())
}

/// Move flags for two seconds, while the ball flies through them.
fn cloth(context: &Context<'_>) -> Result<()> {
    const STEPS: usize = 120;
    for side in [16, 64, 128] {
        let cloth = Cloth::new(context, side)?;
        let seen = paper(
            context,
            vk::Extent2D {
                width: side * 4,
                height: side,
            },
        )?;
        // Steps that one submission has must not matter, nor what was before.
        let mut runs: [Vec<Vec<u32>>; 3] = Default::default();
        let mut touched = 0;
        // The last one has a little more wind, by about ten rounding errors.
        for (run, (each, more)) in runs.iter_mut().zip([(1, 0.0), (3, 0.0), (1, 1e-6)]) {
            let mut steps: Vec<_> = (1..=STEPS).map(|at| forces(at as f32 * STEP)).collect();
            for force in &mut steps {
                force.wind *= 1.0 + more;
            }
            for (at, steps) in steps.chunks(each).enumerate() {
                // The run ends before the next one starts.
                unsafe {
                    context.device.run(WAIT_NS, |api, commands| {
                        if at == 0 {
                            cloth.restart(api, commands);
                        }
                        cloth.run(api, commands, 0, steps);
                        let size = seen.size() as u64;
                        let all = [vk::BufferCopy::default().size(size)];
                        let (from, to) = (cloth.places().raw(), seen.raw());
                        api.cmd_copy_buffer(commands, from, to, &all);
                        show(api, commands);
                    })?;
                    touched = touched.max(cloth.touching(0)?);
                }
                if (at + 1) * each % 3 == 0 {
                    run.push(words(&seen)?);
                }
            }
        }
        // Rounding errors must not decide what the picture shows after 60 steps.
        let place = |words: &[u32]| Vec3::from([words[0], words[1], words[2]].map(f32::from_bits));
        let pairs = runs[0][19].chunks_exact(4).zip(runs[2][19].chunks_exact(4));
        let mut drift: Vec<f32> = pairs.map(|(a, b)| place(a).distance(place(b))).collect();
        drift.sort_by(f32::total_cmp);
        let drift = drift[drift.len() * 95 / 100];
        let tied = at_rest(side);
        let mut longest = 0.0_f32;
        let mut wrong = 0;
        for (at, words) in runs[0].iter().enumerate() {
            let places: Vec<_> = words.chunks_exact(4).map(place).collect();
            let ball = forces((at + 1) as f32 * 3.0 * STEP);
            for (i, place) in places.iter().enumerate() {
                let first = (i as u32).is_multiple_of(side);
                let moved = first && *place != tied[i];
                let inside = !first && place.distance(ball.ball) < ball.radius - 1e-3;
                wrong += u32::from(!place.is_finite() || moved || inside);
            }
            longest = longest.max(stretch(&places, side));
        }
        let same = runs[0] == runs[1];
        context.platform.log(format_args!(
            "cloth {side}x{side}: threads up to {longest:.3} times as long, {touched} points \
             touched the ball, an error grows to {:.3} mm",
            drift * 1000.0
        ));
        if wrong > 0 || !same || touched == 0 || longest > 1.25 || drift > 3e-3 {
            context.platform.log(format_args!(
                "cloth {side}x{side}: {wrong} points wrong, the same again: {same}"
            ));
            return Err(Error::Data("what the GPU wrote"));
        }
    }
    Ok(())
}

/// The heights that the GPU found against those of the CPU, at many places.
fn land(context: &Context<'_>) -> Result<()> {
    let found = heights(context, vk::BufferUsageFlags::empty())?;
    let size = vk::Extent2D {
        width: TEXELS / 2,
        height: TEXELS,
    };
    let seen = paper(context, size)?;
    let all = [vk::BufferCopy::default().size(seen.size() as u64)];
    // The run ends before the next one starts.
    unsafe {
        context.device.run(WAIT_NS, |api, commands| {
            api.cmd_copy_buffer(commands, found.raw(), seen.raw(), &all);
            show(api, commands);
        })
    }?;
    let words = words(&seen)?;
    let mut most = 0;
    for at in (0..TEXELS * TEXELS).step_by(977) {
        let word = words[at as usize / 2];
        let gpu = word >> (16 * (at % 2)) & 0xffff;
        let place = Vec2::new((at % TEXELS) as f32, (at / TEXELS) as f32) / TEXELS as f32;
        let cpu = libm::roundf(height(place) * 65535.0) as u32;
        most = most.max(gpu.abs_diff(cpu));
    }
    // Two of 65535 are less than a centimeter.
    if most > 2 {
        context.platform.log(format_args!(
            "land: heights differ by up to {most} of 65535"
        ));
        return Err(Error::Data("what the GPU wrote"));
    }
    Ok(())
}

/// Cut a patch into parts and count them, and look for gaps between two patches
/// of different numbers of parts.
fn patches(context: &Context<'_>) -> Result<()> {
    const SIDE: u32 = 256;
    if context.features.tessellation_shader != vk::TRUE {
        context
            .platform
            .log(format_args!("patches: not run, the GPU cannot tessellate"));
        return Ok(());
    }
    let device = context.device;
    let extent = vk::Extent2D {
        width: SIDE,
        height: SIDE,
    };
    let info = ImageInfo {
        format: CANVAS,
        extent,
        levels: 1,
        samples: vk::SampleCountFlags::TYPE_1,
        usage: vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        aspect: vk::ImageAspectFlags::COLOR,
    };
    let image = Image::new(device, &info)?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let seen = paper(context, extent)?;
    let resources = [
        (
            vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            Binding::Texture(&image, &exact),
        ),
        (vk::DescriptorType::STORAGE_BUFFER, Binding::Storage(&seen)),
    ];
    let look = Work::new(context, shader!("rust/checks/look.comp.spv"), &resources)?;
    let [vertex, control, evaluation] = [
        vk::ShaderStageFlags::VERTEX,
        vk::ShaderStageFlags::TESSELLATION_CONTROL,
        vk::ShaderStageFlags::TESSELLATION_EVALUATION,
    ];
    let stages = vertex | control | evaluation;
    let words_ = vk::PushConstantRange::default()
        .stage_flags(stages)
        .size(32);
    let layout = PipelineLayout::new(device, &[], &[words_])?;
    let fragment = vk::ShaderStageFlags::FRAGMENT;
    let pipeline = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/checks/patch.vert.spv")),
            Stage::new(control, shader!("rust/checks/patch.tesc.spv")),
            Stage::new(evaluation, shader!("rust/checks/patch.tese.spv")),
            Stage::new(fragment, shader!("rust/checks/patch.frag.spv")),
        ],
        shape: vk::PrimitiveTopology::PATCH_LIST,
        points: 4,
        colors: &[CANVAS],
        ..Look::DEFAULT
    };
    // The shaders have these constants and no resources.
    let pipeline = unsafe { pipeline.build(&layout) }?;
    let target = Role {
        layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        stages: vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
        access: vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
    };
    let picture = |parts: [f32; 4], pair: bool| -> Result<Vec<u32>> {
        let [a, b, c, d] = parts.map(f32::to_bits);
        let settings = [a, b, c, d, pair.into(), 0, 0, 0];
        let color = vk::RenderingAttachmentInfo::default()
            .image_view(image.view())
            .image_layout(target.layout)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE);
        let colors = [color];
        let pass = vk::RenderingInfo::default()
            .render_area(extent.into())
            .layer_count(1)
            .color_attachments(&colors);
        // Each run ends before the next one starts.
        unsafe {
            device.run(WAIT_NS, |api, commands| {
                image.change(api, commands, Role::NEW, target);
                api.cmd_begin_rendering(commands, &pass);
                draw::view(api, commands, extent);
                let point = vk::PipelineBindPoint::GRAPHICS;
                api.cmd_bind_pipeline(commands, point, pipeline.raw());
                let bytes = gpu::bytes(&settings);
                api.cmd_push_constants(commands, layout.raw(), stages, 0, bytes);
                api.cmd_draw(commands, if pair { 8 } else { 4 }, 1, 0, 0);
                api.cmd_end_rendering(commands);
                image.change(api, commands, target, Role::COMPUTE_TEXTURE);
                look.record(api, commands, 0, extent);
                show(api, commands);
            })
        }?;
        words(&seen)
    };
    let fail = |what: &str, parts: &[f32], count: usize| {
        context
            .platform
            .log(format_args!("patches {parts:?}: {count} pixels {what}"));
        Err(Error::Data("what the GPU drew"))
    };
    // Vertices are black and bright in turn, so colors go up and down once for
    // every two parts.
    for parts in [1, 2, 4, 8] {
        let wave = |at: u32| {
            let at = (at as f32 + 0.5) / SIDE as f32 * parts as f32;
            let part = at - libm::floorf(at);
            255.0
                * if (at as u32).is_multiple_of(2) {
                    part
                } else {
                    1.0 - part
                }
        };
        let wrong = |(at, word): (u32, &u32)| {
            let (x, y) = (at % SIDE, at / SIDE);
            let near = |found: u32, at: u32| ((found & 255) as f32 - wave(at)).abs() < 2.0;
            !near(*word, x) || !near(word >> 8, y)
        };
        let words = picture([parts as f32; 4], false)?;
        let wrong = (0..).zip(&words).filter(|&pair| wrong(pair)).count();
        if wrong > 0 {
            return fail("are wrong", &[parts as f32], wrong);
        }
    }
    // Whatever each of two patches has, their common edge must be the same.
    let holes = |words: &[u32]| words.iter().filter(|&&word| word >> 16 & 255 == 0).count();
    let mut tried = 0;
    for own in [1.0, 5.0, 24.0] {
        for other in [1.0, 2.0, 11.5, 64.0] {
            for common in [1.0, 2.0, 2.7, 3.0, 8.0, 13.2, 64.0] {
                let parts = [own, common, common, other];
                let holes = holes(&picture(parts, true)?);
                if holes > 0 {
                    return fail("between two patches are empty", &parts, holes);
                }
                tried += 1;
            }
        }
    }
    // This check must be able to see a gap.
    let gaps = holes(&picture([4.0, 3.0, 8.0, 4.0], true)?);
    if gaps == 0 {
        return fail("are empty where some must be", &[3.0, 8.0], gaps);
    }
    context.platform.log(format_args!(
        "patches: {tried} pairs without a gap, and {gaps} empty pixels with a wrong edge"
    ));
    Ok(())
}
