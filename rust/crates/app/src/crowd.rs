// SPDX-License-Identifier: GPL-3.0-or-later
//! Many objects that move in every frame, and a mesh that changes its form, for
//! rays.
use crate::{
    Context, Error, Result, SLOTS,
    gpu::{self, shader},
    metrics::Pass,
    model::{Model, Vertex},
    rays::{self, Material, Object, World},
};
use alloc::vec::Vec;
use ps5_vulkan::{
    AccelerationStructure, Binding, Buffer, DescriptorLayout, DescriptorSet, DynamicStructure,
    Pipeline, PipelineLayout, Place, Rebuild, Recording, Slot, Stage, vk,
};

/// What each frame in flight has for itself.
struct Own {
    /// Of all meshes. The GPU writes those of the soft one.
    vertices: Buffer,
    set: DescriptorSet,
    soft: DynamicStructure,
    /// Written by the CPU.
    copies: Buffer,
    things: Buffer,
}

/// A [`World`] whose objects move. Its last mesh is soft.
pub struct Crowd {
    world: World,
    slots: Vec<Own>,
    /// Of the soft mesh.
    indices: Buffer,
    count: u32,
    points: u32,
    /// All frames share it. Each build waits for the rays before it.
    scene: DynamicStructure,
    most: usize,
    layout: PipelineLayout,
    wave: Pipeline,
}

fn address(buffer: &Buffer) -> Result<vk::DeviceOrHostAddressConstKHR> {
    Ok(vk::DeviceOrHostAddressConstKHR {
        device_address: buffer.address()?,
    })
}

impl Crowd {
    /// Room for up to `most` objects.
    pub fn new(
        context: &Context<'_>,
        models: &[Model],
        materials: &[Material],
        most: usize,
    ) -> Result<Self> {
        type Use = vk::BufferUsageFlags;
        let device = context.device;
        let soft = models.last().ok_or(Error::Data("meshes for rays"))?;
        let world = World::new(context, models, materials)?;
        let read =
            Use::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR | Use::SHADER_DEVICE_ADDRESS;
        let compute = vk::ShaderStageFlags::COMPUTE;
        let kind = vk::DescriptorType::STORAGE_BUFFER;
        let layout = DescriptorLayout::new(device, &[Slot::new(0, kind, compute)])?;
        let all: Vec<Vertex> = models.iter().flat_map(|m| &m.vertices).copied().collect();
        let fast = vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_BUILD;
        // Only its form matters here, and there are no addresses yet.
        let nowhere = vk::DeviceOrHostAddressConstKHR { device_address: 0 };
        let last = soft.vertices.len() as u32 - 1;
        let form = rays::triangles(nowhere, size_of::<Vertex>(), last, nowhere, true);
        let count = soft.indices.len() as u32 / 3;
        let slots = (0..SLOTS).map(|_| -> Result<_> {
            let usage = read | Use::STORAGE_BUFFER;
            let vertices = gpu::buffer(context, gpu::bytes(&all), usage)?;
            let host = |size, usage| Buffer::new(device, size, usage, Place::Host);
            Ok(Own {
                set: DescriptorSet::new(&layout, &[Binding::Storage(&vertices)])?,
                vertices,
                soft: DynamicStructure::new(device, fast, form, count)?,
                copies: host(most * 64, read)?,
                things: host(most * 16, Use::STORAGE_BUFFER)?,
            })
        });
        let slots = slots.collect::<Result<Vec<_>>>()?;
        let words = vk::PushConstantRange::default()
            .stage_flags(compute)
            .size(12);
        let layout = PipelineLayout::new(device, &[&layout], &[words])?;
        let code = Stage::new(compute, shader!("rust/raytracingdynamic/wave.comp.spv"));
        let scene = DynamicStructure::new(device, fast, rays::instances(nowhere), most as u32)?;
        for (name, it) in [("soft mesh", &slots[0].soft), ("scene", &scene)] {
            let sizes = it.sizes();
            context.platform.log(format_args!(
                "{name}: {} bytes, and {} to build or {} to update it",
                sizes.structure, sizes.build, sizes.update
            ));
        }
        Ok(Self {
            indices: gpu::buffer(context, gpu::bytes(&soft.indices), read)?,
            count,
            points: last + 1,
            world,
            slots,
            scene,
            most,
            // The shader reads this set and three words.
            wave: unsafe { crate::watch::compute(&layout, &code) }?,
            layout,
        })
    }

    /// What `rays/world.glsl` reads in frames with this slot.
    pub fn bindings(&self, slot: usize) -> [Binding<'_>; 5] {
        let own = &self.slots[slot];
        let scene = self.scene.structure();
        (self.world).bindings_with(scene, &own.vertices, &own.things)
    }

    pub fn passes(&self) -> [Pass; 3] {
        let none = vk::Extent2D::default();
        ["wave", "soft mesh", "scene"].map(|name| Pass { name, extent: none })
    }

    /// Move everything, in three measured passes. An update only happens where
    /// Vulkan allows it.
    ///
    /// # Safety
    /// No pass may be open, and the GPU must have finished the last frame of this
    /// slot.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        slot: usize,
        objects: &[Object],
        update: bool,
        time: f32,
    ) -> Result<()> {
        if objects.is_empty() || objects.len() > self.most {
            return Err(Error::Data("number of objects for rays"));
        }
        let own = &self.slots[slot];
        let last = self.world.meshes() - 1;
        let (things, mut copies) = self.world.list(objects)?;
        for (copy, object) in copies.iter_mut().zip(objects) {
            if object.mesh == last {
                copy.shape = own.soft.structure();
            }
        }
        let words: Vec<_> = copies.iter().map(|c| c.words()).collect::<Result<_>>()?;
        let [_, first] = self.world.start(last);
        let points = self.points;
        let how = |it: &DynamicStructure, form: &_, count| match update {
            true if it.allows_update(form, count) => Rebuild::Update,
            _ => Rebuild::Whole,
        };
        // Each build waits for what is before it, and the addresses are of buffers
        // that live as long as this.
        unsafe {
            own.copies.write(0, gpu::bytes(&words))?;
            own.things.write(0, gpu::bytes(&things))?;
            frame.keep(&own.vertices);
            frame.keep(&self.indices);
            frame.keep(&own.copies);
            frame.keep(&own.set);
            frame.keep(&self.wave);
            let (api, commands) = frame.raw();
            let (point, stage) = (
                vk::PipelineBindPoint::COMPUTE,
                vk::ShaderStageFlags::COMPUTE,
            );
            let layout = self.layout.raw();
            let push = [first, points, time.to_bits()];
            api.cmd_bind_pipeline(commands, point, self.wave.raw());
            api.cmd_bind_descriptor_sets(commands, point, layout, 0, &[own.set.raw()], &[]);
            api.cmd_push_constants(commands, layout, stage, 0, gpu::bytes(&push));
            api.cmd_dispatch(commands, points.div_ceil(64), 1, 1);
            // The builds see it, but closest hit shaders read it as well.
            let done = [vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)];
            api.cmd_pipeline_barrier(
                commands,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR,
                vk::DependencyFlags::empty(),
                &done,
                &[],
                &[],
            );
            frame.mark();

            let mut place = address(&own.vertices)?;
            place.device_address += u64::from(first) * size_of::<Vertex>() as u64;
            let indices = address(&self.indices)?;
            let form = rays::triangles(place, size_of::<Vertex>(), points - 1, indices, true);
            let mode = how(&own.soft, &form, self.count);
            own.soft.record(frame, mode, form, self.count, &[])?;
            frame.mark();

            let form = rays::instances(address(&own.copies)?);
            let count = copies.len() as u32;
            let used: Vec<&AccelerationStructure> = copies.iter().map(|copy| copy.shape).collect();
            let mode = how(&self.scene, &form, count);
            self.scene.record(frame, mode, form, count, &used)?;
            frame.mark();
        }
        Ok(())
    }
}
