// SPDX-License-Identifier: GPL-3.0-or-later
//! A metal gallery that mirrors what the picture shows, and the sky where the
//! picture has no answer.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Look, Target},
    geometry::{FIELDS, Geometry, Thing},
    gpu::{self, Shape, shader},
    input::{Input, button},
    metrics::Pass,
    mirror::{self, HEIGHTS, Mirror},
    model::{Model, floats},
    occlusion::lens,
    reflections::{Reflections, Settings},
    run::WAIT_NS,
    window::Rows,
};
use alloc::{boxed::Box, format, vec::Vec};
use glam::{Mat4, Vec3};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Role,
    Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "ssr",
    group: Group::Graphics,
    title: "Screen space reflections",
    about: "Metal that mirrors what the picture already shows",
    needs: |_| true,
    whole_pad: false,
    frames: 120,
    controls: "left stick walks, right stick looks, Cross changes between the sky alone, a flat \
               mirror and the picture, Square changes the steps of each ray, Triangle shows where \
               the picture has an answer, left and right change the resolution, Circle resets \
               the camera",
    create,
};

/// The other ways, the answers, a view without the red box, half the size, and
/// few steps.
pub const VARIANTS: &[&str] = &["sky", "flat", "hits", "gone", "missed", "low", "few"];

const CAMERA: Camera = Camera {
    // The opposite of where it is, except for its height.
    position: Vec3::new(-0.5, 1.45, -5.6),
    rotation: Vec3::new(-14.0, -4.0, 0.0),
    angle: 55.0,
    near: 0.1,
    far: 60.0,
    flip: true,
    walk: Some(2.5),
};
/// From here the box is outside of the picture, but its mirror image is not.
const PAST: Camera = Camera {
    rotation: Vec3::new(-48.0, -4.0, 0.0),
    ..CAMERA
};
const COUNTS: [u32; 3] = [16, 96, 192];
/// Three matrices, three vectors and four numbers.
const UNIFORM: usize = (3 * 16 + 3 * 4 + 4) * 4;
/// In percent: things, walls and the floor.
const SHINES: [u32; 3] = [0, 35, 85];

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Sky,
    Flat,
    Picture,
}

/// The floor, whose top is at zero.
fn floor() -> Model {
    let mut model = Model::empty();
    for z in -9..9 {
        for x in -3..3 {
            let middle = Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5);
            let color = match (x + z) & 1 {
                0 => Vec3::new(0.62, 0.64, 0.68),
                _ => Vec3::new(0.52, 0.54, 0.59),
            };
            model.sheet(middle, Vec3::Z * 0.5, Vec3::X * 0.5, color);
        }
    }
    model.close();
    model
}

fn walls() -> Model {
    let mut model = Model::empty();
    for z in -4..4 {
        for x in [-3.1, 3.1] {
            let middle = Vec3::new(x, 1.5, z as f32 * 2.2 + 1.1);
            let half = Vec3::new(0.1, 1.5, 0.95);
            model.cuboid(middle, half, Vec3::new(0.50, 0.55, 0.62));
        }
    }
    model.close();
    model
}

/// What stands in the gallery.
fn things() -> Model {
    let mut model = Model::empty();
    let stone = Vec3::new(0.72, 0.66, 0.56);
    for z in -4..=4 {
        let z = z as f32 * 2.2;
        for x in [-2.85, 2.85] {
            model.cuboid(Vec3::new(x, 1.6, z), Vec3::new(0.15, 1.6, 0.15), stone);
        }
        let beam = Vec3::new(3.0, 0.12, 0.15);
        model.cuboid(Vec3::new(0.0, 3.3, z), beam, stone * 0.8);
        for (x, color) in [
            (-2.68, Vec3::new(1.0, 0.55, 0.12)),
            (2.68, Vec3::new(0.15, 0.75, 1.0)),
        ] {
            model.cuboid(Vec3::new(x, 1.6, z), Vec3::new(0.02, 1.0, 0.05), color);
        }
    }
    let base = Vec3::new(0.45, 0.25, 0.45);
    model.cuboid(Vec3::new(0.0, 0.25, 0.0), base, Vec3::new(0.34, 0.36, 0.42));
    let red = Vec3::new(0.86, 0.14, 0.10);
    model.cuboid(Vec3::new(-1.35, 0.6, 1.2), Vec3::new(0.35, 0.6, 0.35), red);
    let green = Vec3::new(0.16, 0.62, 0.34);
    model.ball(Vec3::new(1.5, 0.42, 0.9), 0.42, 48, green);
    let yellow = Vec3::new(0.95, 0.74, 0.14);
    model.column(Vec3::new(1.4, 0.0, -2.2), 0.3, 1.5, 40, yellow);
    model.close();
    model
}

struct Quality {
    reflections: Reflections,
    mirror: Mirror,
    set: DescriptorSet,
}

struct Ssr {
    aspect: f32,
    things: Vec<Thing>,
    geometry: Geometry,
    /// The picture without reflections.
    light: Target,
    light_set: DescriptorSet,
    qualities: Vec<Quality>,
    slots: Vec<(Buffer, DescriptorSet)>,
    light_layout: PipelineLayout,
    under_layout: PipelineLayout,
    layout: PipelineLayout,
    draw_light: Pipeline,
    draw_under: Pipeline,
    compose: Pipeline,
    camera: Camera,
    way: Way,
    count: usize,
    low: bool,
    sure: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
    let pictures = |count| {
        let slots: Vec<_> = (0..count)
            .map(|binding| Slot::new(binding, kind, fragment))
            .collect();
        DescriptorLayout::new(device, &slots)
    };
    let uniform = vk::DescriptorType::UNIFORM_BUFFER;
    let scene_slots = DescriptorLayout::new(device, &[Slot::new(0, uniform, vertex | fragment)])?;
    let (light_slots, image_slots) = (pictures(4)?, pictures(7)?);
    let geometry = Geometry::new(context, &scene_slots, &SHINES)?;

    let path = "assets/models/FlightHelmet/glTF/FlightHelmet.gltf";
    let mut helmet = Model::read(context.platform, path)?;
    helmet.bake();
    helmet.fit(1.3)?;
    let place = Mat4::from_translation(Vec3::Y * 1.15);
    helmet.parts.iter_mut().for_each(|part| part.place = place);
    helmet.bake();
    let things = [(floor(), 2), (walls(), 1), (things(), 0), (helmet, 0)]
        .map(|(model, shine)| geometry.thing(context, &model, None, shine));

    let path = "assets/textures/ps5/hdr/kloofendal_cube.ktx";
    let around = gpu::read(context, path, Shape::Cube)?;
    let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
    let exact = gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
    let smooth = gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
    let light = Target::sized(device, context.extent, &[mirror::FORMAT], None)?;
    let seen = [
        Binding::Texture(geometry.colors(), &exact),
        Binding::Texture(geometry.normals(), &exact),
        Binding::Texture(geometry.depth(), &exact),
        Binding::Texture(&around, &smooth),
    ];
    let surfaces = [geometry.normals(), geometry.depth(), geometry.colors()];
    let qualities = HEIGHTS.map(|height| -> Result<_> {
        let extent = mirror::extent(context, height);
        let reflections = Reflections::new(context, extent, surfaces, &light.colors[0])?;
        let mirror = Mirror::new(context, height)?;
        let mut bindings = Vec::from(seen);
        bindings.extend([
            Binding::Texture(&light.colors[0], &exact),
            Binding::Texture(reflections.image(), &exact),
            Binding::Texture(mirror.picture(), &smooth),
        ]);
        let set = DescriptorSet::new(&image_slots, &bindings)?;
        Ok(Quality {
            reflections,
            mirror,
            set,
        })
    });

    // Each way fills only its own image, but the last pass knows both.
    let qualities = qualities.into_iter().collect::<Result<Vec<_>>>()?;
    // Nothing uses them yet.
    unsafe {
        device.run(WAIT_NS, |api, commands| {
            for quality in &qualities {
                for image in [quality.reflections.image(), quality.mirror.picture()] {
                    image.change(api, commands, Role::NEW, Role::FRAGMENT_TEXTURE);
                }
            }
        })
    }?;

    let cover = Stage::new(vertex, shader!("rust/ssao/cover.vert.spv"));
    let draw_light = Look {
        shaders: &[
            cover,
            Stage::new(fragment, shader!("rust/ssr/light.frag.spv")),
        ],
        colors: &[mirror::FORMAT],
        ..Look::DEFAULT
    };
    let draw_under = Look {
        shaders: &[
            Stage::new(vertex, shader!("rust/ssr/under.vert.spv")),
            Stage::new(fragment, shader!("rust/ssr/under.frag.spv")),
        ],
        fields: FIELDS,
        colors: &[mirror::FORMAT],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let compose = Look {
        shaders: &[
            cover,
            Stage::new(fragment, shader!("rust/ssr/compose.frag.spv")),
        ],
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    let light_layout = PipelineLayout::new(device, &[&scene_slots, &light_slots], &[])?;
    let under_layout = PipelineLayout::new(device, &[&scene_slots, &geometry.skins], &[])?;
    let layout = PipelineLayout::new(device, &[&scene_slots, &image_slots], &[])?;
    let variant = context.variant.get();
    Ok(Box::new(Ssr {
        aspect: context.aspect(),
        things: things.into_iter().collect::<Result<_>>()?,
        light_set: DescriptorSet::new(&light_slots, &seen)?,
        qualities,
        geometry,
        light,
        slots: draw::uniform_sets(context, UNIFORM, &scene_slots, &[])?,
        // The shaders read these sets.
        draw_light: unsafe { draw_light.build(&light_layout) }?,
        draw_under: unsafe { draw_under.build(&under_layout) }?,
        compose: unsafe { compose.build(&layout) }?,
        light_layout,
        under_layout,
        layout,
        camera: match variant {
            "gone" | "missed" => PAST,
            _ => CAMERA,
        },
        way: match variant {
            "sky" => Way::Sky,
            "flat" => Way::Flat,
            _ => Way::Picture,
        },
        count: if variant == "few" { 0 } else { 1 },
        low: variant == "low",
        sure: matches!(variant, "hits" | "missed"),
    }))
}

impl Ssr {
    fn quality(&self) -> &Quality {
        &self.qualities[usize::from(self.low)]
    }

    fn uniform(&self) -> Vec<f32> {
        let (projection, view) = (self.camera.projection(self.aspect), self.camera.view());
        let light = Vec3::new(0.35, 0.80, 0.55).normalize();
        let vectors = [
            lens(&projection),
            self.camera.eye().extend(1.0),
            light.extend(0.0),
        ];
        let mut values = floats(&[projection, view, mirror::under(view)], &vectors);
        // The shaders read these as integers.
        let flags = [self.way as u32, self.sure.into(), 0, 0];
        values.extend(flags.map(f32::from_bits));
        values
    }
}

impl Sample for Ssr {
    fn settings(&mut self, rows: &mut Rows) {
        let ways = [
            (Way::Sky, "the sky alone"),
            (Way::Flat, "a flat mirror"),
            (Way::Picture, "the picture"),
        ];
        rows.pick("Reflections", &mut self.way, &ways);
        let counts = COUNTS.map(|count| format!("{count}"));
        rows.choice("Steps", &mut self.count, &counts);
        rows.switch("Where there is an answer", &mut self.sure);
        rows.switch("Half resolution", &mut self.low);
    }

    fn step(&mut self, input: &Input, seconds: f32) {
        if input.pressed(button::CROSS) {
            self.way = match self.way {
                Way::Sky => Way::Flat,
                Way::Flat => Way::Picture,
                Way::Picture => Way::Sky,
            };
        }
        if input.pressed(button::SQUARE) {
            self.count = (self.count + 1) % COUNTS.len();
        }
        self.sure ^= input.pressed(button::TRIANGLE);
        if input.pressed(button::LEFT) || input.pressed(button::RIGHT) {
            self.low = input.pressed(button::LEFT);
        }
        self.camera.step(input, seconds);
        if input.pressed(button::CIRCLE) {
            self.camera = CAMERA;
        }
        // Stay in the gallery, over its floor.
        let place = &mut self.camera.position;
        let most = Vec3::new(2.4, 2.9, 8.6);
        *place = place.clamp(Vec3::new(-most.x, 0.3, -most.z), most);
    }

    fn mode(&self) -> &'static str {
        match (self.way, self.low) {
            (Way::Sky, _) => "the sky alone",
            (Way::Flat, _) => "a flat mirror",
            (Way::Picture, false) => "the picture",
            (Way::Picture, true) => "the picture, low",
        }
    }

    fn passes(&self) -> Vec<Pass> {
        let mut passes = Vec::from([self.geometry.pass(), self.light.pass("light")]);
        match self.way {
            Way::Sky => {}
            Way::Flat => passes.push(self.quality().mirror.pass("mirror")),
            Way::Picture => passes.push(self.quality().reflections.pass()),
        }
        passes
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (uniform, set) = &self.slots[slot];
        let settings = Settings {
            lens: lens(&self.camera.projection(self.aspect)),
            reach: 12.0,
            thick: 0.25,
            steps: COUNTS[self.count],
            near: self.camera.near,
        };
        // The GPU finished the last frame of this slot, and everything matches
        // the layouts.
        unsafe {
            uniform.write(0, gpu::bytes(&self.uniform()))?;
            self.geometry.run(frame, set, &self.things);
            self.light.begin(frame);
            frame.bind_pipeline(&self.draw_light, &[]);
            draw::bind(frame, &self.light_layout, 0, set);
            draw::bind(frame, &self.light_layout, 1, &self.light_set);
            draw::cover(frame);
            self.light.end(frame);
            frame.mark();
            // Compose reads both images, whatever is in them.
            let quality = self.quality();
            match self.way {
                Way::Sky => {}
                Way::Flat => {
                    quality.mirror.cast(frame, [0.0; 4], |frame| {
                        frame.bind_pipeline(&self.draw_under, &[]);
                        draw::bind(frame, &self.under_layout, 0, set);
                        for thing in &self.things {
                            thing.draw(frame, &self.under_layout);
                        }
                    });
                    frame.mark();
                }
                Way::Picture => quality.reflections.run(frame, &settings),
            }
        }
        Ok(())
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // Everything matches the layout.
        unsafe {
            frame.bind_pipeline(&self.compose, &[]);
            draw::bind(frame, &self.layout, 0, &self.slots[slot].1);
            draw::bind(frame, &self.layout, 1, &self.quality().set);
            draw::cover(frame);
        }
        Ok(())
    }
}
