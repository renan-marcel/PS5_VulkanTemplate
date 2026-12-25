// SPDX-License-Identifier: GPL-3.0-or-later
//! A picture drawn the usual way, whose light comes from rays that start at what
//! the camera sees.
use crate::{
    Context, Result,
    camera::Camera,
    draw::{self, Look, Target},
    geometry::{FIELDS, Geometry, Thing},
    gpu::{self, shader},
    metrics::Pass,
    model::{Model, floats},
    occlusion::lens,
    rays::{self, Material, Object, Placed, World},
    run::WAIT_NS,
};
use alloc::vec::Vec;
use glam::{Mat4, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, Recording,
    Role, Slot, Stage, vk,
};

/// What rays and compute shaders write, for any amount of light.
pub const LIGHT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
const DEPTH: vk::Format = vk::Format::D32_SFLOAT;
/// Four matrices and four vectors.
pub const UNIFORM: usize = (4 * 16 + 4 * 4) * 4;

/// Every stage of a pipeline that traces rays or computes.
pub fn work() -> vk::ShaderStageFlags {
    vk::ShaderStageFlags::RAYGEN_KHR
        | vk::ShaderStageFlags::CLOSEST_HIT_KHR
        | vk::ShaderStageFlags::COMPUTE
}

/// How passes of this frame and of the next one read what rays or compute shaders
/// wrote.
pub const READ: Role = Role::texture(vk::PipelineStageFlags::from_raw(
    vk::PipelineStageFlags::FRAGMENT_SHADER.as_raw()
        | vk::PipelineStageFlags::COMPUTE_SHADER.as_raw()
        | vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR.as_raw(),
));

/// A part of the scene, with places of the world.
pub struct Part {
    pub model: Model,
    /// In the list of amounts of shine.
    pub shine: usize,
    /// Its number is that of the part.
    pub material: Material,
}

impl Part {
    /// Its colors are those of its triangles.
    pub fn new(model: Model) -> Self {
        Self {
            model,
            shine: 0,
            material: Material {
                color: Vec3::ONE,
                kind: 0,
                numbers: [0.0; 4],
            },
        }
    }

    /// With an amount of shine from the list, in percent.
    pub fn shiny(self, shines: &[u32], at: usize) -> Self {
        let mut material = self.material;
        material.numbers[0] = shines[at] as f32 / 100.0;
        Self {
            shine: at,
            material,
            ..self
        }
    }
}

/// What a frame gives to all shaders.
pub struct Values {
    pub camera: Camera,
    /// Place of the light.
    pub light: Vec3,
    /// Half of its width.
    pub size: f32,
    pub flags: [u32; 4],
    pub numbers: [f32; 4],
}

impl Values {
    /// As `rays/room.glsl` reads them.
    pub fn floats(&self, aspect: f32) -> Vec<f32> {
        let projection = self.camera.projection(aspect);
        let view = self.camera.view();
        let [x, y, z, w] = self.flags.map(f32::from_bits);
        floats(
            &[projection, view, view.inverse(), map(self.light)],
            &[
                lens(&projection),
                self.light.extend(self.size),
                Vec4::new(x, y, z, w),
                Vec4::from(self.numbers),
            ],
        )
    }
}

/// Of the first two sets of every pipeline that traces or computes: [`Values`],
/// and then the scene, depth, normals and the buffers of `rays/world.glsl`.
pub fn layouts(context: &Context<'_>) -> Result<[DescriptorLayout; 2]> {
    type On = vk::ShaderStageFlags;
    let every = On::VERTEX | On::FRAGMENT | work();
    let uniform = vk::DescriptorType::UNIFORM_BUFFER;
    let (image, buffer) = (
        vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
        vk::DescriptorType::STORAGE_BUFFER,
    );
    let mut slots = Vec::from([
        Slot::new(0, vk::DescriptorType::ACCELERATION_STRUCTURE_KHR, work()),
        Slot::new(1, image, work()),
        Slot::new(2, image, work()),
    ]);
    slots.extend([3, 4, 5, 6].map(|binding| Slot::new(binding, buffer, work())));
    Ok([
        DescriptorLayout::new(context.device, &[Slot::new(0, uniform, every)])?,
        DescriptorLayout::new(context.device, &slots)?,
    ])
}

/// Of the second set: what a [`World`] gives, with depth and normals.
pub fn seen_bindings<'a>(world: [Binding<'a>; 5], images: [Binding<'a>; 2]) -> [Binding<'a>; 7] {
    let ([scene, a, b, c, d], [depth, normals]) = (world, images);
    [scene, depth, normals, a, b, c, d]
}

pub struct Hybrid {
    pub aspect: f32,
    pub geometry: Geometry,
    things: Vec<Thing>,
    slots: Vec<(Buffer, DescriptorSet)>,
    /// Set 0 of every pipeline.
    pub room: DescriptorLayout,
    /// Set 1 of those that trace or compute: scene, depth, normals, and the
    /// buffers of `rays/world.glsl`.
    pub seen: DescriptorLayout,
    seen_set: DescriptorSet,
    /// Set 1 of those that compose: colors, normals and depth.
    pub pictures: DescriptorLayout,
    pictures_set: DescriptorSet,
}

/// Toward the floor, wide enough for the whole room.
fn map(light: Vec3) -> Mat4 {
    let look = Mat4::look_to_rh(light, -Vec3::Y, Vec3::X);
    Mat4::perspective_rh(120.0_f32.to_radians(), 1.0, 0.1, 12.0) * look
}

impl Hybrid {
    pub fn new(
        context: &Context<'_>,
        extent: vk::Extent2D,
        parts: Vec<Part>,
        shines: &[u32],
    ) -> Result<Self> {
        let device = context.device;
        let [room, seen] = layouts(context)?;
        let geometry = Geometry::sized(context, extent, &room, shines)?;
        let (image, fragment) = (
            vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            vk::ShaderStageFlags::FRAGMENT,
        );
        let slots = [0, 1, 2].map(|binding| Slot::new(binding, image, fragment));
        let pictures = DescriptorLayout::new(device, &slots)?;

        let things = parts
            .iter()
            .map(|part| geometry.thing(context, &part.model, None, part.shine));
        let things = things.collect::<Result<_>>()?;
        let materials: Vec<_> = parts.iter().map(|part| part.material).collect();
        let models: Vec<_> = parts.into_iter().map(|part| part.model).collect();
        let world = World::new(context, &models, &materials)?;
        let objects: Vec<_> = (0..models.len())
            .map(|at| Object {
                mesh: at,
                place: Mat4::IDENTITY,
                material: at as u32,
                id: at as u32,
                mask: 0xFF,
                record: 0,
            })
            .collect();
        let placed: Placed = world.place(context, &objects)?;

        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let read = |image| Binding::Texture(image, &exact);
        let images = [read(geometry.depth()), read(geometry.normals())];
        let bindings = seen_bindings(world.bindings(&placed), images);
        // The sets keep the world.
        let seen_set = DescriptorSet::new(&seen, &bindings)?;
        let images = [geometry.colors(), geometry.normals(), geometry.depth()];
        let pictures_set = DescriptorSet::new(&pictures, &images.map(read))?;
        Ok(Self {
            aspect: context.aspect(),
            slots: draw::uniform_sets(context, UNIFORM, &room, &[])?,
            things,
            geometry,
            room,
            seen,
            seen_set,
            pictures,
            pictures_set,
        })
    }

    /// The first two sets of a pipeline that traces or computes.
    pub fn sets(&self, slot: usize) -> [&DescriptorSet; 2] {
        [&self.slots[slot].1, &self.seen_set]
    }

    pub fn pass(&self) -> Pass {
        self.geometry.pass()
    }

    /// Draw every part again in another pass, with a pipeline for each amount of
    /// shine. Its sets are the room, `skins` of the geometry, and this one.
    ///
    /// # Safety
    /// As for [`crate::geometry::Thing::draw`].
    pub unsafe fn draw(
        &self,
        frame: &mut Recording,
        slot: usize,
        layout: &PipelineLayout,
        pipelines: &[Pipeline],
        set: &DescriptorSet,
    ) {
        unsafe {
            draw::bind(frame, layout, 0, &self.slots[slot].1);
            draw::bind(frame, layout, 2, set);
            for thing in &self.things {
                frame.bind_pipeline(&pipelines[thing.shine], &[]);
                thing.draw(frame, layout);
            }
        }
    }

    /// Cover a pass with a pipeline whose sets are the room, the pictures, and
    /// this one.
    ///
    /// # Safety
    /// The pipeline must match.
    pub unsafe fn cover(
        &self,
        frame: &mut Recording,
        slot: usize,
        layout: &PipelineLayout,
        pipeline: &Pipeline,
        set: &DescriptorSet,
    ) {
        unsafe {
            frame.bind_pipeline(pipeline, &[]);
            draw::bind(frame, layout, 0, &self.slots[slot].1);
            draw::bind(frame, layout, 1, &self.pictures_set);
            draw::bind(frame, layout, 2, set);
            draw::cover(frame);
        }
    }

    /// Draw what the camera sees, and let every later pass read it.
    ///
    /// # Safety
    /// As for [`crate::Sample::prepare`].
    pub unsafe fn run(&self, frame: &mut Recording, slot: usize, values: &Values) -> Result<()> {
        // The caller promises the same.
        unsafe {
            self.set(slot, values)?;
            self.geometry.run(frame, &self.slots[slot].1, &self.things);
            share(frame);
        }
        Ok(())
    }

    /// Only change what the shaders know, for rays that start at the camera.
    ///
    /// # Safety
    /// The GPU must have finished the last frame of this slot.
    pub unsafe fn set(&self, slot: usize, values: &Values) -> Result<()> {
        let (uniform, _) = &self.slots[slot];
        let data = values.floats(self.aspect);
        unsafe { uniform.write(0, gpu::bytes(&data)) }?;
        Ok(())
    }
}

/// Let shaders that trace or compute read what fragment shaders could read so
/// far. [`Target::end`] only waits for the latter.
///
/// # Safety
/// No pass may be open.
pub unsafe fn share(frame: &mut Recording) {
    let ready = [vk::MemoryBarrier::default().dst_access_mask(vk::AccessFlags::SHADER_READ)];
    let (api, commands) = frame.raw();
    unsafe {
        api.cmd_pipeline_barrier(
            commands,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR,
            vk::DependencyFlags::empty(),
            &ready,
            &[],
            &[],
        );
    }
}

/// The depth that a light sees.
pub struct LightMap {
    target: Target,
    layout: PipelineLayout,
    pipeline: Pipeline,
}

impl LightMap {
    pub fn new(context: &Context<'_>, hybrid: &Hybrid, side: u32) -> Result<Self> {
        let layout =
            PipelineLayout::new(context.device, &[&hybrid.room, &hybrid.geometry.skins], &[])?;
        let vertex = vk::ShaderStageFlags::VERTEX;
        let look = Look {
            shaders: &[Stage::new(vertex, shader!("rust/rays/light.vert.spv"))],
            fields: FIELDS,
            depth: DEPTH,
            ..Look::DEFAULT
        };
        let target = Target::new(context, side, &[], Some(DEPTH))?;
        // Nothing uses it yet.
        unsafe {
            context.device.run(WAIT_NS, |api, commands| {
                (target.depth.iter()).for_each(|image| {
                    image.change(api, commands, Role::NEW, Role::FRAGMENT_TEXTURE)
                });
            })
        }?;
        Ok(Self {
            target,
            // The shader reads the first field and the first set.
            pipeline: unsafe { look.build(&layout) }?,
            layout,
        })
    }

    pub fn image(&self) -> &Image {
        self.target.depth.as_ref().expect("made with a depth")
    }

    pub fn pass(&self) -> Pass {
        self.target.pass("light's map")
    }

    /// Fill it, in a measured pass, before [`Hybrid::run`] ends the wait of the
    /// compute shaders.
    ///
    /// # Safety
    /// As for [`Hybrid::run`], in the same frame and after its first write.
    pub unsafe fn run(&self, frame: &mut Recording, hybrid: &Hybrid, slot: usize) {
        unsafe {
            self.target.begin(frame);
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, &hybrid.slots[slot].1);
            for thing in &hybrid.things {
                thing.draw(frame, &self.layout);
            }
            self.target.end(frame);
            share(frame);
            frame.mark();
        }
    }
}

/// An image that rays or compute shaders fill in every frame. Between that,
/// fragment shaders can read it.
pub struct Sheet {
    pub image: Image,
    pub extent: vk::Extent2D,
}

impl Sheet {
    /// For any amount of light.
    pub fn new(context: &Context<'_>, extent: vk::Extent2D) -> Result<Self> {
        Self::of(context, LIGHT, extent)
    }

    /// The format must be one that every GPU can write, or have been asked for.
    pub fn of(context: &Context<'_>, format: vk::Format, extent: vk::Extent2D) -> Result<Self> {
        let image = rays::canvas(context, format, extent)?;
        // Nothing uses it yet.
        unsafe {
            context.device.run(WAIT_NS, |api, commands| {
                image.change(api, commands, Role::NEW, Role::FRAGMENT_TEXTURE);
            })
        }?;
        Ok(Self { image, extent })
    }

    pub fn pass(&self, name: &'static str) -> Pass {
        Pass {
            name,
            extent: self.extent,
        }
    }

    /// Let shaders of the stage of `role` write it, or read it after that.
    ///
    /// # Safety
    /// `from` must be how it was used last.
    pub unsafe fn change(&self, frame: &mut Recording, from: Role, to: Role) {
        frame.keep(&self.image);
        let (api, commands) = frame.raw();
        unsafe { self.image.change(api, commands, from, to) };
    }
}

/// A compute pipeline with the sets of a [`Hybrid`], for whole pictures in
/// groups of 8x8.
pub struct Painter {
    layout: PipelineLayout,
    pipeline: Pipeline,
}

impl Painter {
    /// # Safety
    /// The shader must match the slots and the words.
    pub unsafe fn new(
        context: &Context<'_>,
        slots: &[&DescriptorLayout],
        words: u32,
        code: &[u32],
    ) -> Result<Self> {
        let compute = vk::ShaderStageFlags::COMPUTE;
        let range = vk::PushConstantRange::default()
            .stage_flags(compute)
            .size(words * 4);
        let ranges = [range];
        let ranges = if words > 0 { &ranges[..] } else { &[] };
        let layout = PipelineLayout::new(context.device, slots, ranges)?;
        // The caller promises the rest.
        let pipeline = unsafe { crate::watch::compute(&layout, &Stage::new(compute, code)) }?;
        Ok(Self { layout, pipeline })
    }

    /// # Safety
    /// The sets and the words must match, and the images must be ready.
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        sets: &[&DescriptorSet],
        words: &[u32],
        extent: vk::Extent2D,
    ) {
        frame.keep(&self.pipeline);
        sets.iter().for_each(|set| frame.keep(*set));
        let sets: Vec<_> = sets.iter().map(|set| set.raw()).collect();
        let (api, commands) = frame.raw();
        let (point, layout) = (vk::PipelineBindPoint::COMPUTE, self.layout.raw());
        unsafe {
            api.cmd_bind_pipeline(commands, point, self.pipeline.raw());
            api.cmd_bind_descriptor_sets(commands, point, layout, 0, &sets, &[]);
            if !words.is_empty() {
                let stage = vk::ShaderStageFlags::COMPUTE;
                api.cmd_push_constants(commands, layout, stage, 0, gpu::bytes(words));
            }
            let (x, y) = (extent.width.div_ceil(8), extent.height.div_ceil(8));
            api.cmd_dispatch(commands, x, y, 1);
        }
    }
}

/// Makes the picture of the screen from the geometry and what rays found.
pub struct Composer {
    layout: PipelineLayout,
    pipeline: Pipeline,
    pub slots: DescriptorLayout,
}

impl Composer {
    /// Set 2 has as many textures as `images`.
    ///
    /// # Safety
    /// The shader must match these sets.
    pub unsafe fn new(
        context: &Context<'_>,
        hybrid: &Hybrid,
        images: u32,
        code: &[u32],
    ) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slots: Vec<_> = (0..images)
            .map(|binding| Slot::new(binding, kind, fragment))
            .collect();
        let slots = DescriptorLayout::new(device, &slots)?;
        let layout = PipelineLayout::new(device, &[&hybrid.room, &hybrid.pictures, &slots], &[])?;
        let look = Look {
            shaders: &[
                Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
                Stage::new(fragment, code),
            ],
            colors: &[context.color],
            depth: context.depth,
            ..Look::DEFAULT
        };
        // The caller promises the rest.
        let pipeline = unsafe { look.build(&layout) }?;
        Ok(Self {
            layout,
            pipeline,
            slots,
        })
    }

    /// A set for [`Self::draw`].
    pub fn set(&self, context: &Context<'_>, images: &[&Image]) -> Result<DescriptorSet> {
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let images: Vec<_> = (images.iter())
            .map(|image| Binding::Texture(image, &exact))
            .collect();
        Ok(DescriptorSet::new(&self.slots, &images)?)
    }

    /// # Safety
    /// As for [`crate::Sample::draw`], after [`Hybrid::run`].
    pub unsafe fn draw(
        &self,
        frame: &mut Recording,
        hybrid: &Hybrid,
        slot: usize,
        set: &DescriptorSet,
    ) {
        unsafe {
            hybrid.cover(frame, slot, &self.layout, &self.pipeline, set);
        }
    }
}

/// A floor of 10 by 10 meters with columns, a ball, a box and a hanging plate.
pub fn hall() -> Vec<Part> {
    let mut floor = Model::empty();
    for z in -5..5 {
        for x in -5..5 {
            let middle = Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5);
            let light = if (x + z) & 1 == 0 { 0.72 } else { 0.58 };
            let color = Vec3::new(1.0, 0.97, 0.92) * light;
            floor.sheet(middle, Vec3::Z * 0.5, Vec3::X * 0.5, color);
        }
    }
    floor.close();
    let mut things = Model::empty();
    let stone = Vec3::new(0.80, 0.74, 0.64);
    for (x, z) in [
        (-3.2, -2.6),
        (0.0, -3.2),
        (3.2, -2.6),
        (-3.6, 0.8),
        (3.6, 0.8),
    ] {
        let base = Vec3::new(x, 0.0, z);
        things.cuboid(
            base + Vec3::Y * 0.1,
            Vec3::new(0.38, 0.1, 0.38),
            stone * 0.8,
        );
        things.column(base + Vec3::Y * 0.2, 0.24, 2.2, 40, stone);
        things.cuboid(
            base + Vec3::Y * 2.5,
            Vec3::new(0.38, 0.1, 0.38),
            stone * 0.8,
        );
    }
    things.ball(
        Vec3::new(-1.1, 0.7, 0.6),
        0.7,
        64,
        Vec3::new(0.78, 0.26, 0.18),
    );
    let blue = Vec3::new(0.22, 0.42, 0.70);
    things.cuboid(Vec3::new(1.7, 0.4, -0.9), Vec3::new(0.4, 0.4, 0.4), blue);
    things.column(PLATE, 0.55, 0.06, 40, Vec3::new(0.85, 0.70, 0.25));
    things.close();
    [floor, things].map(Part::new).into()
}

/// The lower side of the plate.
pub const PLATE: Vec3 = Vec3::new(1.0, 2.9, 1.2);
/// Above the plate, below it, and to the side.
pub const LIGHTS: [Vec3; 3] = [
    Vec3::new(1.0, 4.2, 1.0),
    Vec3::new(1.0, 2.6, 1.0),
    Vec3::new(-3.0, 3.4, 2.6),
];
/// From the open side of the hall.
pub const HALL: Camera = Camera {
    position: Vec3::new(0.0, 1.35, -7.8),
    rotation: Vec3::new(-20.0, -16.0, 0.0),
    angle: 45.0,
    far: 60.0,
    flip: true,
    ..Camera::ORBIT
};

/// Keep an orbit over the floor.
pub fn limit(camera: &mut Camera) {
    camera.rotation.x = camera.rotation.x.clamp(-85.0, -3.0);
    camera.position.z = camera.position.z.clamp(-14.0, -3.0);
}
