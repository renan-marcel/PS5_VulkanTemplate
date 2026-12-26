// SPDX-License-Identifier: GPL-3.0-or-later
//! A flag in the wind, and a ball that flies through it.
use super::{Entry, Group};
use crate::{
    Context, Platform, Result, SLOTS, Sample,
    camera::Camera,
    cascades::{self, Maps},
    cloth::{Cloth, Forces, STEP},
    draw::{self, Field, Look, Mesh, Records},
    gpu::{self, shader},
    input::{Input, button},
    metrics::Pass,
    model::{Model, floats},
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::{Mat4, Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "computecloth",
    group: Group::Graphics,
    title: "Cloth",
    about: "A flag that the GPU moves, in the wind and around a ball",
    needs: |_| true,
    whole_pad: false,
    frames: 60,
    controls: "left stick moves the ball, right stick turns and zooms, Cross stops the time, \
               Square changes the wind, Triangle starts again, left and right change the number \
               of points, Circle resets the camera and the ball",
    create,
};

/// Fewer and more points, and little wind.
pub const VARIANTS: &[&str] = &["coarse", "fine", "calm"];

const CAMERA: Camera = Camera {
    position: Vec3::new(-1.5, 2.25, -7.2),
    rotation: Vec3::new(-6.0, -16.0, 0.0),
    angle: 42.0,
    near: 0.2,
    far: 100.0,
    flip: true,
    ..Camera::ORBIT
};
const BACKGROUND: [f32; 4] = [0.60, 0.68, 0.78, 1.0];
/// To the light.
const LIGHT: Vec3 = Vec3::new(-0.42, 0.78, 0.55);
/// The shadow map covers this far from the camera.
const FAR: f32 = 12.0;
const SIDE: u32 = 2048;
/// Three matrices, three vectors, a number and padding.
const UNIFORM: usize = (3 * 16 + 4 * 4) * 4;

const SIDES: [u32; 3] = [16, 64, 128];
const WINDS: [f32; 3] = [2.0, 9.0, 15.0];
const RADIUS: f32 = 0.36;
/// The cloth stays this far from the ball, so none of it shows through.
const GAP: f32 = 0.02;
/// Meters per second, with the stick.
const SPEED: f32 = 2.5;
/// No more steps in one frame, even after a pause.
const MOST: usize = 3;
/// Seconds that the controller shakes when the ball starts to touch the flag.
const SHAKE: f32 = 0.12;

/// Where the ball flies by itself.
fn flight(time: f32) -> Vec3 {
    let turn = Vec2::from_angle(time * 1.7);
    Vec3::new(1.75 + 0.35 * turn.y, 2.45, 1.7 * turn.x)
}

/// The wind at a time, which gets stronger and weaker.
fn blow(strength: f32, time: f32) -> Vec3 {
    let part = |speed: f32, start: f32| Vec2::from_angle(time * speed + start).y;
    let now = strength * (1.0 + 0.30 * part(1.3, 0.4) + 0.15 * part(3.7, 2.0));
    Vec3::new(now, 0.0, now * 0.28 * part(0.9, 1.0))
}

/// What moves the flag at a time.
pub fn forces(time: f32) -> Forces {
    Forces {
        ball: flight(time),
        radius: RADIUS + GAP,
        wind: blow(WINDS[1], time),
        time,
    }
}

struct ComputeCloth {
    aspect: f32,
    cloths: Vec<Cloth>,
    still: Mesh,
    ball: Mesh,
    map: Maps,
    slots: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    solid: Pipeline,
    solid_cast: Pipeline,
    sheet: Pipeline,
    sheet_cast: Pipeline,
    camera: Camera,
    /// Which cloth, and which wind.
    fineness: usize,
    wind: usize,
    /// Time since the start, and what is left for the next step.
    time: f32,
    rest: f32,
    stopped: bool,
    restart: bool,
    /// Where the user put the ball.
    held: Option<Vec3>,
    steps: Vec<Forces>,
    /// Whether each slot moved this cloth, and whether the ball touched it.
    moved: [bool; SLOTS],
    touching: bool,
    shake: f32,
    shaking: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let mut still = Model::empty();
    let ground = Vec3::new(0.58, 0.60, 0.62);
    still.sheet(Vec3::ZERO, Vec3::Z * 40.0, Vec3::X * 40.0, ground);
    let metal = Vec3::new(0.62, 0.64, 0.68);
    let beside = Vec3::new(-0.045, 0.0, 0.0);
    still.column(beside, 0.04, 3.72, 40, metal);
    still.column(beside, 0.22, 0.12, 48, metal * 0.7);
    let gold = Vec3::new(0.90, 0.66, 0.20);
    still.ball(beside + Vec3::Y * 3.76, 0.085, 40, gold);
    let mut ball = Model::empty();
    ball.ball(Vec3::ZERO, RADIUS, 96, Vec3::new(0.86, 0.24, 0.16));

    let map = Maps::new(context, SIDE, 1, false)?;
    let compare = Maps::sampler(context)?;
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment),
        Maps::slot(1, false, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let constants = vk::PushConstantRange::default()
        .stage_flags(vertex)
        .size(64);
    let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
    let slots = map.bind(&compare, |map| {
        draw::uniform_sets(context, UNIFORM, &slots, &[map])
    })?;

    let solid = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/computecloth/solid.vert.spv")),
            Stage::new(fragment, shader!("rust/computecloth/solid.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Color],
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let points = Records {
        bytes: 32,
        per_copy: false,
        fields: &[
            (vk::Format::R32G32B32_SFLOAT, 0),
            (vk::Format::R32G32B32_SFLOAT, 16),
        ],
    };
    let sheet = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/computecloth/cloth.vert.spv")),
            Stage::new(fragment, shader!("rust/computecloth/cloth.frag.spv")),
        ],
        fields: &[],
        records: Some(points),
        cull: vk::CullModeFlags::NONE,
        ..solid
    };
    let solid_cast = Look {
        shaders: &[Stage::new(
            vertex,
            shader!("rust/computecloth/solid_cast.vert.spv"),
        )],
        fields: &[Field::Position],
        // Without it, surfaces would shadow themselves.
        bias: Some([1.25, 1.75]),
        depth: cascades::FORMAT,
        ..Look::DEFAULT
    };
    let sheet_cast = Look {
        shaders: &[Stage::new(
            vertex,
            shader!("rust/computecloth/cloth_cast.vert.spv"),
        )],
        fields: &[],
        records: Some(Records {
            fields: &[(vk::Format::R32G32B32_SFLOAT, 0)],
            ..points
        }),
        ..solid_cast
    };
    let cloths = SIDES.map(|side| Cloth::new(context, side));
    let variant = context.variant.get();
    Ok(Box::new(ComputeCloth {
        aspect: context.aspect(),
        cloths: cloths.into_iter().collect::<Result<_>>()?,
        still: Mesh::new(context, &still)?,
        ball: Mesh::new(context, &ball)?,
        map,
        slots,
        // The shaders read these fields, this set and this constant.
        solid: unsafe { solid.build(&layout) }?,
        solid_cast: unsafe { solid_cast.build(&layout) }?,
        sheet: unsafe { sheet.build(&layout) }?,
        sheet_cast: unsafe { sheet_cast.build(&layout) }?,
        layout,
        camera: CAMERA,
        fineness: match variant {
            "coarse" => 0,
            "fine" => 2,
            _ => 1,
        },
        wind: if variant == "calm" { 0 } else { 1 },
        time: 0.0,
        rest: 0.0,
        stopped: false,
        restart: true,
        held: None,
        steps: Vec::new(),
        moved: [false; SLOTS],
        touching: false,
        shake: 0.0,
        shaking: false,
    }))
}

impl ComputeCloth {
    fn ball(&self) -> Vec3 {
        self.held.unwrap_or_else(|| flight(self.time))
    }

    /// Start the cloth again.
    fn again(&mut self) {
        self.restart = true;
        self.time = 0.0;
        self.rest = 0.0;
        self.held = None;
        self.moved = [false; SLOTS];
        self.touching = false;
    }

    /// Draw everything into the shadow map or the picture.
    ///
    /// # Safety
    /// The set must be bound, and the pipelines must match the open pass.
    unsafe fn all(&self, frame: &mut Recording, solid: &Pipeline, sheet: &Pipeline) {
        let vertex = vk::ShaderStageFlags::VERTEX;
        let words = |place: Mat4| place.to_cols_array().map(f32::to_bits);
        let cloth = &self.cloths[self.fineness];
        unsafe {
            frame.bind_pipeline(solid, &[]);
            draw::push(frame, &self.layout, vertex, &words(Mat4::IDENTITY));
            self.still.draw(frame, 1);
            let place = Mat4::from_translation(self.ball());
            draw::push(frame, &self.layout, vertex, &words(place));
            self.ball.draw(frame, 1);
            frame.bind_pipeline(sheet, &[]);
            draw::push(frame, &self.layout, vertex, &[cloth.side; 4]);
            draw::records(frame, 0, cloth.vertices());
            let (api, commands) = frame.raw();
            let indices = cloth.indices().raw();
            api.cmd_bind_index_buffer(commands, indices, 0, vk::IndexType::UINT32);
            let count = (cloth.side - 1) * (cloth.side - 1) * 6;
            api.cmd_draw_indexed(commands, count, 1, 0, 0, 0);
        }
    }
}

impl Sample for ComputeCloth {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Stop the time", &mut self.stopped);
        rows.choice("Wind", &mut self.wind, &["calm", "fresh", "strong"]);
        let sides = SIDES.map(|side| format!("{side} x {side}"));
        let other = rows.choice("Points", &mut self.fineness, &sides);
        if rows.action("Start again") || other {
            self.again();
        }
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.stopped ^= input.pressed(button::CROSS);
        if input.pressed(button::SQUARE) {
            self.wind = (self.wind + 1) % WINDS.len();
        }
        let chosen = match () {
            () if input.pressed(button::RIGHT) => (self.fineness + 1).min(SIDES.len() - 1),
            () if input.pressed(button::LEFT) => self.fineness.saturating_sub(1),
            () => self.fineness,
        };
        if input.pressed(button::TRIANGLE) || chosen != self.fineness {
            self.fineness = chosen;
            self.again();
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
            self.held = None;
        }
        // The left stick has the ball, and the right one all of the camera.
        let [x, y] = input.right;
        let mut seen = *input;
        (seen.left, seen.right) = ([x, 0.0], [0.0, y]);
        self.camera.step(&seen, seconds);
        let [x, y] = input.left;
        if x != 0.0 || y != 0.0 {
            let back = self.camera.view().inverse();
            let way = back.transform_vector3(Vec3::new(x, 0.0, y));
            let flat = Vec3::new(way.x, 0.0, way.z).normalize_or_zero();
            let place = self.ball() + flat * (x * x + y * y).min(1.0) * SPEED * seconds;
            let (low, high) = (Vec3::new(0.5, 0.4, -4.0), Vec3::new(5.0, 4.0, 4.0));
            self.held = Some(place.clamp(low, high));
        }
        self.shake -= seconds;

        self.steps.clear();
        if self.stopped {
            return;
        }
        self.rest += seconds;
        // Two times that should be equal may differ in their last bits.
        while self.rest > STEP * 0.99 {
            self.rest = (self.rest - STEP).max(0.0);
            if self.steps.len() == MOST {
                continue;
            }
            self.time += STEP;
            self.steps.push(Forces {
                ball: self.ball(),
                wind: blow(WINDS[self.wind], self.time),
                ..forces(self.time)
            });
        }
    }

    fn act(&mut self, platform: &dyn Platform) {
        let shaking = self.shake > 0.0;
        if shaking != self.shaking {
            self.shaking = shaking;
            platform.vibrate(if shaking { [70, 110] } else { [0, 0] });
        }
    }

    fn background(&self) -> [f32; 4] {
        BACKGROUND
    }

    fn needs(&self) -> u32 {
        u32::MAX
    }

    fn mode(&self) -> &'static str {
        ["16x16", "64x64", "128x128"][self.fineness]
    }

    fn passes(&self) -> Vec<Pass> {
        let simulation = Pass {
            name: "simulation",
            extent: Default::default(),
        };
        [simulation, self.map.pass("shadow map")].into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        if self.moved[slot] {
            let touching = unsafe { self.cloths[self.fineness].touching(slot) }? > 0;
            if touching && !self.touching {
                self.shake = SHAKE;
            }
            self.touching = touching;
        }
        let cloth = &self.cloths[self.fineness];
        cloth.keep(frame);
        let (uniform, set) = &self.slots[slot];
        let light = LIGHT.normalize();
        let [map, ..] = cascades::fit(&self.camera, self.aspect, light, FAR, 6.0, SIDE, 1);
        let matrices = [
            self.camera.projection(self.aspect),
            self.camera.view(),
            map.from_world,
        ];
        let vectors = [
            light.extend(0.0),
            self.camera.eye().extend(1.0),
            BACKGROUND.into(),
            Vec4::new(map.texel, 0.0, 0.0, 0.0),
        ];
        unsafe {
            uniform.write(0, gpu::bytes(&floats(&matrices, &vectors)))?;
            let (api, commands) = frame.raw();
            if core::mem::take(&mut self.restart) {
                cloth.restart(api, commands);
            }
            if !self.steps.is_empty() {
                cloth.run(api, commands, slot, &self.steps);
                self.moved[slot] = true;
            }
            frame.mark();
            self.map.cast(frame, 0, |frame| {
                draw::bind(frame, &self.layout, 0, set);
                self.all(frame, &self.solid_cast, &self.sheet_cast);
            });
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            draw::bind(frame, &self.layout, 0, &self.slots[slot].1);
            self.all(frame, &self.solid, &self.sheet);
        }
        Ok(())
    }
}
