// SPDX-License-Identifier: GPL-3.0-or-later
//! A lake that mirrors the world and bends what is under water.
use super::{
    Entry, Group,
    computecullandlod::{noise, rock},
};
use crate::{
    Context, Platform, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh, Target},
    gpu::{self, shader},
    input::{Input, button},
    metrics::Pass,
    mirror::{self, HEIGHTS, Mirror},
    model::{Model, floats},
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use core::f32::consts::TAU;
use glam::{Mat4, Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "water",
    group: Group::Graphics,
    title: "Water",
    about: "A lake with waves, reflections, refraction and foam",
    needs: |_| true,
    whole_pad: false,
    frames: 180,
    controls: "left stick turns, right stick zooms, Cross throws a ball, Square changes the \
               waves, Triangle shows the pictures that the water uses, left and right change \
               their resolution, Circle resets the camera",
    create,
};

/// Low resolution, high waves, the pictures that the water uses, and two pairs
/// for checks: only the reflection of still water and the same world drawn upside
/// down, and only what is under still water and the same without water.
pub const VARIANTS: &[&str] = &["low", "rough", "parts", "mirror", "turned", "under", "dry"];

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.7, -12.5),
    rotation: Vec3::new(-11.0, 12.0, 0.0),
    angle: 50.0,
    near: 0.2,
    far: 200.0,
    flip: true,
    ..Camera::ORBIT
};
const BACKGROUND: [f32; 4] = [0.70, 0.74, 0.80, 1.0];
/// To the light.
const LIGHT: Vec3 = Vec3::new(-0.62, 0.52, -0.59);
const DEPTH: vk::Format = vk::Format::D32_SFLOAT;
/// Half of the land and of the water in meters. The land covers the rest.
const LAND: f32 = 44.0;
const LAKE: f32 = 18.0;
const STRENGTHS: [f32; 3] = [0.35, 1.0, 2.2];
/// Five matrices, eight vectors, and eight numbers with padding.
const UNIFORM: usize = (5 * 16 + 7 * 4 + 8) * 4;

/// Every ball needs this long to the water.
const FALL: f32 = 1.0;
const GRAVITY: f32 = 9.81;
const RADIUS: f32 = 0.22;
/// Where the balls fall, one after the other.
const PLACES: [Vec2; 5] = [
    Vec2::new(0.6, 3.2),
    Vec2::new(-2.4, 1.6),
    Vec2::new(3.0, 0.4),
    Vec2::new(-0.8, -2.2),
    Vec2::new(1.6, 5.0),
];
/// Seconds that the controller shakes after an impact.
const SHAKE: f32 = 0.16;

/// How high the land is.
fn height(at: Vec2) -> f32 {
    let step = |from: f32, to: f32, x: f32| {
        let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let noise = |scale: f32, start: f32| {
        let at = at * scale + start;
        noise(Vec3::new(at.x, 0.0, at.y))
    };
    let away = at.length() + (noise(0.16, 30.0) - 0.5) * 6.0;
    let hills = step(16.0, 36.0, away) * (1.5 + 9.0 * noise(0.09, 60.0));
    -1.9 + 2.5 * step(6.0, 14.5, away) + hills + (noise(0.8, 90.0) - 0.5) * 0.25
}

fn land(at: Vec2) -> (f32, Vec3) {
    let height = height(at);
    let sand = Vec3::new(0.66, 0.58, 0.42);
    let grass = Vec3::new(0.25, 0.36, 0.15);
    let stone = Vec3::new(0.44, 0.42, 0.40);
    let part = |from: f32, to: f32| ((height - from) / (to - from)).clamp(0.0, 1.0);
    let color = sand.lerp(grass, part(0.45, 0.95));
    (height, color.lerp(stone, part(3.5, 7.0)))
}

/// Everything that does not move: land, ruins and rocks.
fn world() -> Model {
    let mut model = Model::empty();
    model.field(LAND, 220, land);
    let marble = Vec3::new(0.80, 0.76, 0.68);
    for at in 0..9 {
        let turn = Vec2::from_angle((at as f32 + 0.35) / 9.0 * TAU) * 4.6;
        let base = Vec3::new(turn.x, height(turn) - 0.2, turn.y - 1.5);
        // Some are broken, and one only shows its top.
        let top = [2.3, 2.3, 0.9, 2.3, 0.12, 2.3, 1.5, 0.5, 2.3][at];
        model.column(base, 0.27, top - base.y, 32, marble);
        if top > 2.0 {
            let top = Vec3::new(base.x, top + 0.1, base.z);
            model.cuboid(top, Vec3::new(0.40, 0.10, 0.40), marble * 0.92);
        }
    }
    model.close();
    let rocks = [
        [-6.2, 3.4, 1.10],
        [-5.0, 4.6, 0.55],
        [5.6, 3.9, 0.85],
        [2.2, 6.4, 0.42],
        [7.6, -3.0, 1.40],
        [-7.4, -4.4, 1.60],
        [0.4, -8.6, 1.10],
        [-2.6, 0.2, 0.62],
    ];
    for (at, [x, z, size]) in rocks.into_iter().enumerate() {
        let base = height(Vec2::new(x, z)).max(-size * 0.45);
        let place = Mat4::from_translation(Vec3::new(x, base + size * 0.2, z))
            * Mat4::from_rotation_y(at as f32 * 2.4)
            * Mat4::from_scale(Vec3::splat(size));
        // The second level of detail is enough here.
        let mut stone = rock();
        let part = stone.parts[1];
        stone.indices = stone.indices[part.first as usize..][..part.count as usize].into();
        stone.parts.clear();
        stone.close();
        for vertex in &mut stone.vertices {
            vertex[8..11].copy_from_slice(&[0.42, 0.40, 0.38]);
        }
        model.join(stone, place);
    }
    model
}

struct Pictures {
    mirror: Mirror,
    under: Target,
    set: DescriptorSet,
}

/// Which of the scene a pipeline draws: things or the sky, from which side, and
/// into what.
struct Set {
    things: Pipeline,
    sky: Pipeline,
}

struct Water {
    aspect: f32,
    size: Vec2,
    world: Mesh,
    saucer: Mesh,
    ball: Mesh,
    lake: Mesh,
    pictures: Vec<Pictures>,
    slots: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    /// For the mirror, for what is under water, and for the screen.
    sets: [Set; 3],
    /// The world upside down on the screen, for a check.
    extra: Option<Set>,
    water: Pipeline,
    inset: Pipeline,
    camera: Camera,
    time: f32,
    strength: usize,
    /// Without waves, for checks.
    still: bool,
    low: bool,
    show: bool,
    only: u32,
    /// Whether to leave the water out.
    dry: bool,
    /// Where the last ball started and will fall, and when.
    thrown: Option<(Vec3, Vec2, f32)>,
    count: usize,
    impacts: [Vec4; 4],
    shake: f32,
    shaking: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let both = vertex | fragment;
    let scene_slots = [Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, both)];
    let scene_slots = DescriptorLayout::new(device, &scene_slots)?;
    let picture_slots = [0, 1, 2].map(|binding| Slot::new(binding, kind, fragment));
    let picture_slots = DescriptorLayout::new(device, &picture_slots)?;
    let constants = vk::PushConstantRange::default()
        .stage_flags(vertex)
        .size(64);
    let layout = PipelineLayout::new(device, &[&scene_slots, &picture_slots], &[constants])?;

    let mut saucer = Model::empty();
    saucer.saucer();
    saucer.close();
    let mut ball = Model::empty();
    ball.ball(Vec3::ZERO, RADIUS, 40, Vec3::new(0.86, 0.22, 0.12));
    let mut lake = Model::empty();
    lake.field(LAKE, 320, |_| (0.0, Vec3::ONE));

    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
    let sharp = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let variant = context.variant.get();
    let only = match variant {
        "mirror" => 1,
        "under" => 2,
        _ => 0,
    };
    let still = only > 0 || ["turned", "dry"].contains(&variant);
    let pictures = HEIGHTS.map(|height| -> Result<_> {
        // Checks need every pixel.
        let height = if still { u32::MAX } else { height };
        let mirror = Mirror::new(context, height)?;
        let extent = mirror::extent(context, height);
        let under = Target::with_depth(device, extent, &[mirror::FORMAT], DEPTH)?;
        let depth = under.depth.as_ref().expect("made with a depth");
        let bindings = [
            Binding::Texture(mirror.picture(), &smooth),
            Binding::Texture(&under.colors[0], &smooth),
            Binding::Texture(depth, &sharp),
        ];
        let set = DescriptorSet::new(&picture_slots, &bindings)?;
        Ok(Pictures { mirror, under, set })
    });

    let set = |mirrored: bool, dry: bool, color, depth| -> Result<Set> {
        let constants = [mirrored.into(), dry.into()];
        let stage = |stage, code, count: usize| Stage {
            constants: &constants[..count],
            ..Stage::new(stage, code)
        };
        let things = Look {
            shaders: &[
                stage(vertex, shader!("rust/water/things.vert.spv"), 1),
                stage(fragment, shader!("rust/water/things.frag.spv"), 2),
            ],
            fields: &[Field::Position, Field::Normal, Field::Color],
            // A mirrored triangle turns the other way.
            cull: match mirrored {
                true => vk::CullModeFlags::FRONT,
                false => vk::CullModeFlags::BACK,
            },
            colors: &[color],
            depth,
            ..Look::DEFAULT
        };
        let sky = Look {
            shaders: &[
                stage(vertex, shader!("rust/water/sky.vert.spv"), 1),
                Stage::new(fragment, shader!("rust/water/sky.frag.spv")),
            ],
            fields: &[],
            cull: vk::CullModeFlags::NONE,
            hides: false,
            ..things
        };
        // The shaders read these fields, both sets and this constant.
        let (things, sky) = unsafe { (things.build(&layout)?, sky.build(&layout)?) };
        Ok(Set { things, sky })
    };
    let water = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/water/water.vert.spv")),
            Stage::new(fragment, shader!("rust/water/water.frag.spv")),
        ],
        fields: &[Field::Position],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let inset = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/water/inset.vert.spv")),
            Stage::new(fragment, shader!("rust/water/inset.frag.spv")),
        ],
        fields: &[],
        ..water
    };
    let sets = [
        set(true, false, mirror::FORMAT, context.depth)?,
        set(false, false, mirror::FORMAT, DEPTH)?,
        set(false, variant == "turned", context.color, context.depth)?,
    ];
    let extra = match variant {
        "turned" => Some(set(true, false, context.color, context.depth)?),
        _ => None,
    };
    let size = context.extent;
    let mut sample = Water {
        aspect: context.aspect(),
        size: Vec2::new(size.width as f32, size.height as f32),
        world: Mesh::new(context, &world())?,
        saucer: Mesh::new(context, &saucer)?,
        ball: Mesh::new(context, &ball)?,
        lake: Mesh::new(context, &lake)?,
        pictures: pictures.into_iter().collect::<Result<_>>()?,
        slots: draw::uniform_sets(context, UNIFORM, &scene_slots, &[])?,
        sets,
        extra,
        water: unsafe { water.build(&layout) }?,
        inset: unsafe { inset.build(&layout) }?,
        layout,
        camera: CAMERA,
        time: 0.0,
        strength: if variant == "rough" { 2 } else { 1 },
        still,
        low: variant == "low",
        show: variant == "parts",
        only,
        dry: ["turned", "dry"].contains(&variant),
        thrown: None,
        count: 0,
        impacts: [Vec4::ZERO; 4],
        shake: 0.0,
        shaking: false,
    };
    sample.throw();
    Ok(Box::new(sample))
}

impl Water {
    fn throw(&mut self) {
        let from = self.camera.eye() + Vec3::new(0.4, -0.5, 0.0);
        let to = PLACES[self.count % PLACES.len()];
        self.thrown = Some((from, to, self.time));
        self.count += 1;
    }

    /// Where the ball is. It sinks after it fell.
    fn ball(&self) -> Option<Vec3> {
        let (from, to, start) = self.thrown?;
        let age = self.time - start;
        let end = Vec3::new(to.x, 0.0, to.y);
        if age >= FALL {
            let bottom = height(to) + RADIUS;
            return Some(end + Vec3::Y * (-0.7 * (age - FALL)).max(bottom));
        }
        let speed = (end - from) / FALL + Vec3::Y * (0.5 * GRAVITY * FALL);
        Some(from + speed * age - Vec3::Y * (0.5 * GRAVITY * age * age))
    }

    fn saucer(&self) -> Mat4 {
        let turn = Vec2::from_angle(self.time * 0.35 + 0.9);
        let place = Vec3::new(turn.y * 2.4 - 0.4, 2.0 + 0.12 * turn.x, turn.x * 1.6 - 1.5);
        Mat4::from_translation(place)
            * Mat4::from_rotation_x(0.10)
            * Mat4::from_rotation_y(self.time * 1.3)
    }

    /// Draw everything except the water.
    ///
    /// # Safety
    /// The pipelines must match the open pass, and the scene's set must be bound.
    unsafe fn all(&self, frame: &mut Recording, set: &Set) {
        let vertex = vk::ShaderStageFlags::VERTEX;
        let words = |place: Mat4| place.to_cols_array().map(f32::to_bits);
        unsafe {
            frame.bind_pipeline(&set.things, &[]);
            draw::push(frame, &self.layout, vertex, &words(Mat4::IDENTITY));
            self.world.draw(frame, 1);
            draw::push(frame, &self.layout, vertex, &words(self.saucer()));
            self.saucer.draw(frame, 1);
            if let Some(ball) = self.ball() {
                let place = Mat4::from_translation(ball);
                draw::push(frame, &self.layout, vertex, &words(place));
                self.ball.draw(frame, 1);
            }
            frame.bind_pipeline(&set.sky, &[]);
            draw::cover(frame);
        }
    }

    fn uniform(&self) -> Vec<f32> {
        let (projection, view) = (self.camera.projection(self.aspect), self.camera.view());
        let mirrored = mirror::under(view);
        let matrices = [
            projection,
            view,
            mirrored,
            (projection * view).inverse(),
            (projection * mirrored).inverse(),
        ];
        let lens = Vec4::new(
            projection.x_axis.x,
            projection.y_axis.y,
            projection.z_axis.z,
            projection.w_axis.z,
        );
        let mut vectors = Vec::from([
            self.camera.eye().extend(1.0),
            LIGHT.normalize().extend(0.0),
            lens,
        ]);
        vectors.extend(self.impacts);
        let mut values = floats(&matrices, &vectors);
        let strength = if self.still {
            0.0
        } else {
            STRENGTHS[self.strength]
        };
        values.extend([self.size.x, self.size.y, self.time, strength]);
        // The shaders read it as an integer.
        values.extend([f32::from_bits(self.only), 0.0, 0.0, 0.0]);
        values
    }

    fn pictures(&self) -> &Pictures {
        &self.pictures[usize::from(self.low)]
    }
}

impl Sample for Water {
    fn settings(&mut self, rows: &mut Rows) {
        if rows.action("Throw a ball") {
            self.throw();
        }
        let names = ["calm", "normal", "rough"];
        rows.choice("Waves", &mut self.strength, &names);
        rows.switch("Show its pictures", &mut self.show);
        rows.switch("Half resolution", &mut self.low);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.show ^= input.pressed(button::TRIANGLE);
        self.low = match self.low {
            true => !input.pressed(button::LEFT),
            false => input.pressed(button::RIGHT),
        };
        if input.pressed(button::SQUARE) {
            self.strength = (self.strength + 1) % STRENGTHS.len();
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        // Under water nothing would be right.
        self.camera.rotation.x = self.camera.rotation.x.clamp(-85.0, -4.0);
        if input.pressed(button::CROSS) {
            self.throw();
        }
        let before = self.time;
        self.time += seconds;
        self.shake -= seconds;
        if let Some((_, to, start)) = self.thrown {
            // Two times that should be equal may differ in their last bits.
            let end = start + FALL - 1e-3;
            if before < end && self.time >= end && !self.still {
                self.impacts.rotate_right(1);
                self.impacts[0] = Vec4::new(to.x, to.y, self.time, 1.0);
                self.shake = SHAKE;
            }
        }
    }

    fn act(&mut self, platform: &dyn Platform) {
        let shaking = self.shake > 0.0;
        if shaking != self.shaking {
            self.shaking = shaking;
            platform.vibrate(if shaking { [150, 90] } else { [0, 0] });
        }
    }

    fn background(&self) -> [f32; 4] {
        BACKGROUND
    }

    fn mode(&self) -> &'static str {
        match (self.dry, self.low) {
            (true, _) => "no water",
            (_, false) => "full pictures",
            (_, true) => "low pictures",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        if self.dry {
            return Vec::new();
        }
        let pictures = self.pictures();
        [
            pictures.mirror.pass("reflection"),
            pictures.under.pass("refraction"),
        ]
        .into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (uniform, set) = &self.slots[slot];
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            uniform.write(0, gpu::bytes(&self.uniform()))?;
            if self.dry {
                return Ok(());
            }
            let pictures = self.pictures();
            pictures.mirror.cast(frame, BACKGROUND, |frame| {
                draw::bind(frame, &self.layout, 0, set);
                self.all(frame, &self.sets[0]);
            });
            frame.mark();
            pictures.under.begin_over(frame, BACKGROUND);
            draw::bind(frame, &self.layout, 0, set);
            self.all(frame, &self.sets[1]);
            pictures.under.end(frame);
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            draw::bind(frame, &self.layout, 0, &self.slots[slot].1);
            self.all(frame, &self.sets[2]);
            if let Some(extra) = &self.extra {
                self.all(frame, extra);
            }
            if self.dry {
                return Ok(());
            }
            draw::bind(frame, &self.layout, 1, &self.pictures().set);
            frame.bind_pipeline(&self.water, &[]);
            self.lake.draw(frame, 1);
            if self.show {
                frame.bind_pipeline(&self.inset, &[]);
                let (api, commands) = frame.raw();
                api.cmd_draw(commands, 6, 3, 0, 0);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_surrounds_the_lake() {
        for at in 0..720 {
            let way = Vec2::from_angle(at as f32 / 720.0 * TAU);
            // The edge of the water is a square.
            let edge = way / way.abs().max_element() * LAKE;
            assert!(height(edge) > 0.1, "{edge}");
        }
        for place in PLACES {
            assert!(height(place) < -1.0, "{place}");
        }
    }
}
