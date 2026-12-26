// SPDX-License-Identifier: GPL-3.0-or-later
//! Sharp shadows near the camera and long ones far away, in one picture.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    cascades::{self, MOST, Maps},
    draw::{self, Field, Look, Mesh},
    gpu::{self, Shape, shader},
    input::{Input, button},
    metrics::Pass,
    model::{Model, floats},
    random::Random,
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use core::f32::consts::TAU;
use glam::{Mat4, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "shadowmappingcascade",
    group: Group::Graphics,
    title: "Cascaded shadows",
    about: "Four shadow maps, small near the camera and large far away",
    needs: |_| true,
    whole_pad: false,
    frames: 180,
    controls: "left stick turns, right stick zooms, Cross turns the shadows on and off, Square \
               changes how many maps there are, Triangle colors them, left and right change their \
               resolution, Circle resets the camera",
    create,
};

/// Two smaller maps, one image for each map, and the colors of the maps.
pub const VARIANTS: &[&str] = &["low", "separate", "colors"];

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 1.4, -9.0),
    rotation: Vec3::new(-9.0, 8.0, 0.0),
    angle: 55.0,
    near: 0.5,
    far: 220.0,
    flip: true,
    ..Camera::ORBIT
};
const BACKGROUND: [f32; 4] = [0.62, 0.72, 0.84, 1.0];
/// To the light, whose shadows reach this far from the camera.
const LIGHT: Vec3 = Vec3::new(0.62, 0.55, 0.36);
const FAR: f32 = 90.0;
/// Things before a slice that still shadow it.
const REACH: f32 = 60.0;
/// Pixels along a side, and maps.
const SIZES: [(u32, usize); 2] = [(2048, 4), (1024, 2)];
/// Six matrices, five vectors and four numbers.
const UNIFORM: usize = (6 * 16 + 5 * 4 + 4) * 4;

/// Columns along a path, with plants at both sides.
fn garden(context: &Context<'_>) -> Result<Model> {
    let mut model = Model::empty();
    // What is not a plant has a number below zero in place of its tangent.
    let mark = |model: &mut Model, from: usize, kind: f32| {
        for v in &mut model.vertices[from..] {
            v[11] = kind;
        }
        model.vertices.len()
    };
    let ground = Vec3::new(0.0, 0.0, -45.0);
    model.sheet(ground, Vec3::Z * 90.0, Vec3::X * 90.0, Vec3::ONE);
    let from = mark(&mut model, 0, -2.0);
    let stone = Vec3::new(0.78, 0.74, 0.66);
    for row in 0..18 {
        let z = 3.0 - row as f32 * 6.0;
        for x in [-3.2, 3.2] {
            let base = Vec3::new(x, 0.0, z);
            model.column(base, 0.32, 4.2, 28, stone);
            for y in [0.12, 4.32] {
                model.cuboid(
                    base + Vec3::Y * y,
                    Vec3::new(0.48, 0.12, 0.48),
                    stone * 0.92,
                );
            }
        }
        if row % 3 == 0 {
            let beam = Vec3::new(3.9, 0.22, 0.42);
            model.cuboid(Vec3::new(0.0, 4.66, z), beam, stone * 0.96);
        }
    }
    mark(&mut model, from, -1.0);

    let path = "assets/models/ps5/plants.gltf";
    let mut plants = Model::read(context.platform, path)?;
    plants.bake();
    let mut random = Random::new();
    for i in 0..1500 {
        let part = plants.parts[i % plants.parts.len()];
        // Not on the path.
        let side = if random.unit() < 0.5 { -1.0 } else { 1.0 };
        let x = side * (4.4 + 26.0 * random.unit() * random.unit());
        let z = 8.0 - 105.0 * random.unit();
        let place = Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_rotation_y(random.unit() * TAU)
            * Mat4::from_scale(Vec3::splat(0.8 + 0.9 * random.unit()));
        for at in part.first..part.first + part.count {
            // Leaves are small: every corner gets a vertex of its own.
            let mut v = plants.vertices[plants.indices[at as usize] as usize];
            let spot = place.transform_point3(Vec3::new(v[0], v[1], v[2]));
            let normal = place.transform_vector3(Vec3::new(v[3], v[4], v[5]));
            v[..3].copy_from_slice(&spot.to_array());
            v[3..6].copy_from_slice(&normal.normalize_or_zero().to_array());
            v[11] = (i % plants.parts.len()) as f32;
            model.indices.push(model.vertices.len() as u32);
            model.vertices.push(v);
        }
    }
    Ok(model)
}

struct Detail {
    maps: Maps,
    slots: Vec<(Buffer, DescriptorSet)>,
}

struct Cascaded {
    aspect: f32,
    garden: Mesh,
    details: Vec<Detail>,
    layout: PipelineLayout,
    cast: Pipeline,
    lit: Pipeline,
    camera: Camera,
    on: bool,
    count: usize,
    low: bool,
    paint: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let variant = context.variant.get();
    let separate = variant == "separate";
    let path = "assets/textures/ps5/texturearray_plants_rgba.ktx";
    let leaves = gpu::read(context, path, Shape::Array)?;
    let path = "assets/textures/ps5/ground_dry_rgba.ktx";
    let earth = gpu::read(context, path, Shape::Flat)?;
    let linear = vk::Filter::LINEAR;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let edge = gpu::sampler(context, linear, edge, 16.0)?;
    let repeat = gpu::sampler(context, linear, vk::SamplerAddressMode::REPEAT, 16.0)?;
    let compare = Maps::sampler(context)?;

    let picture = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment),
        Slot::new(1, picture, fragment),
        Slot::new(2, picture, fragment),
        Maps::slot(3, separate, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let constants = vk::PushConstantRange::default()
        .stage_flags(vertex)
        .size(64);
    let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
    let details = SIZES.map(|(side, count)| -> Result<_> {
        let maps = Maps::new(context, side, count, separate)?;
        let slots = maps.bind(&compare, |maps| {
            let others = [
                Binding::Texture(&leaves, &edge),
                Binding::Texture(&earth, &repeat),
                maps,
            ];
            draw::uniform_sets(context, UNIFORM, &slots, &others)
        })?;
        Ok(Detail { maps, slots })
    });

    let lit: &[u32] = match separate {
        true => shader!("rust/shadowmappingcascade/lit_separate.frag.spv"),
        false => shader!("rust/shadowmappingcascade/lit.frag.spv"),
    };
    let scene = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/shadowmappingcascade/scene.vert.spv")),
            Stage::new(fragment, lit),
        ],
        fields: &[
            Field::Position,
            Field::Normal,
            Field::Texture,
            Field::Color,
            Field::Tangent,
        ],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let cast = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/shadowmappingcascade/cast.vert.spv")),
            Stage::new(fragment, shader!("rust/shadowmappingcascade/cast.frag.spv")),
        ],
        fields: &[Field::Position, Field::Texture, Field::Tangent],
        // Without it, surfaces would shadow themselves.
        bias: Some([1.25, 1.75]),
        depth: cascades::FORMAT,
        ..Look::DEFAULT
    };
    Ok(Box::new(Cascaded {
        aspect: context.aspect(),
        garden: Mesh::new(context, &garden(context)?)?,
        details: details.into_iter().collect::<Result<_>>()?,
        // The shaders read these fields, this set and this matrix.
        cast: unsafe { cast.build(&layout) }?,
        lit: unsafe { scene.build(&layout) }?,
        layout,
        camera: CAMERA,
        on: true,
        count: MOST,
        low: variant == "low",
        paint: variant == "colors",
    }))
}

impl Cascaded {
    fn detail(&self) -> &Detail {
        &self.details[usize::from(self.low)]
    }

    /// Maps in use.
    fn count(&self) -> usize {
        match self.on {
            true => self.count.min(self.detail().maps.len()),
            false => 0,
        }
    }
}

impl Sample for Cascaded {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Shadows", &mut self.on);
        let counts: Vec<_> = (2..=MOST)
            .map(|count| (count, format!("{count}")))
            .collect();
        let counts: Vec<_> = counts
            .iter()
            .map(|(count, name)| (*count, &**name))
            .collect();
        rows.pick("Maps", &mut self.count, &counts);
        rows.switch("Color the maps", &mut self.paint);
        rows.switch("Half resolution", &mut self.low);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.on ^= input.pressed(button::CROSS);
        self.paint ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::SQUARE) {
            self.count = match self.count {
                2 => MOST,
                more => more - 1,
            };
        }
        if input.pressed(button::LEFT) || input.pressed(button::RIGHT) {
            self.low = input.pressed(button::LEFT);
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
    }

    fn background(&self) -> [f32; 4] {
        BACKGROUND
    }

    fn mode(&self) -> &'static str {
        match (self.on, self.low) {
            (false, _) => "no shadows",
            (_, false) => "2048x2048",
            (_, true) => "1024x1024",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        let names = ["map 1", "map 2", "map 3", "map 4"];
        let names = names.into_iter().take(self.count());
        names.map(|name| self.detail().maps.pass(name)).collect()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (detail, count) = (self.detail(), self.count());
        let (uniform, set) = &detail.slots[slot];
        let light = LIGHT.normalize();
        let side = detail.maps.extent.width;
        let maps = count.max(1);
        let maps = cascades::fit(&self.camera, self.aspect, light, FAR, REACH, side, maps);
        let mut matrices = Vec::from([self.camera.projection(self.aspect), self.camera.view()]);
        matrices.extend(maps.map(|map| map.from_world));
        let vectors = [
            Vec4::from_array(maps.map(|map| map.end)),
            Vec4::from_array(maps.map(|map| map.texel)),
            light.extend(0.0),
            self.camera.eye().extend(1.0),
            BACKGROUND.into(),
        ];
        let mut values = floats(&matrices, &vectors);
        // The shaders read the last ones as integers.
        let flags = [count as u32, self.paint.into(), 0];
        values.push(self.camera.near);
        values.extend(flags.map(f32::from_bits));
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            uniform.write(0, gpu::bytes(&values))?;
            for (at, map) in maps[..count].iter().enumerate() {
                let from_world = map.from_world.to_cols_array().map(f32::to_bits);
                detail.maps.cast(frame, at, |frame| {
                    frame.bind_pipeline(&self.cast, &[]);
                    draw::bind(frame, &self.layout, 0, set);
                    let vertex = vk::ShaderStageFlags::VERTEX;
                    draw::push(frame, &self.layout, vertex, &from_world);
                    self.garden.draw(frame, 1);
                });
                frame.mark();
            }
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            frame.bind_pipeline(&self.lit, &[]);
            draw::bind(frame, &self.layout, 0, &self.detail().slots[slot].1);
            self.garden.draw(frame, 1);
        }
        Ok(())
    }
}
