// SPDX-License-Identifier: GPL-3.0-or-later
//! Positions, normals and colors go to images first. One pass over the screen
//! then lights every pixel once.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    clock::Clock,
    draw::{self, Field, Look, Mesh, Target},
    gpu::{self, Shape, shader},
    input::{Input, button},
    metrics::Pass,
    model::floats,
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Mat4, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "deferred",
    group: Group::Graphics,
    title: "Deferred shading",
    about: "Positions, normals and colors in several targets, then the lights in one pass",
    needs: |_| true,
    whole_pad: false,
    frames: 299,
    controls: "left stick walks, right stick looks, Cross shows the next image (positions, \
               normals, colors, reflections), Circle resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(2.15, 0.3, -8.75),
    rotation: Vec3::new(-0.75, 12.5, 0.0),
    walk: Some(5.0),
    ..Camera::ORBIT
};
const SIDE: u32 = 2048;
/// Positions, normals and colors.
const IMAGES: [vk::Format; 3] = [
    vk::Format::R16G16B16A16_SFLOAT,
    vk::Format::R16G16B16A16_SFLOAT,
    vk::Format::R8G8B8A8_UNORM,
];
const PLACES: [Vec4; 3] = [
    Vec4::ZERO,
    Vec4::new(-4.0, 0.0, -4.0, 0.0),
    Vec4::new(4.0, 0.0, -4.0, 0.0),
];
const LIGHTS: usize = 6;
/// The final picture and four images.
const VIEWS: u32 = 5;

struct Slots {
    scene: Buffer,
    floor_set: DescriptorSet,
    model_set: DescriptorSet,
    lights: Buffer,
    lights_set: DescriptorSet,
}

struct Deferred {
    aspect: f32,
    model: Mesh,
    floor: Mesh,
    images: Target,
    slots: Vec<Slots>,
    scene_layout: PipelineLayout,
    lights_layout: PipelineLayout,
    fill: Pipeline,
    compose: Pipeline,
    camera: Camera,
    clock: Clock,
    view: u32,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let model = Mesh::read(context, "assets/models/armor/armor.gltf")?;
    let floor = Mesh::read(context, "assets/models/ps5/floor.gltf")?;
    let texture = |path| gpu::read(context, path, Shape::Flat);
    let model_pictures = [
        texture("assets/models/armor/colormap_rgba.ktx")?,
        texture("assets/models/armor/normalmap_rgba.ktx")?,
    ];
    let floor_pictures = [
        texture("assets/textures/ps5/cobblestone_color_rgba.ktx")?,
        texture("assets/textures/ps5/cobblestone_normal_rgba.ktx")?,
    ];
    let images = Target::new(context, SIDE, &IMAGES, Some(context.depth))?;
    let repeat = vk::SamplerAddressMode::REPEAT;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, repeat, 16.0)?;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;

    let uniform = |binding, stages| Slot::new(binding, vk::DescriptorType::UNIFORM_BUFFER, stages);
    let picture = |binding| {
        Slot::new(
            binding,
            vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            fragment,
        )
    };
    let scene_slots = [uniform(0, vertex), picture(1), picture(2)];
    let scene_slots = DescriptorLayout::new(device, &scene_slots)?;
    let lights_slots = [picture(1), picture(2), picture(3), uniform(4, fragment)];
    let lights_slots = DescriptorLayout::new(device, &lights_slots)?;
    let scenes = gpu::uniforms(context, 3 * 64 + 3 * 16)?;
    // The lights, the camera, the chosen view and padding.
    let lights = gpu::uniforms(context, LIGHTS * 32 + 2 * 16)?;
    let mut slots = Vec::new();
    for (scene, lights) in scenes.into_iter().zip(lights) {
        let surface = |[color, normal]: &[_; 2]| {
            DescriptorSet::new(
                &scene_slots,
                &[
                    Binding::Uniform(&scene),
                    Binding::Texture(color, &smooth),
                    Binding::Texture(normal, &smooth),
                ],
            )
        };
        let pictures = images.colors.iter().map(|i| Binding::Texture(i, &exact));
        let bindings: Vec<_> = pictures.chain([Binding::Uniform(&lights)]).collect();
        slots.push(Slots {
            floor_set: surface(&floor_pictures)?,
            model_set: surface(&model_pictures)?,
            lights_set: DescriptorSet::new(&lights_slots, &bindings)?,
            scene,
            lights,
        });
    }

    let scene_layout = PipelineLayout::new(device, &[&scene_slots], &[])?;
    let lights_layout = PipelineLayout::new(device, &[&lights_slots], &[])?;
    let fill = Look {
        shaders: &[
            Stage::new(vertex, shader!("deferred/mrt.vert.spv")),
            Stage::new(fragment, shader!("deferred/mrt.frag.spv")),
        ],
        fields: &[
            Field::Position,
            Field::Texture,
            Field::Color,
            Field::Normal,
            Field::Tangent,
        ],
        cull: vk::CullModeFlags::BACK,
        colors: &IMAGES,
        depth: context.depth,
        ..Look::DEFAULT
    };
    let compose = Look {
        shaders: &[
            Stage::new(vertex, shader!("deferred/deferred.vert.spv")),
            Stage::new(fragment, shader!("deferred/deferred.frag.spv")),
        ],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    Ok(Box::new(Deferred {
        aspect: context.aspect(),
        model,
        floor,
        images,
        slots,
        // The shaders read these fields and these sets.
        fill: unsafe { fill.build(&scene_layout) }?,
        compose: unsafe { compose.build(&lights_layout) }?,
        scene_layout,
        lights_layout,
        camera: CAMERA,
        clock: Clock::new(0.25),
        view: 0,
    }))
}

/// Position, color and strength of each light.
fn lights(clock: &Clock) -> [(Vec3, Vec3, f32); LIGHTS] {
    // The original adds these 45 to radians, and the others to degrees.
    let (plain, shifted) = (clock.circle(0.0), clock.circle(45.0));
    let degrees = |d: f32| clock.circle(d.to_radians());
    // Turns the other way.
    let back = |d: f32| clock.circle(-d.to_radians()) * glam::Vec2::new(1.0, -1.0);
    [
        (
            Vec3::new(plain.y * 5.0, 0.0, plain.x * 5.0),
            Vec3::splat(1.5),
            3.75,
        ),
        (
            Vec3::new(-4.0 + shifted.y * 2.0, 0.0, shifted.x * 2.0),
            Vec3::X,
            15.0,
        ),
        (
            Vec3::new(4.0 + plain.y * 2.0, -1.0, plain.x * 2.0),
            Vec3::new(0.0, 0.0, 2.5),
            5.0,
        ),
        (Vec3::new(0.0, -0.9, 0.5), Vec3::new(1.0, 1.0, 0.0), 2.0),
        (
            Vec3::new(degrees(90.0).y * 5.0, -0.5, -degrees(45.0).x * 5.0),
            Vec3::new(0.0, 1.0, 0.2),
            5.0,
        ),
        (
            Vec3::new(back(135.0).y * 10.0, -1.0, -back(-45.0).x * 10.0),
            Vec3::new(1.0, 0.7, 0.3),
            25.0,
        ),
    ]
}

impl Sample for Deferred {
    fn settings(&mut self, rows: &mut Rows) {
        let views = [
            (0, "final picture"),
            (1, "positions"),
            (2, "normals"),
            (3, "colors"),
            (4, "reflections"),
        ];
        rows.pick("Show", &mut self.view, &views);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            self.view = (self.view + 1) % VIEWS;
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        self.clock.step(seconds);
    }

    fn passes(&self) -> Vec<Pass> {
        [self.images.pass("geometry")].into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let slot = &self.slots[slot];
        let matrices = [
            self.camera.projection(self.aspect),
            Mat4::IDENTITY,
            self.camera.view(),
        ];
        let mut values = Vec::new();
        for (position, color, strength) in lights(&self.clock) {
            values.extend(position.extend(0.0).to_array());
            values.extend(color.extend(strength).to_array());
        }
        values.extend(self.camera.seen_from().to_array());
        // The shader reads this one as an integer.
        values.extend([f32::from_bits(self.view), 0.0, 0.0, 0.0]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            slot.scene
                .write(0, gpu::bytes(&floats(&matrices, &PLACES)))?;
            slot.lights.write(0, gpu::bytes(&values))?;
            self.images.begin(frame);
            frame.bind_pipeline(&self.fill, &[]);
            draw::bind(frame, &self.scene_layout, 0, &slot.floor_set);
            self.floor.draw(frame, 1);
            draw::bind(frame, &self.scene_layout, 0, &slot.model_set);
            self.model.draw(frame, PLACES.len() as u32);
            self.images.end(frame);
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            frame.bind_pipeline(&self.compose, &[]);
            draw::bind(frame, &self.lights_layout, 0, &self.slots[slot].lights_set);
            draw::cover(frame);
        }
        Ok(())
    }
}
