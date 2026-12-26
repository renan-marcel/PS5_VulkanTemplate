// SPDX-License-Identifier: GPL-3.0-or-later
//! Dust in a hall catches the light of its windows.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    cascades::{self, Maps},
    draw::{self, Look, Target},
    geometry::{FIELDS, Geometry, Thing},
    gpu::{self, Shape, shader},
    input::{Input, button},
    metrics::Pass,
    mirror::extent,
    model::{Model, floats},
    occlusion::lens,
    run::WAIT_NS,
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::{Mat4, Vec2, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Role,
    Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "volumetriclighting",
    group: Group::Graphics,
    title: "Light in the air",
    about: "Dust in a hall shows the light of the windows and the shadows of the columns",
    needs: |_| true,
    whole_pad: false,
    frames: 120,
    controls: "left stick walks and turns, right stick moves the sun, Cross turns the dust on and \
               off, Square changes how much there is, Triangle shows its light alone, left and \
               right change the steps of each ray, up and down its resolution, Circle resets \
               camera and sun",
    create,
};

/// Its light alone, no dust in two ways, few and many steps, and the lower
/// resolution.
pub const VARIANTS: &[&str] = &["alone", "clear", "off", "few", "many", "low"];

const CAMERA: Camera = Camera {
    // The opposite of where it is, except for its height.
    position: Vec3::new(1.5, 1.7, -8.8),
    rotation: Vec3::new(5.0, 10.0, 0.0),
    angle: 60.0,
    near: 0.1,
    far: 120.0,
    flip: true,
    walk: Some(3.0),
};
/// Degrees over the horizon, and around.
const SUN: [f32; 2] = [38.0, -38.0];
/// The hall: half of its width, its height, and its two ends.
const HALF: f32 = 4.5;
const HIGH: f32 = 6.5;
const ENDS: [f32; 2] = [-26.0, 10.0];
/// Light that a meter catches.
const DENSITIES: [f32; 4] = [0.0, 0.018, 0.04, 0.09];
const STEPS: [u32; 4] = [8, 16, 32, 64];
const REACH: f32 = 45.0;
const SIDE: u32 = 2048;
/// The shadow map covers a ball around the hall.
const MIDDLE: Vec3 = Vec3::new(0.0, 3.0, -8.0);
const RADIUS: f32 = 20.0;
const AIR: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
/// Three matrices, three vectors, six numbers and padding.
const UNIFORM: usize = (3 * 16 + 3 * 4 + 8) * 4;

/// Walls, roof and columns. The sun comes through the wall at the right.
fn hall() -> Model {
    let mut model = Model::empty();
    let stone = Vec3::new(0.70, 0.64, 0.55);
    let (long, middle) = ((ENDS[1] - ENDS[0]) / 2.0, (ENDS[1] + ENDS[0]) / 2.0);
    let mut part = |x: f32, y: f32, z: f32, half: [f32; 3], color: Vec3| {
        model.cuboid(Vec3::new(x, y, z), half.into(), color);
    };
    let wide = HALF + 0.5;
    part(0.0, -0.25, middle, [wide, 0.25, long], stone * 0.8);
    part(0.0, HIGH + 0.25, middle, [wide, 0.25, long], stone * 0.7);
    part(
        -HALF - 0.25,
        HIGH / 2.0,
        middle,
        [0.25, HIGH / 2.0, long],
        stone,
    );
    for end in ENDS {
        part(0.0, HIGH / 2.0, end, [wide, HIGH / 2.0, 0.25], stone * 0.9);
    }
    // Under and over the windows, and between them.
    part(HALF + 0.25, 0.6, middle, [0.25, 0.6, long], stone);
    part(HALF + 0.25, 6.0, middle, [0.25, 0.5, long], stone);
    for at in 0..9 {
        let z = ENDS[1] - 0.95 - at as f32 * 4.0;
        part(HALF + 0.25, HIGH / 2.0, z, [0.25, HIGH / 2.0, 0.85], stone);
        // Two bars in each window.
        for bar in [0.85 + 0.77, 0.85 + 1.53] {
            part(
                HALF + 0.25,
                HIGH / 2.0,
                z - bar,
                [0.06, HIGH / 2.0, 0.05],
                stone * 0.4,
            );
        }
    }
    for at in 0..8 {
        let z = ENDS[1] - 4.1 - at as f32 * 4.0;
        for x in [-2.6, 2.6] {
            let base = Vec3::new(x, 0.0, z);
            model.column(base, 0.27, HIGH, 32, stone * 1.1);
            for y in [0.12, HIGH - 0.15] {
                let half = Vec3::new(0.42, 0.14, 0.42);
                model.cuboid(base + Vec3::Y * y, half, stone * 0.95);
            }
        }
        let beam = Vec3::new(HALF, 0.2, 0.22);
        model.cuboid(Vec3::new(0.0, HIGH - 0.2, z), beam, stone * 0.6);
    }
    let base = Vec3::new(0.7, 0.2, 0.7);
    model.cuboid(Vec3::new(-0.5, 0.2, 0.9), base, stone * 0.7);
    let wood = Vec3::new(0.42, 0.26, 0.15);
    for (x, y, z, half) in [
        (-3.6, 0.45, -1.4, 0.45),
        (-3.5, 0.35, -2.4, 0.35),
        (-3.65, 1.15, -1.5, 0.25),
        (3.7, 0.40, -5.2, 0.40),
    ] {
        model.cuboid(Vec3::new(x, y, z), Vec3::splat(half), wood);
    }
    model.close();
    model
}

struct Quality {
    air: Target,
    soft: Target,
    soften: DescriptorSet,
    compose: DescriptorSet,
}

struct Volumetric {
    aspect: f32,
    things: [Thing; 2],
    geometry: Geometry,
    maps: Maps,
    qualities: Vec<Quality>,
    slots: Vec<(Buffer, DescriptorSet)>,
    depth_set: DescriptorSet,
    /// For the shadow map, the rays, the average, and the whole picture.
    layouts: [PipelineLayout; 4],
    pipelines: [Pipeline; 4],
    camera: Camera,
    sun: [f32; 2],
    on: bool,
    alone: bool,
    low: bool,
    density: usize,
    steps: usize,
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
    let scene_slots = [
        Slot::new(0, uniform, vertex | fragment),
        Maps::slot(1, false, fragment),
    ];
    let scene_slots = DescriptorLayout::new(device, &scene_slots)?;
    let (one, two, four) = (pictures(1)?, pictures(2)?, pictures(4)?);
    let geometry = Geometry::new(context, &scene_slots, &[0])?;

    let mut knight = Model::read(context.platform, "assets/models/armor/armor.gltf")?;
    knight.bake();
    knight.fit(2.2)?;
    let place = Mat4::from_translation(Vec3::new(-0.5, 1.5, 0.9));
    knight.parts.iter_mut().for_each(|part| part.place = place);
    knight.bake();
    let texture = |path| gpu::read(context, path, Shape::Flat);
    let maps = (
        &texture("assets/models/armor/colormap_rgba.ktx")?,
        &texture("assets/models/armor/normalmap_rgba.ktx")?,
    );
    let things = [
        geometry.thing(context, &hall(), None, 0)?,
        geometry.thing(context, &knight, Some(maps), 0)?,
    ];

    let maps = Maps::new(context, SIDE, 1, false)?;
    let compare = Maps::sampler(context)?;
    let slots = maps.bind(&compare, |maps| {
        draw::uniform_sets(context, UNIFORM, &scene_slots, &[maps])
    })?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let depth = Binding::Texture(geometry.depth(), &exact);
    let qualities = [540, 270].map(|height| -> Result<_> {
        let extent = extent(context, height);
        let target = || Target::sized(device, extent, &[AIR], None);
        let (air, soft) = (target()?, target()?);
        let from = [depth, Binding::Texture(&air.colors[0], &exact)];
        let all = [
            Binding::Texture(geometry.colors(), &exact),
            Binding::Texture(geometry.normals(), &exact),
            depth,
            Binding::Texture(&soft.colors[0], &exact),
        ];
        Ok(Quality {
            soften: DescriptorSet::new(&two, &from)?,
            compose: DescriptorSet::new(&four, &all)?,
            air,
            soft,
        })
    });
    let qualities = qualities.into_iter().collect::<Result<Vec<_>>>()?;
    // Without dust nothing fills them, but the last pass knows them.
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            for quality in &qualities {
                let image = &quality.soft.colors[0];
                image.change(api, commands, Role::NEW, Role::FRAGMENT_TEXTURE);
            }
        })
    }?;
    let depth_set = DescriptorSet::new(&one, &[depth])?;

    let layout = |other| PipelineLayout::new(device, &[&scene_slots, other], &[]);
    let layouts = [
        layout(&geometry.skins)?,
        layout(&one)?,
        layout(&two)?,
        layout(&four)?,
    ];
    let cast = Look {
        shaders: &[Stage::new(
            vertex,
            shader!("rust/volumetriclighting/cast.vert.spv"),
        )],
        fields: FIELDS,
        // Without it, surfaces would shadow themselves.
        bias: Some([1.25, 1.75]),
        depth: cascades::FORMAT,
        ..Look::DEFAULT
    };
    let cover = |layout, code, color, depth| {
        let look = Look {
            shaders: &[
                Stage::new(vertex, shader!("rust/ssao/cover.vert.spv")),
                Stage::new(fragment, code),
            ],
            colors: &[color],
            depth,
            ..Look::DEFAULT
        };
        // The shaders read these sets.
        unsafe { look.build(layout) }
    };
    let none = vk::Format::UNDEFINED;
    let air = shader!("rust/volumetriclighting/air.frag.spv");
    let soften = shader!("rust/volumetriclighting/soften.frag.spv");
    let compose = shader!("rust/volumetriclighting/compose.frag.spv");
    let pipelines = [
        unsafe { cast.build(&layouts[0]) }?,
        cover(&layouts[1], air, AIR, none)?,
        cover(&layouts[2], soften, AIR, none)?,
        cover(&layouts[3], compose, context.color, context.depth)?,
    ];
    let variant = context.variant.get();
    let sample = Volumetric {
        aspect: context.aspect(),
        things,
        geometry,
        maps,
        qualities,
        slots,
        depth_set,
        layouts,
        pipelines,
        camera: CAMERA,
        sun: SUN,
        on: variant != "off",
        alone: variant == "alone",
        low: variant == "low",
        density: if variant == "clear" { 0 } else { 2 },
        steps: match variant {
            "few" => 0,
            "many" => 3,
            _ => 1,
        },
    };
    Ok(Box::new(sample))
}

impl Volumetric {
    fn quality(&self) -> &Quality {
        &self.qualities[usize::from(self.low)]
    }

    fn uniform(&self) -> Vec<f32> {
        let (projection, view) = (self.camera.projection(self.aspect), self.camera.view());
        let [up, around] = self.sun.map(|angle| Vec2::from_angle(angle.to_radians()));
        let light = Vec3::new(up.x * around.x, up.y, up.x * around.y);
        let eye = MIDDLE + light * RADIUS * 2.0;
        let map = Mat4::orthographic_rh(-RADIUS, RADIUS, -RADIUS, RADIUS, RADIUS, RADIUS * 3.0)
            * Mat4::look_at_rh(eye, MIDDLE, Vec3::Y);
        let vectors = [
            lens(&projection),
            self.camera.eye().extend(1.0),
            light.extend(0.0),
        ];
        let mut values = floats(&[projection, view, map], &vectors);
        let texel = 2.0 * RADIUS / SIDE as f32;
        values.extend([DENSITIES[self.density], REACH, texel]);
        // The shaders read these as integers.
        let flags = [STEPS[self.steps], self.on.into(), self.alone.into(), 0, 0];
        values.extend(flags.map(f32::from_bits));
        values
    }
}

impl Sample for Volumetric {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Dust", &mut self.on);
        let names = ["none", "a little", "normal", "much"];
        rows.choice("How much", &mut self.density, &names);
        rows.switch("Show its light alone", &mut self.alone);
        let steps = STEPS.map(|count| format!("{count}"));
        rows.choice("Steps", &mut self.steps, &steps);
        rows.switch("Quarter resolution", &mut self.low);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.on ^= input.pressed(button::CROSS);
        self.alone ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::SQUARE) {
            self.density = (self.density + 1) % DENSITIES.len();
        }
        if input.pressed(button::RIGHT) {
            self.steps = (self.steps + 1).min(STEPS.len() - 1);
        }
        if input.pressed(button::LEFT) {
            self.steps = self.steps.saturating_sub(1);
        }
        if input.pressed(button::UP) || input.pressed(button::DOWN) {
            self.low = input.pressed(button::DOWN);
        }
        let mut walk = *input;
        (walk.left, walk.right) = ([0.0, input.left[1]], [input.left[0], 0.0]);
        self.camera.step(&walk, seconds);
        let [up, around] = &mut self.sun;
        *up = (*up - input.right[1] * 25.0 * seconds).clamp(12.0, 70.0);
        *around = (*around + input.right[0] * 25.0 * seconds).clamp(-60.0, 60.0);
        if input.pressed(button::CIRCLE) {
            (self.camera, self.sun) = (CAMERA, SUN);
        }
        // Stay in the hall.
        let place = &mut self.camera.position;
        place.x = place.x.clamp(-HALF + 0.4, HALF - 0.4);
        place.y = CAMERA.position.y;
        place.z = place.z.clamp(-ENDS[1] + 0.6, -ENDS[0] - 0.6);
    }

    fn mode(&self) -> &'static str {
        match (self.on, self.low) {
            (false, _) => "no dust",
            (true, false) => "dust",
            (true, true) => "dust, low",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from([self.geometry.pass(), self.maps.pass("shadow map")]);
        if self.on {
            let quality = self.quality();
            passes.extend([quality.air.pass("rays"), quality.soft.pass("soften")]);
        }
        passes
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (uniform, set) = &self.slots[slot];
        let quality = self.quality();
        // The GPU finished the last frame of this slot, and everything matches
        // the layouts.
        unsafe {
            uniform.write(0, gpu::bytes(&self.uniform()))?;
            self.geometry.run(frame, set, &self.things);
            self.maps.cast(frame, 0, |frame| {
                frame.bind_pipeline(&self.pipelines[0], &[]);
                draw::bind(frame, &self.layouts[0], 0, set);
                for thing in &self.things {
                    thing.draw(frame, &self.layouts[0]);
                }
            });
            frame.mark();
            if self.on {
                let passes = [
                    (&quality.air, &self.depth_set),
                    (&quality.soft, &quality.soften),
                ];
                for (at, (target, images)) in (1..).zip(passes) {
                    target.begin(frame);
                    frame.bind_pipeline(&self.pipelines[at], &[]);
                    draw::bind(frame, &self.layouts[at], 0, set);
                    draw::bind(frame, &self.layouts[at], 1, images);
                    draw::cover(frame);
                    target.end(frame);
                    frame.mark();
                }
            }
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            frame.bind_pipeline(&self.pipelines[3], &[]);
            draw::bind(frame, &self.layouts[3], 0, &self.slots[slot].1);
            draw::bind(frame, &self.layouts[3], 1, &self.quality().compose);
            draw::cover(frame);
        }
        Ok(())
    }
}
