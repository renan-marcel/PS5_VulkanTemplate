// SPDX-License-Identifier: GPL-3.0-or-later
//! Two rings of rocks around a planet: one mesh, drawn thousands of times by a
//! single command.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh, Records},
    gpu::{self, Shape, shader},
    input::{Input, button},
    model::floats,
    random::Random,
    window::Rows,
};
use alloc::{boxed::Box, format, vec, vec::Vec};
use core::f32::consts::{PI, TAU};
use glam::{Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "instancing",
    group: Group::Graphics,
    title: "Instancing",
    about: "Thousands of rocks in one draw, each with data of its own",
    needs: |_| true,
    whole_pad: false,
    // The first frame of the original advances one second.
    frames: 359,
    controls: "left stick turns, right stick zooms, Cross stops the rocks, Circle resets the \
               camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(5.5, -1.85, -18.5),
    rotation: Vec3::new(-17.2, -4.7, 0.0),
    near: 1.0,
    ..Camera::ORBIT
};
const COPIES: usize = 8192;
/// Inner and outer radius of each ring.
const RINGS: [[f32; 2]; 2] = [[7.0, 11.0], [14.0, 18.0]];
/// Position, turn, size and number of the picture, as `u32`.
type Rock = [u32; 8];

struct Instancing {
    aspect: f32,
    rock: Mesh,
    planet: Mesh,
    rocks: Buffer,
    buffers: Vec<Buffer>,
    rock_sets: Vec<DescriptorSet>,
    planet_sets: Vec<DescriptorSet>,
    layout: PipelineLayout,
    draw_rocks: Pipeline,
    draw_planet: Pipeline,
    draw_stars: Pipeline,
    camera: Camera,
    paused: bool,
    /// Turns of the rocks around themselves and around the planet.
    turns: [f32; 2],
}

fn scatter(pictures: u32) -> Vec<Rock> {
    let mut random = Random::new();
    let mut rocks = vec![Rock::default(); COPIES];
    for i in 0..COPIES / 2 {
        for (ring, [inner, outer]) in RINGS.into_iter().enumerate() {
            let square = (outer * outer - inner * inner) * random.unit() + inner * inner;
            let distance = Vec2::splat(square).powf(0.5).x;
            let place = Vec2::from_angle(TAU * random.unit()) * distance;
            let mut values = [0.0; 7];
            values[0] = place.x;
            values[1] = random.unit() * 0.5 - 0.25;
            values[2] = place.y;
            for turn in &mut values[3..6] {
                *turn = PI * random.unit();
            }
            values[6] = (1.5 + random.unit() - random.unit()) * 0.75;
            let rock = &mut rocks[i + ring * COPIES / 2];
            for (to, value) in rock.iter_mut().zip(values) {
                *to = value.to_bits();
            }
            // One too many, like the original. The GPU takes the last picture.
            rock[7] = random.up_to(pictures);
        }
    }
    rocks
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let path = "assets/textures/ps5/texturearray_rocks_rgba.ktx";
    let rock_pictures = gpu::read(context, path, Shape::Array)?;
    let path = "assets/textures/ps5/lavaplanet_rgba.ktx";
    let planet_picture = gpu::read(context, path, Shape::Flat)?;
    let linear = vk::Filter::LINEAR;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let edge = gpu::sampler(context, linear, edge, 16.0)?;
    let repeat = gpu::sampler(context, linear, vk::SamplerAddressMode::REPEAT, 16.0)?;

    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex),
        Slot::new(1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    // Two matrices, the light, two turns and padding.
    let buffers = gpu::uniforms(context, 2 * 64 + 2 * 16)?;
    let sets = |texture: Binding<'_>| {
        let sets = buffers.iter().map(|buffer| {
            let bindings = [Binding::Uniform(buffer), texture];
            DescriptorSet::new(&slots, &bindings)
        });
        sets.collect::<ps5_vulkan::Result<Vec<_>>>()
    };
    let rock_sets = sets(Binding::Texture(&rock_pictures, &edge))?;
    let planet_sets = sets(Binding::Texture(&planet_picture, &repeat))?;

    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let colors = [context.color];
    let screen = Look {
        colors: &colors,
        depth: context.depth,
        ..Look::DEFAULT
    };
    let planet = Look {
        shaders: &[
            Stage::new(vertex, shader!("instancing/planet.vert.spv")),
            Stage::new(fragment, shader!("instancing/planet.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Texture, Field::Color],
        cull: vk::CullModeFlags::BACK,
        ..screen
    };
    let rocks = Look {
        shaders: &[
            Stage::new(vertex, shader!("instancing/instancing.vert.spv")),
            Stage::new(fragment, shader!("instancing/instancing.frag.spv")),
        ],
        records: Some(Records {
            bytes: size_of::<Rock>() as u32,
            per_copy: true,
            fields: &[
                (vk::Format::R32G32B32_SFLOAT, 0),
                (vk::Format::R32G32B32_SFLOAT, 12),
                (vk::Format::R32_SFLOAT, 24),
                (vk::Format::R32_SINT, 28),
            ],
        }),
        ..planet
    };
    let stars = Look {
        shaders: &[
            Stage::new(vertex, shader!("instancing/starfield.vert.spv")),
            Stage::new(fragment, shader!("instancing/starfield.frag.spv")),
        ],
        hides: false,
        ..screen
    };
    let scattered = scatter(rock_pictures.range().layer_count);
    let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
    Ok(Box::new(Instancing {
        aspect: context.aspect(),
        rock: Mesh::read(context, "assets/models/ps5/rock.gltf")?,
        planet: Mesh::read(context, "assets/models/ps5/planet.gltf")?,
        rocks: gpu::buffer(context, gpu::bytes(&scattered), usage)?,
        buffers,
        rock_sets,
        planet_sets,
        // The shaders read these fields and this set.
        draw_rocks: unsafe { rocks.build(&layout) }?,
        draw_planet: unsafe { planet.build(&layout) }?,
        draw_stars: unsafe { stars.build(&layout) }?,
        layout,
        camera: CAMERA,
        paused: false,
        turns: [0.0; 2],
    }))
}

impl Sample for Instancing {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Stop the rocks", &mut self.paused);
        rows.fact("Instances", &format!("{COPIES}"));
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.paused ^= input.pressed(button::CROSS);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        if !self.paused {
            self.turns[0] += seconds * 0.35;
            self.turns[1] += seconds * 0.01;
        }
    }

    fn background(&self) -> [f32; 4] {
        [0.0, 0.0, 0.2, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let matrices = [self.camera.projection(self.aspect), self.camera.view()];
        let light = Vec4::new(0.0, -5.0, 0.0, 1.0);
        let turns = Vec4::new(self.turns[0], self.turns[1], 0.0, 0.0);
        let values = floats(&matrices, &[light, turns]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            self.buffers[slot].write(0, gpu::bytes(&values))?;
            draw::bind(frame, &self.layout, 0, &self.planet_sets[slot]);
            frame.bind_pipeline(&self.draw_stars, &[]);
            draw::cover(frame);
            frame.bind_pipeline(&self.draw_planet, &[]);
            self.planet.draw(frame, 1);
            draw::bind(frame, &self.layout, 0, &self.rock_sets[slot]);
            frame.bind_pipeline(&self.draw_rocks, &[]);
            draw::records(frame, 1, &self.rocks);
            self.rock.draw(frame, COPIES as u32);
        }
        Ok(())
    }
}
