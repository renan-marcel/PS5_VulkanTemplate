// SPDX-License-Identifier: GPL-3.0-or-later
//! Balls that a shader knows by their formula, next to balls of triangles.
use super::{Entry, Group};
use crate::{
    Context, Error, Result, Sample,
    camera::Camera,
    gpu::{self, shader},
    input::{Input, button},
    metrics::Pass,
    model::Model,
    random::Random,
    rays::{self, Canvases, Copied, Material, Object, Tracer, World, closest, size},
    run::WAIT_NS,
    window::Rows,
};
use alloc::{boxed::Box, format, vec, vec::Vec};
use glam::{DMat4, DVec3, Mat4, Quat, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Hit, PipelineLayout, Place, RayGroups,
    RayPipeline, Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "raytracingprocedural",
    group: Group::Rays,
    title: "Balls without triangles",
    about: "Up to 4096 balls and eggs that a shader finds by their formula, or as triangles",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 90,
    controls: "left stick turns, right stick zooms, Cross changes between formulas and \
               triangles, Square changes how many there are, Triangle shows normals, up and \
               down change the resolution, Circle resets the camera",
    create,
};

/// Triangles, normals, other numbers of balls, and full size.
pub const VARIANTS: &[&str] = &[
    "triangles",
    "normals",
    "trianglesnormals",
    "few",
    "many",
    "trianglesmany",
    "1080",
];

const SIZES: [vk::Extent2D; 2] = [size(960, 540), size(1920, 1080)];
/// Along each side of a cube of balls.
const SIDES: [usize; 3] = [4, 8, 16];
const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 1.6, -9.0),
    rotation: Vec3::new(-18.0, 30.0, 0.0),
    angle: 45.0,
    far: 100.0,
    flip: true,
    ..Camera::ORBIT
};
const COLORS: u32 = 5;
/// The box around a ball with a radius of 1.
const AROUND: [f32; 6] = [-1.0, -1.0, -1.0, 1.0, 1.0, 1.0];

fn floor() -> Model {
    let mut model = Model::empty();
    for z in -6..6 {
        for x in -6..6 {
            let middle = Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5);
            let light = if (x + z) & 1 == 0 { 0.62 } else { 0.40 };
            model.sheet(middle, Vec3::Z * 0.5, Vec3::X * 0.5, Vec3::splat(light));
        }
    }
    model
}

/// A cube of balls. Every third one is an egg, longer along one of its axes.
fn balls(side: usize, mesh: usize, record: u32) -> impl Iterator<Item = Object> {
    let step = 3.6 / side as f32;
    (0..side * side * side).map(move |at| {
        let cell = [at % side, at / side % side, at / side / side].map(|n| n as f32 + 0.5);
        let middle = Vec3::from(cell) * step - Vec3::new(1.8, -0.15, 1.8);
        let radius = step * 0.42;
        let scale = match at % 3 {
            0 => Vec3::new(0.55, 1.0, 0.75),
            _ => Vec3::ONE,
        };
        let turn = Quat::from_rotation_z(at as f32 * 0.7) * Quat::from_rotation_x(at as f32);
        Object {
            mesh,
            place: Mat4::from_scale_rotation_translation(scale * radius, turn, middle),
            // Not in step with the rows.
            material: (at * 7 / 3) as u32 % COLORS,
            id: 0,
            mask: 0xFF,
            record,
        }
    })
}

struct Balls {
    aspect: f32,
    canvases: Canvases,
    tracer: Tracer,
    camera: Camera,
    triangles: bool,
    side: usize,
    normals: bool,
    size: usize,
}

/// A ball by its formula, whose shaders are at these numbers.
fn formula(close: usize, shape: usize) -> Hit {
    Hit {
        closest: Some(close),
        any: None,
        shape: Some(shape),
    }
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    type On = vk::ShaderStageFlags;
    let material = |color: [f32; 3], metal| Material {
        color: color.into(),
        kind: 0,
        numbers: [metal, 0.0, 0.0, 0.0],
    };
    let materials = [
        material([0.82, 0.28, 0.20], 0.0),
        material([0.95, 0.76, 0.38], 0.9),
        material([0.24, 0.50, 0.68], 0.0),
        material([0.88, 0.88, 0.92], 0.9),
        material([0.40, 0.62, 0.32], 0.0),
        material([1.0, 1.0, 1.0], 0.0),
    ];
    let mut mesh = Model::empty();
    mesh.ball(Vec3::ZERO, 1.0, 48, Vec3::ONE);
    let mut world = World::new(context, &[mesh, floor()], &materials)?;
    let round = world.add(rays::boxes(context, &[AROUND])?);
    context.platform.log(format_args!(
        "a ball takes {} bytes as a formula and {} as triangles",
        world.size(round),
        world.size(0)
    ));
    // First all sizes as formulas, and then as triangles.
    let ways = [(round, 1), (0, 0)].into_iter();
    let placed = ways.flat_map(|way| SIDES.map(|side| (way, side)));
    let placed = placed.map(|((mesh, record), side)| {
        let floor = Object {
            mesh: 1,
            place: Mat4::IDENTITY,
            material: COLORS,
            id: 0,
            mask: 0xFF,
            record: 0,
        };
        let all: Vec<_> = balls(side, mesh, record).chain([floor]).collect();
        world.place(context, &all)
    });
    let placed = placed.collect::<Result<Vec<_>>>()?;
    let scenes: Vec<_> = placed.iter().map(|placed| world.bindings(placed)).collect();
    let scenes: Vec<_> = scenes.iter().map(|scene| &scene[..]).collect();
    let slots = rays::slots(context, On::RAYGEN_KHR | On::CLOSEST_HIT_KHR, 4)?;
    let canvases = Canvases::new(context, &SIZES, &slots, rays::CAMERA, &scenes)?;
    let shaders = [
        Stage::new(
            On::RAYGEN_KHR,
            shader!("rust/raytracingmaterials/look.rgen.spv"),
        ),
        Stage::new(
            On::MISS_KHR,
            shader!("rust/raytracingmaterials/nothing.rmiss.spv"),
        ),
        Stage::new(
            On::MISS_KHR,
            shader!("rust/raytracingmaterials/open.rmiss.spv"),
        ),
        Stage::new(
            On::CLOSEST_HIT_KHR,
            shader!("rust/raytracingmaterials/solid.rchit.spv"),
        ),
        Stage::new(
            On::CLOSEST_HIT_KHR,
            shader!("rust/raytracingprocedural/ball.rchit.spv"),
        ),
        Stage::new(
            On::INTERSECTION_KHR,
            shader!("rust/raytracingprocedural/ball.rint.spv"),
        ),
    ];
    let groups = RayGroups {
        first: &[0],
        miss: &[1, 2],
        hit: &[closest(3), formula(4, 5)],
        call: &[],
    };
    let variant = context.variant.get();
    Ok(Box::new(Balls {
        aspect: context.aspect(),
        canvases,
        // The shaders read these slots.
        tracer: unsafe { Tracer::new(context, &[&slots], 0, &shaders, &groups) }?,
        camera: CAMERA,
        triangles: variant.starts_with("triangles"),
        side: match variant.trim_start_matches("triangles") {
            "few" => 0,
            "many" => 2,
            _ => 1,
        },
        normals: variant.ends_with("normals"),
        size: usize::from(variant == "1080"),
    }))
}

impl Sample for Balls {
    fn settings(&mut self, rows: &mut Rows) {
        let ways = [(false, "formulas"), (true, "triangles")];
        rows.pick("Shapes", &mut self.triangles, &ways);
        let counts = SIDES.map(|side| format!("{}", side.pow(3)));
        rows.choice("Objects", &mut self.side, &counts);
        rows.switch("Show normals", &mut self.normals);
        let names = SIZES.map(|size| format!("{} lines", size.height));
        rows.choice("Resolution", &mut self.size, &names);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.triangles ^= input.pressed(button::CROSS);
        if input.pressed(button::SQUARE) {
            self.side = (self.side + 1) % SIDES.len();
        }
        self.normals ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::UP) {
            self.size = SIZES.len() - 1;
        }
        if input.pressed(button::DOWN) {
            self.size = 0;
        }
        self.camera.step(input, seconds);
        self.camera.rotation.x = self.camera.rotation.x.clamp(-85.0, -2.0);
        self.camera.position.z = self.camera.position.z.clamp(-16.0, -5.0);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        Vec::from([("objects", SIDES[self.side].pow(3) as u64)])
    }

    fn mode(&self) -> &'static str {
        match self.triangles {
            true => "triangles",
            false => "formulas",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        Vec::from([self.canvases.pass(self.size)])
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // The start shader shows normals for a two.
        let flags = [if self.normals { 2 } else { 0 }, 0xFF, 0, 0];
        let camera = rays::camera(&self.camera, self.aspect, flags);
        let scene = usize::from(self.triangles) * SIDES.len() + self.side;
        // The tracer has the slots of the canvases.
        unsafe { (self.canvases).run(frame, slot, [self.size, scene], &self.tracer, &camera) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.canvases.draw(frame, slot, self.size) };
        Ok(())
    }
}

/// A ray of the check: start, way, shortest and longest distance.
type Ray = (DVec3, DVec3, f64, f64);

/// Where a ray meets a ball with a radius of 1 at `place`, and the point in the
/// space of the ball. Nothing if the last bits decide.
fn meet(place: &DMat4, &(from, way, least, most): &Ray) -> Option<Option<(f64, DVec3)>> {
    let back = place.inverse();
    let (from, way) = (back.transform_point3(from), back.transform_vector3(way));
    let (a, b, c) = (way.dot(way), from.dot(way), from.dot(from) - 1.0);
    let inside = b * b - a * c;
    if inside.abs() < 1e-5 * a {
        return None;
    }
    if inside < 0.0 {
        return Some(None);
    }
    let half = libm::sqrt(inside);
    let ends = [(-b - half) / a, (-b + half) / a];
    if ends
        .iter()
        .any(|t| (t - least).abs() < 1e-4 || (t - most).abs() < 1e-4)
    {
        return None;
    }
    let first = ends.into_iter().find(|&t| t > least);
    Some(first.filter(|&t| t < most).map(|t| (t, from + way * t)))
}

/// Rays that touch, miss and leave a ball that is longer along one axis, against
/// the same on the CPU. Rays that only meet its box must find nothing.
pub fn check(context: &Context<'_>) -> Result<()> {
    if !context.extras.tracing {
        let line = format_args!("balls: left out. This GPU has no ray tracing pipelines");
        context.platform.log(line);
        return Ok(());
    }
    type On = vk::ShaderStageFlags;
    let device = context.device;
    let turn = Quat::from_rotation_y(0.6) * Quat::from_rotation_x(1.1);
    let scale = Vec3::new(0.5, 2.0, 1.25);
    let place = Mat4::from_scale_rotation_translation(scale, turn, Vec3::new(1.0, 2.0, 3.0));
    let exact = place.as_dmat4();
    // From the space of the ball.
    let own = |from: [f64; 3], way: [f64; 3]| -> Ray {
        let from = exact.transform_point3(from.into());
        let way = exact.transform_vector3(way.into()).normalize();
        (from, way, 0.0, 100.0)
    };
    let cut = |ray: Ray, least, most| (ray.0, ray.1, least, most);
    let (up, side) = ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
    let through = own([0.0, 0.0, -3.0], [0.0, 0.0, 1.0]);
    // Its sides are 2.5 and 5 meters away.
    let mut rays: Vec<(&str, bool, Ray)> = vec![
        ("just outside", false, own([1.001, -3.0, 0.0], up)),
        ("just inside", true, own([0.999, -3.0, 0.0], up)),
        ("corner of the box", false, own([0.9, -3.0, 0.9], up)),
        ("side of the box", false, own([-3.0, 0.75, 0.75], side)),
        ("from its middle", true, own([0.0; 3], [0.3, 0.8, -0.2])),
        ("from inside", true, own([0.4, -0.5, 0.3], side)),
        ("behind it", false, own([0.0, 3.0, 0.0], up)),
        ("through it", true, through),
        ("from between its sides", true, cut(through, 3.0, 100.0)),
        ("ends before it", false, cut(through, 0.0, 2.0)),
        ("ends inside of it", false, cut(through, 3.0, 4.0)),
        ("starts after it", false, cut(through, 6.0, 100.0)),
    ];
    let mut random = Random::seeded(41);
    let mut point = || DVec3::from_array([0; 3].map(|_| f64::from(random.unit()) * 2.0 - 1.0));
    let middle = exact.w_axis.truncate();
    while rays.len() < 4096 {
        let (from, to) = (middle + point() * 4.0, middle + point() * 1.6);
        if (to - from).length() > 0.1 {
            rays.push(("random", false, (from, (to - from).normalize(), 0.0, 100.0)));
        }
    }

    let words: Vec<[f32; 8]> = rays
        .iter()
        .map(|&(_, _, (from, way, least, most))| {
            let ([x, y, z], [a, b, c]) = (from.as_vec3().to_array(), way.as_vec3().to_array());
            [x, y, z, least as f32, a, b, c, most as f32]
        })
        .collect();
    let storage = vk::BufferUsageFlags::STORAGE_BUFFER;
    let given = gpu::buffer(context, gpu::bytes(&words), storage)?;
    let found = Buffer::new(device, rays.len() * 16, storage, Place::Host)?;
    let shape = rays::boxes(context, &[AROUND])?;
    let scene = rays::scene(context, &[Copied::new(&shape, place, 0)])?;
    let kind = vk::DescriptorType::STORAGE_BUFFER;
    let slots = [
        Slot::new(
            0,
            vk::DescriptorType::ACCELERATION_STRUCTURE_KHR,
            On::RAYGEN_KHR,
        ),
        Slot::new(1, kind, On::RAYGEN_KHR),
        Slot::new(2, kind, On::RAYGEN_KHR),
    ];
    let slots = DescriptorLayout::new(device, &slots)?;
    let bindings = [
        Binding::Scene(&scene),
        Binding::Storage(&given),
        Binding::Storage(&found),
    ];
    let set = DescriptorSet::new(&slots, &bindings)?;
    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let shaders = [
        Stage::new(On::RAYGEN_KHR, shader!("rust/checks/list.rgen.spv")),
        Stage::new(On::MISS_KHR, shader!("rust/checks/list.rmiss.spv")),
        Stage::new(On::CLOSEST_HIT_KHR, shader!("rust/checks/list.rchit.spv")),
        Stage::new(
            On::INTERSECTION_KHR,
            shader!("rust/raytracingprocedural/ball.rint.spv"),
        ),
    ];
    let groups = RayGroups {
        first: &[0],
        miss: &[1],
        hit: &[formula(2, 3)],
        call: &[],
    };
    // The shaders read this set, and only the first ones start rays.
    let pipeline = unsafe { RayPipeline::new(&layout, &shaders, &groups, 1, None) }?;
    let shown = [vk::MemoryBarrier::default()
        .src_access_mask(vk::AccessFlags::SHADER_WRITE)
        .dst_access_mask(vk::AccessFlags::HOST_READ)];
    let point = vk::PipelineBindPoint::RAY_TRACING_KHR;
    let mut traced = Ok(());
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            api.cmd_bind_pipeline(commands, point, pipeline.pipeline().raw());
            api.cmd_bind_descriptor_sets(commands, point, layout.raw(), 0, &[set.raw()], &[]);
            traced = pipeline.trace(commands, 0, [rays.len() as u32, 1, 1]);
            api.cmd_pipeline_barrier(
                commands,
                vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR,
                vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &shown,
                &[],
                &[],
            );
        })
    }?;
    traced?;
    let mut bytes = vec![0; rays.len() * 16];
    // The run ended.
    unsafe { found.read(0, &mut bytes) }?;
    let numbers: Vec<_> = (bytes.as_chunks::<4>().0.iter())
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let (mut hits, mut misses, mut close) = (0, 0, 0);
    for ((name, meets, ray), got) in rays.iter().zip(numbers.as_chunks::<4>().0) {
        let Some(wanted) = meet(&exact, ray) else {
            close += 1;
            continue;
        };
        // What this list says about the first ones must be true as well.
        let right_list = *name == "random" || wanted.is_some() == *meets;
        let right = match wanted {
            Some((far, at)) => {
                let away = Vec3::new(got[0], got[1], got[2]).as_dvec3() - at;
                hits += 1;
                (f64::from(got[3]) - far).abs() < 1e-3 && away.length() < 4e-3
            }
            None => {
                misses += 1;
                got[3] == -1.0
            }
        };
        if !right || !right_list {
            let line = format_args!("ball, {name}: {got:?} instead of {wanted:?}");
            context.platform.log(line);
            return Err(Error::Data("result of a ray"));
        }
    }
    context.platform.log(format_args!(
        "balls: {hits} rays met it and {misses} did not, as expected. {close} were too close"
    ));
    if hits < 100 || misses < 100 || close > 40 {
        return Err(Error::Data("rays that find nothing new"));
    }
    Ok(())
}
