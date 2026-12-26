// SPDX-License-Identifier: GPL-3.0-or-later
//! Shadows from the depth that the light sees.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    clock::Clock,
    draw::{self, Field, Look, Mesh, Target},
    gpu::{self, shader},
    input::{Input, button},
    metrics::Pass,
    model::floats,
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "shadowmapping",
    group: Group::Graphics,
    title: "Shadow mapping",
    about: "The depth that a light sees, filtered into soft shadows",
    needs: |_| true,
    whole_pad: false,
    frames: 299,
    controls: "left stick turns, right stick zooms, Cross changes the scene, Square turns the \
               soft edges on and off, Triangle shows the light's depth, Circle resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.0, -12.5),
    rotation: Vec3::new(-25.0, -390.0, 0.0),
    near: 1.0,
    ..Camera::ORBIT
};
/// Enough for such a small scene.
const DEPTH: vk::Format = vk::Format::D16_UNORM;
const SIDE: u32 = 2048;
/// Near and far planes of the light. A short range gives finer depth.
const RANGE: [f32; 2] = [1.0, 96.0];

struct Slots {
    light: Buffer,
    light_set: DescriptorSet,
    scene: Buffer,
    scene_set: DescriptorSet,
}

struct ShadowMapping {
    aspect: f32,
    scenes: [Mesh; 2],
    shadow: Target,
    slots: Vec<Slots>,
    light_layout: PipelineLayout,
    scene_layout: PipelineLayout,
    cast: Pipeline,
    hard: Pipeline,
    soft: Pipeline,
    debug: Pipeline,
    camera: Camera,
    clock: Clock,
    scene: usize,
    smooth: bool,
    show_depth: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let scenes = [
        Mesh::read(context, "assets/models/ps5/shadowscene_columns.gltf")?,
        Mesh::read(context, "assets/models/ps5/shadowscene_shapes.gltf")?,
    ];
    let shadow = Target::new(context, SIDE, &[], Some(DEPTH))?;
    let linear = vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
    let filter = match device.format_features(DEPTH).contains(linear) {
        true => vk::Filter::LINEAR,
        false => vk::Filter::NEAREST,
    };
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let sampler = gpu::sampler(context, filter, edge, 1.0)?;

    let uniform = Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment);
    let picture = Slot::new(1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment);
    let light_slots = DescriptorLayout::new(device, &[uniform])?;
    let scene_slots = DescriptorLayout::new(device, &[uniform, picture])?;
    let lights = gpu::uniforms(context, 64)?;
    let mut slots = Vec::new();
    // Four matrices, the light, its two planes and padding.
    for (light, scene) in lights.into_iter().zip(gpu::uniforms(context, 288)?) {
        let mut bindings = Vec::from([Binding::Uniform(&scene)]);
        bindings.extend(shadow.depth.iter().map(|d| Binding::Texture(d, &sampler)));
        slots.push(Slots {
            light_set: DescriptorSet::new(&light_slots, &[Binding::Uniform(&light)])?,
            scene_set: DescriptorSet::new(&scene_slots, &bindings)?,
            light,
            scene,
        });
    }

    let light_layout = PipelineLayout::new(device, &[&light_slots], &[])?;
    let scene_layout = PipelineLayout::new(device, &[&scene_slots], &[])?;
    let colors = [context.color];
    let lit = |soft: &[u32]| {
        let look = Look {
            shaders: &[
                Stage::new(vertex, shader!("shadowmapping/scene.vert.spv")),
                Stage {
                    constants: soft,
                    ..Stage::new(fragment, shader!("shadowmapping/scene.frag.spv"))
                },
            ],
            fields: &[Field::Position, Field::Texture, Field::Color, Field::Normal],
            cull: vk::CullModeFlags::BACK,
            colors: &colors,
            depth: context.depth,
            ..Look::DEFAULT
        };
        // The shaders read these fields and this set.
        unsafe { look.build(&scene_layout) }
    };
    let cast = Look {
        shaders: &[Stage::new(
            vertex,
            shader!("shadowmapping/offscreen.vert.spv"),
        )],
        fields: &[Field::Position],
        // Without it, surfaces would shadow themselves.
        bias: Some([1.25, 1.75]),
        depth: DEPTH,
        ..Look::DEFAULT
    };
    let debug = Look {
        shaders: &[
            Stage::new(vertex, shader!("shadowmapping/quad.vert.spv")),
            Stage::new(fragment, shader!("shadowmapping/quad.frag.spv")),
        ],
        colors: &colors,
        depth: context.depth,
        ..Look::DEFAULT
    };
    Ok(Box::new(ShadowMapping {
        aspect: context.aspect(),
        scenes,
        shadow,
        slots,
        cast: unsafe { cast.build(&light_layout) }?,
        hard: lit(&[0])?,
        soft: lit(&[1])?,
        debug: unsafe { debug.build(&scene_layout) }?,
        light_layout,
        scene_layout,
        camera: CAMERA,
        clock: Clock::new(0.125),
        scene: 0,
        smooth: true,
        show_depth: false,
    }))
}

impl Sample for ShadowMapping {
    fn settings(&mut self, rows: &mut Rows) {
        let scenes = ["columns and a knot", "shapes on a floor"];
        rows.choice("Scene", &mut self.scene, &scenes);
        rows.switch("Show the light's depth", &mut self.show_depth);
        rows.switch("PCF filtering", &mut self.smooth);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            self.scene = 1 - self.scene;
        }
        self.smooth ^= input.pressed(button::SQUARE);
        self.show_depth ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        self.clock.step(seconds);
    }

    fn background(&self) -> [f32; 4] {
        [0.025, 0.025, 0.025, 1.0]
    }

    fn passes(&self) -> Vec<Pass> {
        [self.shadow.pass("shadow map")].into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let slot = &self.slots[slot];
        let turn = self.clock.circle(0.0);
        let light = Vec3::new(turn.x * 40.0, -50.0 + turn.y * 20.0, 25.0 + turn.y * 5.0);
        let [near, far] = RANGE;
        let from_light = Mat4::perspective_rh(45f32.to_radians(), 1.0, near, far)
            * Mat4::look_at_rh(light, Vec3::ZERO, Vec3::Y);
        let matrices = [
            self.camera.projection(self.aspect),
            self.camera.view(),
            Mat4::IDENTITY,
            from_light,
        ];
        let mut values = floats(&matrices, &[light.extend(1.0)]);
        values.extend([near, far, 0.0, 0.0]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            slot.light
                .write(0, gpu::bytes(&from_light.to_cols_array()))?;
            slot.scene.write(0, gpu::bytes(&values))?;
            self.shadow.begin(frame);
            frame.bind_pipeline(&self.cast, &[]);
            draw::bind(frame, &self.light_layout, 0, &slot.light_set);
            self.scenes[self.scene].draw(frame, 1);
            self.shadow.end(frame);
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let pipeline = match (self.show_depth, self.smooth) {
            (true, _) => &self.debug,
            (false, true) => &self.soft,
            (false, false) => &self.hard,
        };
        // Everything matches the layout.
        unsafe {
            frame.bind_pipeline(pipeline, &[]);
            draw::bind(frame, &self.scene_layout, 0, &self.slots[slot].scene_set);
            if self.show_depth {
                draw::cover(frame);
            } else {
                self.scenes[self.scene].draw(frame, 1);
            }
        }
        Ok(())
    }
}
