// SPDX-License-Identifier: GPL-3.0-or-later
//! Whole paths of light from the camera to a lamp, more in every frame.
use super::{
    Entry, Group,
    raytracinggi::{CAMERA, LAMP, SHINES, STRENGTH, cornell},
};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    gpu::shader,
    hybrid::{Composer, Hybrid, Part, READ, Sheet, Values},
    input::{Input, button},
    lab::Page,
    metrics::Pass,
    model::Model,
    rays::{Tracer, closest, size},
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::{Mat4, Vec3};
use kit::gfx::draw_list::Rect;
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, RayGroups, Recording, Role, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "pathtracing",
    group: Group::Rays,
    title: "Paths of light",
    about: "Metal and glass in a box, from whole paths of light that add up to a clean picture",
    needs: |extras| extras.tracing,
    whole_pad: false,
    frames: 64,
    controls: "left stick turns, right stick zooms, Cross stops, Square changes how often light \
               bounces, Triangle starts again, left and right change what is in the box, Circle \
               resets the camera",
    create,
};

/// One path for each pixel, sixteen, which the frames after the stop must not
/// change, sixteen after a new start, blocks, and light that bounces once.
pub const VARIANTS: &[&str] = &["first", "sixteen", "again", "blocks", "one"];

const PICTURE: vk::Extent2D = size(960, 540);
const BOUNCES: [u32; 4] = [1, 2, 4, 8];
/// Kinds of `pathtracing/found.glsl`.
const METAL: u32 = 1;
const GLASS: u32 = 2;
const LIGHT: u32 = 3;

struct Scene {
    hybrid: Hybrid,
    composer: Composer,
    read: DescriptorSet,
    write: DescriptorSet,
    tracer: Tracer,
}

struct Paths {
    scenes: Vec<Scene>,
    result: Sheet,
    /// Amounts of light, not divided yet.
    sum: Sheet,
    page: Page,
    camera: Camera,
    scene: usize,
    bounces: usize,
    /// Paths of each pixel in the sum. Every frame adds one.
    kept: u32,
    stopped: bool,
    /// What the sum belongs to.
    key: Option<(Mat4, usize, usize)>,
    /// The variant stops or starts again after this many steps.
    stop: Option<u32>,
    again: Option<u32>,
    steps: u32,
}

/// The box with metal and glass, or with blocks.
fn parts(blocks: bool) -> Vec<Part> {
    let mut parts = cornell(blocks);
    for lamp in parts.iter_mut().filter(|part| part.shine == 1) {
        lamp.material.kind = LIGHT;
    }
    if blocks {
        return parts;
    }
    let mut ball = |place, radius, color, kind, number| {
        let mut model = Model::empty();
        model.ball(place, radius, 96, color);
        model.close();
        let mut part = Part::new(model);
        part.material.kind = kind;
        part.material.numbers[1] = number;
        parts.push(part);
    };
    let gold = Vec3::new(1.0, 0.78, 0.42);
    ball(Vec3::new(-0.65, 0.6, -0.5), 0.6, gold, METAL, 0.06);
    let clear = Vec3::new(0.80, 0.96, 0.92);
    ball(Vec3::new(0.62, 0.5, 0.35), 0.5, clear, GLASS, 1.5);
    parts
}

impl Scene {
    fn new(context: &Context<'_>, blocks: bool, [result, sum]: [&Sheet; 2]) -> Result<Self> {
        type On = vk::ShaderStageFlags;
        // Nothing draws its pictures, so they are tiny.
        let hybrid = Hybrid::new(context, size(16, 9), parts(blocks), &SHINES)?;
        let kind = vk::DescriptorType::STORAGE_IMAGE;
        let slots = [0, 1].map(|at| Slot::new(at, kind, On::RAYGEN_KHR));
        let slots = DescriptorLayout::new(context.device, &slots)?;
        let images = [&result.image, &sum.image].map(Binding::StorageImage);
        let shaders = [
            Stage::new(On::RAYGEN_KHR, shader!("rust/pathtracing/path.rgen.spv")),
            Stage::new(On::MISS_KHR, shader!("rust/pathtracing/nothing.rmiss.spv")),
            Stage::new(
                On::MISS_KHR,
                shader!("rust/raytracingshadows/open.rmiss.spv"),
            ),
            Stage::new(
                On::CLOSEST_HIT_KHR,
                shader!("rust/pathtracing/surface.rchit.spv"),
            ),
        ];
        let groups = RayGroups {
            first: &[0],
            miss: &[1, 2],
            hit: &[closest(3)],
            call: &[],
        };
        let all = [&hybrid.room, &hybrid.seen, &slots];
        // The shaders read these sets and two words, and one texture.
        let tracer = unsafe { Tracer::new(context, &all, 2, &shaders, &groups) }?;
        let show = shader!("rust/pathtracing/show.frag.spv");
        let composer = unsafe { Composer::new(context, &hybrid, 1, show) }?;
        Ok(Self {
            read: composer.set(context, &[&result.image])?,
            write: DescriptorSet::new(&slots, &images)?,
            hybrid,
            composer,
            tracer,
        })
    }
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let result = Sheet::new(context, PICTURE)?;
    let sum = Sheet::of(context, vk::Format::R32G32B32A32_SFLOAT, PICTURE)?;
    let scene = |blocks| Scene::new(context, blocks, [&result, &sum]);
    let scenes = Vec::from([scene(false)?, scene(true)?]);
    let variant = context.variant.get();
    Ok(Box::new(Paths {
        scenes,
        result,
        sum,
        page: Page::new(context)?,
        camera: CAMERA,
        scene: (variant == "blocks").into(),
        bounces: match variant {
            "one" => 0,
            "blocks" => 1,
            _ => 3,
        },
        kept: 0,
        stopped: false,
        key: None,
        stop: match variant {
            "first" => Some(1),
            "sixteen" => Some(16),
            "again" => Some(20),
            _ => None,
        },
        again: (variant == "again").then_some(5),
        steps: 0,
    }))
}

impl Paths {
    fn page(&mut self) {
        let extent = self.sum.extent;
        let pixels = u64::from(extent.width) * u64::from(extent.height);
        self.page.list.clear();
        let theme = self.page.theme();
        let area = Rect {
            x: 60.0,
            y: 60.0,
            w: 400.0,
            h: 190.0,
        };
        self.page.list.rounded_rect(area, 14.0, theme.surface);
        let rows = [
            ("samples per pixel", format!("{}", self.kept)),
            ("bounces", format!("{}", BOUNCES[self.bounces])),
            (
                "paths",
                format!("{:.1} M", (pixels * u64::from(self.kept)) as f64 / 1e6),
            ),
            ("images", format!("{:.1} MB", pixels as f64 * 24.0 / 1e6)),
        ];
        for ((name, value), row) in rows.iter().zip(0..) {
            let y = 104.0 + row as f32 * 40.0;
            self.page.word(name, 84.0, y, 24.0, theme.text_muted);
            self.page.number(value, 436.0, y, 24.0, theme.text);
        }
    }
}

impl Sample for Paths {
    fn settings(&mut self, rows: &mut Rows) {
        rows.switch("Stop", &mut self.stopped);
        let bounces = BOUNCES.map(|count| format!("{count}"));
        rows.choice("Bounces", &mut self.bounces, &bounces);
        rows.choice("In the box", &mut self.scene, &["balls", "blocks"]);
        if rows.action("Start again") {
            self.key = None;
        }
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        self.steps += 1;
        self.stopped ^= input.pressed(button::CROSS);
        if self.stop.is_some_and(|stop| self.steps > stop) {
            self.stopped = true;
            self.stop = None;
        }
        if input.pressed(button::SQUARE) {
            self.bounces = (self.bounces + 1) % BOUNCES.len();
        }
        if input.pressed(button::LEFT) || input.pressed(button::RIGHT) {
            self.scene = 1 - self.scene;
        }
        if input.pressed(button::TRIANGLE) || self.again == Some(self.steps) {
            self.key = None;
        }
        self.camera.step(input, seconds);
        // Not through the walls.
        self.camera.rotation.x = self.camera.rotation.x.clamp(-12.0, 12.0);
        self.camera.rotation.y = self.camera.rotation.y.clamp(-30.0, 30.0);
        self.camera.position.z = self.camera.position.z.clamp(-9.0, -3.5);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
            self.key = None;
        }
    }

    fn needs(&self) -> u32 {
        u32::MAX
    }

    fn mode(&self) -> &'static str {
        if self.stopped {
            "stopped"
        } else {
            "adding paths"
        }
    }

    fn passes(&self) -> Vec<Pass> {
        Vec::from([self.sum.pass("paths")])
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        Vec::from([
            ("samples_per_pixel", self.kept.into()),
            ("bounces", BOUNCES[self.bounces].into()),
        ])
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let scene = &self.scenes[self.scene];
        let map = self.camera.projection(scene.hybrid.aspect) * self.camera.view();
        let key = Some((map, self.scene, self.bounces));
        if self.key != key {
            self.kept = 0;
            self.key = key;
        }
        let values = Values {
            camera: self.camera,
            light: LAMP.0,
            size: LAMP.1,
            flags: [0; 4],
            numbers: [STRENGTH[0], STRENGTH[1], 0.0, 0.0],
        };
        // A stop still needs one picture of what is there now.
        let runs = !self.stopped || self.kept == 0;
        let words = [BOUNCES[self.bounces], self.kept];
        // The images change hands in this order.
        unsafe {
            scene.hybrid.set(slot, &values)?;
            if runs {
                let sheets = [&self.result, &self.sum];
                for sheet in sheets {
                    sheet.change(frame, READ, Role::RAY_STORAGE);
                }
                let [room, seen] = scene.hybrid.sets(slot);
                let sets = [room, seen, &scene.write];
                (scene.tracer).run(frame, &sets, &words, 0, self.sum.extent)?;
                for sheet in sheets {
                    sheet.change(frame, Role::RAY_STORAGE, READ);
                }
                self.kept += 1;
            }
            frame.mark();
        }
        self.page();
        unsafe { self.page.prepare(frame, slot) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let scene = &self.scenes[self.scene];
        unsafe {
            (scene.composer).draw(frame, &scene.hybrid, slot, &scene.read);
            self.page.draw(frame, slot);
        }
        Ok(())
    }
}
