// SPDX-License-Identifier: GPL-3.0-or-later
//! The glowing parts are drawn alone, blurred in two passes, and added to the
//! scene.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    clock::Clock,
    draw::{self, Blend, Field, Look, Mesh, Target},
    gpu::{self, Shape, shader},
    input::{Input, button},
    metrics::Pass,
    model::floats,
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat3, Mat4, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "bloom",
    group: Group::Graphics,
    title: "Bloom",
    about: "Bright parts blurred in two passes and added back",
    needs: |_| true,
    whole_pad: false,
    frames: 299,
    controls: "left stick turns, right stick zooms, Cross turns the glow on and off, Triangle \
               and Square make it wider and narrower, Circle resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.0, -10.25),
    rotation: Vec3::new(7.5, -343.0, 0.0),
    angle: 45.0,
    ..Camera::ORBIT
};
/// Small on purpose: it widens the blur, and nobody sees the pixels.
const SIDE: u32 = 256;
const GLOW: vk::Format = vk::Format::R8G8B8A8_UNORM;
const STRENGTH: f32 = 1.5;

struct Slots {
    scene: Buffer,
    scene_set: DescriptorSet,
    sky: Buffer,
    sky_set: DescriptorSet,
    blur: Buffer,
    /// Reads the glowing parts.
    first_set: DescriptorSet,
    /// Reads the result of the first blur.
    second_set: DescriptorSet,
}

struct Bloom {
    aspect: f32,
    ship: Mesh,
    ship_glow: Mesh,
    sky: Mesh,
    glow: Target,
    blurred: Target,
    slots: Vec<Slots>,
    scene_layout: PipelineLayout,
    /// For the sky and the blur.
    picture_layout: PipelineLayout,
    draw_glow: Pipeline,
    draw_ship: Pipeline,
    draw_sky: Pipeline,
    blur_down: Pipeline,
    blur_across: Pipeline,
    camera: Camera,
    clock: Clock,
    on: bool,
    width: f32,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let stars = gpu::read(
        context,
        "assets/textures/ps5/cubemap_space.ktx",
        Shape::Cube,
    )?;
    let glow = Target::new(context, SIDE, &[GLOW], Some(context.depth))?;
    let blurred = Target::new(context, SIDE, &[GLOW], None)?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
    let steep = gpu::sampler(context, vk::Filter::LINEAR, edge, 16.0)?;

    let uniform = Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment);
    let picture = Slot::new(1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment);
    let scene_slots = DescriptorLayout::new(device, &[uniform])?;
    let picture_slots = DescriptorLayout::new(device, &[uniform, picture])?;
    let scenes = gpu::uniforms(context, 3 * 64)?;
    let skies = gpu::uniforms(context, 3 * 64)?;
    let blurs = gpu::uniforms(context, 16)?;
    let mut slots = Vec::new();
    for ((scene, sky), blur) in scenes.into_iter().zip(skies).zip(blurs) {
        let set = |uniform, image, sampler| {
            let bindings = [Binding::Uniform(uniform), Binding::Texture(image, sampler)];
            DescriptorSet::new(&picture_slots, &bindings)
        };
        slots.push(Slots {
            scene_set: DescriptorSet::new(&scene_slots, &[Binding::Uniform(&scene)])?,
            sky_set: set(&sky, &stars, &steep)?,
            first_set: set(&blur, &glow.colors[0], &smooth)?,
            second_set: set(&blur, &blurred.colors[0], &smooth)?,
            scene,
            sky,
            blur,
        });
    }

    let scene_layout = PipelineLayout::new(device, &[&scene_slots], &[])?;
    let picture_layout = PipelineLayout::new(device, &[&picture_slots], &[])?;
    let colors = [context.color];
    let screen = Look {
        colors: &colors,
        depth: context.depth,
        ..Look::DEFAULT
    };
    let ship = Look {
        shaders: &[
            Stage::new(vertex, shader!("bloom/phongpass.vert.spv")),
            Stage::new(fragment, shader!("bloom/phongpass.frag.spv")),
        ],
        fields: &[Field::Position, Field::Texture, Field::Color, Field::Normal],
        cull: vk::CullModeFlags::BACK,
        ..screen
    };
    let bright = Look {
        shaders: &[
            Stage::new(vertex, shader!("bloom/colorpass.vert.spv")),
            Stage::new(fragment, shader!("bloom/colorpass.frag.spv")),
        ],
        fields: &[Field::Position, Field::Texture, Field::Color],
        cull: vk::CullModeFlags::BACK,
        colors: &[GLOW],
        ..screen
    };
    // Seen from the inside, behind everything.
    let sky = Look {
        shaders: &[
            Stage::new(vertex, shader!("bloom/skybox.vert.spv")),
            Stage::new(fragment, shader!("bloom/skybox.frag.spv")),
        ],
        fields: &[Field::Position],
        cull: vk::CullModeFlags::FRONT,
        hides: false,
        ..screen
    };
    let blur = |across: &[u32], look: Look<'_>| {
        let shaders = [
            Stage::new(vertex, shader!("bloom/gaussblur.vert.spv")),
            Stage {
                constants: across,
                ..Stage::new(fragment, shader!("bloom/gaussblur.frag.spv"))
            },
        ];
        let look = Look {
            shaders: &shaders,
            blend: Blend::Add,
            ..look
        };
        unsafe { look.build(&picture_layout) }
    };
    let off_screen = Look {
        colors: &[GLOW],
        ..Look::DEFAULT
    };
    Ok(Box::new(Bloom {
        aspect: context.aspect(),
        ship: Mesh::read(context, "assets/models/retroufo.gltf")?,
        ship_glow: Mesh::read(context, "assets/models/retroufo_glow.gltf")?,
        sky: Mesh::read(context, "assets/models/ps5/cube.gltf")?,
        glow,
        blurred,
        slots,
        // The shaders read these fields and these sets.
        draw_glow: unsafe { bright.build(&scene_layout) }?,
        draw_ship: unsafe { ship.build(&scene_layout) }?,
        draw_sky: unsafe { sky.build(&picture_layout) }?,
        blur_down: blur(&[0], off_screen)?,
        blur_across: blur(&[1], screen)?,
        scene_layout,
        picture_layout,
        camera: CAMERA,
        clock: Clock::new(0.125),
        on: true,
        width: 1.0,
    }))
}

impl Sample for Bloom {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Bloom", &mut self.on);
        rows.number("Width", &mut self.width, [0.25, 4.0], 0.25);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.on ^= input.pressed(button::CROSS);
        if input.pressed(button::TRIANGLE) {
            self.width = (self.width + 0.25).min(4.0);
        }
        if input.pressed(button::SQUARE) {
            self.width = (self.width - 0.25).max(0.25);
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        self.clock.step(seconds);
    }

    fn passes(&self) -> Vec<Pass> {
        let passes = [self.glow.pass("glow"), self.blurred.pass("blur down")];
        match self.on {
            true => passes.into(),
            false => Vec::new(),
        }
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let slot = &self.slots[slot];
        let (projection, view) = (self.camera.projection(self.aspect), self.camera.view());
        let turn = self.clock.circle(0.0);
        let ship = Mat4::from_translation(Vec3::new(turn.y * 0.25, -1.0, turn.x * 0.25))
            * Mat4::from_rotation_x(turn.y * -0.15)
            * Mat4::from_rotation_y(self.clock.angle());
        // The sky turns with the camera and never comes closer.
        let sky = Mat4::from_mat3(Mat3::from_mat4(view));
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            let scene = floats(&[projection, view, ship], &[]);
            slot.scene.write(0, gpu::bytes(&scene))?;
            let sky = floats(&[projection, sky, Mat4::IDENTITY], &[]);
            slot.sky.write(0, gpu::bytes(&sky))?;
            slot.blur.write(0, gpu::bytes(&[self.width, STRENGTH]))?;
            if !self.on {
                return Ok(());
            }
            self.glow.begin(frame);
            frame.bind_pipeline(&self.draw_glow, &[]);
            draw::bind(frame, &self.scene_layout, 0, &slot.scene_set);
            self.ship_glow.draw(frame, 1);
            self.glow.end(frame);
            frame.mark();
            self.blurred.begin(frame);
            frame.bind_pipeline(&self.blur_down, &[]);
            draw::bind(frame, &self.picture_layout, 0, &slot.first_set);
            draw::cover(frame);
            self.blurred.end(frame);
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let slot = &self.slots[slot];
        // Everything matches the layout.
        unsafe {
            frame.bind_pipeline(&self.draw_sky, &[]);
            draw::bind(frame, &self.picture_layout, 0, &slot.sky_set);
            self.sky.draw(frame, 1);
            frame.bind_pipeline(&self.draw_ship, &[]);
            draw::bind(frame, &self.scene_layout, 0, &slot.scene_set);
            self.ship.draw(frame, 1);
            if self.on {
                frame.bind_pipeline(&self.blur_across, &[]);
                draw::bind(frame, &self.picture_layout, 0, &slot.second_set);
                draw::cover(frame);
            }
        }
        Ok(())
    }
}
