// SPDX-License-Identifier: GPL-3.0-or-later
//! The farthest depth of every part of a picture, small and large, from boxes
//! that hide what is behind them. It never says that something is hidden when
//! any part of it can be seen.
use crate::{
    Context, Result,
    camera::Camera,
    draw::{self, Look},
    gpu::{self, shader},
    metrics::Pass,
};
use alloc::vec::Vec;
use glam::{Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Image, ImageInfo, ImagePart, Pipeline,
    PipelineLayout, Recording, Role, Slot, Stage, ash, levels, vk,
};

const DEPTH: vk::Format = vk::Format::D32_SFLOAT;
const FORMAT: vk::Format = vk::Format::R32_SFLOAT;
/// A side of the shader's groups.
const GROUP: u32 = 8;

/// Both the objects' choice and a picture of a level may read it.
const READ: Role = Role::texture(vk::PipelineStageFlags::from_raw(
    vk::PipelineStageFlags::COMPUTE_SHADER.as_raw()
        | vk::PipelineStageFlags::FRAGMENT_SHADER.as_raw(),
));
const DRAWN: Role = Role {
    layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
    stages: vk::PipelineStageFlags::from_raw(
        vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS.as_raw()
            | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS.as_raw(),
    ),
    access: vk::AccessFlags::from_raw(
        vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ.as_raw()
            | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE.as_raw(),
    ),
};

/// The last frame may still use it, but what was in it does not matter.
const fn after(role: Role) -> Role {
    Role {
        layout: vk::ImageLayout::UNDEFINED,
        stages: role.stages,
        access: vk::AccessFlags::empty(),
    }
}

pub struct Pyramid {
    extent: vk::Extent2D,
    depth: Image,
    image: Image,
    parts: Vec<(ImagePart, DescriptorSet)>,
    boxes: DescriptorSet,
    solid_layout: PipelineLayout,
    solid: Pipeline,
    layout: PipelineLayout,
    reduce: Pipeline,
}

impl Pyramid {
    /// The first of `boxes` will hide others. They have the form of
    /// [`crate::culling::Object`].
    pub fn new(context: &Context<'_>, extent: vk::Extent2D, boxes: &Buffer) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let compute = vk::ShaderStageFlags::COMPUTE;
        let info = ImageInfo {
            format: DEPTH,
            extent,
            levels: 1,
            samples: vk::SampleCountFlags::TYPE_1,
            usage: vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            aspect: vk::ImageAspectFlags::DEPTH,
        };
        let depth = Image::new(device, &info)?;
        let info = ImageInfo {
            format: FORMAT,
            levels: levels(extent),
            usage: vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED,
            aspect: vk::ImageAspectFlags::COLOR,
            ..info
        };
        let image = Image::new(device, &info)?;

        let slots = [
            Slot::new(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, compute),
            Slot::new(1, vk::DescriptorType::STORAGE_IMAGE, compute),
        ];
        let slots = DescriptorLayout::new(device, &slots)?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let mut parts: Vec<(ImagePart, DescriptorSet)> = Vec::new();
        for level in 0..info.levels {
            let part = ImagePart::new(&image, level, 0)?;
            let from = match parts.last() {
                Some((last, _)) => Binding::TexturePart(last, &exact),
                None => Binding::Texture(&depth, &exact),
            };
            let set = DescriptorSet::new(&slots, &[from, Binding::StoragePart(&part)])?;
            parts.push((part, set));
        }
        let layout = PipelineLayout::new(device, &[&slots], &[])?;
        let reduce = Stage::new(compute, shader!("rust/hizocclusion/reduce.comp.spv"));

        let storage = vk::DescriptorType::STORAGE_BUFFER;
        let slots = DescriptorLayout::new(device, &[Slot::new(0, storage, vertex)])?;
        let constants = vk::PushConstantRange::default()
            .stage_flags(vertex | fragment)
            .size(128);
        let solid_layout = PipelineLayout::new(device, &[&slots], &[constants])?;
        let solid = Look {
            shaders: &[
                Stage::new(vertex, shader!("rust/hizocclusion/solid.vert.spv")),
                Stage::new(fragment, shader!("rust/hizocclusion/solid.frag.spv")),
            ],
            cull: vk::CullModeFlags::BACK,
            depth: DEPTH,
            ..Look::DEFAULT
        };
        Ok(Self {
            boxes: DescriptorSet::new(&slots, &[Binding::Storage(boxes)])?,
            // The shaders have these sets and these constants.
            solid: unsafe { solid.build(&solid_layout) }?,
            reduce: unsafe { Pipeline::compute(&layout, &reduce) }?,
            extent,
            depth,
            image,
            parts,
            solid_layout,
            layout,
        })
    }

    /// The first level is as large as the picture. Compute and fragment shaders
    /// can read it after [`run`](Self::run).
    pub fn image(&self) -> &Image {
        &self.image
    }

    pub fn levels(&self) -> u32 {
        self.parts.len() as u32
    }

    /// Both are measured on their own.
    pub fn passes(&self) -> [Pass; 2] {
        let extent = self.extent;
        ["hiding boxes", "farthest depths"].map(|name| Pass { name, extent })
    }

    /// Fill it from the first `count` boxes, in two measured parts.
    ///
    /// # Safety
    /// No pass may be open.
    pub unsafe fn run(&self, frame: &mut Recording, camera: &Camera, aspect: f32, count: u32) {
        frame.keep(&self.depth);
        frame.keep(&self.image);
        frame.keep(&self.boxes);
        for (part, set) in &self.parts {
            frame.keep(part);
            frame.keep(set);
        }
        unsafe {
            frame.bind_pipeline(&self.solid, &[]);
            let (api, commands) = frame.raw();
            self.hide(api, commands, camera, aspect, count);
            frame.mark();
            frame.bind_pipeline(&self.reduce, &[]);
            let (api, commands) = frame.raw();
            self.reduce(api, commands);
            frame.mark();
        }
    }

    /// The same without keeping anything alive.
    ///
    /// # Safety
    /// As for [`run`](Self::run). This must live until the GPU finished.
    pub unsafe fn record(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        camera: &Camera,
        aspect: f32,
        count: u32,
    ) {
        unsafe {
            self.hide(api, commands, camera, aspect, count);
            self.reduce(api, commands);
        }
    }

    unsafe fn hide(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        camera: &Camera,
        aspect: f32,
        count: u32,
    ) {
        let extent = self.extent;
        let (projection, view) = (camera.projection(aspect), camera.view());
        let back = view.inverse();
        let way = |seen: Vec3| back.transform_vector3(seen);
        let scale = Vec3::new(projection.x_axis.x, projection.y_axis.y, 1.0);
        let rows: [Vec4; 4] = [
            camera.eye().extend(2.0 / extent.width as f32),
            way(Vec3::NEG_Z).extend(2.0 / extent.height as f32),
            way(Vec3::X / scale.x).extend(camera.near),
            way(Vec3::Y / scale.y).extend(projection.z_axis.z),
        ];
        let mut words = Vec::from((projection * view).to_cols_array());
        words.extend(rows.iter().flat_map(|row| row.to_array()));
        let depth = vk::RenderingAttachmentInfo::default()
            .image_view(self.depth.view())
            .image_layout(DRAWN.layout)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            });
        let pass = vk::RenderingInfo::default()
            .render_area(extent.into())
            .layer_count(1)
            .depth_attachment(&depth);
        let old = Role {
            stages: DRAWN.stages | vk::PipelineStageFlags::COMPUTE_SHADER,
            ..after(DRAWN)
        };
        let point = vk::PipelineBindPoint::GRAPHICS;
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        unsafe {
            self.depth.change(api, commands, old, DRAWN);
            api.cmd_begin_rendering(commands, &pass);
            draw::view(api, commands, extent);
            api.cmd_bind_pipeline(commands, point, self.solid.raw());
            let (layout, sets) = (self.solid_layout.raw(), [self.boxes.raw()]);
            api.cmd_bind_descriptor_sets(commands, point, layout, 0, &sets, &[]);
            api.cmd_push_constants(commands, layout, stages, 0, gpu::bytes(&words));
            api.cmd_draw(commands, 36, count, 0, 0);
            api.cmd_end_rendering(commands);
            let read = Role::COMPUTE_TEXTURE;
            self.depth.change(api, commands, DRAWN, read);
        }
    }

    unsafe fn reduce(&self, api: &ash::Device, commands: vk::CommandBuffer) {
        let point = vk::PipelineBindPoint::COMPUTE;
        unsafe {
            api.cmd_bind_pipeline(commands, point, self.reduce.raw());
            for (part, set) in &self.parts {
                part.change(api, commands, after(READ), Role::COMPUTE_STORAGE);
                let sets = [set.raw()];
                api.cmd_bind_descriptor_sets(commands, point, self.layout.raw(), 0, &sets, &[]);
                let size = part.extent();
                let (x, y) = (size.width.div_ceil(GROUP), size.height.div_ceil(GROUP));
                api.cmd_dispatch(commands, x, y, 1);
                part.change(api, commands, Role::COMPUTE_STORAGE, READ);
            }
        }
    }
}
