// SPDX-License-Identifier: GPL-3.0-or-later
//! A square kilometer of mountains. The GPU cuts each patch into as many
//! triangles as its size on the screen needs.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    culling::View,
    draw::{self, Look, Records},
    gpu::{self, Shape, shader},
    input::{Input, button},
    model::floats,
    window::Rows,
};
use alloc::{boxed::Box, format, vec, vec::Vec};
use glam::{Vec2, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, Place,
    Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "terraintessellation",
    group: Group::Graphics,
    title: "Terrain",
    about: "Mountains whose triangles the GPU makes, as many as the screen needs",
    needs: |_| true,
    whole_pad: false,
    frames: 120,
    controls: "left stick flies, right stick looks, Cross changes between tessellation and \
               meshes of fixed sizes, Square changes the detail, Triangle colors the density and \
               draws the edges, Circle resets the camera",
    create,
};

/// Fixed meshes, the density, and large and small triangles.
pub const VARIANTS: &[&str] = &["mesh", "density", "coarse", "fine"];

/// Texels in a row of the heights, and rows.
pub const TEXELS: u32 = 2048;
const FORMAT: vk::Format = vk::Format::R16_UNORM;
/// In meters.
const SIDE: f32 = 1024.0;
const HEIGHT: f32 = 230.0;
/// Patches in a row, and rows.
const PATCHES: u32 = 64;
/// Patches in one draw. With all parts they have less than 65536 vertices, and
/// llvmpipe draws nonsense with more.
const GROUP: u32 = 8;
/// Pixels between two vertices, on a screen of 2160 lines.
const TARGETS: [f32; 3] = [48.0, 16.0, 7.0];
/// Squares in a row of the fixed meshes.
const MESHES: [u32; 6] = [2, 4, 8, 16, 32, 64];
const LIGHT: Vec3 = Vec3::new(0.62, 0.42, -0.46);
const BACKGROUND: [f32; 4] = [0.62, 0.70, 0.80, 1.0];
/// Two matrices, eight vectors, seven numbers and padding.
const UNIFORM: usize = (2 * 16 + 8 * 4 + 8) * 4;
/// The camera stays this far over the land.
const OVER: f32 = 4.0;

const CAMERA: Camera = Camera {
    // The opposite of where it is, except for its height.
    position: Vec3::new(-20.0, 74.0, -440.0),
    rotation: Vec3::new(-6.0, 0.0, 0.0),
    angle: 55.0,
    near: 0.5,
    far: 2500.0,
    flip: true,
    walk: Some(45.0),
};

/// From 0 to 1 for whole numbers, as in noise.glsl.
fn random(x: i32, y: i32) -> f32 {
    let n = ((x as u32).wrapping_mul(1_597_334_677) ^ (y as u32).wrapping_mul(3_812_015_801))
        .wrapping_mul(1_597_334_677);
    ((n ^ (n >> 15)) >> 8) as f32 / 16_777_215.0
}

fn noise(place: Vec2) -> f32 {
    let corner = place.floor();
    let part = place - corner;
    let part = part * part * (3.0 - 2.0 * part);
    let (x, y) = (corner.x as i32, corner.y as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |y| mix(random(x, y), random(x + 1, y), part.x);
    mix(row(y), row(y + 1), part.y)
}

/// The height of the land from 0 to 1. Its corners are at 0 and 1. The shader
/// `height.comp` does the same.
pub fn height(place: Vec2) -> f32 {
    let (mut sum, mut size, mut part) = (0.0, 0.5, 1.0);
    let mut at = place * 5.0 + 17.0;
    for _ in 0..8 {
        let ridge = 1.0 - (2.0 * noise(at) - 1.0).abs();
        let ridge = ridge * ridge * part;
        sum += ridge * size;
        part = (ridge * 1.7).clamp(0.0, 1.0);
        size *= 0.5;
        at = at * 2.0 + 31.0;
    }
    let middle = 0.5 + (noise(Vec2::new(3.0, place.y * 5.0 + 9.0)) - 0.5) * 0.22;
    let away = (((place.x - middle).abs() - 0.015) / 0.24).clamp(0.0, 1.0);
    let away = away * away * (3.0 - 2.0 * away);
    (sum * (0.10 + 0.90 * away) + 0.02).clamp(0.0, 1.0)
}

/// The height in meters at a place of the world.
fn ground(place: Vec2) -> f32 {
    height((place / SIDE + 0.5).clamp(Vec2::ZERO, Vec2::ONE)) * HEIGHT
}

/// Let the GPU find all heights, two in each word.
pub fn heights(context: &Context<'_>, more: vk::BufferUsageFlags) -> Result<Buffer> {
    let device = context.device;
    let compute = vk::ShaderStageFlags::COMPUTE;
    let kind = vk::DescriptorType::STORAGE_BUFFER;
    let slots = DescriptorLayout::new(device, &[Slot::new(0, kind, compute)])?;
    let words = vk::PushConstantRange::default()
        .stage_flags(compute)
        .size(16);
    let layout = PipelineLayout::new(device, &[&slots], &[words])?;
    let code = shader!("rust/terraintessellation/height.comp.spv");
    // The shader has this set and this constant.
    let pipeline = unsafe { crate::watch::compute(&layout, &Stage::new(compute, code)) }?;
    let size = (TEXELS * TEXELS * 2) as usize;
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_SRC | more;
    let buffer = Buffer::new(device, size, usage, Place::Device)?;
    let set = DescriptorSet::new(&slots, &[Binding::Storage(&buffer)])?;
    let point = vk::PipelineBindPoint::COMPUTE;
    let done = vk::MemoryBarrier::default()
        .src_access_mask(vk::AccessFlags::SHADER_WRITE)
        .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
    // It ends before anything else uses the buffer.
    unsafe {
        device.run(crate::run::WAIT_NS, |api, commands| {
            api.cmd_bind_pipeline(commands, point, pipeline.raw());
            let sets = [set.raw()];
            api.cmd_bind_descriptor_sets(commands, point, layout.raw(), 0, &sets, &[]);
            let settings = gpu::bytes(&[TEXELS; 4]);
            api.cmd_push_constants(commands, layout.raw(), compute, 0, settings);
            api.cmd_dispatch(commands, TEXELS * TEXELS / 2 / 64, 1, 1);
            api.cmd_pipeline_barrier(
                commands,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[done],
                &[],
                &[],
            );
        })
    }?;
    Ok(buffer)
}

fn relief(context: &Context<'_>) -> Result<Image> {
    let extent = vk::Extent2D {
        width: TEXELS,
        height: TEXELS,
    };
    let heights = heights(context, vk::BufferUsageFlags::empty())?;
    gpu::paint(context, FORMAT, extent, &heights, false)
}

/// Filled, and only its edges if the GPU can draw those.
struct Way {
    faces: Pipeline,
    edges: Option<Pipeline>,
}

struct SlotParts {
    uniform: Buffer,
    set: DescriptorSet,
    /// The patches that the fixed meshes draw, one size after the other.
    list: Buffer,
}

struct Terrain {
    aspect: f32,
    screen: f32,
    slots: Vec<SlotParts>,
    layout: PipelineLayout,
    /// Without it, the GPU cannot tessellate.
    patches: Option<Way>,
    mesh: Way,
    sky: Pipeline,
    most: f32,
    camera: Camera,
    fixed: bool,
    detail: usize,
    density: bool,
    /// How many patches of each fixed mesh this frame has.
    counts: [u32; MESHES.len()],
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let control = vk::ShaderStageFlags::TESSELLATION_CONTROL;
    let evaluation = vk::ShaderStageFlags::TESSELLATION_EVALUATION;
    let can = context.features.tessellation_shader == vk::TRUE;
    let mut all = vertex | fragment;
    if can {
        all |= control | evaluation;
    }
    let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, all),
        Slot::new(1, kind, all),
        Slot::new(2, kind, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let constants = vk::PushConstantRange::default()
        .stage_flags(vertex)
        .size(16);
    let layout = PipelineLayout::new(device, &[&slots], &[constants])?;

    let relief = relief(context)?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
    let path = "assets/textures/ps5/texturearray_rocks_rgba.ktx";
    let rocks = gpu::read(context, path, Shape::Array)?;
    let repeat = vk::SamplerAddressMode::REPEAT;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, repeat, 8.0)?;
    let others = [
        Binding::Texture(&relief, &smooth),
        Binding::Texture(&rocks, &sampler),
    ];
    let sets = draw::uniform_sets(context, UNIFORM, &slots, &others)?;
    let empty = vec![0; (PATCHES * PATCHES * 4) as usize];
    let slots = sets.into_iter().map(|(uniform, set)| {
        let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
        let list = Buffer::with(device, &empty, usage)?;
        Ok(SlotParts { uniform, set, list })
    });

    let code = shader!("rust/terraintessellation/land.frag.spv");
    let (faces, edges) = (
        Stage::new(fragment, code),
        Stage {
            constants: &[1],
            ..Stage::new(fragment, code)
        },
    );
    let lines = context.features.fill_mode_non_solid == vk::TRUE;
    let way = |stages: &[Stage<'_>], look: Look<'_>| -> Result<Way> {
        let build = |last, mode| {
            let mut shaders = stages.to_vec();
            shaders.push(last);
            let look = Look {
                shaders: &shaders,
                mode,
                colors: &[context.color],
                depth: context.depth,
                ..look
            };
            // The shaders have this set and this constant.
            unsafe { look.build(&layout) }
        };
        Ok(Way {
            faces: build(faces, vk::PolygonMode::FILL)?,
            edges: match lines {
                true => Some(build(edges, vk::PolygonMode::LINE)?),
                false => None,
            },
        })
    };
    let code = shader!("rust/terraintessellation/patch.vert.spv");
    let stages = [
        Stage::new(vertex, code),
        Stage::new(control, shader!("rust/terraintessellation/patch.tesc.spv")),
        Stage::new(
            evaluation,
            shader!("rust/terraintessellation/patch.tese.spv"),
        ),
    ];
    let look = Look {
        points: 4,
        shape: vk::PrimitiveTopology::PATCH_LIST,
        ..Look::DEFAULT
    };
    let patches = match can {
        true => Some(way(&stages, look)?),
        false => None,
    };
    let code = shader!("rust/terraintessellation/mesh.vert.spv");
    let look = Look {
        records: Some(Records {
            bytes: 4,
            per_copy: true,
            fields: &[(vk::Format::R32_UINT, 0)],
        }),
        ..Look::DEFAULT
    };
    let mesh = way(&[Stage::new(vertex, code)], look)?;
    let sky = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/terraintessellation/sky.vert.spv")),
            Stage::new(fragment, shader!("rust/terraintessellation/sky.frag.spv")),
        ],
        hides: false,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let most = context
        .device
        .properties()
        .limits
        .max_tessellation_generation_level;
    let variant = context.variant.get();
    Ok(Box::new(Terrain {
        aspect: context.aspect(),
        screen: context.extent.height as f32,
        slots: slots.collect::<Result<_>>()?,
        patches,
        mesh,
        sky: unsafe { sky.build(&layout) }?,
        layout,
        most: most.clamp(1, 64) as f32,
        camera: CAMERA,
        fixed: variant == "mesh" || !can,
        detail: match variant {
            "coarse" => 0,
            "fine" => 2,
            _ => 1,
        },
        density: variant == "density",
        counts: [0; MESHES.len()],
    }))
}

impl Terrain {
    /// Pixels of a meter that is a meter away.
    fn zoom(&self) -> f32 {
        self.camera.projection(self.aspect).y_axis.y.abs() * self.screen / 2.0
    }

    fn target(&self) -> f32 {
        TARGETS[self.detail] * self.screen / 2160.0
    }

    fn uniform(&self, view: &View) -> Vec<f32> {
        let matrices = [self.camera.projection(self.aspect), self.camera.view()];
        let mut vectors = Vec::from(view.planes);
        vectors.extend([view.eye.extend(1.0), LIGHT.normalize().extend(0.0)]);
        let mut values = floats(&matrices, &vectors);
        let patches = PATCHES as f32;
        values.extend([SIDE, HEIGHT, patches, self.zoom(), self.target(), self.most]);
        // The shaders read it as an integer.
        values.extend([f32::from_bits(self.density.into()), 0.0]);
        values
    }

    /// The patches that the camera may see, for each size of the fixed meshes.
    fn lists(&self, view: &View) -> [Vec<u32>; MESHES.len()] {
        let mut lists = [const { Vec::new() }; MESHES.len()];
        let size = SIDE / PATCHES as f32;
        let reach = self.zoom() * size / self.target();
        for number in 0..PATCHES * PATCHES {
            let at = Vec2::new((number % PATCHES) as f32, (number / PATCHES) as f32) + 0.5;
            let place = at * size - SIDE / 2.0;
            // Every height is possible in it.
            let ball = Vec3::new(place.x, HEIGHT / 2.0, place.y);
            let radius = Vec2::new(size * 0.71, HEIGHT / 2.0).length();
            if view.choose(ball.extend(radius)).is_none() {
                continue;
            }
            let away = Vec3::new(place.x, ground(place), place.y).distance(view.eye);
            let parts = reach / (away - size / 2.0).max(1.0);
            let mesh = MESHES.iter().position(|&squares| squares as f32 >= parts);
            lists[mesh.unwrap_or(MESHES.len() - 1)].push(number);
        }
        lists
    }

    /// # Safety
    /// The set must be bound in the pass of the screen.
    unsafe fn land(&self, frame: &mut Recording, slot: usize, edges: bool) {
        let way = match &self.patches {
            Some(way) if !self.fixed => way,
            _ => &self.mesh,
        };
        let pipeline = match edges {
            true => way.edges.as_ref(),
            false => Some(&way.faces),
        };
        let Some(pipeline) = pipeline else {
            return;
        };
        unsafe {
            frame.bind_pipeline(pipeline, &[]);
            if !self.fixed {
                let (api, commands) = frame.raw();
                for first in (0..PATCHES * PATCHES).step_by(GROUP as usize) {
                    api.cmd_draw(commands, GROUP * 4, 1, first * 4, 0);
                }
                return;
            }
            draw::records(frame, 0, &self.slots[slot].list);
            let mut first = 0;
            for (&squares, &count) in MESHES.iter().zip(&self.counts) {
                let vertex = vk::ShaderStageFlags::VERTEX;
                draw::push(frame, &self.layout, vertex, &[squares; 4]);
                let vertices = (squares + 2) * (squares + 2) * 6;
                let (api, commands) = frame.raw();
                if count > 0 {
                    api.cmd_draw(commands, vertices, count, 0, first);
                }
                first += count;
            }
        }
    }
}

impl Sample for Terrain {
    fn settings(&mut self, rows: &mut Rows) {
        if self.patches.is_some() {
            let ways = [(false, "tessellation"), (true, "fixed meshes")];
            rows.pick("Ground", &mut self.fixed, &ways);
        }
        let details = TARGETS.map(|pixels| format!("{pixels:.0} pixels an edge"));
        rows.choice("Detail", &mut self.detail, &details);
        rows.switch("Show the density", &mut self.density);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.fixed ^= input.pressed(button::CROSS);
        self.fixed |= self.patches.is_none();
        self.density ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::SQUARE) {
            self.detail = (self.detail + 1) % TARGETS.len();
        }
        self.camera.step(input, seconds);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        // Stay over the land.
        let place = &mut self.camera.position;
        let most = SIDE / 2.0 - 2.0;
        (place.x, place.z) = (place.x.clamp(-most, most), place.z.clamp(-most, most));
        let least = ground(Vec2::new(-place.x, -place.z)) + OVER;
        place.y = place.y.clamp(least, HEIGHT * 1.8);
    }

    fn background(&self) -> [f32; 4] {
        BACKGROUND
    }

    fn mode(&self) -> &'static str {
        match (&self.patches, self.fixed) {
            (None, _) => "fixed meshes, no tessellation",
            (_, true) => "fixed meshes",
            (_, false) => "tessellation",
        }
    }

    unsafe fn prepare(&mut self, _: &mut Recording, slot: usize) -> Result<()> {
        let view = View::new(&self.camera, self.aspect, [0.0; 4], 0);
        let own = &self.slots[slot];
        // The GPU finished the last frame of this slot.
        unsafe { own.uniform.write(0, gpu::bytes(&self.uniform(&view))) }?;
        if self.fixed {
            let lists = self.lists(&view);
            unsafe { own.list.write(0, gpu::bytes(&lists.concat())) }?;
            self.counts = lists.map(|list| list.len() as u32);
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            draw::bind(frame, &self.layout, 0, &self.slots[slot].set);
            self.land(frame, slot, false);
            if self.density {
                self.land(frame, slot, true);
            }
            frame.bind_pipeline(&self.sky, &[]);
            draw::cover(frame);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_starts_over_a_valley() {
        let place = Vec2::new(-CAMERA.position.x, -CAMERA.position.z);
        assert!(ground(place) + OVER < CAMERA.position.y);
        let all = (0..4096).map(|i| height(Vec2::new((i % 64) as f32, (i / 64) as f32) / 64.0));
        let most = all.fold(0.0, f32::max);
        assert!((0.55..=1.0).contains(&most), "{most}");
    }
}
