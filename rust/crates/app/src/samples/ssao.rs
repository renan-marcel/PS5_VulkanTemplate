// SPDX-License-Identifier: GPL-3.0-or-later
//! Corners and contacts get less light from around, from the depth of the
//! picture alone.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Look},
    geometry::{Geometry, Thing},
    gpu::{self, Shape, shader},
    input::{Input, button},
    metrics::Pass,
    model::{Model, floats},
    occlusion::{Occlusion, Settings, lens},
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::{Mat4, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "ssao",
    group: Group::Graphics,
    title: "Ambient occlusion",
    about: "Soft shadows in corners and under things, from the depth of the picture",
    needs: |_| true,
    whole_pad: false,
    frames: 120,
    controls: "left stick turns, right stick zooms, Cross turns the effect on and off, Square \
               changes its quality, Triangle shows it alone, up and down change its reach, left \
               and right its resolution, Circle resets the camera",
    create,
};

/// The effect alone, and with a lower resolution.
pub const VARIANTS: &[&str] = &["alone", "low"];

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 1.0, -5.4),
    rotation: Vec3::new(-14.0, 24.0, 0.0),
    angle: 45.0,
    flip: true,
    ..Camera::ORBIT
};
const BACKGROUND: [f32; 4] = [0.60, 0.66, 0.72, 1.0];
const COUNTS: [u32; 3] = [16, 32, 64];
const RADIUS: f32 = 0.45;
/// Parts of the screen's height: 1080 and 540 lines on a 4K one.
const PARTS: [u32; 2] = [2, 4];
/// Two matrices, four vectors and four numbers.
const UNIFORM: usize = (2 * 16 + 4 * 4 + 4) * 4;

/// A room without files: a floor, a wall, columns and boxes that touch them.
fn room() -> Model {
    let mut model = Model::empty();
    let stone = Vec3::new(0.78, 0.74, 0.68);
    model.sheet(Vec3::ZERO, Vec3::Z * 5.0, Vec3::X * 5.0, stone);
    model.cuboid(
        Vec3::new(0.0, 1.5, -2.6),
        Vec3::new(5.0, 1.5, 0.1),
        Vec3::new(0.70, 0.72, 0.74),
    );
    for x in [-2.7, -0.9, 0.9, 2.7] {
        let base = Vec3::new(x, 0.0, -2.1);
        model.column(base, 0.20, 2.7, 40, stone);
        for y in [0.09, 2.7] {
            let half = Vec3::new(0.29, 0.09, 0.29);
            model.cuboid(base + Vec3::Y * y, half, stone * 0.95);
        }
    }
    // A pedestal for the knight, and things for contacts.
    model.cuboid(
        Vec3::new(0.0, 0.1, 0.0),
        Vec3::new(0.75, 0.1, 0.75),
        Vec3::new(0.62, 0.60, 0.58),
    );
    let red = Vec3::new(0.72, 0.30, 0.22);
    model.cuboid(Vec3::new(1.75, 0.35, 0.35), Vec3::splat(0.35), red);
    let blue = Vec3::new(0.26, 0.44, 0.62);
    model.ball(Vec3::new(-1.55, 0.38, 0.75), 0.38, 48, blue);
    for step in 0..4 {
        let half = Vec3::new(0.45, 0.10 * (4 - step) as f32, 0.15);
        let middle = Vec3::new(-2.1, half.y, -1.35 + step as f32 * 0.3);
        model.cuboid(middle, half, stone * 0.9);
    }
    model.close();
    model
}

struct Quality {
    occlusion: Occlusion,
    set: DescriptorSet,
}

struct Ssao {
    aspect: f32,
    things: [Thing; 2],
    geometry: Geometry,
    qualities: Vec<Quality>,
    slots: Vec<(Buffer, DescriptorSet)>,
    compose_layout: PipelineLayout,
    compose: Pipeline,
    camera: Camera,
    radius: f32,
    count: usize,
    low: bool,
    on: bool,
    alone: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let pictures = |count| {
        let slots: Vec<_> = (0..count)
            .map(|binding| Slot::new(binding, kind, fragment))
            .collect();
        DescriptorLayout::new(device, &slots)
    };
    let uniform = vk::DescriptorType::UNIFORM_BUFFER;
    let scene_slots = DescriptorLayout::new(device, &[Slot::new(0, uniform, vertex | fragment)])?;
    let image_slots = pictures(4)?;
    let geometry = Geometry::new(context, &scene_slots, &[0])?;
    let compose_layout = PipelineLayout::new(device, &[&scene_slots, &image_slots], &[])?;

    let mut model = Model::read(context.platform, "assets/models/armor/armor.gltf")?;
    model.bake();
    model.fit(2.0)?;
    let mut knight = Model::empty();
    knight.join(model, Mat4::from_translation(Vec3::Y * 1.2));

    let texture = |path| gpu::read(context, path, Shape::Flat);
    let maps = (
        &texture("assets/models/armor/colormap_rgba.ktx")?,
        &texture("assets/models/armor/normalmap_rgba.ktx")?,
    );
    let things = [
        geometry.thing(context, &room(), None, 0)?,
        geometry.thing(context, &knight, Some(maps), 0)?,
    ];

    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let qualities = PARTS.map(|part| -> Result<_> {
        let extent = vk::Extent2D {
            width: (context.extent.width / part).max(1),
            height: (context.extent.height / part).max(1),
        };
        let occlusion = Occlusion::new(context, extent, geometry.depth(), geometry.normals())?;
        let all = [
            geometry.colors(),
            geometry.normals(),
            geometry.depth(),
            occlusion.image(),
        ];
        let bindings = all.map(|image| Binding::Texture(image, &exact));
        let set = DescriptorSet::new(&image_slots, &bindings)?;
        Ok(Quality { occlusion, set })
    });

    let compose = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
            Stage::new(fragment, shader!("rust/ssao/compose.frag.spv")),
        ],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let variant = context.variant.get();
    Ok(Box::new(Ssao {
        aspect: context.aspect(),
        things,
        geometry,
        qualities: qualities.into_iter().collect::<Result<_>>()?,
        slots: draw::uniform_sets(context, UNIFORM, &scene_slots, &[])?,
        // The shaders read these sets.
        compose: unsafe { compose.build(&compose_layout) }?,
        compose_layout,
        camera: CAMERA,
        radius: RADIUS,
        count: 1,
        low: variant == "low",
        on: true,
        alone: variant == "alone",
    }))
}

impl Ssao {
    fn quality(&self) -> &Quality {
        &self.qualities[usize::from(self.low)]
    }
}

impl Sample for Ssao {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Dark corners", &mut self.on);
        let counts = COUNTS.map(|count| format!("{count}"));
        rows.choice("Points", &mut self.count, &counts);
        rows.number("Reach", &mut self.radius, [0.1, 1.5], 0.05);
        rows.switch("Show them alone", &mut self.alone);
        rows.switch("Quarter resolution", &mut self.low);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.on ^= input.pressed(button::CROSS);
        self.alone ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::SQUARE) {
            self.count = (self.count + 1) % COUNTS.len();
        }
        if input.pressed(button::LEFT) || input.pressed(button::RIGHT) {
            self.low = input.pressed(button::LEFT);
        }
        for (pressed, factor) in [(button::UP, 1.25), (button::DOWN, 0.8)] {
            if input.pressed(pressed) {
                self.radius = (self.radius * factor).clamp(0.1, 1.5);
            }
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
    }

    fn mode(&self) -> &'static str {
        match (self.on, self.low) {
            (false, _) => "no occlusion",
            (_, false) => "half resolution",
            (_, true) => "quarter resolution",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from([self.geometry.pass()]);
        if self.on {
            passes.extend(self.quality().occlusion.passes());
        }
        passes
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (uniform, set) = &self.slots[slot];
        let (projection, view) = (self.camera.projection(self.aspect), self.camera.view());
        let settings = Settings {
            lens: lens(&projection),
            radius: self.radius,
            count: COUNTS[self.count],
        };
        let seen = |way: Vec3| view.transform_vector3(way.normalize()).extend(0.0);
        let vectors: [Vec4; 4] = [
            settings.lens,
            seen(Vec3::new(0.55, 0.75, 0.60)),
            seen(Vec3::Y),
            BACKGROUND.into(),
        ];
        let mut values = floats(&[projection, view], &vectors);
        // The shader reads the last ones as integers.
        let flags = [self.on, self.alone, false].map(u32::from);
        values.push(self.radius);
        values.extend(flags.map(f32::from_bits));
        // The GPU finished the last frame of this slot, and everything matches
        // the layouts.
        unsafe {
            uniform.write(0, gpu::bytes(&values))?;
            self.geometry.run(frame, set, &self.things);
            if self.on {
                self.quality().occlusion.run(frame, &settings);
            }
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            frame.bind_pipeline(&self.compose, &[]);
            draw::bind(frame, &self.compose_layout, 0, &self.slots[slot].1);
            draw::bind(frame, &self.compose_layout, 1, &self.quality().set);
            draw::cover(frame);
        }
        Ok(())
    }
}
