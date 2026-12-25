// SPDX-License-Identifier: GPL-3.0-or-later
//! A scene that also writes where everything was in the last frame.
//!
//! A motion goes from a place of the picture to where the same surface was, in
//! parts of the picture: X to the right and Y down, from 0 to 1. It never has
//! the shift that moves a frame by less than a pixel.
use crate::{
    Context, Error, Result,
    camera::Camera,
    cascades,
    draw::{self, Field, Look, Mesh, Records},
    gpu::{self, Shape, shader},
    metrics::Pass,
    model::{Model, Pose, Rig, floats},
    occlusion::lens,
    random::Random,
    samples::gltfskinning::{JOINTS, robot},
};
use alloc::{vec, vec::Vec};
use core::f32::consts::{FRAC_PI_2, TAU};
use glam::{Mat4, Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Device, Image, ImageInfo, Pipeline,
    PipelineLayout, Recording, Role, Slot, Stage, ash, vk,
};

pub const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;
pub const MOTION: vk::Format = vk::Format::R16G16_SFLOAT;
pub const WAS: vk::Format = vk::Format::R32_SFLOAT;
pub const DEPTH: vk::Format = vk::Format::D32_SFLOAT;
/// Things that move as a whole. A vertex names its mover by [`mover`].
pub const MOVERS: usize = 4;
const LIGHT: Vec3 = Vec3::new(0.52, 0.70, 0.45);
/// The shadow map covers this far from the camera.
const FAR: f32 = 14.0;
const SIDE: u32 = 2048;
/// Five matrices, three vectors, three numbers with padding, and the matrices of
/// both frames.
const UNIFORM: usize = (5 * 16 + 4 * 4 + 2 * 16 * (MOVERS + JOINTS)) * 4;

const DRAWN: Role = Role {
    layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
    stages: vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
    access: vk::AccessFlags::from_raw(
        vk::AccessFlags::COLOR_ATTACHMENT_READ.as_raw()
            | vk::AccessFlags::COLOR_ATTACHMENT_WRITE.as_raw(),
    ),
};
const TESTED: Role = Role {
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
/// Later passes of this frame and of the next one read the images.
const READ: Role = Role::texture(vk::PipelineStageFlags::from_raw(
    vk::PipelineStageFlags::FRAGMENT_SHADER.as_raw()
        | vk::PipelineStageFlags::COMPUTE_SHADER.as_raw(),
));

/// Before a pass that replaces everything: the last frames may still read it.
fn old(role: Role) -> Role {
    Role {
        layout: vk::ImageLayout::UNDEFINED,
        stages: READ.stages | role.stages,
        ..role
    }
}

/// The number that a thing with this place in [`Moment::places`] has as the
/// first number of its tangents.
pub fn mover(at: usize) -> f32 {
    -3.0 - at as f32
}

/// The scene at one time.
#[derive(Clone)]
pub struct Moment {
    pub camera: Camera,
    pub time: f32,
    pub places: [Mat4; MOVERS],
    /// From where each joint of the robot rests to where it is.
    pub joints: Vec<Mat4>,
}

/// The images of one frame, all of one size.
pub struct Film {
    pub color: Image,
    pub motion: Image,
    /// How far from the camera everything was in the last frame.
    pub was: Image,
    pub depth: Image,
    pub extent: vk::Extent2D,
    /// Added to the level of textures. Below zero for frames that add up to a
    /// larger picture.
    pub detail: f32,
}

impl Film {
    pub fn new(device: &Device, extent: vk::Extent2D) -> Result<Self> {
        let image = |format, usage| {
            let info = ImageInfo {
                format,
                extent,
                levels: 1,
                samples: vk::SampleCountFlags::TYPE_1,
                usage: usage | vk::ImageUsageFlags::SAMPLED,
                aspect: match format {
                    DEPTH => vk::ImageAspectFlags::DEPTH,
                    _ => vk::ImageAspectFlags::COLOR,
                },
            };
            Image::new(device, &info)
        };
        let color = vk::ImageUsageFlags::COLOR_ATTACHMENT;
        Ok(Self {
            color: image(COLOR, color)?,
            motion: image(MOTION, color)?,
            was: image(WAS, color)?,
            depth: image(DEPTH, vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT)?,
            extent,
            detail: 0.0,
        })
    }

    fn colors(&self) -> [&Image; 3] {
        [&self.color, &self.motion, &self.was]
    }

    /// Let shaders read the images before a frame filled them.
    ///
    /// # Safety
    /// Nothing may use them yet.
    pub unsafe fn open(&self, api: &ash::Device, commands: vk::CommandBuffer) {
        for image in self.colors().into_iter().chain([&self.depth]) {
            unsafe { image.change(api, commands, Role::NEW, READ) };
        }
    }

    /// Bytes of its images.
    pub fn bytes(&self) -> u64 {
        4 * 4 * u64::from(self.extent.width) * u64::from(self.extent.height)
    }

    pub fn pass(&self) -> Pass {
        Pass {
            name: "scene",
            extent: self.extent,
        }
    }

    pub fn keep(&self, frame: &mut Recording) {
        for image in self.colors().into_iter().chain([&self.depth]) {
            frame.keep(image);
        }
    }
}

struct Walker {
    mesh: Mesh,
    bones: Buffer,
    cast: Pipeline,
    look: Pipeline,
}

pub struct Moving {
    things: Mesh,
    walker: Option<Walker>,
    map: Image,
    slots: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    cast: Pipeline,
    look: Pipeline,
    sky: Pipeline,
}

impl Moving {
    /// The model has a kind of surface in its tangents, as in `things.vert`.
    pub fn new(context: &Context<'_>, things: &Model, walker: Option<&Model>) -> Result<Self> {
        let device = context.device;
        let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
        let info = ImageInfo {
            format: cascades::FORMAT,
            extent: vk::Extent2D {
                width: SIDE,
                height: SIDE,
            },
            levels: 1,
            samples: vk::SampleCountFlags::TYPE_1,
            usage: vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            aspect: vk::ImageAspectFlags::DEPTH,
        };
        let map = Image::array(device, &info, 1)?;
        let path = "assets/textures/ps5/texturearray_plants_rgba.ktx";
        let leaves = gpu::read(context, path, Shape::Array)?;
        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 16.0)?;
        let compare = cascades::Maps::sampler(context)?;
        let slots = [
            Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment),
            cascades::Maps::slot(1, false, fragment),
            Slot::new(2, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment),
        ];
        let slots = DescriptorLayout::new(device, &slots)?;
        let layout = PipelineLayout::new(device, &[&slots], &[])?;
        let others = [
            Binding::Texture(&map, &compare),
            Binding::Texture(&leaves, &smooth),
        ];
        let sets = draw::uniform_sets(context, UNIFORM, &slots, &others)?;

        let look = Look {
            colors: &[COLOR, MOTION, WAS],
            depth: DEPTH,
            ..Look::DEFAULT
        };
        let cast = Look {
            // Without it, surfaces would shadow themselves.
            bias: Some([1.25, 1.75]),
            depth: cascades::FORMAT,
            ..Look::DEFAULT
        };
        // The shaders read these fields and this set.
        let build = |look: Look<'_>, shaders: &[Stage<'_>]| unsafe {
            Look { shaders, ..look }.build(&layout)
        };
        let yes = [1];
        let casting = |code| Stage {
            constants: &yes,
            ..Stage::new(vertex, code)
        };
        let walker = walker.map(|model| -> Result<_> {
            let bones: Vec<_> = model.bones.iter().map(|b| b.words()).collect();
            let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
            let own = |look: Look<'static>| Look {
                fields: &[Field::Position, Field::Normal, Field::Color],
                records: Some(Records {
                    bytes: 24,
                    per_copy: false,
                    fields: &[
                        (vk::Format::R16G16B16A16_UINT, 0),
                        (vk::Format::R32G32B32A32_SFLOAT, 8),
                    ],
                }),
                ..look
            };
            let code = shader!("rust/motion/robot.vert.spv");
            let pixels = shader!("rust/motion/robot.frag.spv");
            let stages = [Stage::new(vertex, code), Stage::new(fragment, pixels)];
            Ok(Walker {
                mesh: Mesh::new(context, model)?,
                bones: gpu::buffer(context, gpu::bytes(&bones), usage)?,
                cast: build(own(cast), &[casting(code)])?,
                look: build(own(look), &stages)?,
            })
        });
        let own = |look: Look<'static>| Look {
            fields: &[
                Field::Position,
                Field::Normal,
                Field::Texture,
                Field::Color,
                Field::Tangent,
            ],
            ..look
        };
        let code = shader!("rust/motion/things.vert.spv");
        let holes = Stage::new(fragment, shader!("rust/motion/cast.frag.spv"));
        let pixels = Stage::new(fragment, shader!("rust/motion/things.frag.spv"));
        let sky = [
            Stage::new(vertex, shader!("rust/motion/sky.vert.spv")),
            Stage::new(fragment, shader!("rust/motion/sky.frag.spv")),
        ];
        Ok(Self {
            things: Mesh::new(context, things)?,
            walker: walker.transpose()?,
            map,
            slots: sets,
            cast: build(own(cast), &[casting(code), holes])?,
            look: build(own(look), &[Stage::new(vertex, code), pixels])?,
            sky: build(look, &sky)?,
            layout,
        })
    }

    fn uniform([now, before]: [&Moment; 2], aspect: f32, shift: Vec2, detail: f32) -> Vec<f32> {
        let light = LIGHT.normalize();
        let (flat, view) = (now.camera.projection(aspect), now.camera.view());
        let projection = shifted(flat, shift);
        let [map, ..] = cascades::fit(&now.camera, aspect, light, FAR, 6.0, SIDE, 1);
        let all = |at: &Moment| at.camera.projection(aspect) * at.camera.view();
        let mut matrices = Vec::from([projection, view, map.from_world, all(now), all(before)]);
        let vectors = [
            light.extend(0.0),
            now.camera.eye().extend(1.0),
            lens(&flat),
            Vec4::new(now.time, before.time, map.texel, detail),
        ];
        let mut values = floats(&matrices, &vectors);
        matrices.clear();
        matrices.extend(now.places);
        matrices.extend(before.places);
        for moment in [now, before] {
            let missing = JOINTS.saturating_sub(moment.joints.len());
            matrices.extend(moment.joints.iter().take(JOINTS));
            matrices.extend(vec![Mat4::IDENTITY; missing]);
        }
        values.extend(floats(&matrices, &[]));
        values
    }

    /// Draw one frame, in two measured passes. `shift` moves it by less than a
    /// pixel.
    ///
    /// # Safety
    /// As for [`record`](Self::record).
    pub unsafe fn run(
        &self,
        frame: &mut Recording,
        slot: usize,
        film: &Film,
        [now, before]: [&Moment; 2],
        shift: [f32; 2],
    ) -> Result<()> {
        film.keep(frame);
        frame.keep(&self.map);
        frame.keep(&self.slots[slot].1);
        unsafe {
            // This keeps them.
            for pipeline in [&self.cast, &self.look, &self.sky] {
                frame.bind_pipeline(pipeline, &[]);
            }
            self.things.bind(frame);
            if let Some(walker) = &self.walker {
                frame.bind_pipeline(&walker.cast, &[]);
                frame.bind_pipeline(&walker.look, &[]);
                walker.mesh.bind(frame);
                draw::records(frame, 1, &walker.bones);
            }
            self.write(slot, film, [now, before], shift)?;
            let (api, commands) = frame.raw();
            self.shadow(api, commands, slot);
            frame.mark();
            let (api, commands) = frame.raw();
            self.picture(api, commands, slot, film);
            frame.mark();
        }
        Ok(())
    }

    /// The same without keeping anything alive.
    ///
    /// # Safety
    /// No pass may be open, and the GPU must have finished the last frame with
    /// this slot. Everything must live until the GPU finished.
    pub unsafe fn record(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        film: &Film,
        moments: [&Moment; 2],
        shift: [f32; 2],
    ) -> Result<()> {
        unsafe {
            self.write(0, film, moments, shift)?;
            self.shadow(api, commands, 0);
            self.picture(api, commands, 0, film);
        }
        Ok(())
    }

    unsafe fn write(
        &self,
        slot: usize,
        film: &Film,
        moments: [&Moment; 2],
        shift: [f32; 2],
    ) -> Result<()> {
        let size = Vec2::new(film.extent.width as f32, film.extent.height as f32);
        let values = Self::uniform(
            moments,
            size.x / size.y,
            Vec2::from(shift) / size,
            film.detail,
        );
        Ok(unsafe { self.slots[slot].0.write(0, gpu::bytes(&values)) }?)
    }

    unsafe fn things(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        slot: usize,
        [things, robot]: [&Pipeline; 2],
    ) {
        let point = vk::PipelineBindPoint::GRAPHICS;
        let sets = [self.slots[slot].1.raw()];
        unsafe {
            api.cmd_bind_descriptor_sets(commands, point, self.layout.raw(), 0, &sets, &[]);
            api.cmd_bind_pipeline(commands, point, things.raw());
            self.things.draw_raw(api, commands);
            if let Some(walker) = &self.walker {
                api.cmd_bind_pipeline(commands, point, robot.raw());
                api.cmd_bind_vertex_buffers(commands, 1, &[walker.bones.raw()], &[0]);
                walker.mesh.draw_raw(api, commands);
            }
        }
    }

    unsafe fn shadow(&self, api: &ash::Device, commands: vk::CommandBuffer, slot: usize) {
        let extent = vk::Extent2D {
            width: SIDE,
            height: SIDE,
        };
        let depth = far(&self.map);
        let pass = vk::RenderingInfo::default()
            .render_area(extent.into())
            .layer_count(1)
            .depth_attachment(&depth);
        let robot = self
            .walker
            .as_ref()
            .map_or(&self.cast, |walker| &walker.cast);
        unsafe {
            self.map.change(api, commands, old(TESTED), TESTED);
            api.cmd_begin_rendering(commands, &pass);
            draw::view(api, commands, extent);
            self.things(api, commands, slot, [&self.cast, robot]);
            api.cmd_end_rendering(commands);
            self.map.change(api, commands, TESTED, READ);
        }
    }

    unsafe fn picture(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        slot: usize,
        film: &Film,
    ) {
        let colors = film.colors().map(|image| {
            vk::RenderingAttachmentInfo::default()
                .image_view(image.view())
                .image_layout(DRAWN.layout)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
        });
        let depth = far(&film.depth);
        let pass = vk::RenderingInfo::default()
            .render_area(film.extent.into())
            .layer_count(1)
            .color_attachments(&colors)
            .depth_attachment(&depth);
        let point = vk::PipelineBindPoint::GRAPHICS;
        let robot = self
            .walker
            .as_ref()
            .map_or(&self.look, |walker| &walker.look);
        unsafe {
            for image in film.colors() {
                image.change(api, commands, old(DRAWN), DRAWN);
            }
            film.depth.change(api, commands, old(TESTED), TESTED);
            api.cmd_begin_rendering(commands, &pass);
            draw::view(api, commands, film.extent);
            self.things(api, commands, slot, [&self.look, robot]);
            api.cmd_bind_pipeline(commands, point, self.sky.raw());
            api.cmd_draw(commands, 3, 1, 0, 0);
            api.cmd_end_rendering(commands);
            for image in film.colors() {
                image.change(api, commands, DRAWN, READ);
            }
            film.depth.change(api, commands, TESTED, READ);
        }
    }

    pub fn pass(&self) -> Pass {
        Pass {
            name: "shadow map",
            extent: vk::Extent2D {
                width: SIDE,
                height: SIDE,
            },
        }
    }
}

fn far(image: &Image) -> vk::RenderingAttachmentInfo<'static> {
    vk::RenderingAttachmentInfo::default()
        .image_view(image.view())
        .image_layout(TESTED.layout)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .clear_value(vk::ClearValue {
            depth_stencil: vk::ClearDepthStencilValue {
                depth: 1.0,
                stencil: 0,
            },
        })
}

/// A projection whose picture moves by `shift`, in parts of its size.
pub fn shifted(mut projection: Mat4, shift: Vec2) -> Mat4 {
    projection.z_axis.x -= 2.0 * shift.x;
    projection.z_axis.y -= 2.0 * shift.y;
    projection
}

/// Replace what is in images of one size with one pass. Later passes can read
/// them.
///
/// # Safety
/// No pass may be open. `draw` must match the images, and leave the pass open.
pub unsafe fn onto(
    frame: &mut Recording,
    colors: &[&Image],
    depth: Option<&Image>,
    extent: vk::Extent2D,
    draw: impl FnOnce(&mut Recording),
) {
    for image in colors.iter().copied().chain(depth) {
        frame.keep(image);
    }
    let attachments: Vec<_> = colors
        .iter()
        .map(|image| {
            vk::RenderingAttachmentInfo::default()
                .image_view(image.view())
                .image_layout(DRAWN.layout)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
        })
        .collect();
    let clear = depth.map(far);
    let mut pass = vk::RenderingInfo::default()
        .render_area(extent.into())
        .layer_count(1)
        .color_attachments(&attachments);
    if let Some(clear) = &clear {
        pass = pass.depth_attachment(clear);
    }
    unsafe {
        let (api, commands) = frame.raw();
        for image in colors {
            image.change(api, commands, old(DRAWN), DRAWN);
        }
        if let Some(depth) = depth {
            depth.change(api, commands, old(TESTED), TESTED);
        }
        api.cmd_begin_rendering(commands, &pass);
        draw::view(api, commands, extent);
        draw(frame);
        let (api, commands) = frame.raw();
        api.cmd_end_rendering(commands);
        for image in colors {
            image.change(api, commands, DRAWN, READ);
        }
        if let Some(depth) = depth {
            depth.change(api, commands, TESTED, READ);
        }
    }
}

/// Give everything after `from` a kind of surface.
pub fn mark(model: &mut Model, from: usize, kind: f32) -> usize {
    for v in &mut model.vertices[from..] {
        v[11] = kind;
    }
    model.vertices.len()
}

/// A yard with a fence of thin bars, plants, a striped box and two balls that
/// move, and a robot that walks in a circle.
pub struct Yard {
    pub moving: Moving,
    rig: Rig,
}

/// The robot's circle in meters, and how fast it walks.
const CIRCLE: f32 = 1.7;
const WALK: f32 = 1.38;

fn yard(context: &Context<'_>) -> Result<Model> {
    let mut model = Model::empty();
    let ground = Vec3::new(0.0, 0.0, -20.0);
    let earth = Vec3::new(0.52, 0.50, 0.45);
    model.sheet(ground, Vec3::Z * 60.0, Vec3::X * 60.0, earth);
    let mut from = mark(&mut model, 0, -2.0);
    // Bars of a centimeter and a half.
    let iron = Vec3::new(0.10, 0.11, 0.13);
    for at in 0..=60 {
        let x = at as f32 * 0.1 - 3.0;
        let half = Vec3::new(0.0075, 0.75, 0.0075);
        model.cuboid(Vec3::new(x, 0.78, -3.2), half, iron);
    }
    for y in [0.2, 0.8, 1.4] {
        model.cuboid(Vec3::new(0.0, y, -3.2), Vec3::new(3.05, 0.015, 0.012), iron);
    }
    let stone = Vec3::new(0.70, 0.62, 0.50);
    for x in [-3.2, 3.2] {
        model.cuboid(Vec3::new(x, 0.85, -3.2), Vec3::new(0.16, 0.85, 0.16), stone);
    }
    from = mark(&mut model, from, -1.0);
    // The movers, each around its own middle.
    model.cuboid(Vec3::ZERO, Vec3::splat(0.32), Vec3::ONE);
    // Stripes run across the sides.
    from = mark(&mut model, from, mover(0));
    model.ball(Vec3::ZERO, 0.22, 40, Vec3::new(0.95, 0.42, 0.08));
    from = mark(&mut model, from, mover(1));
    model.ball(Vec3::ZERO, 0.12, 32, Vec3::new(0.10, 0.55, 0.95));
    mark(&mut model, from, mover(2));

    let mut plants = Model::read(context.platform, "assets/models/ps5/plants.gltf")?;
    plants.bake();
    let mut random = Random::new();
    for i in 0..260 {
        let part = plants.parts[i % plants.parts.len()];
        let x = 11.0 * (random.unit() - 0.5);
        let z = -3.9 - 6.0 * random.unit() * random.unit();
        let place = Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_rotation_y(random.unit() * TAU)
            * Mat4::from_scale(Vec3::splat(0.6 + 0.6 * random.unit()));
        for at in part.first..part.first + part.count {
            let mut v = plants.vertices[plants.indices[at as usize] as usize];
            let spot = place.transform_point3(Vec3::new(v[0], v[1], v[2]));
            v[..3].copy_from_slice(&spot.to_array());
            v[11] = (i % plants.parts.len()) as f32;
            model.indices.push(model.vertices.len() as u32);
            model.vertices.push(v);
        }
    }
    Ok(model)
}

impl Yard {
    pub fn new(context: &Context<'_>) -> Result<Self> {
        let (model, rig) = robot(context)?;
        if rig.clips.len() < 2 {
            return Err(Error::Data("glTF without a walk"));
        }
        let moving = Moving::new(context, &yard(context)?, Some(&model))?;
        Ok(Self { moving, rig })
    }

    fn poses(&self, time: f32) -> Vec<Pose> {
        let length = self.rig.clips[1].length;
        self.rig
            .pose(1, time - libm::floorf(time / length) * length)
    }

    pub fn at(&self, camera: Camera, time: f32) -> Moment {
        let angle = time * WALK / CIRCLE;
        let on = Vec2::from_angle(angle);
        let middle = Vec3::new(on.x * CIRCLE, 0.0, on.y * CIRCLE - 0.6);
        // It looks along Z, and walks along the circle.
        let robot = Mat4::from_translation(middle) * Mat4::from_rotation_y(-angle);
        let joints = self.rig.palette(&self.poses(time));
        let wave = Vec2::from_angle(time * 1.3);
        let around = Vec2::from_angle(time * 2.4 + FRAC_PI_2);
        let stripes = Mat4::from_translation(Vec3::new(wave.y * 1.5, 0.55, -2.2))
            * Mat4::from_rotation_y(time * 0.9);
        let ball = Vec3::new(-2.0 + around.x * 0.5, 0.75 + around.y * 0.45, -1.4);
        let small = Vec3::new(1.9, 0.4 + around.y.abs() * 0.7, -0.6);
        Moment {
            camera,
            time,
            places: [
                stripes,
                Mat4::from_translation(ball),
                Mat4::from_translation(small),
                Mat4::IDENTITY,
            ],
            joints: joints.into_iter().map(|joint| robot * joint).collect(),
        }
    }
}
