// SPDX-License-Identifier: GPL-3.0-or-later
//! Objects that fly over a pond with waves. Every frame builds the scene for rays
//! again, from nothing or as an update.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    crowd::Crowd,
    gpu::shader,
    input::{Input, button},
    metrics::Pass,
    model::Model,
    rays::{self, Canvases, Material, Object, Tracer, closest, size},
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use core::f32::consts::TAU;
use glam::{Mat4, Quat, Vec2, Vec3};
use ps5_vulkan::{RayGroups, Recording, Stage, vk};

pub const ENTRY: Entry = Entry {
    name: "raytracingdynamic",
    group: Group::Rays,
    title: "Moving scenes for rays",
    about: "Up to 256 objects that fly over a pond, with a scene that every frame builds again",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 180,
    controls: "left stick turns, right stick zooms, Cross stops the time, Square changes between \
               new scenes and updates, Triangle shows what moves, up and down change the number \
               of objects, Circle resets the camera",
    create,
};

/// Updates, other numbers of objects, and what moves.
pub const VARIANTS: &[&str] = &["update", "two", "twoupdate", "many", "manyupdate", "moving"];

const COUNTS: [usize; 3] = [2, 64, 256];
/// The ground and the pond.
const OTHERS: usize = 2;
const PICTURE: vk::Extent2D = size(1920, 1080);
const CAMERA: Camera = Camera {
    position: Vec3::new(0.0, 0.2, -10.5),
    rotation: Vec3::new(-28.0, 24.0, 0.0),
    angle: 45.0,
    far: 100.0,
    flip: true,
    ..Camera::ORBIT
};
/// Half of the pond's width.
const POND: f32 = 2.4;
/// As `look.rgen` colors them: green moves as it is, blue changes its form, gray
/// stands still.
const MOVES: u32 = 1;
const SOFT: u32 = 2;
const STILL: u32 = 3;
const METAL: u32 = 5;

fn ground() -> Model {
    let mut model = Model::empty();
    for z in -7..7 {
        for x in -7..7 {
            let middle = Vec3::new(x as f32 + 0.5, -0.25, z as f32 + 0.5);
            let light = if (x + z) & 1 == 0 { 0.60 } else { 0.42 };
            model.sheet(middle, Vec3::Z * 0.5, Vec3::X * 0.5, Vec3::splat(light));
        }
    }
    // The rim of the pond.
    let stone = Vec3::new(0.66, 0.60, 0.52);
    for side in [-1.0, 1.0] {
        let away = (POND + 0.1) * side;
        let long = POND + 0.2;
        model.cuboid(Vec3::new(away, 0.0, 0.0), Vec3::new(0.1, 0.25, long), stone);
        model.cuboid(Vec3::new(0.0, 0.0, away), Vec3::new(long, 0.25, 0.1), stone);
    }
    model
}

fn models() -> [Model; 4] {
    let mut ball = Model::empty();
    ball.ball(Vec3::ZERO, 1.0, 40, Vec3::ONE);
    let mut cube = Model::empty();
    cube.cuboid(Vec3::ZERO, Vec3::splat(0.8), Vec3::ONE);
    let mut pond = Model::empty();
    pond.field(POND, 64, |_| (0.0, Vec3::ONE));
    [ball, cube, ground(), pond]
}

/// Where one of `count` objects is after some seconds.
fn pose(at: usize, count: usize, time: f32) -> Mat4 {
    let part = |step: f32| {
        let long = at as f32 * step;
        long - libm::floorf(long)
    };
    let speed = 0.25 + 0.35 * part(0.569_84);
    let away = 1.0 + 2.6 * part(0.618_034);
    let round = Vec2::from_angle(part(0.754_877) * TAU + time * speed);
    let high = 0.9 + 2.0 * part(0.438_579) + 0.18 * libm::sinf(time * 1.7 + at as f32);
    let large = match count {
        0..=2 => 0.5,
        3..=64 => 0.22,
        _ => 0.13,
    };
    let axis = Vec3::new(part(0.35) - 0.5, 0.6, part(0.81) - 0.5).normalize();
    Mat4::from_scale_rotation_translation(
        Vec3::splat(large),
        Quat::from_axis_angle(axis, time * (0.6 + speed)),
        Vec3::new(round.x * away, high, round.y * away),
    )
}

fn objects(count: usize, time: f32) -> Vec<Object> {
    let object = |mesh, place, material, id| Object {
        mesh,
        place,
        material,
        id,
        mask: 0xFF,
        record: 0,
    };
    let flying = (0..count).map(|at| {
        let place = pose(at, count, time);
        object(at % 2, place, at as u32 % METAL, MOVES)
    });
    let still = object(2, Mat4::IDENTITY, METAL + 1, STILL);
    let pond = object(3, Mat4::IDENTITY, METAL, SOFT);
    [still, pond].into_iter().chain(flying).collect()
}

struct Dynamic {
    aspect: f32,
    crowd: Crowd,
    canvases: Canvases,
    tracer: Tracer,
    camera: Camera,
    time: f32,
    stopped: bool,
    update: bool,
    count: usize,
    moving: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    type On = vk::ShaderStageFlags;
    let material = |color: [f32; 3], metal| Material {
        color: color.into(),
        kind: 0,
        numbers: [metal, 0.0, 0.0, 0.0],
    };
    let materials = [
        material([0.80, 0.25, 0.18], 0.0),
        material([0.95, 0.75, 0.35], 0.9),
        material([0.25, 0.60, 0.35], 0.0),
        material([0.85, 0.85, 0.90], 0.9),
        material([0.70, 0.45, 0.75], 0.0),
        // Water, and then the ground.
        material([0.22, 0.42, 0.50], 0.6),
        material([1.0, 1.0, 1.0], 0.0),
    ];
    let most = COUNTS[COUNTS.len() - 1] + OTHERS;
    let crowd = Crowd::new(context, &models(), &materials, most)?;
    let slots = rays::slots(context, On::RAYGEN_KHR | On::CLOSEST_HIT_KHR, 4)?;
    // Frames have vertices and objects of their own.
    let scenes = [crowd.bindings(0), crowd.bindings(1)];
    let scenes = [&scenes[0][..], &scenes[1][..]];
    let canvases = Canvases::new(context, &[PICTURE], &slots, rays::CAMERA, &scenes)?;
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
    ];
    let groups = RayGroups {
        first: &[0],
        miss: &[1, 2],
        hit: &[closest(3)],
        call: &[],
    };
    let variant = context.variant.get();
    Ok(Box::new(Dynamic {
        aspect: context.aspect(),
        crowd,
        canvases,
        // The shaders read these slots.
        tracer: unsafe { Tracer::new(context, &[&slots], 0, &shaders, &groups) }?,
        camera: CAMERA,
        time: 0.0,
        stopped: false,
        update: variant.ends_with("update"),
        count: match variant.trim_end_matches("update") {
            "two" => 0,
            "many" => 2,
            _ => 1,
        },
        moving: variant == "moving",
    }))
}

impl Sample for Dynamic {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Stop the time", &mut self.stopped);
        let ways = [(false, "made again"), (true, "updated")];
        rows.pick("Scene", &mut self.update, &ways);
        let counts = COUNTS.map(|count| format!("{count}"));
        rows.choice("Objects", &mut self.count, &counts);
        rows.switch("Show what moves", &mut self.moving);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.stopped ^= input.pressed(button::CROSS);
        self.update ^= input.pressed(button::SQUARE);
        self.moving ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::UP) {
            self.count = (self.count + 1).min(COUNTS.len() - 1);
        }
        if input.pressed(button::DOWN) {
            self.count = self.count.saturating_sub(1);
        }
        if !self.stopped {
            self.time += seconds;
        }
        self.camera.step(input, seconds);
        self.camera.rotation.x = self.camera.rotation.x.clamp(-85.0, -5.0);
        self.camera.position.z = self.camera.position.z.clamp(-18.0, -5.0);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        Vec::from([("objects", COUNTS[self.count] as u64)])
    }

    fn mode(&self) -> &'static str {
        match self.update {
            true => "updates",
            false => "new scenes",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from(self.crowd.passes());
        passes.push(self.canvases.pass(0));
        passes
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let objects = objects(COUNTS[self.count], self.time);
        let flags = [self.moving.into(), 0xFF, 0, 0];
        let camera = rays::camera(&self.camera, self.aspect, flags);
        // The rays follow the builds, and the tracer has the slots of the canvases.
        unsafe {
            (self.crowd).run(frame, slot, &objects, self.update, self.time)?;
            (self.canvases).run(frame, slot, [0, slot], &self.tracer, &camera)
        }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.canvases.draw(frame, slot, 0) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing touches the ground or leaves the picture.
    #[test]
    fn objects_stay_over_the_pond() {
        for count in COUNTS {
            for frame in 0..600 {
                for at in 0..count {
                    let place = pose(at, count, frame as f32 / 6.0);
                    let middle = place.w_axis.truncate();
                    let reach = place.x_axis.truncate().length();
                    assert!(middle.y - reach * 1.4 > -0.05, "{count} {at}");
                    assert!(Vec2::new(middle.x, middle.z).length() < 3.7);
                }
            }
        }
    }
}
