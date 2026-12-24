// SPDX-License-Identifier: GPL-3.0-or-later
//! Shadows from rays that the fragment shader sends to the light.
use super::Entry;
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh},
    gpu::{self, shader},
    input::{Input, button},
    model::{Model, Vertex, floats},
    run::WAIT_NS,
};
use alloc::{boxed::Box, vec::Vec};
use core::f32::consts::TAU;
use glam::{Mat4, Vec2, Vec3, Vec4};
use ps5_vulkan::{
    AccelerationStructure, Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline,
    PipelineLayout, Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "rayquery",
    title: "Ray queries",
    about: "Shadows from rays that the fragment shader traces",
    needs: |extras| extras.rays,
    whole_pad: false,
    // One less than the others with a light like this. The original's second
    // descriptor set reads the uniforms of the first, so its picture shows the
    // light of the frame before.
    frames: 298,
    controls: "left stick turns, right stick zooms, Cross stops the light, Circle resets the \
               camera",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 3.0, -10.0),
    far: 512.0,
    ..Camera::ORBIT
};
/// Turns of the light per second.
const SPEED: f32 = 0.25 * 0.25;

struct RayQuery {
    aspect: f32,
    mesh: Mesh,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    pipeline: Pipeline,
    camera: Camera,
    turn: f32,
    stop: bool,
}

/// Arrange the triangles of a model for rays, in one instance.
fn structure(context: &Context<'_>, model: &Model) -> Result<AccelerationStructure> {
    let device = context.device;
    let make = |data| {
        let usage = vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
            | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
        let buffer = gpu::buffer(context, data, usage)?;
        let address = vk::DeviceOrHostAddressConstKHR {
            device_address: buffer.address()?,
        };
        Result::Ok((buffer, address))
    };
    let geometry =
        vk::AccelerationStructureGeometryKHR::default().flags(vk::GeometryFlagsKHR::OPAQUE);
    let (_vertices, vertex_data) = make(gpu::bytes(&model.vertices))?;
    let (_indices, index_data) = make(gpu::bytes(&model.indices))?;
    let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
        .vertex_format(vk::Format::R32G32B32_SFLOAT)
        .vertex_data(vertex_data)
        .vertex_stride(size_of::<Vertex>() as u64)
        .max_vertex(model.vertices.len() as u32 - 1)
        .index_type(vk::IndexType::UINT32)
        .index_data(index_data);
    let shape = geometry
        .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
        .geometry(vk::AccelerationStructureGeometryDataKHR { triangles });
    let count = model.indices.len() as u32 / 3;
    // The model has no index outside of its vertices, and the buffers live
    // until the end of this function.
    let shape = unsafe { AccelerationStructure::build(device, WAIT_NS, shape, count, &[]) }?;

    let address = shape.address()?;
    let (zero, one) = (0, 1.0_f32.to_bits());
    let instance = [
        // Rows of its place in the scene.
        [one, zero, zero, zero],
        [zero, one, zero, zero],
        [zero, zero, one, zero],
        [
            // Every ray sees it, from both sides.
            0xFF << 24,
            vk::GeometryInstanceFlagsKHR::TRIANGLE_FACING_CULL_DISABLE.as_raw() << 24,
            address as u32,
            (address >> 32) as u32,
        ],
    ];
    let (_instance, data) = make(gpu::bytes(&instance))?;
    let instances = vk::AccelerationStructureGeometryInstancesDataKHR::default().data(data);
    let scene = geometry
        .geometry_type(vk::GeometryTypeKHR::INSTANCES)
        .geometry(vk::AccelerationStructureGeometryDataKHR { instances });
    // The instance refers to the structure above, which is kept.
    Ok(unsafe { AccelerationStructure::build(device, WAIT_NS, scene, 1, &[&shape]) }?)
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let path = "assets/models/ps5/shadowscene_columns.gltf";
    let mut model = Model::read(context.platform, path)?;
    model.bake();
    model.flip();
    let scene = structure(context, &model)?;
    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex),
        Slot::new(1, vk::DescriptorType::ACCELERATION_STRUCTURE_KHR, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("rayquery/scene.vert.spv")),
            Stage::new(fragment, shader!("rayquery/scene.frag.spv")),
        ],
        fields: &[Field::Position, Field::Texture, Field::Color, Field::Normal],
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    Ok(Box::new(RayQuery {
        aspect: context.aspect(),
        mesh: Mesh::new(context, &model)?,
        uniforms: draw::uniform_sets(context, 3 * 64 + 16, &slots, &[Binding::Scene(&scene)])?,
        // The shaders read these fields and this set.
        pipeline: unsafe { look.build(&layout) }?,
        layout,
        camera: CAMERA,
        turn: 0.0,
        stop: false,
    }))
}

impl RayQuery {
    fn light(&self) -> Vec4 {
        let around = Vec2::from_angle(self.turn * TAU);
        Vec4::new(
            around.x * 40.0,
            around.y * 20.0 - 50.0,
            around.y * 5.0 + 25.0,
            0.0,
        )
    }
}

impl Sample for RayQuery {
    fn step(&mut self, input: &Input, seconds: f32) {
        self.stop ^= input.pressed(button::CROSS);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        if !self.stop {
            self.turn = (self.turn + SPEED * seconds) % 1.0;
        }
    }

    fn background(&self) -> [f32; 4] {
        [0.0, 0.0, 0.2, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (buffer, set) = &self.uniforms[slot];
        let matrices = [
            self.camera.projection(self.aspect),
            self.camera.view(),
            Mat4::IDENTITY,
        ];
        let values = floats(&matrices, &[self.light()]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            buffer.write(0, gpu::bytes(&values))?;
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, set);
            self.mesh.draw(frame, 1);
        }
        Ok(())
    }
}
