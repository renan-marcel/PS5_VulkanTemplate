// SPDX-License-Identifier: GPL-3.0-or-later
//! A field of rocks. The GPU leaves out those that the camera does not see, and
//! chooses how fine each of the others is.
use super::{Entry, Group};
use crate::{
    Context, Result, SLOTS, Sample,
    camera::Camera,
    culling::{Culling, Found, LODS, Object, View},
    draw::{self, Field, Look, Mesh, Records},
    gpu::{self, Shape, shader},
    input::{Input, button},
    metrics::Pass,
    model::{Model, Part, floats},
    random::Random,
    window::Rows,
};
use alloc::{boxed::Box, format, vec, vec::Vec};
use core::f32::consts::TAU;
use glam::{Mat4, Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Place, Recording,
    Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "computecullandlod",
    group: Group::Graphics,
    title: "Culling and detail",
    about: "Up to 250,000 rocks, and the GPU chooses which to draw and how fine",
    needs: |_| true,
    whole_pad: false,
    frames: 180,
    controls: "left stick turns, right stick zooms, Cross turns the culling on and off, Square \
               changes how many rocks there are, Triangle colors the levels of detail, Circle \
               resets the camera",
    create,
};

/// Without culling, the colors of the levels, the fewest and the most rocks.
pub const VARIANTS: &[&str] = &["all", "colors", "fewest", "most"];

const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 3.0, -70.0),
    rotation: Vec3::new(-7.0, 20.0, 0.0),
    near: 0.5,
    far: 1200.0,
    flip: true,
    ..Camera::ORBIT
};
/// Degrees that the camera turns in a second.
const DRIFT: f32 = 2.0;
const LIGHT: Vec3 = Vec3::new(0.62, 0.38, 0.45);
const COUNTS: [u32; 5] = [10_000, 25_000, 50_000, 100_000, 250_000];
/// Where the rocks are, seen from the middle of the ring.
const RING: [f32; 2] = [24.0, 420.0];
const THICK: f32 = 26.0;
/// On a screen of 2160 lines, levels end at a radius of about 210, 85, 30 and 9
/// pixels.
const LIMITS: [f32; LODS - 1] = [9.0, 22.0, 62.0, 208.0];
/// Three matrices, two vectors, the time and padding.
const UNIFORM: usize = (3 * 16 + 3 * 4) * 4;

/// Numbers from 0 to 1 at whole places, and smooth between them.
pub fn noise(at: Vec3) -> f32 {
    let hash = |x: i32, y: i32, z: i32| {
        let mut h = (x as u32).wrapping_mul(0x9e37_79b1)
            ^ (y as u32).wrapping_mul(0x85eb_ca77)
            ^ (z as u32).wrapping_mul(0xc2b2_ae3d);
        h = (h ^ (h >> 15)).wrapping_mul(0x27d4_eb2f);
        ((h ^ (h >> 13)) & 0xffff) as f32 / 65535.0
    };
    let whole = at.floor();
    let part = at - whole;
    let part = part * part * (3.0 - 2.0 * part);
    let [x, y, z] = whole.to_array().map(|v| v as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |y, z| mix(hash(x, y, z), hash(x + 1, y, z), part.x);
    let sheet = |z| mix(row(y, z), row(y + 1, z), part.y);
    mix(sheet(z), sheet(z + 1), part.z)
}

/// One rock in a ball with a radius of one. Each part is a level of detail, and
/// all of them share the vertices.
pub fn rock() -> Model {
    // Twelve corners, and twenty triangles between them.
    let t = (1.0 + libm::sqrtf(5.0)) / 2.0;
    let corners = [
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ];
    let mut points: Vec<_> = corners.map(|c| Vec3::from(c).normalize()).into();
    let mut faces: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    // Each finer level adds a point in the middle of every edge.
    let mut levels = Vec::from([faces.clone()]);
    for _ in 1..LODS {
        let mut edges: Vec<[u32; 3]> = Vec::new();
        for &[a, b, c] in &faces {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                if from < to {
                    edges.push([from, to, 0]);
                }
            }
        }
        edges.sort_unstable();
        for edge in &mut edges {
            edge[2] = points.len() as u32;
            let middle = points[edge[0] as usize] + points[edge[1] as usize];
            points.push(middle.normalize());
        }
        let between = |a: u32, b: u32| {
            let key = (a.min(b), a.max(b));
            let at = edges.binary_search_by_key(&key, |edge| (edge[0], edge[1]));
            edges[at.unwrap_or_default()][2]
        };
        faces = (faces.iter())
            .flat_map(|&[a, b, c]| {
                let (ab, bc, ca) = (between(a, b), between(b, c), between(c, a));
                [[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]
            })
            .collect();
        levels.push(faces.clone());
    }
    for point in &mut points {
        let p = *point;
        let bumps = noise(p * 1.7 + 11.0) * 0.55
            + noise(p * 4.1 + 37.0) * 0.22
            + noise(p * 9.3 + 71.0) * 0.08;
        *point = p * (0.55 + bumps);
    }
    let most = points.iter().map(|p| p.length()).fold(0.0, f32::max);
    // The normals of the finest level, also for the others.
    let mut normals = vec![Vec3::ZERO; points.len()];
    for face in &faces {
        let [a, b, c] = face.map(|i| points[i as usize]);
        let normal = (b - a).cross(c - a);
        for &i in face {
            normals[i as usize] += normal;
        }
    }
    let mut model = Model::empty();
    for (point, normal) in points.iter().zip(&normals) {
        let ([x, y, z], [nx, ny, nz]) = (
            (*point / most).to_array(),
            normal.normalize_or_zero().to_array(),
        );
        model
            .vertices
            .push([x, y, z, nx, ny, nz, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0]);
    }
    for faces in levels.iter().rev() {
        model.parts.push(Part {
            first: model.indices.len() as u32,
            count: faces.len() as u32 * 3,
            picture: None,
            place: Mat4::IDENTITY,
        });
        model.indices.extend(faces.iter().flatten());
    }
    model
}

/// Rocks in a ring, few of them large.
pub fn scatter(count: u32) -> Vec<Object> {
    let mut random = Random::new();
    let rock = |_| {
        let [near, far] = RING;
        let away = libm::sqrtf(near * near + (far * far - near * near) * random.unit());
        let place = Vec2::from_angle(TAU * random.unit()) * away;
        let height = (random.unit() + random.unit() - 1.0) * THICK;
        let small = random.unit();
        let size = 0.22 + 0.5 * small + 2.6 * libm::powf(small, 24.0);
        let up = 1.0 - 2.0 * random.unit();
        let side = Vec2::from_angle(TAU * random.unit()) * libm::sqrtf(1.0 - up * up);
        let speed = 0.1 + 0.5 * random.unit();
        [place.x, height, place.y, size, side.x, up, side.y, speed]
    };
    (0..count).map(rock).collect()
}

struct CullAndLod {
    aspect: f32,
    rock: Mesh,
    culling: Culling,
    slots: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    rocks: Pipeline,
    sky: Pipeline,
    pictures: u32,
    camera: Camera,
    time: f32,
    test: bool,
    paint: bool,
    count: usize,
    /// Frames that each slot had, and what the last finished one found.
    drawn: [bool; SLOTS],
    found: Found,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let model = rock();
    let most = COUNTS[COUNTS.len() - 1];
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
    let objects = gpu::buffer(context, gpu::bytes(&scatter(most)), usage)?;
    let levels = core::array::from_fn(|i| [model.parts[i].first, model.parts[i].count]);
    let path = "assets/textures/ps5/texturearray_rocks_rgba.ktx";
    let pictures = gpu::read(context, path, Shape::Array)?;
    let repeat = vk::SamplerAddressMode::REPEAT;
    let sampler = gpu::sampler(context, vk::Filter::LINEAR, repeat, 8.0)?;

    let slots = [
        Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex | fragment),
        Slot::new(1, vk::DescriptorType::STORAGE_BUFFER, vertex),
        Slot::new(2, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, fragment),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let others = [
        Binding::Storage(&objects),
        Binding::Texture(&pictures, &sampler),
    ];
    let sets = draw::uniform_sets(context, UNIFORM, &slots, &others)?;
    let constants = vk::PushConstantRange::default()
        .stage_flags(fragment)
        .size(12);
    let layout = PipelineLayout::new(device, &[&slots], &[constants])?;
    let rocks = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/computecullandlod/rock.vert.spv")),
            Stage::new(fragment, shader!("rust/computecullandlod/rock.frag.spv")),
        ],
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
    let sky = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/computecullandlod/sky.vert.spv")),
            Stage::new(fragment, shader!("rust/computecullandlod/sky.frag.spv")),
        ],
        fields: &[],
        records: None,
        cull: vk::CullModeFlags::NONE,
        hides: false,
        ..rocks
    };
    let variant = context.variant.get();
    Ok(Box::new(CullAndLod {
        aspect: context.aspect(),
        rock: Mesh::new(context, &model)?,
        culling: Culling::new(context, &objects, levels, most, Place::Device, None)?,
        slots: sets,
        // The shaders read these fields, this set and these constants.
        rocks: unsafe { rocks.build(&layout) }?,
        sky: unsafe { sky.build(&layout) }?,
        layout,
        pictures: pictures.range().layer_count,
        camera: CAMERA,
        time: 0.0,
        test: variant != "all",
        paint: variant == "colors",
        count: match variant {
            "fewest" => 0,
            "most" => COUNTS.len() - 1,
            _ => 2,
        },
        drawn: [false; SLOTS],
        found: Found::default(),
    }))
}

impl Sample for CullAndLod {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Leave out what is not seen", &mut self.test);
        let counts = COUNTS.map(|count| format!("{count}"));
        rows.choice("Rocks", &mut self.count, &counts);
        rows.switch("Color the levels", &mut self.paint);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.test ^= input.pressed(button::CROSS);
        self.paint ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::SQUARE) {
            self.count = (self.count + 1) % COUNTS.len();
        }
        self.camera.rotation.y += DRIFT * seconds;
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        self.camera.step(input, seconds);
        self.time += seconds;
    }

    fn mode(&self) -> &'static str {
        match self.test {
            true => "culling",
            false => "everything",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        [self.culling.pass("culling")].into()
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let names = ["level 1", "level 2", "level 3", "level 4", "level 5"];
        let levels = names.into_iter().zip(self.found.levels.map(u64::from));
        let ends = [
            ("dropped rocks", self.found.dropped.into()),
            ("rocks", COUNTS[self.count].into()),
        ];
        levels.chain(ends).collect()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        if core::mem::replace(&mut self.drawn[slot], true) {
            self.found = unsafe { self.culling.found(slot) }?;
        }
        let mut view = View::new(&self.camera, self.aspect, LIMITS, COUNTS[self.count]);
        view.test = self.test;
        let (projection, place) = (self.camera.projection(self.aspect), self.camera.view());
        let matrices = [projection, place, (projection * place).inverse()];
        let vectors = [
            view.eye.extend(1.0),
            LIGHT.normalize().extend(0.0),
            Vec4::new(self.time, 0.0, 0.0, 0.0),
        ];
        unsafe {
            let uniform = &self.slots[slot].0;
            uniform.write(0, gpu::bytes(&floats(&matrices, &vectors)))?;
            self.culling.run(frame, slot, &view)?;
            frame.mark();
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            draw::bind(frame, &self.layout, 0, &self.slots[slot].1);
            frame.bind_pipeline(&self.rocks, &[]);
            self.rock.bind(frame);
            for level in 0..LODS {
                let words = [level as u32, self.paint.into(), self.pictures];
                draw::push(frame, &self.layout, vk::ShaderStageFlags::FRAGMENT, &words);
                self.culling.draw(frame, slot, level);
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
    fn rocks_fit_in_their_balls() {
        let model = rock();
        let counts: Vec<_> = model.parts.iter().map(|part| part.count / 3).collect();
        assert_eq!(counts, [5120, 1280, 320, 80, 20]);
        assert_eq!(model.vertices.len(), 2562);
        for v in &model.vertices {
            assert!(Vec3::new(v[0], v[1], v[2]).length() < 1.0001);
        }
        // Every triangle faces away from the middle.
        for face in model.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| {
                let v = &model.vertices[face[i] as usize];
                Vec3::new(v[0], v[1], v[2])
            });
            assert!((b - a).cross(c - a).dot(a + b + c) > 0.0);
        }
    }

    #[test]
    fn objects_have_a_size_and_an_axis() {
        for [_, _, _, size, x, y, z, _] in scatter(1000) {
            assert!((0.2..3.4).contains(&size));
            assert!((Vec3::new(x, y, z).length() - 1.0).abs() < 1e-3);
        }
    }
}
