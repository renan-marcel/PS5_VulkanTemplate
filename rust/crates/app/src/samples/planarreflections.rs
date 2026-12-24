// SPDX-License-Identifier: GPL-3.0-or-later
//! A metal floor that shows the scene once more, drawn from under the floor.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh, Skins, Target},
    gpu::{self, shader},
    input::{Input, button},
    metrics::Pass,
    model::{Model, floats},
};
use alloc::{boxed::Box, vec::Vec};
use core::f32::consts::TAU;
use glam::{Mat4, Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "planarreflections",
    group: Group::Graphics,
    title: "Planar reflections",
    about: "A metal floor that mirrors the scene, drawn once more from below",
    needs: |_| true,
    whole_pad: false,
    frames: 120,
    controls: "left stick turns, right stick zooms, Cross turns the mirror on and off, Square \
               changes its resolution, Triangle shows its picture, Circle resets the camera",
    create,
};

/// A perfect mirror, and the same picture made by drawing the mirrored scene
/// where the floor would be.
pub const VARIANTS: &[&str] = &["mirror", "through"];

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.6, -5.0),
    rotation: Vec3::new(-15.0, 14.0, 0.0),
    angle: 50.0,
    flip: true,
    ..Camera::ORBIT
};
const BACKGROUND: [f32; 4] = [0.055, 0.075, 0.11, 1.0];
const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
/// Half of the floor in meters.
const SIDE: f32 = 6.0;
/// Two resolutions of the mirror, for a screen of any size.
const HEIGHTS: [u32; 2] = [1080, 540];
/// Three matrices, three vectors and four numbers.
const UNIFORM: usize = (3 * 16 + 3 * 4 + 4) * 4;

/// The helmet between columns, and a box that is partly under the floor.
fn things(context: &Context<'_>) -> Result<Model> {
    let path = "assets/models/FlightHelmet/glTF/FlightHelmet.gltf";
    let mut helmet = Model::read(context.platform, path)?;
    helmet.bake();
    helmet.fit(1.5)?;
    let mut model = Model::empty();
    model.cuboid(
        Vec3::new(0.0, 0.2, 0.0),
        Vec3::new(0.5, 0.2, 0.5),
        Vec3::new(0.50, 0.46, 0.40),
    );
    // The two in front would hide the helmet.
    for at in [0, 3, 4, 5, 6, 7] {
        let turn = Vec2::from_angle((at as f32 + 0.5) / 8.0 * TAU) * 3.0;
        let base = Vec3::new(turn.x, 0.0, turn.y);
        let color = match at % 2 {
            0 => Vec3::new(0.72, 0.64, 0.52),
            _ => Vec3::new(0.42, 0.50, 0.58),
        };
        model.column(base, 0.22, 2.2, 32, color);
        for y in [0.08, 2.24] {
            model.cuboid(
                base + Vec3::Y * y,
                Vec3::new(0.32, 0.08, 0.32),
                color * 0.85,
            );
        }
    }
    // Different on each side, so a wrong reflection is easy to see.
    let corner = Vec3::new(1.25, 0.15, 0.95);
    model.cuboid(
        corner,
        Vec3::new(0.35, 0.45, 0.25),
        Vec3::new(0.80, 0.16, 0.10),
    );
    model.cuboid(
        corner + Vec3::new(0.35, 0.30, 0.0),
        Vec3::new(0.15, 0.10, 0.12),
        Vec3::new(0.95, 0.70, 0.12),
    );
    model.ball(
        Vec3::new(-1.25, 0.35, 0.95),
        0.35,
        40,
        Vec3::new(0.14, 0.42, 0.66),
    );
    model.close();
    let place = Mat4::from_translation(Vec3::Y * 1.15);
    model.join(helmet, place);
    Ok(model)
}

struct Mirror {
    target: Target,
    set: DescriptorSet,
}

struct Reflections {
    aspect: f32,
    things: Mesh,
    skins: Skins,
    floor: Mesh,
    mirrors: Vec<Mirror>,
    slots: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    draw_things: Pipeline,
    draw_mirrored: Pipeline,
    draw_floor: Pipeline,
    /// The mirrored scene without a mirror.
    draw_through: Pipeline,
    show: Pipeline,
    camera: Camera,
    on: bool,
    low: bool,
    show_mirror: bool,
    perfect: bool,
    through: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let both = vertex | fragment;
    let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let scene_slots = [Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, both)];
    let scene_slots = DescriptorLayout::new(device, &scene_slots)?;
    let picture = DescriptorLayout::new(device, &[Slot::new(0, kind, fragment)])?;
    let layout = PipelineLayout::new(device, &[&scene_slots, &picture], &[])?;

    let model = things(context)?;
    let repeat = vk::SamplerAddressMode::REPEAT;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, repeat, 8.0)?;
    let skins = Skins::new(context, &picture, &model.pictures, &smooth, true)?;
    let mut floor = Model::empty();
    floor.sheet(Vec3::ZERO, Vec3::Z * SIDE, Vec3::X * SIDE, Vec3::ONE);

    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
    let perfect = context.variant.get() == "mirror";
    let mirrors = HEIGHTS.map(|height| -> Result<_> {
        let height = match perfect {
            true => context.extent.height,
            false => height.min(context.extent.height),
        };
        let extent = vk::Extent2D {
            width: context.extent.width * height / context.extent.height,
            height,
        };
        let target = Target::sized(device, extent, &[FORMAT], Some(context.depth))?;
        let binding = [Binding::Texture(&target.colors[0], &sampler)];
        let set = DescriptorSet::new(&picture, &binding)?;
        Ok(Mirror { target, set })
    });

    let look = |mirrored: u32, through: u32, color, cull| {
        let constants = [mirrored, through];
        let shaders = [
            Stage {
                constants: &constants[..1],
                ..Stage::new(vertex, shader!("rust/planarreflections/things.vert.spv"))
            },
            Stage {
                constants: &constants,
                ..Stage::new(fragment, shader!("rust/planarreflections/things.frag.spv"))
            },
        ];
        let look = Look {
            shaders: &shaders,
            fields: &[Field::Position, Field::Normal, Field::Texture, Field::Color],
            cull,
            colors: &[color],
            depth: context.depth,
            ..Look::DEFAULT
        };
        // The shaders read these fields and both sets.
        unsafe { look.build(&layout) }
    };
    let (back, front) = (vk::CullModeFlags::BACK, vk::CullModeFlags::FRONT);
    let screen = Look {
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let draw_floor = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/planarreflections/floor.vert.spv")),
            Stage::new(fragment, shader!("rust/planarreflections/floor.frag.spv")),
        ],
        fields: &[Field::Position],
        cull: back,
        ..screen
    };
    let show = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/planarreflections/show.vert.spv")),
            Stage::new(fragment, shader!("rust/planarreflections/show.frag.spv")),
        ],
        ..screen
    };
    let through = context.variant.get() == "through";
    Ok(Box::new(Reflections {
        aspect: context.aspect(),
        things: Mesh::new(context, &model)?,
        skins,
        floor: Mesh::new(context, &floor)?,
        mirrors: mirrors.into_iter().collect::<Result<_>>()?,
        slots: draw::uniform_sets(context, UNIFORM, &scene_slots, &[])?,
        draw_things: look(0, through.into(), context.color, back)?,
        // A mirrored triangle turns the other way.
        draw_mirrored: look(1, 0, FORMAT, front)?,
        draw_through: look(1, 1, context.color, front)?,
        draw_floor: unsafe { draw_floor.build(&layout) }?,
        show: unsafe { show.build(&layout) }?,
        layout,
        camera: CAMERA,
        on: true,
        low: false,
        show_mirror: false,
        perfect,
        through,
    }))
}

impl Reflections {
    /// The mirror needs the camera over the floor.
    fn mirror(&self) -> Option<&Mirror> {
        let wanted = self.on && !self.through && self.camera.eye().y > 0.0;
        wanted.then(|| &self.mirrors[usize::from(self.low)])
    }

    fn uniform(&self) -> Vec<f32> {
        let view = self.camera.view();
        let matrices = [
            self.camera.projection(self.aspect),
            view,
            view * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0)),
        ];
        let light = Vec4::new(0.45, 0.80, 0.55, 0.0);
        let eye = self.camera.eye().extend(1.0);
        let mut values = floats(&matrices, &[eye, light, BACKGROUND.into()]);
        // The shaders read the last ones as integers.
        let flags = [self.mirror().is_some(), self.perfect, false].map(u32::from);
        values.push(SIDE);
        values.extend(flags.map(f32::from_bits));
        values
    }
}

impl Sample for Reflections {
    fn step(&mut self, input: &Input, seconds: f32) {
        self.on ^= input.pressed(button::CROSS);
        self.low ^= input.pressed(button::SQUARE);
        self.show_mirror ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
    }

    fn background(&self) -> [f32; 4] {
        BACKGROUND
    }

    fn mode(&self) -> &'static str {
        match (self.mirror(), self.low) {
            (None, _) => "no mirror",
            (_, false) => "full mirror",
            (_, true) => "low mirror",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        let mirror = self.mirror().map(|mirror| mirror.target.pass("mirror"));
        mirror.into_iter().collect()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (uniform, set) = &self.slots[slot];
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            uniform.write(0, gpu::bytes(&self.uniform()))?;
            if let Some(mirror) = self.mirror() {
                mirror.target.begin_over(frame, BACKGROUND);
                frame.bind_pipeline(&self.draw_mirrored, &[]);
                draw::bind(frame, &self.layout, 0, set);
                self.things.draw_parts(frame, &self.layout, &self.skins);
                mirror.target.end(frame);
                frame.mark();
            }
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let mirror = self.mirror();
        // Everything matches the layout.
        unsafe {
            if let Some(mirror) = mirror.filter(|_| self.show_mirror) {
                frame.bind_pipeline(&self.show, &[]);
                draw::bind(frame, &self.layout, 0, &self.slots[slot].1);
                draw::bind(frame, &self.layout, 1, &mirror.set);
                draw::cover(frame);
                return Ok(());
            }
            frame.bind_pipeline(&self.draw_things, &[]);
            draw::bind(frame, &self.layout, 0, &self.slots[slot].1);
            self.things.draw_parts(frame, &self.layout, &self.skins);
            if self.through {
                frame.bind_pipeline(&self.draw_through, &[]);
                self.things.draw_parts(frame, &self.layout, &self.skins);
                return Ok(());
            }
            frame.bind_pipeline(&self.draw_floor, &[]);
            // Without a mirror the shader does not read it.
            let mirror = mirror.unwrap_or(&self.mirrors[0]);
            draw::bind(frame, &self.layout, 1, &mirror.set);
            self.floor.draw(frame, 1);
        }
        Ok(())
    }
}
