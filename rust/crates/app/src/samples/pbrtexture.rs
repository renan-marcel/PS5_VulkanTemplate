// SPDX-License-Identifier: GPL-3.0-or-later
//! Metal, paint and wear lit by a photographed sky.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    bake::{self, Filter},
    camera::Camera,
    draw::{self, Field, Look, Mesh},
    gpu::{self, Shape, shader},
    input::{Input, button},
    model::floats,
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use core::f32::consts::{FRAC_PI_2, TAU};
use glam::{Mat3, Mat4, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "pbrtexture",
    group: Group::Graphics,
    title: "Physically based rendering",
    about: "Metal and roughness maps lit by a photographed sky",
    needs: |_| true,
    whole_pad: false,
    // Nothing moves by itself.
    frames: 60,
    controls: "left stick walks, right stick looks, Cross shows and hides the sky, Triangle and \
               Square make it brighter and darker, Circle resets the camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.7, 0.1, 1.7),
    rotation: Vec3::new(-7.75, 150.25, 0.0),
    walk: Some(4.0),
    ..Camera::ORBIT
};
/// Three matrices and the camera.
const PLACE_BYTES: usize = 3 * 64 + 16;
/// Four lights, exposure and gamma.
const LIGHT_BYTES: usize = 5 * 16;
const EXPOSURE: f32 = 4.5;

/// One frame in flight.
struct Uniforms {
    scene: Buffer,
    sky: Buffer,
    light: Buffer,
    scene_set: DescriptorSet,
    sky_set: DescriptorSet,
}

struct PbrTexture {
    aspect: f32,
    object: Mesh,
    around: Mesh,
    uniforms: Vec<Uniforms>,
    scene_layout: PipelineLayout,
    sky_layout: PipelineLayout,
    draw_object: Pipeline,
    draw_sky: Pipeline,
    camera: Camera,
    exposure: f32,
    show_sky: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let object = Mesh::read(context, "assets/models/ps5/videocamera/videocamera.gltf")?;
    let around = Mesh::read(context, "assets/models/ps5/cube.gltf")?;
    let path = "assets/textures/ps5/hdr/kloofendal_cube.ktx";
    let environment = gpu::read(context, path, Shape::Cube)?;
    let linear = vk::Filter::LINEAR;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let steep = gpu::sampler(context, linear, edge, 16.0)?;
    let edge = gpu::sampler(context, linear, edge, 1.0)?;
    let repeat = gpu::sampler(context, linear, vk::SamplerAddressMode::REPEAT, 16.0)?;
    let picture = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;

    // The light from every direction, for dull and for shiny surfaces.
    let slots = DescriptorLayout::new(device, &[Slot::new(0, picture, fragment)])?;
    let set = DescriptorSet::new(&slots, &[Binding::Texture(&environment, &steep)])?;
    let layout = PipelineLayout::new(device, &[&slots], &[bake::push()])?;
    let from_middle = Stage::new(vertex, shader!("pbrtexture/filtercube.vert.spv"));
    let dull = Filter {
        format: vk::Format::R32G32B32A32_SFLOAT,
        side: 64,
        shaders: &[
            from_middle,
            Stage::new(fragment, shader!("pbrtexture/irradiancecube.frag.spv")),
        ],
        // Steps around and up.
        words: |_, _| [TAU / 180.0, FRAC_PI_2 / 64.0].map(f32::to_bits),
    };
    let shiny = Filter {
        format: vk::Format::R16G16B16A16_SFLOAT,
        side: 512,
        shaders: &[
            from_middle,
            Stage::new(fragment, shader!("pbrtexture/prefilterenvmap.frag.spv")),
        ],
        // Smaller levels are for rougher surfaces. Then the count of rays.
        words: |level, levels| [(level as f32 / (levels - 1) as f32).to_bits(), 32],
    };
    let table = [
        Stage::new(vertex, shader!("pbrtexture/genbrdflut.vert.spv")),
        Stage::new(fragment, shader!("pbrtexture/genbrdflut.frag.spv")),
    ];
    // The shaders read the environment and the constants.
    let (dull, shiny, table) = unsafe {
        (
            dull.cube(context, &around, &layout, &set)?,
            shiny.cube(context, &around, &layout, &set)?,
            bake::flat(context, vk::Format::R16G16_SFLOAT, 512, &table)?,
        )
    };

    let uniform = vk::DescriptorType::UNIFORM_BUFFER;
    let mut slots = Vec::from([
        Slot::new(0, uniform, vertex | fragment),
        Slot::new(1, uniform, fragment),
    ]);
    slots.extend((2..10).map(|binding| Slot::new(binding, picture, fragment)));
    let scene_slots = DescriptorLayout::new(device, &slots)?;
    let sky_slots = DescriptorLayout::new(device, &slots[..3])?;
    let surface = ["albedo", "normal", "ao", "metallic", "roughness"].map(|name| {
        let path = format!("assets/models/ps5/videocamera/{name}.ktx");
        gpu::read(context, &path, Shape::Flat)
    });
    let surface = surface.into_iter().collect::<Result<Vec<_>>>()?;

    let mut uniforms = Vec::new();
    let scenes = gpu::uniforms(context, PLACE_BYTES)?;
    let skies = gpu::uniforms(context, PLACE_BYTES)?;
    let lights = gpu::uniforms(context, LIGHT_BYTES)?;
    for ((scene, sky), light) in scenes.into_iter().zip(skies).zip(lights) {
        let mut bindings = Vec::from([
            Binding::Uniform(&scene),
            Binding::Uniform(&light),
            Binding::Texture(&dull, &edge),
            Binding::Texture(&table, &edge),
            Binding::Texture(&shiny, &edge),
        ]);
        bindings.extend(surface.iter().map(|image| Binding::Texture(image, &repeat)));
        let scene_set = DescriptorSet::new(&scene_slots, &bindings)?;
        let bindings = [
            Binding::Uniform(&sky),
            Binding::Uniform(&light),
            Binding::Texture(&environment, &steep),
        ];
        let sky_set = DescriptorSet::new(&sky_slots, &bindings)?;
        uniforms.push(Uniforms {
            scene,
            sky,
            light,
            scene_set,
            sky_set,
        });
    }

    let scene_layout = PipelineLayout::new(device, &[&scene_slots], &[])?;
    let sky_layout = PipelineLayout::new(device, &[&sky_slots], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("pbrtexture/pbrtexture.vert.spv")),
            Stage::new(fragment, shader!("pbrtexture/pbrtexture.frag.spv")),
        ],
        fields: &[
            Field::Position,
            Field::Normal,
            Field::Texture,
            Field::Tangent,
        ],
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let sky = Look {
        shaders: &[
            Stage::new(vertex, shader!("pbrtexture/skybox.vert.spv")),
            Stage::new(fragment, shader!("pbrtexture/skybox.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Texture],
        // It is seen from the inside, behind everything.
        cull: vk::CullModeFlags::FRONT,
        hidden: false,
        hides: false,
        ..look
    };
    Ok(Box::new(PbrTexture {
        aspect: context.aspect(),
        object,
        around,
        uniforms,
        // The shaders read these fields and these sets.
        draw_object: unsafe { look.build(&scene_layout) }?,
        draw_sky: unsafe { sky.build(&sky_layout) }?,
        scene_layout,
        sky_layout,
        camera: CAMERA,
        exposure: EXPOSURE,
        show_sky: true,
    }))
}

impl PbrTexture {
    fn place(&self, model: Mat4) -> Vec<f32> {
        let matrices = [
            self.camera.projection(self.aspect),
            model,
            self.camera.view(),
        ];
        floats(&matrices, &[(-self.camera.position).extend(0.0)])
    }

    fn light(&self) -> Vec<f32> {
        let far = 15.0;
        let lamp = |x: f32, z: f32| Vec4::new(x * far, -far / 2.0, z * far, 1.0);
        let lamps = [
            lamp(-1.0, -1.0),
            lamp(-1.0, 1.0),
            lamp(1.0, 1.0),
            lamp(1.0, -1.0),
            Vec4::new(self.exposure, 2.2, 0.0, 0.0),
        ];
        floats(&[], &lamps)
    }
}

impl Sample for PbrTexture {
    fn settings(&mut self, rows: &mut Rows) {
        rows.number("Exposure", &mut self.exposure, [0.5, 12.0], 0.5);
        rows.switch("Skybox", &mut self.show_sky);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.show_sky ^= input.pressed(button::CROSS);
        if input.pressed(button::TRIANGLE) {
            self.exposure = (self.exposure + 0.5).min(12.0);
        }
        if input.pressed(button::SQUARE) {
            self.exposure = (self.exposure - 0.5).max(0.5);
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
            self.exposure = EXPOSURE;
        }
        self.camera.step(input, seconds);
    }

    fn background(&self) -> [f32; 4] {
        [0.1, 0.1, 0.1, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let uniforms = &self.uniforms[slot];
        let model = Mat4::from_rotation_y(-FRAC_PI_2);
        // The sky turns with the camera and never comes closer.
        let turn = Mat4::from_mat3(Mat3::from_mat4(self.camera.view()));
        // The GPU finished the last frame of this slot, and everything matches
        // the layouts.
        unsafe {
            (uniforms.scene).write(0, gpu::bytes(&self.place(model)))?;
            uniforms.sky.write(0, gpu::bytes(&self.place(turn)))?;
            uniforms.light.write(0, gpu::bytes(&self.light()))?;
            if self.show_sky {
                frame.bind_pipeline(&self.draw_sky, &[]);
                draw::bind(frame, &self.sky_layout, 0, &uniforms.sky_set);
                self.around.draw(frame, 1);
            }
            frame.bind_pipeline(&self.draw_object, &[]);
            draw::bind(frame, &self.scene_layout, 0, &uniforms.scene_set);
            self.object.draw(frame, 1);
        }
        Ok(())
    }
}
