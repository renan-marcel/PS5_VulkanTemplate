// SPDX-License-Identifier: GPL-3.0-or-later
//! A walk through a station in orbit, with everything that the other samples
//! show one by one. Small frames add up to a 4K picture, and the interface is
//! drawn over it. Three of its six qualities also ask rays.
use super::{Entry, Group, menu::Place};
use crate::{
    Context, Platform, Result, Sample,
    air::{self, Air},
    camera::Camera,
    draw::{self, Blend, Look, Target},
    gpu::{self, shader},
    history::{Key, Order, Turn, jitter},
    hybrid::share,
    input::{Input, button},
    metrics::Pass,
    motion::{self, Film},
    occlusion::{self, Occlusion, lens},
    reflections::{self, Reflections},
    run::WAIT_NS,
    station::{self, DOORS, END, LIGHT, MAPS, Moment, Station, Surfaces, effect},
    temporal::Upscaler,
    traced::{Answers, Ask, Mirrors, Solid, Starts, Sun, Wish},
    ui::{GLASS, Kit, Layer},
    window::Rows,
};
use alloc::{boxed::Box, string::String, vec::Vec};
use glam::{Vec2, Vec3, Vec4};
use kit::{
    audio::cues::{Cue, SoundSet},
    gfx::draw_list::{Color, DrawList, FULL_UV, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH},
    ui::{
        components::{
            component::{Canvas, default_theme},
            hud::{HudBacking, ObjectiveTracker},
            overlay::StatusKind,
            toast::ToastStack,
        },
        feedback::Feedback,
    },
};
use ps5_vulkan::{
    Binding, DescriptorLayout, DescriptorSet, Image, Pipeline, PipelineLayout, Recording, Role,
    Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "orbitalstation",
    group: Group::Graphics,
    title: "Orbital station",
    about: "A walk from a room to the open deck, with every effect of the other samples",
    needs: |_| true,
    whole_pad: false,
    frames: 360,
    controls: "the camera walks until a stick moves: then the left one walks and the right one \
               looks, Cross opens and closes the closest door, Square changes the light, Triangle \
               the quality, left and right show the images behind the picture, down and up take \
               effects away and bring them back, Circle starts again",
    create,
};

/// Stops on the way. The other qualities, no effects and the alarm in the room,
/// the ways, and the room after all qualities took turns.
pub const VARIANTS: &[&str] = &[
    "room", "door", "corridor", "economy", "high", "plain", "alarm", "ways", "balanced", "quality",
    "extreme", "switch",
];

/// The kit's lists read the picture from an image of this format.
const VIEW: vk::Format = vk::Format::R8G8B8A8_UNORM;
const LIGHTS: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
const SCREEN: Rect = Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
const SPARKS: u32 = 90;
const ONE: vk::Extent2D = vk::Extent2D {
    width: 1,
    height: 1,
};

struct Quality {
    title: &'static str,
    /// For the log and the reports.
    mode: &'static str,
    /// Of the small frames, for a screen of 2160 lines.
    lines: u32,
    maps: usize,
    /// Effects that it has.
    effects: u32,
    /// Points around a pixel, and steps of the rays of mirrors and air.
    points: u32,
    steps: u32,
    air: u32,
    wish: Wish,
}

/// Those before this one need no rays.
const TRACED: usize = 3;
const QUALITIES: [Quality; 6] = [
    Quality {
        title: "Economy",
        mode: "economy, 1080 lines",
        lines: 1080,
        maps: 1,
        effects: effect::OCCLUSION | effect::GLOW | effect::SPARKS,
        points: 8,
        steps: 0,
        air: 0,
        wish: NO_RAYS,
    },
    Quality {
        title: "Performance",
        mode: "performance, 1080 lines",
        lines: 1080,
        maps: MAPS,
        effects: ALL,
        points: 12,
        steps: 32,
        air: 16,
        wish: NO_RAYS,
    },
    Quality {
        title: "High",
        mode: "high, 1440 lines",
        lines: 1440,
        maps: MAPS,
        effects: ALL,
        points: 16,
        steps: 48,
        air: 24,
        wish: NO_RAYS,
    },
    // The dusty air still reads one shadow map.
    Quality {
        title: "Balanced with rays",
        mode: "balanced, 1260 lines, ray shadows, and rays where the picture mirrors nothing",
        lines: 1260,
        maps: 1,
        effects: ALL | effect::RAY_SUN,
        points: 12,
        steps: 32,
        air: 16,
        wish: Wish {
            sun: Some(Sun::Hard),
            mirrors: Some((Mirrors::Mixed, 2)),
            ..NO_RAYS
        },
    },
    Quality {
        title: "Quality with rays",
        mode: "quality, 1440 lines, soft ray shadows, reflections and occlusion",
        lines: 1440,
        maps: 1,
        effects: ALL | effect::RAY_SUN,
        points: 0,
        steps: 0,
        air: 24,
        wish: Wish {
            sun: Some(Sun::Soft(2)),
            open: Some(2),
            mirrors: Some((Mirrors::Rough, 2)),
            bounces: None,
        },
    },
    Quality {
        title: "Extreme with rays",
        mode: "extreme, 2160 lines, soft ray shadows, reflections, occlusion and bounced light",
        lines: 2160,
        maps: 1,
        effects: ALL | effect::RAY_SUN | effect::BOUNCES,
        points: 0,
        steps: 0,
        air: 24,
        wish: Wish {
            sun: Some(Sun::Soft(2)),
            open: Some(3),
            mirrors: Some((Mirrors::Rough, 3)),
            bounces: Some(4),
        },
    },
];
const NO_RAYS: Wish = Wish {
    sun: None,
    open: None,
    mirrors: None,
    bounces: None,
};
const ALL: u32 =
    effect::OCCLUSION | effect::REFLECTIONS | effect::AIR | effect::GLOW | effect::SPARKS;

/// In the order that up brings them back.
const EFFECTS: [(u32, &str); 7] = [
    (effect::OCCLUSION, "Occlusion"),
    (effect::GLOW, "Glow"),
    (effect::SPARKS, "Sparks"),
    (effect::AIR, "Dusty air"),
    (effect::REFLECTIONS, "Reflections"),
    (effect::RAY_SUN, "Ray shadows"),
    (effect::BOUNCES, "Bounced light"),
];

struct Light {
    title: &'static str,
    /// The sun, and the brightness of the screens.
    sun: Vec4,
    lamps: Vec3,
}

const LIGHTING: [Light; 3] = [
    Light {
        title: "Day shift",
        sun: Vec4::new(3.4, 3.1, 2.7, 0.9),
        lamps: Vec3::ONE,
    },
    Light {
        title: "Alarm",
        sun: Vec4::new(1.6, 1.4, 1.2, 0.9),
        lamps: Vec3::new(1.1, 0.10, 0.06),
    },
    Light {
        title: "Night shift",
        sun: Vec4::new(2.6, 2.5, 2.4, 0.5),
        lamps: Vec3::new(0.06, 0.10, 0.18),
    },
];

/// What left and right show.
const VIEWS: [&str; 9] = [
    "picture",
    "colors",
    "directions",
    "distance",
    "motion",
    "occlusion",
    "reflections",
    "air",
    "glow",
];

/// Seconds, the place, and where the camera looks: degrees down and to the
/// right.
const WALK: [(f32, Vec3, f32, f32); 9] = [
    (0.0, Vec3::new(2.4, 1.65, -0.9), 3.0, -27.0),
    (3.0, Vec3::new(1.5, 1.65, -2.6), 4.0, -22.0),
    (5.0, Vec3::new(0.2, 1.65, -5.6), 2.0, 0.0),
    (6.6, Vec3::new(0.0, 1.65, -9.1), 1.0, 0.0),
    (9.6, Vec3::new(-0.2, 1.65, -14.6), 0.0, 8.0),
    (12.4, Vec3::new(0.0, 1.65, -21.1), -1.0, 3.0),
    (15.0, Vec3::new(-0.8, 1.65, -26.2), -5.0, 20.0),
    (18.0, Vec3::new(-0.4, 1.65, -29.0), -5.0, 32.0),
    (24.0, Vec3::new(0.6, 1.70, -30.4), -6.0, 38.0),
];
/// When each door opens on the walk.
const OPEN: [f32; 2] = [3.9, 9.6];
/// Reference runs walk faster, so that 360 frames get outside.
const HURRY: f32 = 2.8;

const START: Camera = Camera {
    position: Vec3::ZERO,
    rotation: Vec3::ZERO,
    angle: 62.0,
    near: 0.08,
    far: 1600.0,
    flip: true,
    walk: Some(2.6),
};

/// A walking camera keeps the opposite of where it is, except for its height.
fn position(place: Vec3) -> Vec3 {
    place * Vec3::new(-1.0, 1.0, -1.0)
}

/// The camera at a time of the walk. Its speed has no steps.
fn walk(time: f32) -> Camera {
    let last = WALK.len() - 1;
    let at = WALK.iter().rposition(|key| key.0 <= time).unwrap_or(0);
    let value = |key: &(f32, Vec3, f32, f32)| (key.1, Vec3::new(key.2, key.3, 0.0));
    let (place, look) = if at == last {
        value(&WALK[last])
    } else {
        let part = (time - WALK[at].0) / (WALK[at + 1].0 - WALK[at].0);
        let long = WALK[at + 1].0 - WALK[at].0;
        // How fast it is at each end: as fast as between the neighbors.
        let speed = |i: usize| {
            if i == 0 || i == last {
                return (Vec3::ZERO, Vec3::ZERO);
            }
            let ((a, b), (c, d)) = (value(&WALK[i - 1]), value(&WALK[i + 1]));
            let time = WALK[i + 1].0 - WALK[i - 1].0;
            ((c - a) / time, (d - b) / time)
        };
        let (from, to) = (value(&WALK[at]), value(&WALK[at + 1]));
        let (leave, arrive) = (speed(at), speed(at + 1));
        let mix = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
            let (p, p2) = (part, part * part);
            let p3 = p2 * p;
            a * (2.0 * p3 - 3.0 * p2 + 1.0)
                + b * (3.0 * p2 - 2.0 * p3)
                + c * long * (p3 - 2.0 * p2 + p)
                + d * long * (p3 - p2)
        };
        (
            mix(from.0, to.0, leave.0, arrive.0),
            mix(from.1, to.1, leave.1, arrive.1),
        )
    };
    Camera {
        position: position(place),
        rotation: look,
        ..START
    }
}

/// Keep a walking camera inside. Doors only let it through when they are open.
fn inside(before: Vec3, now: Vec3, doors: [f32; 2]) -> Vec3 {
    let mut now = Vec3::new(now.x, 1.65, now.z);
    for (z, open) in DOORS.into_iter().zip(doors) {
        let near = 0.35;
        // The wall is only open in its middle.
        if open < 0.8 || before.x.abs() > 0.7 {
            if before.z > z {
                now.z = now.z.max(z + near);
            } else {
                now.z = now.z.min(z - near);
            }
        } else if (now.z - z).abs() < near {
            now.x = now.x.clamp(-0.7, 0.7);
        }
    }
    let wide = if now.z > DOORS[0] {
        3.0
    } else if now.z > DOORS[1] {
        1.2
    } else {
        4.6
    };
    now.x = now.x.clamp(-wide, wide);
    now.z = now.z.clamp(END + 0.4, -0.5);
    now
}

/// What only one quality needs. Another one gives it back.
struct Stack {
    films: [Film; 2],
    surfaces: Surfaces,
    lights: Target,
    /// The depth is another image in every second frame.
    occlusion: Option<[Occlusion; 2]>,
    reflections: Option<[Reflections; 2]>,
    air: Option<[Air; 2]>,
    answers: Option<Answers>,
    /// Bright parts, blurred to the right, and then down.
    glow: [Target; 3],
    bright: DescriptorSet,
    blur: [DescriptorSet; 2],
    images: [DescriptorSet; 2],
    more: [DescriptorSet; 2],
    last: [DescriptorSet; 2],
    add: [DescriptorSet; 2],
}

impl Stack {
    fn new(
        context: &Context<'_>,
        quality: &Quality,
        (station, solid): (&Station, Option<&Solid>),
        upscaler: &Upscaler,
        (slots, blank): (&[DescriptorLayout; 4], &Image),
    ) -> Result<Self> {
        let (wish, lines) = (&quality.wish, quality.lines);
        let has = |effect: u32| quality.effects & effect != 0;
        let (device, whole) = (context.device, context.extent);
        let part = |by: u32| {
            let part = |length: u32| (length * lines / 2160 / by).max(1);
            vk::Extent2D {
                width: part(whole.width),
                height: part(whole.height),
            }
        };
        let extent = part(1);
        let film = || -> Result<_> {
            let mut film = Film::new(device, extent)?;
            // Textures as sharp as the large picture needs them.
            film.detail = libm::log2f(extent.height as f32 / whole.height as f32);
            Ok(film)
        };
        let films = [film()?, film()?];
        let surfaces = Surfaces::new(context, extent)?;
        let lights = Target::sized(device, extent, &[LIGHTS], None)?;
        let light = &lights.colors[0];
        let occlusion =
            |film: &Film| Occlusion::new(context, part(2), &film.depth, surfaces.normals());
        let occlusion = match has(effect::OCCLUSION) && wish.open.is_none() {
            true => Some([occlusion(&films[0])?, occlusion(&films[1])?]),
            false => None,
        };
        let reflections = |film: &Film| {
            let images = [surfaces.normals(), &film.depth, surfaces.colors()];
            Reflections::new(context, part(2), images, light)
        };
        let rough = matches!(wish.mirrors, Some((Mirrors::Rough, _)));
        let reflections = match has(effect::REFLECTIONS) && !rough {
            true => Some([reflections(&films[0])?, reflections(&films[1])?]),
            false => None,
        };
        let air = |film: &Film| Air::new(context, part(2), &film.depth, &station.maps);
        let air = match has(effect::AIR) {
            true => Some([air(&films[0])?, air(&films[1])?]),
            false => None,
        };
        let known = |at: usize| reflections.as_ref().map_or(blank, |both| both[at].image());
        let starts = Starts {
            depths: films.each_ref().map(|film| &film.depth),
            normals: surfaces.normals(),
            surfaces: surfaces.colors(),
            known: [known(0), known(1)],
        };
        let answers =
            solid.map(|solid| Answers::new(context, solid, station, extent, &starts, wish));
        let answers = answers.transpose()?;
        // The blank image is in place of what this quality does not have.
        let answer = |ask| answers.as_ref().and_then(|all| all.image(ask));
        let open = |at: usize| match (&occlusion, answer(Ask::Open)) {
            (_, Some(image)) => image,
            (Some(both), None) => both[at].image(),
            (None, None) => blank,
        };
        let mirrored = |at: usize| answer(Ask::Mirrors).unwrap_or_else(|| known(at));
        let dust = |at: usize| air.as_ref().map_or(blank, |both| both[at].image());
        let glow = || Target::sized(device, part(4), &[LIGHTS], None);
        let glow = [glow()?, glow()?, glow()?];
        // Without an effect nothing fills its image, but the last pass knows it.
        unsafe {
            device.run(WAIT_NS, |api, commands| {
                for film in &films {
                    film.open(api, commands);
                }
                let occlusion = occlusion.iter().flatten().map(Occlusion::image);
                let reflections = reflections.iter().flatten().map(Reflections::image);
                let glow = [&glow[2].colors[0]];
                for image in occlusion.chain(reflections).chain(glow) {
                    image.change(api, commands, Role::NEW, Role::FRAGMENT_TEXTURE);
                }
            })
        }?;

        let edge = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let exact = &gpu::sampler(context, vk::Filter::NEAREST, edge, 1.0)?;
        let smooth = &gpu::sampler(context, vk::Filter::LINEAR, edge, 1.0)?;
        let [images, more, last, one] = slots;
        let single = |image: &Image| DescriptorSet::new(one, &[Binding::Texture(image, smooth)]);
        let images = |at: usize| {
            let film: &Film = &films[at];
            let bindings = [
                Binding::Texture(surfaces.colors(), exact),
                Binding::Texture(surfaces.normals(), exact),
                Binding::Texture(surfaces.glows(), exact),
                Binding::Texture(&film.motion, exact),
                Binding::Texture(&film.depth, exact),
                Binding::Texture(open(at), smooth),
                Binding::Texture(answer(Ask::Sun).unwrap_or(blank), exact),
                Binding::Texture(answer(Ask::Bounces).unwrap_or(blank), exact),
            ];
            DescriptorSet::new(images, &bindings)
        };
        let more = |at: usize| {
            let bindings = [
                Binding::Texture(light, exact),
                Binding::Texture(mirrored(at), exact),
                Binding::Texture(dust(at), exact),
            ];
            DescriptorSet::new(more, &bindings)
        };
        let last = |at: usize| {
            let bindings = [
                Binding::Texture(&upscaler.pictures[at].colors[0], exact),
                Binding::Texture(&glow[2].colors[0], smooth),
            ];
            DescriptorSet::new(last, &bindings)
        };
        Ok(Self {
            bright: single(light)?,
            blur: [single(&glow[0].colors[0])?, single(&glow[1].colors[0])?],
            images: [images(0)?, images(1)?],
            more: [more(0)?, more(1)?],
            last: [last(0)?, last(1)?],
            add: upscaler.sets(&films)?,
            films,
            surfaces,
            lights,
            occlusion,
            reflections,
            air,
            glow,
            answers,
        })
    }

    /// Bytes of its images.
    fn bytes(&self) -> u64 {
        let size = |extent: vk::Extent2D| u64::from(extent.width) * u64::from(extent.height);
        // Colors, directions, glow and light, for each pixel.
        let large = (4 + 8 + 4 + 8) * size(self.lights.extent);
        // Two images of occlusion, one of reflections and two of air, twice.
        let half = 2
            * (self.occlusion.is_some() as u64 * 2
                + self.reflections.is_some() as u64 * 8
                + self.air.is_some() as u64 * 16)
            * size(self.lights.extent)
            / 4;
        let glow = 3 * 8 * size(self.glow[0].extent);
        let answers = self.answers.as_ref().map_or(0, Answers::bytes);
        self.films.iter().map(Film::bytes).sum::<u64>() + large + half + glow + answers
    }
}

struct Walk {
    station: Station,
    upscaler: Upscaler,
    /// Made when a quality first needs it.
    solid: Option<Solid>,
    /// Whether this GPU can use [`Solid`].
    rays: bool,
    stack: Stack,
    /// The quality that the stack is for.
    loaded: usize,
    slots: [DescriptorLayout; 4],
    blank: Image,
    layouts: [PipelineLayout; 3],
    /// Light, sparks, finish and the last pass.
    light: Pipeline,
    sparks: Pipeline,
    finish: Pipeline,
    last: Pipeline,
    glow_layout: PipelineLayout,
    /// Bright parts, and the blur to the right and down.
    glow: [Pipeline; 3],
    view: Target,
    kit: Kit,
    /// The picture, and what is over it.
    lists: [DrawList; 2],
    objectives: ObjectiveTracker,
    goals: [i32; 3],
    toasts: ToastStack,
    feedback: Feedback,
    order: Order,
    turn: Turn,
    before: Option<(Moment, [f32; 2])>,
    camera: Camera,
    /// The time of the walk. None after a stick moved.
    walk: Option<f32>,
    /// The walk stops here.
    hold: f32,
    pace: f32,
    open: [bool; 2],
    doors: [f32; 2],
    time: f32,
    /// Counts steps.
    frame: u32,
    quality: usize,
    /// All qualities take turns, and then the first one comes back.
    switch: bool,
    needs: u32,
    lighting: usize,
    effects: usize,
    shown: usize,
    /// Buttons that the window pressed.
    asked: u32,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let station = Station::new(context)?;
    let slots = |count: u32| {
        let kind = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
        let slots: Vec<_> = (0..count)
            .map(|binding| Slot::new(binding, kind, fragment | vertex))
            .collect();
        DescriptorLayout::new(device, &slots)
    };
    let slots = [slots(8)?, slots(3)?, slots(2)?, slots(1)?];
    let [images, more, last, one] = &slots;
    let layout = |sets: &[&DescriptorLayout]| PipelineLayout::new(device, sets, &[]);
    let layouts = [
        layout(&[&station.slots, images])?,
        layout(&[&station.slots, images, more])?,
        layout(&[&station.slots, images, more, last])?,
    ];
    let glow_layout = layout(&[one])?;
    let cover = shader!("rust/ssao/cover.vert.spv");
    let build = |shaders: &[Stage<'_>], color, blend, layout| {
        let look = Look {
            shaders,
            colors: &[color],
            blend,
            ..Look::DEFAULT
        };
        // The shaders read the sets of these layouts.
        unsafe { look.build(layout) }
    };
    let pass = |code, color, layout| {
        let shaders = [Stage::new(vertex, cover), Stage::new(fragment, code)];
        build(&shaders, color, Blend::Replace, layout)
    };
    let sparks = [
        Stage::new(vertex, shader!("rust/station/spark.vert.spv")),
        Stage::new(fragment, shader!("rust/station/spark.frag.spv")),
    ];
    let blur = |down: u32| {
        let code = shader!("rust/station/blur.frag.spv");
        let stage = Stage {
            constants: &[down],
            ..Stage::new(fragment, code)
        };
        let shaders = [Stage::new(vertex, cover), stage];
        build(&shaders, LIGHTS, Blend::Replace, &glow_layout)
    };
    let [first, second, third] = &layouts;
    let light = pass(shader!("rust/station/light.frag.spv"), LIGHTS, first)?;
    let sparks = build(&sparks, VIEW, Blend::Add, first)?;
    let finish = shader!("rust/station/finish.frag.spv");
    let finish = pass(finish, motion::COLOR, second)?;
    let last = pass(shader!("rust/station/last.frag.spv"), VIEW, third)?;
    let bright = shader!("rust/station/bright.frag.spv");
    let bright = pass(bright, LIGHTS, &glow_layout)?;
    let glow = [bright, blur(0)?, blur(1)?];

    let mut kit = Kit::new(context)?;
    let view = Target::sized(device, context.extent, &[VIEW], None)?;
    let picture = kit.paint.show(&view.colors[0])?;
    let lists: [DrawList; 2] = Default::default();
    lists[0].image(picture, SCREEN, FULL_UV, Color::rgb(0xff_ffff, 1.0), 0.0);
    let theme = *default_theme();
    let mut toasts = ToastStack::default();
    toasts.style.base.theme = theme;
    toasts.set_bounds(Rect::new(64.0, 64.0, 480.0, 300.0));
    let mut objectives = ObjectiveTracker::default();
    objectives.style.base.base.theme = theme;
    objectives.style.base.backing = HudBacking::Plate;
    objectives.title = "Inspection".into();
    objectives.set_bounds(Rect::new(1440.0, 64.0, 416.0, 190.0));

    let upscaler = Upscaler::new(context, context.extent)?;
    let variant = context.variant.get();
    let rays = Solid::possible(context);
    // The page about rays starts with them.
    let from_rays = context.live && context.place.get() == Place::Samples(Group::Rays);
    let quality = match variant {
        "economy" => 0,
        "high" => 2,
        "balanced" => TRACED,
        "quality" => TRACED + 1,
        "extreme" => TRACED + 2,
        _ if from_rays => TRACED,
        _ => 1,
    };
    // The closest one that asks no rays.
    let quality = if quality >= TRACED && !rays {
        1
    } else {
        quality
    };
    let blank = gpu::upload(context, VIEW, ONE, &[0; 4], false)?;
    let solid = match quality >= TRACED {
        true => Some(Solid::new(context)?),
        false => None,
    };
    let stack = Stack::new(
        context,
        &QUALITIES[quality],
        (&station, solid.as_ref()),
        &upscaler,
        (&slots, &blank),
    )?;
    let mut walk = Walk {
        station,
        upscaler,
        solid,
        rays,
        stack,
        loaded: quality,
        slots,
        blank,
        layouts,
        light,
        sparks,
        finish,
        last,
        glow_layout,
        glow,
        view,
        kit,
        lists,
        objectives,
        goals: [0; 3],
        toasts,
        feedback: Feedback::default(),
        order: Order::default(),
        turn: Turn {
            write: 0,
            read: None,
        },
        before: None,
        camera: START,
        walk: None,
        hold: match variant {
            "room" | "economy" | "high" | "plain" | "alarm" | "balanced" | "quality"
            | "extreme" | "switch" => 2.0,
            "door" => 4.75,
            "corridor" => 10.4,
            _ => f32::INFINITY,
        },
        pace: if context.reference { HURRY } else { 1.0 },
        open: [false; 2],
        doors: [0.0; 2],
        time: 0.0,
        frame: 0,
        quality,
        switch: variant == "switch",
        needs: match variant {
            "balanced" | "quality" => 48,
            "extreme" => 24,
            _ => 96,
        },
        lighting: usize::from(variant == "alarm"),
        effects: if variant == "plain" { 0 } else { EFFECTS.len() },
        asked: 0,
        shown: if variant == "ways" { 4 } else { 0 },
    };
    walk.restart();
    Ok(Box::new(walk))
}

impl Walk {
    /// Go back to the start of the walk.
    fn restart(&mut self) {
        (self.walk, self.camera) = (Some(0.0), walk(0.0));
        (self.open, self.doors) = ([false; 2], [0.0; 2]);
        self.order.cut();
        self.toasts.clear(true);
        self.objectives.clear(true);
        self.goals = [
            "Leave the control room",
            "Cross the corridor",
            "Reach the deck",
        ]
        .map(|goal| self.objectives.add(goal.into(), String::new(), None));
    }

    fn say(&mut self, title: &str, body: &str) {
        let (title, body) = (title.into(), body.into());
        self.toasts.clear(true);
        self.toasts.push(StatusKind::Info, title, body, 2.0);
    }

    fn door(&mut self, at: usize, open: bool) {
        if self.open[at] != open {
            self.open[at] = open;
            let cue = if open { Cue::Open } else { Cue::Back };
            self.feedback.play(cue, 1.0, 0.0, 1.0);
            self.feedback.rumble(0.35, 0.18);
        }
    }

    fn quality(&self) -> &'static Quality {
        &QUALITIES[self.quality]
    }

    /// Bits of the effects that are drawn.
    fn bits(&self) -> u32 {
        let on = EFFECTS[..self.effects].iter().map(|effect| effect.0);
        let bits = self.quality().effects & on.sum::<u32>();
        match self.quality().wish.mirrors {
            Some(_) if bits & effect::REFLECTIONS != 0 => bits | effect::RAY_MIRRORS,
            _ => bits,
        }
    }

    /// The next quality that this GPU can use.
    fn next(&mut self) {
        let count = if self.rays { QUALITIES.len() } else { TRACED };
        self.quality = (self.quality + 1) % count;
    }
}

impl Sample for Walk {
    fn settings(&mut self, rows: &mut Rows) {
        let count = if self.rays { QUALITIES.len() } else { TRACED };
        let names: Vec<_> = QUALITIES[..count].iter().map(|q| q.title).collect();
        rows.choice("Quality", &mut self.quality, &names);
        let names = LIGHTING.each_ref().map(|light| light.title);
        rows.choice("Light", &mut self.lighting, &names);
        rows.choice("Show", &mut self.shown, &VIEWS);
        let own = self.quality().effects;
        let effects = (1..).zip(EFFECTS).filter(|(_, (bit, _))| own & bit != 0);
        let mut names = Vec::from([(0, "none")]);
        names.extend(effects.map(|(at, (_, name))| (at, name)));
        // All of them count, even those that this quality does not have.
        let last = names.last().map_or(0, |last| last.0);
        let mut effect = self.effects.min(last);
        if rows.pick("Effects up to", &mut effect, &names) {
            self.effects = effect;
        }
        if rows.action("Open or close the door") {
            self.asked |= button::CROSS;
        }
        if rows.action("Start again") {
            self.asked |= button::CIRCLE;
        }
    }

    fn step(&mut self, pad: &Input, seconds: f32) {
        let pad = &Input {
            pressed: pad.pressed | core::mem::take(&mut self.asked),
            ..*pad
        };
        let (_, seconds) = self.kit.step(pad, seconds);
        self.feedback.clear();
        self.time += seconds;
        self.frame = self.frame.wrapping_add(1);
        if self.switch && self.frame.is_multiple_of(20) && self.frame <= 20 * QUALITIES.len() as u32
        {
            self.next();
        }
        if pad.pressed(button::CIRCLE) {
            self.restart();
        }
        if pad.pressed(button::SQUARE) {
            self.lighting = (self.lighting + 1) % LIGHTING.len();
            self.say(LIGHTING[self.lighting].title, "Lighting");
            self.feedback.play(Cue::Toggle, 1.0, 0.0, 1.0);
        }
        if pad.pressed(button::TRIANGLE) {
            self.next();
            self.say(self.quality().title, "Quality");
            self.feedback.play(Cue::Toggle, 1.0, 0.0, 1.0);
        }
        let views = VIEWS.len();
        for (key, step) in [(button::LEFT, views - 1), (button::RIGHT, 1)] {
            if pad.pressed(key) {
                self.shown = (self.shown + step) % views;
                self.say(VIEWS[self.shown], "Image");
            }
        }
        // Those that this quality does not have go by.
        let has = |at: usize| self.quality().effects & EFFECTS[at].0 != 0;
        if pad.pressed(button::UP)
            && let Some(at) = (self.effects..EFFECTS.len()).find(|&at| has(at))
        {
            self.effects = at + 1;
            self.say(EFFECTS[at].1, "Effect added");
        } else if pad.pressed(button::DOWN)
            && let Some(at) = (0..self.effects).rev().find(|&at| has(at))
        {
            self.effects = at;
            self.say(EFFECTS[at].1, "Effect taken away");
        }

        let moved = pad.left.iter().chain(&pad.right).any(|v| v.abs() > 0.2);
        if moved || pad.pressed(button::CROSS) {
            self.walk = None;
        }
        if let Some(time) = self.walk {
            let time = (time + seconds * self.pace).min(self.hold);
            for (at, open) in OPEN.into_iter().enumerate() {
                if time >= open {
                    self.door(at, true);
                }
            }
            (self.walk, self.camera) = (Some(time), walk(time));
            if time > WALK[WALK.len() - 1].0 {
                self.restart();
            }
        } else {
            let before = self.camera.eye();
            self.camera.step(pad, seconds);
            let place = inside(before, self.camera.eye(), self.doors);
            self.camera.position = position(place);
            if pad.pressed(button::CROSS) {
                let away = |door: f32| (place.z - door).abs();
                let at = usize::from(away(DOORS[1]) < away(DOORS[0]));
                // Never on the camera.
                if away(DOORS[at]) < 5.0 && away(DOORS[at]) > 0.5 {
                    self.door(at, !self.open[at]);
                } else {
                    self.feedback.play(Cue::Error, 1.0, 0.0, 1.0);
                }
            }
        }
        for (door, open) in self.doors.iter_mut().zip(self.open) {
            let step = seconds * self.pace * 1.1;
            *door = if open { *door + step } else { *door - step }.clamp(0.0, 1.0);
        }
        let z = self.camera.eye().z;
        let done = [z < DOORS[0], z < DOORS[1], z < END + 8.0];
        for (goal, done) in self.goals.into_iter().zip(done) {
            if done && !self.objectives.done(goal) {
                self.objectives.complete(goal, Some(&mut self.feedback));
            }
        }
        self.objectives.update(seconds);
        self.toasts.update(seconds, &mut self.feedback);
    }

    fn act(&mut self, platform: &dyn Platform) {
        let design = (SoundSet::Glass, None);
        self.kit.act(platform, &self.feedback, design, false);
    }

    fn needs(&self) -> u32 {
        // What is older hardly counts. Larger frames fill the picture sooner, and
        // take the PC much longer.
        self.needs
    }

    fn mode(&self) -> &'static str {
        match self.effects {
            0 => "without effects",
            _ => self.quality().mode,
        }
    }

    fn work(&mut self, context: &Context<'_>) -> Result<()> {
        if self.loaded == self.quality {
            return Ok(());
        }
        let quality = self.quality();
        let traced = self.quality >= TRACED;
        if traced && self.solid.is_none() {
            self.solid = Some(Solid::new(context)?);
        }
        let solid = self.solid.as_ref().filter(|_| traced);
        // Frames that still run keep what they use of the old one.
        self.stack = Stack::new(
            context,
            quality,
            (&self.station, solid),
            &self.upscaler,
            (&self.slots, &self.blank),
        )?;
        if !traced {
            self.solid = None;
        }
        self.loaded = self.quality;
        Ok(())
    }

    fn passes(&self) -> Vec<Pass> {
        let (stack, bits) = (&self.stack, self.bits());
        let extent = stack.films[0].extent;
        let mut passes = self.station.passes(self.quality().maps, extent);
        let ask = |passes: &mut Vec<Pass>, on, ask| {
            let answers = stack.answers.iter().filter(|_| bits & on != 0);
            passes.extend(answers.flat_map(|answers| answers.passes(ask)));
        };
        passes.extend(self.solid.as_ref().map(Solid::pass));
        ask(&mut passes, effect::RAY_SUN, Ask::Sun);
        if bits & effect::OCCLUSION != 0 {
            passes.extend(stack.occlusion.iter().flat_map(|both| both[0].passes()));
        }
        ask(&mut passes, effect::OCCLUSION, Ask::Open);
        ask(&mut passes, effect::BOUNCES, Ask::Bounces);
        passes.push(stack.lights.pass("light"));
        if bits & effect::REFLECTIONS != 0 {
            passes.extend(stack.reflections.iter().map(|both| both[0].pass()));
        }
        ask(&mut passes, effect::REFLECTIONS, Ask::Mirrors);
        if bits & effect::AIR != 0 {
            passes.extend(stack.air.iter().flat_map(|both| both[0].passes()));
        }
        if bits & effect::GLOW != 0 {
            passes.push(stack.glow[0].pass("glow"));
        }
        passes.push(stack.lights.pass("finish"));
        passes.push(self.upscaler.pass());
        passes.push(self.view.pass("picture"));
        passes
    }

    fn counters(&self) -> Vec<(&'static str, u64)> {
        let found = self.station.found;
        [
            ("rocks_drawn", found.levels.iter().sum::<u32>().into()),
            ("rocks_hidden", found.hidden.into()),
            ("frame_bytes", self.stack.bytes()),
            (
                "ray_scene_bytes",
                self.solid.as_ref().map_or(0, Solid::bytes),
            ),
            ("picture_bytes", self.upscaler.bytes()),
            ("lines", self.quality().lines.into()),
        ]
        .into()
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let (quality, bits) = (self.quality(), self.bits());
        let stack = &mut self.stack;
        let extent = stack.films[0].extent;
        self.turn = self.order.turn(Key {
            size: [extent.width, extent.height],
            mode: self.quality as u32,
        });
        if let Some(answers) = &mut stack.answers
            && self.turn.read.is_none()
        {
            answers.cut();
        }
        let now = self.station.at(self.camera, self.time, self.doors);
        let (before, last) = match &self.before {
            Some((moment, shift)) if self.turn.read.is_some() => (moment, *shift),
            _ => (&now, [0.0; 2]),
        };
        // Eight for every pixel of the large picture.
        let own = jitter(
            self.frame.wrapping_sub(1),
            8 * (2160 / quality.lines).pow(2),
        );
        let light = &LIGHTING[self.lighting];
        let settings = station::Settings {
            maps: quality.maps,
            effects: bits,
            shown: self.shown as u32,
            sharp: 0.5,
            sun: light.sun,
            lamps: light.lamps,
        };
        let aspect = extent.width as f32 / extent.height as f32;
        let (camera, write) = (&self.camera, self.turn.write);
        let film = &stack.films[write];
        let lens = lens(&camera.projection(aspect));
        let [first, second, third] = &self.layouts;
        // The GPU finished the last frame of this slot. The one before this one
        // comes first on the same queue, and every image waits for its readers.
        unsafe {
            let images = (film, &stack.surfaces);
            (self.station).run(frame, slot, &settings, images, [&now, before], own)?;
            let set = self.station.set(slot);
            let map = camera.projection(aspect) * camera.view();
            let shot = (write, self.frame, map);
            // Only what this quality has does anything.
            let mut ask = |frame: &mut Recording, on: u32, ask| {
                if let (Some(solid), Some(answers)) = (&self.solid, &mut stack.answers)
                    && bits & on != 0
                {
                    answers.run(frame, solid, set, slot, ask, shot);
                }
            };
            if let Some(solid) = &self.solid {
                let size = Vec2::new(extent.width as f32, extent.height as f32);
                let shift = Vec2::from(own) / size;
                share(frame);
                solid.run(frame, slot, &now, (aspect, shift))?;
            }
            ask(frame, effect::RAY_SUN, Ask::Sun);
            ask(frame, effect::OCCLUSION, Ask::Open);
            ask(frame, effect::BOUNCES, Ask::Bounces);
            if let Some(occlusion) = &stack.occlusion
                && bits & effect::OCCLUSION != 0
            {
                let settings = occlusion::Settings {
                    lens,
                    radius: 0.45,
                    count: quality.points,
                };
                occlusion[write].run(frame, &settings);
            }
            stack.lights.begin(frame);
            frame.bind_pipeline(&self.light, &[]);
            draw::bind(frame, first, 0, set);
            draw::bind(frame, first, 1, &stack.images[write]);
            draw::cover(frame);
            stack.lights.end(frame);
            frame.mark();
            if let Some(reflections) = &stack.reflections
                && bits & effect::REFLECTIONS != 0
            {
                let settings = reflections::Settings {
                    lens,
                    reach: 14.0,
                    thick: 0.35,
                    steps: quality.steps,
                    near: camera.near,
                };
                reflections[write].run(frame, &settings);
                if self.solid.is_some() {
                    share(frame);
                }
            }
            ask(frame, effect::REFLECTIONS, Ask::Mirrors);
            if let Some(air) = &stack.air
                && bits & effect::AIR != 0
            {
                let maps = self.station.fit(camera, aspect, quality.maps);
                let settings = air::Settings {
                    view: camera.view(),
                    maps: maps.map(|map| map.from_world),
                    count: quality.maps as u32,
                    lens,
                    eye: camera.eye(),
                    light: LIGHT.normalize(),
                    ahead: 0.35,
                    sun: light.sun.truncate() * 0.45,
                    around: light.lamps * 0.05,
                    // The room and the corridor.
                    dusty: [Vec3::new(-4.0, 0.0, -21.0), Vec3::new(4.0, 3.4, 0.0)],
                    density: 0.075,
                    reach: 24.0,
                    steps: quality.air,
                };
                air[write].run(frame, slot, &settings)?;
            }
            if bits & effect::GLOW != 0 {
                let sets = [&stack.bright, &stack.blur[0], &stack.blur[1]];
                for (at, set) in sets.into_iter().enumerate() {
                    stack.glow[at].begin(frame);
                    frame.bind_pipeline(&self.glow[at], &[]);
                    draw::bind(frame, &self.glow_layout, 0, set);
                    draw::cover(frame);
                    stack.glow[at].end(frame);
                }
                frame.mark();
            }
            motion::onto(frame, &[&film.color], None, extent, |frame| {
                frame.bind_pipeline(&self.finish, &[]);
                let sets = [set, &stack.images[write], &stack.more[write]];
                for (at, set) in (0..).zip(sets) {
                    draw::bind(frame, second, at, set);
                }
                draw::cover(frame);
            });
            frame.mark();
            stack.films[1 - write].keep(frame);
            (self.upscaler).run(frame, &stack.add, self.turn, lens, [own, last]);
            self.view.begin(frame);
            frame.bind_pipeline(&self.last, &[]);
            let sets = [
                set,
                &stack.images[write],
                &stack.more[write],
                &stack.last[write],
            ];
            for (at, set) in (0..).zip(sets) {
                draw::bind(frame, third, at, set);
            }
            draw::cover(frame);
            // They are too fast for a picture of many frames.
            if bits & effect::SPARKS != 0 && self.shown == 0 {
                frame.bind_pipeline(&self.sparks, &[]);
                draw::bind(frame, first, 0, set);
                draw::bind(frame, first, 1, &stack.images[write]);
                let (api, commands) = frame.raw();
                api.cmd_draw(commands, 6, SPARKS, 0, 0);
            }
            self.view.end(frame);
            frame.mark();
        }
        self.before = Some((now, own));

        let [picture, hud] = &self.lists;
        hud.clear();
        let over = Canvas {
            list: hud,
            fonts: &self.kit.context.fonts,
            glass: GLASS,
            time: self.time,
        };
        self.objectives.draw(&over);
        self.toasts.draw(&over);
        let layers = [Layer::List(picture), Layer::Glass, Layer::List(hud)];
        unsafe { self.kit.paint.prepare(frame, slot, &layers) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.kit.paint.draw(frame, slot) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_walk_goes_through_open_doors() {
        let mut last = walk(0.0).eye();
        for step in 1..=240 {
            let time = step as f32 / 10.0;
            let place = walk(time).eye();
            assert!((place - last).length() < 0.4, "a jump at {time}");
            for (z, open) in DOORS.into_iter().zip(OPEN) {
                if (place.z - z).abs() < 0.4 {
                    assert!(place.x.abs() < 0.7, "a wall at {time}");
                    assert!(time > open + 1.0, "a closed door at {time}");
                }
            }
            last = place;
        }
    }

    #[test]
    fn closed_doors_and_walls_stop_the_camera() {
        let step = |from: [f32; 2], to: [f32; 2], doors| {
            let place = |[x, z]: [f32; 2]| Vec3::new(x, 1.65, z);
            let out = inside(place(from), place(to), doors);
            [out.x, out.z]
        };
        let front = DOORS[0] + 0.36;
        let stopped = step([0.0, front], [0.0, front - 0.1], [0.0; 2]);
        assert!(stopped[1] > DOORS[0] + 0.3);
        let through = step([0.0, front], [0.0, front - 0.1], [1.0, 0.0]);
        assert_eq!(through, [0.0, front - 0.1]);
        // Beside the open door is a wall.
        assert!(step([2.0, front], [2.0, front - 0.1], [1.0; 2])[1] > DOORS[0] + 0.3);
        assert_eq!(step([2.9, -4.0], [3.5, -4.0], [0.0; 2]), [3.0, -4.0]);
        assert!(step([0.0, -32.9], [0.0, -40.0], [1.0; 2])[1] > END);
    }

    #[test]
    fn effects_come_back_one_by_one() {
        let sum: u32 = EFFECTS.iter().map(|effect| effect.0).sum();
        assert_eq!(sum, ALL | effect::RAY_SUN | effect::BOUNCES);
        assert!(QUALITIES.iter().all(|quality| quality.effects & !sum == 0));
    }
}
