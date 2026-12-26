// SPDX-License-Identifier: GPL-3.0-or-later
//! A robot whose skin follows its skeleton.
use super::{Entry, Group};
use crate::{
    Context, Error, Result, Sample,
    camera::Camera,
    cascades::{self, Maps},
    draw::{self, Field, Look, Mesh, Records},
    gpu::{self, shader},
    input::{Input, button},
    metrics::Pass,
    model::{Model, Pose, Rig, floats},
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use glam::{Vec3, Vec4};
use ps5_vulkan::{
    Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "gltfskinning",
    group: Group::Graphics,
    title: "glTF skinning",
    about: "A robot that stands, walks, runs and jumps, moved by its skeleton",
    needs: |_| true,
    whole_pad: false,
    frames: 90,
    controls: "left stick turns, right stick zooms, Cross stops the time, Square changes the \
               movement, Triangle shows the bones, Circle resets the camera",
    create,
};

/// Other movements than the walk, and the walk with its bones.
pub const VARIANTS: &[&str] = &["idle", "run", "jump", "bones"];

pub const ROBOT: &str = "assets/models/ps5/robot.gltf";
/// The clips of the file in its order, and the meters that the robot goes in a
/// second.
const CLIPS: [(&str, f32); 4] = [("idle", 0.0), ("walk", 1.38), ("run", 3.4), ("jump", 0.0)];
/// Seconds from one movement to the next one.
const CHANGE: f32 = 0.25;

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.98, -3.5),
    rotation: Vec3::new(-10.0, -32.0, 0.0),
    angle: 40.0,
    near: 0.2,
    far: 80.0,
    flip: true,
    ..Camera::ORBIT
};
const BACKGROUND: [f32; 4] = [0.60, 0.68, 0.78, 1.0];
/// To the light.
const LIGHT: Vec3 = Vec3::new(0.45, 0.80, 0.62);
/// The shadow map covers this far from the camera.
const FAR: f32 = 9.0;
const SIDE: u32 = 2048;

/// As the shaders have them.
pub const JOINTS: usize = 64;
/// Three matrices, three vectors, two numbers with padding, the joints, and
/// both ends of the bones.
pub const UNIFORM: usize = (3 * 16 + 4 * 4 + JOINTS * 16 + JOINTS * 8) * 4;
/// Numbers before the joints.
pub const BEFORE_JOINTS: usize = 3 * 16 + 4 * 4;

struct Skinning {
    aspect: f32,
    robot: Mesh,
    bones: Buffer,
    rig: Rig,
    map: Maps,
    slots: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    cast: Pipeline,
    skinned: Pipeline,
    ground: Pipeline,
    sticks: Pipeline,
    camera: Camera,
    clip: usize,
    /// Time in the clip.
    time: f32,
    walked: f32,
    /// Where the last movement ended, and the seconds since then.
    before: Vec<Pose>,
    since: f32,
    stopped: bool,
    show_bones: bool,
}

/// Read the robot. The shaders have room for a limited number of joints.
pub fn robot(context: &Context<'_>) -> Result<(Model, Rig)> {
    let mut model = Model::read(context.platform, ROBOT)?;
    let rig = model.rig.take().ok_or(Error::Data("glTF without a skin"))?;
    match rig.len() <= JOINTS && !rig.clips.is_empty() {
        true => Ok((model, rig)),
        false => Err(Error::Data("glTF skin")),
    }
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let (model, rig) = robot(context)?;
    let bones: Vec<_> = model.bones.iter().map(|b| b.words()).collect();
    let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
    let bones = gpu::buffer(context, gpu::bytes(&bones), usage)?;

    let map = Maps::new(context, SIDE, 1, false)?;
    let compare = Maps::sampler(context)?;
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment),
        Maps::slot(1, false, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let slots = map.bind(&compare, |map| {
        draw::uniform_sets(context, UNIFORM, &slots, &[map])
    })?;

    let records = Some(Records {
        bytes: 24,
        per_copy: false,
        fields: &[
            (vk::Format::R16G16B16A16_UINT, 0),
            (vk::Format::R32G32B32A32_SFLOAT, 8),
        ],
    });
    let skinned = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/gltfskinning/robot.vert.spv")),
            Stage::new(fragment, shader!("rust/gltfskinning/robot.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Color],
        records,
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let ground = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/gltfskinning/ground.vert.spv")),
            Stage::new(fragment, shader!("rust/gltfskinning/ground.frag.spv")),
        ],
        fields: &[],
        records: None,
        ..skinned
    };
    let sticks = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/gltfskinning/bones.vert.spv")),
            Stage::new(fragment, shader!("rust/gltfskinning/bones.frag.spv")),
        ],
        // The bones are inside, and must be seen.
        hidden: false,
        hides: false,
        ..ground
    };
    let cast = Look {
        shaders: &[Stage::new(
            vertex,
            shader!("rust/gltfskinning/cast.vert.spv"),
        )],
        fields: &[Field::Position],
        records,
        // Without it, surfaces would shadow themselves.
        bias: Some([1.25, 1.75]),
        depth: cascades::FORMAT,
        ..Look::DEFAULT
    };
    let variant = context.variant.get();
    let clip = CLIPS.iter().position(|(name, _)| *name == variant);
    Ok(Box::new(Skinning {
        aspect: context.aspect(),
        robot: Mesh::new(context, &model)?,
        bones,
        map,
        slots,
        // The shaders read these fields and this set.
        cast: unsafe { cast.build(&layout) }?,
        skinned: unsafe { skinned.build(&layout) }?,
        ground: unsafe { ground.build(&layout) }?,
        sticks: unsafe { sticks.build(&layout) }?,
        layout,
        camera: CAMERA,
        clip: clip.unwrap_or(1).min(rig.clips.len() - 1),
        time: 0.0,
        walked: 0.0,
        before: rig.rest(),
        rig,
        since: CHANGE,
        stopped: false,
        show_bones: variant == "bones",
    }))
}

impl Skinning {
    fn poses(&self) -> Vec<Pose> {
        let mut poses = self.rig.pose(self.clip, self.time);
        let part = self.since / CHANGE;
        if part < 1.0 {
            for (pose, before) in poses.iter_mut().zip(&self.before) {
                *pose = before.mix(pose, part);
            }
        }
        poses
    }
}

impl Skinning {
    /// Go over to another movement.
    fn change(&mut self, clip: usize) {
        self.before = self.poses();
        (self.since, self.clip, self.time) = (0.0, clip, 0.0);
    }
}

impl Sample for Skinning {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Stop the time", &mut self.stopped);
        let names: Vec<_> = self.rig.clips.iter().map(|clip| &*clip.name).collect();
        let mut clip = self.clip;
        if rows.choice("Movement", &mut clip, &names) {
            self.change(clip);
        }
        rows.switch("Show the bones", &mut self.show_bones);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.stopped ^= input.pressed(button::CROSS);
        self.show_bones ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::SQUARE) {
            self.change((self.clip + 1) % self.rig.clips.len());
        }
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        if !self.stopped {
            self.since = (self.since + seconds).min(CHANGE);
            self.time += seconds;
            let length = self.rig.clips[self.clip].length;
            if self.time >= length {
                // A clip ends where it starts.
                self.time = (self.time - length).min(length);
            }
            let speed = CLIPS.get(self.clip).map_or(0.0, |clip| clip.1);
            // The tiles repeat after a meter.
            self.walked += speed * seconds;
            self.walked -= libm::floorf(self.walked);
        }
    }

    fn background(&self) -> [f32; 4] {
        BACKGROUND
    }

    fn mode(&self) -> &'static str {
        CLIPS.get(self.clip).map_or("", |clip| clip.0)
    }

    fn passes(&self) -> Vec<Pass> {
        [self.map.pass("shadow map")].into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (uniform, set) = &self.slots[slot];
        let light = LIGHT.normalize();
        let [map, ..] = cascades::fit(&self.camera, self.aspect, light, FAR, 4.0, SIDE, 1);
        let poses = self.poses();
        let mut matrices = Vec::from([
            self.camera.projection(self.aspect),
            self.camera.view(),
            map.from_world,
        ]);
        let mut values = floats(
            &matrices,
            &[
                light.extend(0.0),
                self.camera.eye().extend(1.0),
                BACKGROUND.into(),
                Vec4::new(map.texel, self.walked, 0.0, 0.0),
            ],
        );
        matrices = self.rig.palette(&poses);
        matrices.resize(JOINTS, glam::Mat4::IDENTITY);
        let bones = self.rig.bones(&poses).into_iter();
        let bones: Vec<_> = bones
            .flat_map(|(a, b)| [a.extend(1.0), b.extend(1.0)])
            .collect();
        values.extend(floats(&matrices, &bones));
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            uniform.write(0, gpu::bytes(&values))?;
            self.map.cast(frame, 0, |frame| {
                frame.bind_pipeline(&self.cast, &[]);
                draw::bind(frame, &self.layout, 0, set);
                draw::records(frame, 1, &self.bones);
                self.robot.draw(frame, 1);
            });
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            draw::bind(frame, &self.layout, 0, &self.slots[slot].1);
            frame.bind_pipeline(&self.ground, &[]);
            let (api, commands) = frame.raw();
            api.cmd_draw(commands, 6, 1, 0, 0);
            frame.bind_pipeline(&self.skinned, &[]);
            draw::records(frame, 1, &self.bones);
            self.robot.draw(frame, 1);
            if self.show_bones {
                frame.bind_pipeline(&self.sticks, &[]);
                let bones = self.rig.bones(&self.rig.rest()).len() as u32;
                let (api, commands) = frame.raw();
                api.cmd_draw(commands, 24, bones, 0, 0);
            }
        }
        Ok(())
    }
}
