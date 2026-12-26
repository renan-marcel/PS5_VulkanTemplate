// SPDX-License-Identifier: GPL-3.0-or-later
//! Particles that a compute shader moves, and that never leave the GPU.
use super::{Entry, Group};
use crate::{
    Context, Result, SLOTS, Sample,
    draw::{self, Blend, Look, Records},
    gpu::{self, Shape, shader},
    input::{Input, button},
    metrics::Pass,
    random::Random,
    window::Rows,
};
use alloc::{boxed::Box, vec::Vec};
use core::f32::consts::TAU;
use glam::Vec2;
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot,
    Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "computeparticles",
    group: Group::Graphics,
    title: "Compute particles",
    about: "Particles moved by a compute shader and drawn as points",
    needs: |_| true,
    whole_pad: false,
    frames: 300,
    controls: "the particles follow a moving point, or the left stick after Cross",
    create,
};

const PARTICLES: u32 = 256 * 1024;
/// Particles per group of the shader.
const GROUP: u32 = 256;
/// Position, speed and place in the color table.
type Particle = [f32; 8];

struct ComputeParticles {
    /// Each frame reads the other one and writes its own.
    particles: Vec<Buffer>,
    uniforms: Vec<Buffer>,
    move_sets: Vec<DescriptorSet>,
    move_layout: PipelineLayout,
    advance: Pipeline,
    look_set: DescriptorSet,
    look_layout: PipelineLayout,
    show: Pipeline,
    /// Seconds of the current frame.
    passed: f32,
    first: bool,
    /// Time until the point starts to move.
    rest: f32,
    turn: f32,
    by_hand: bool,
    target: [f32; 2],
}

fn scatter() -> Vec<Particle> {
    let mut random = Random::new();
    let particle = |_| {
        let x = random.unit() * 2.0 - 1.0;
        let y = random.unit() * 2.0 - 1.0;
        [x, y, 0.0, 0.0, x / 2.0, 0.0, 0.0, 0.0]
    };
    (0..PARTICLES).map(particle).collect()
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let compute = vk::ShaderStageFlags::COMPUTE;
    let start = scatter();
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::VERTEX_BUFFER;
    let particles = (0..SLOTS)
        .map(|_| gpu::buffer(context, gpu::bytes(&start), usage))
        .collect::<Result<Vec<_>>>()?;
    let uniforms = gpu::uniforms(context, 16)?;
    let storage = vk::DescriptorType::STORAGE_BUFFER;
    let slots = [
        Slot::new(0, storage, compute),
        Slot::new(1, storage, compute),
        Slot::new(2, vk::DescriptorType::UNIFORM_BUFFER, compute),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let mut move_sets = Vec::new();
    for (slot, uniform) in uniforms.iter().enumerate() {
        let before = &particles[(slot + SLOTS - 1) % SLOTS];
        let bindings = [
            Binding::Storage(before),
            Binding::Storage(&particles[slot]),
            Binding::Uniform(uniform),
        ];
        move_sets.push(DescriptorSet::new(&slots, &bindings)?);
    }
    let move_layout = PipelineLayout::new(device, &[&slots], &[])?;
    let shader = Stage::new(compute, shader!("computeparticles/particle.comp.spv"));

    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let texture = |path| gpu::read(context, path, Shape::Flat);
    let dot = texture("assets/textures/ps5/particle01_rgba.ktx")?;
    let gradient = texture("assets/textures/ps5/particle_gradient_rgba.ktx")?;
    let repeat = vk::SamplerAddressMode::REPEAT;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, repeat, 1.0)?;
    let picture = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let slots = [0, 1].map(|binding| Slot::new(binding, picture, fragment));
    let slots = DescriptorLayout::new(device, &slots)?;
    let bindings = [
        Binding::Texture(&dot, &sampler),
        Binding::Texture(&gradient, &sampler),
    ];
    let look_set = DescriptorSet::new(&slots, &bindings)?;
    let look_layout = PipelineLayout::new(device, &[&slots], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("computeparticles/particle.vert.spv")),
            Stage::new(fragment, shader!("computeparticles/particle.frag.spv")),
        ],
        records: Some(Records {
            bytes: size_of::<Particle>() as u32,
            per_copy: false,
            fields: &[
                (vk::Format::R32G32_SFLOAT, 0),
                (vk::Format::R32G32B32A32_SFLOAT, 16),
            ],
        }),
        shape: vk::PrimitiveTopology::POINT_LIST,
        hidden: false,
        hides: false,
        blend: Blend::Add,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    Ok(Box::new(ComputeParticles {
        particles,
        uniforms,
        move_sets,
        // The shaders read these records and these sets.
        advance: unsafe { crate::watch::compute(&move_layout, &shader) }?,
        move_layout,
        look_set,
        show: unsafe { look.build(&look_layout) }?,
        look_layout,
        passed: 0.0,
        first: true,
        rest: 20.0,
        turn: 0.0,
        by_hand: false,
        target: [0.0; 2],
    }))
}

impl Sample for ComputeParticles {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Follow the left stick", &mut self.by_hand);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.by_hand ^= input.pressed(button::CROSS);
        // The first frame of the original advances one second.
        self.passed = match core::mem::take(&mut self.first) {
            true => 1.0,
            false => seconds,
        };
        if self.by_hand {
            self.target = input.left;
            return;
        }
        if self.rest > 0.0 {
            self.rest -= self.passed * 5.0;
        } else {
            self.turn += self.passed * 0.04;
            if self.turn > 1.0 {
                self.turn = 0.0;
            }
        }
        self.target = [Vec2::from_angle(self.turn * TAU).y * 0.75, 0.0];
    }

    fn background(&self) -> [f32; 4] {
        [0.025, 0.025, 0.025, 1.0]
    }

    fn needs(&self) -> u32 {
        u32::MAX
    }

    fn passes(&self) -> Vec<Pass> {
        let extent = Default::default();
        let name = "simulation";
        [Pass { name, extent }].into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let [x, y] = self.target;
        // The shader reads the last one as an integer.
        let values = [self.passed * 2.5, x, y, f32::from_bits(PARTICLES)];
        let set = &self.move_sets[slot];
        frame.keep(set);
        let work = vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::VERTEX_INPUT;
        let written = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(
                vk::AccessFlags::SHADER_READ | vk::AccessFlags::VERTEX_ATTRIBUTE_READ,
            )];
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            self.uniforms[slot].write(0, gpu::bytes(&values))?;
            frame.bind_pipeline(&self.advance, &[]);
            let (api, commands) = frame.raw();
            let point = vk::PipelineBindPoint::COMPUTE;
            let none = vk::DependencyFlags::empty();
            // The previous frame may still read what this one overwrites.
            api.cmd_pipeline_barrier(
                commands,
                work,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                none,
                &[],
                &[],
                &[],
            );
            let layout = self.move_layout.raw();
            api.cmd_bind_descriptor_sets(commands, point, layout, 0, &[set.raw()], &[]);
            api.cmd_dispatch(commands, PARTICLES / GROUP, 1, 1);
            // For this frame's drawing and the next frame's shader.
            let from = vk::PipelineStageFlags::COMPUTE_SHADER;
            api.cmd_pipeline_barrier(commands, from, work, none, &written, &[], &[]);
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            frame.bind_pipeline(&self.show, &[]);
            draw::bind(frame, &self.look_layout, 0, &self.look_set);
            draw::records(frame, 0, &self.particles[slot]);
            let (api, commands) = frame.raw();
            api.cmd_draw(commands, PARTICLES, 1, 0, 0);
        }
        Ok(())
    }
}
