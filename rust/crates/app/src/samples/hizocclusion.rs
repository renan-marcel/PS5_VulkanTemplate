// SPDX-License-Identifier: GPL-3.0-or-later
//! A city. The GPU leaves out what is behind the buildings.
use super::{Entry, Group, computecullandlod::rock};
use crate::{
    Context, Result, SLOTS, Sample,
    camera::Camera,
    culling::{Culling, Found, LODS, Object, View},
    draw::{self, Field, Look, Mesh, Records},
    gpu::{self, shader},
    hiz::Pyramid,
    input::{Input, button},
    metrics::Pass,
    mirror::extent,
    model::{Model, floats},
    random::Random,
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::Vec3;
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Place, Recording,
    Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "hizocclusion",
    group: Group::Graphics,
    title: "Occlusion culling",
    about: "A city where the GPU leaves out what is behind the buildings",
    needs: |_| true,
    whole_pad: false,
    frames: 180,
    controls: "left stick flies, right stick looks, Cross draws what is behind the buildings or \
               not, Square keeps the choice while the camera moves on, Triangle shows the \
               farthest depths, Circle resets the camera",
    create,
};

/// Without the buildings' help, two levels of the depths, and the choice of the
/// street seen from above.
pub const VARIANTS: &[&str] = &["outside", "first", "fifth", "above"];

const CAMERA: Camera = Camera {
    // The opposite of where it is, except for its height.
    position: Vec3::new(-1.6, 3.2, -200.0),
    rotation: Vec3::new(3.0, 4.0, 0.0),
    angle: 60.0,
    near: 0.3,
    far: 1500.0,
    flip: true,
    walk: Some(20.0),
};
const ABOVE: Camera = Camera {
    position: Vec3::new(-40.0, 150.0, -290.0),
    rotation: Vec3::new(-32.0, 8.0, 0.0),
    ..CAMERA
};
/// Meters per second, until a stick moves.
const DRIFT: f32 = 5.0;
const LIGHT: Vec3 = Vec3::new(0.48, 0.62, 0.36);
/// Blocks in a row, and rows.
const BLOCKS: i32 = 48;
/// Meters from street to street, and half of a street.
const BLOCK: f32 = 24.0;
const STREET: f32 = 4.0;
const LIMITS: [f32; LODS - 1] = [7.0, 18.0, 50.0, 150.0];
/// Two matrices and two vectors.
const UNIFORM: usize = (2 * 16 + 2 * 4) * 4;
/// Levels that Triangle shows.
const SHOWN: [u32; 5] = [0, 2, 4, 6, 8];

/// Everything in the city. All of it stands still.
pub struct City {
    pub boxes: Vec<Object>,
    /// So many of the first boxes hide others.
    pub buildings: u32,
    pub trees: Vec<Object>,
}

fn object(middle: Vec3, half: Vec3, radius: f32, kind: f32) -> Object {
    let ([x, y, z], [a, b, c]) = (middle.to_array(), half.to_array());
    [x, y, z, radius, a, b, c, kind]
}

/// A box that stands at `foot`.
pub fn standing(foot: Vec3, half: Vec3, kind: f32) -> Object {
    object(foot + Vec3::Y * half.y, half, half.length() * 1.0001, kind)
}

pub fn city() -> City {
    let mut random = Random::new();
    let (mut buildings, mut small, mut trees) = (Vec::new(), Vec::new(), Vec::new());
    let mut tree = |foot: Vec3, size: f32, small: &mut Vec<Object>| {
        let trunk = Vec3::new(0.12, 0.8 + size * 0.5, 0.12);
        small.push(standing(foot, trunk, 3.0));
        let middle = foot + Vec3::Y * (trunk.y * 2.0 + size * 0.6);
        trees.push(object(middle, Vec3::splat(size), size, 0.0));
    };
    for at in 0..BLOCKS * BLOCKS {
        let (x, z) = (at % BLOCKS - BLOCKS / 2, at / BLOCKS - BLOCKS / 2);
        let middle = (Vec3::new(x as f32, 0.0, z as f32) + Vec3::new(0.5, 0.0, 0.5)) * BLOCK;
        let mut part = |from: f32, to: f32| from + (to - from) * random.unit();
        if part(0.0, 1.0) < 0.14 {
            for _ in 0..14 {
                let foot = middle + Vec3::new(part(-7.0, 7.0), 0.0, part(-7.0, 7.0));
                tree(foot, part(0.9, 2.2), &mut small);
            }
        } else {
            let tall = part(0.0, 1.0);
            let high = 5.0 + 9.0 * tall + 26.0 * libm::powf(tall, 9.0);
            let half = Vec3::new(part(5.6, 7.6), high, part(5.6, 7.6));
            buildings.push(standing(middle, half, 0.0));
            let mut roof = middle + Vec3::Y * high * 2.0;
            if part(0.0, 1.0) < 0.4 {
                let half = Vec3::new(half.x * 0.6, high * part(0.2, 0.5), half.z * 0.6);
                buildings.push(standing(roof, half, 0.0));
                roof.y += half.y * 2.0;
            }
            for _ in 0..3 {
                let foot = roof + Vec3::new(part(-2.5, 2.5), 0.0, part(-2.5, 2.5));
                let half = Vec3::new(part(0.3, 0.9), part(0.3, 0.7), part(0.3, 0.9));
                small.push(standing(foot, half, 2.0));
            }
        }
        // Along the two streets of this block.
        for side in 0..8 {
            let along = (side / 2) as f32 * 4.6 - 6.9;
            let off = BLOCK / 2.0 - STREET + 0.5;
            let place = match side % 2 {
                0 => Vec3::new(off, 0.0, along),
                _ => Vec3::new(along, 0.0, off),
            };
            if part(0.0, 1.0) < 0.6 {
                tree(middle + place, part(0.7, 1.2), &mut small);
            }
            let half = [Vec3::new(0.85, 0.65, 2.0), Vec3::new(2.0, 0.65, 0.85)][side % 2];
            let road = place + [Vec3::X, Vec3::Z][side % 2] * 2.2;
            if part(0.0, 1.0) < 0.45 {
                small.push(standing(middle + road, half, 1.0));
            }
        }
    }
    let count = buildings.len() as u32;
    buildings.extend(small);
    City {
        boxes: buildings,
        buildings: count,
        trees,
    }
}

/// What the GPU chooses from, and how it draws them.
struct Kind {
    mesh: Mesh,
    culling: Culling,
    look: Pipeline,
    count: u32,
}

struct Occlusion {
    aspect: f32,
    pyramid: Pyramid,
    buildings: u32,
    kinds: [Kind; 2],
    slots: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    ground: Pipeline,
    level: Pipeline,
    camera: Camera,
    still: bool,
    hide: bool,
    /// The camera that chooses, if it is another one.
    kept: Option<Camera>,
    /// A place in [`SHOWN`].
    shown: Option<usize>,
    /// Frames that each slot had, and what the last finished one found.
    drawn: [bool; SLOTS],
    found: [Found; 2],
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let city = city();
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
    let boxes = gpu::buffer(context, gpu::bytes(&city.boxes), usage)?;
    let trees = gpu::buffer(context, gpu::bytes(&city.trees), usage)?;
    let pyramid = Pyramid::new(context, extent(context, 1080), &boxes)?;

    let storage = vk::DescriptorType::STORAGE_BUFFER;
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment),
        Slot::new(1, storage, vertex),
        Slot::new(2, storage, vertex),
        Slot::new(3, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let others = [
        Binding::Storage(&boxes),
        Binding::Storage(&trees),
        Binding::Texture(pyramid.image(), &exact),
    ];
    let sets = draw::uniform_sets(context, UNIFORM, &slots, &others)?;
    let constants = vk::PushConstantRange::default()
        .stage_flags(fragment)
        .size(12);
    let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
    let look = Look {
        fields: &[Field::Position, Field::Normal],
        records: Some(Records {
            bytes: 4,
            per_copy: true,
            fields: &[(vk::Format::R32_UINT, 0)],
        }),
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let box_stages = [
        Stage::new(vertex, shader!("rust/hizocclusion/box.vert.spv")),
        Stage::new(fragment, shader!("rust/hizocclusion/box.frag.spv")),
    ];
    let tree_stages = [
        Stage::new(vertex, shader!("rust/hizocclusion/tree.vert.spv")),
        Stage::new(fragment, shader!("rust/hizocclusion/tree.frag.spv")),
    ];
    let mut cube = Model::empty();
    cube.cuboid(Vec3::ZERO, Vec3::ONE, Vec3::ONE);
    let all = [0, cube.indices.len() as u32];
    let tree = rock();
    let levels = core::array::from_fn(|i| [tree.parts[i].first, tree.parts[i].count]);
    let kind = |model: &Model,
                objects: &Buffer,
                count: usize,
                levels,
                stages: &[Stage<'_>]|
     -> Result<_> {
        let count = count as u32;
        let depths = Some(pyramid.image());
        let look = Look {
            shaders: stages,
            ..look
        };
        Ok(Kind {
            mesh: Mesh::new(context, model)?,
            culling: Culling::new(context, objects, levels, count, Place::Device, depths)?,
            // The shaders read these fields and this set.
            look: unsafe { look.build(&layout) }?,
            count,
        })
    };
    let kinds = [
        kind(&cube, &boxes, city.boxes.len(), [all; LODS], &box_stages)?,
        kind(&tree, &trees, city.trees.len(), levels, &tree_stages)?,
    ];
    let ground_vertex = Stage::new(vertex, shader!("rust/hizocclusion/ground.vert.spv"));
    let streets = [BLOCK, STREET].map(f32::to_bits);
    let ground = Look {
        shaders: &[
            ground_vertex,
            Stage {
                constants: &streets,
                ..Stage::new(fragment, shader!("rust/hizocclusion/ground.frag.spv"))
            },
        ],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let level = Look {
        shaders: &[
            ground_vertex,
            Stage::new(fragment, shader!("rust/hizocclusion/level.frag.spv")),
        ],
        ..ground
    };
    let variant = context.variant.get();
    let above = variant == "above";
    Ok(Box::new(Occlusion {
        aspect: context.aspect(),
        buildings: city.buildings,
        kinds,
        slots: sets,
        // The shaders read this set and these constants.
        ground: unsafe { ground.build(&layout) }?,
        level: unsafe { level.build(&layout) }?,
        layout,
        pyramid,
        camera: if above { ABOVE } else { CAMERA },
        still: above,
        hide: variant != "outside",
        kept: above.then_some(CAMERA),
        shown: match variant {
            "first" => Some(0),
            "fifth" => Some(2),
            _ => None,
        },
        drawn: [false; SLOTS],
        found: Default::default(),
    }))
}

impl Sample for Occlusion {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Leave out what is hidden", &mut self.hide);
        let mut kept = self.kept.is_some();
        if rows.switch("Keep the choice", &mut kept) {
            self.kept = kept.then_some(self.camera);
        }
        let names = SHOWN.map(|level| format!("level {level}"));
        let mut choices = Vec::from([(None, "no")]);
        choices.extend((0..).zip(&names).map(|(at, name)| (Some(at), &**name)));
        rows.pick("Show the depths", &mut self.shown, &choices);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.hide ^= input.pressed(button::CROSS);
        if input.pressed(button::SQUARE) {
            self.kept = match self.kept {
                None => Some(self.camera),
                Some(_) => None,
            };
        }
        if input.pressed(button::TRIANGLE) {
            let next = self.shown.map_or(0, |at| at + 1);
            self.shown = (next < SHOWN.len()).then_some(next);
        }
        let sticks = [input.left, input.right].concat();
        self.still |= sticks.iter().any(|&part| part != 0.0);
        if !self.still {
            self.camera.position.z += DRIFT * seconds;
        }
        self.camera.step(input, seconds);
        if input.pressed(button::CIRCLE) {
            (self.camera, self.still) = (CAMERA, false);
        }
        let place = &mut self.camera.position;
        place.y = place.y.clamp(1.0, 400.0);
    }

    fn mode(&self) -> &'static str {
        match (self.hide, self.kept) {
            (false, None) => "only the camera's view",
            (false, Some(_)) => "only the view, kept",
            (true, None) => "nothing hidden",
            (true, Some(_)) => "nothing hidden, kept",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from(self.pyramid.passes());
        passes.push(self.kinds[0].culling.pass("culling"));
        passes
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let drawn = |found: Found| found.levels.iter().sum::<u32>().into();
        let [boxes, trees] = self.found;
        [
            ("boxes", drawn(boxes)),
            ("hidden boxes", boxes.hidden.into()),
            ("trees", drawn(trees)),
            ("hidden trees", trees.hidden.into()),
        ]
        .into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        if core::mem::replace(&mut self.drawn[slot], true) {
            for (found, kind) in self.found.iter_mut().zip(&self.kinds) {
                *found = unsafe { kind.culling.found(slot) }?;
            }
        }
        let matrices = [self.camera.projection(self.aspect), self.camera.view()];
        let vectors = [self.camera.eye().extend(1.0), LIGHT.normalize().extend(0.0)];
        let chooses = self.kept.unwrap_or(self.camera);
        unsafe {
            let uniform = &self.slots[slot].0;
            uniform.write(0, gpu::bytes(&floats(&matrices, &vectors)))?;
            self.pyramid
                .run(frame, &chooses, self.aspect, self.buildings);
            for kind in &self.kinds {
                let mut view = View::new(&chooses, self.aspect, LIMITS, kind.count);
                view.hide = self.hide;
                kind.culling.run(frame, slot, &view)?;
            }
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            draw::bind(frame, &self.layout, 0, &self.slots[slot].1);
            if let Some(shown) = self.shown {
                let words = [SHOWN[shown], CAMERA.near.to_bits(), 0];
                draw::push(frame, &self.layout, vk::ShaderStageFlags::FRAGMENT, &words);
                frame.bind_pipeline(&self.level, &[]);
                draw::cover(frame);
                return Ok(());
            }
            for kind in &self.kinds {
                frame.bind_pipeline(&kind.look, &[]);
                kind.mesh.bind(frame);
                for level in 0..LODS {
                    kind.culling.draw(frame, slot, level);
                }
            }
            frame.bind_pipeline(&self.ground, &[]);
            draw::cover(frame);
        }
        Ok(())
    }
}
