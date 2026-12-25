// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows with settings over a 3D scene, as Dear ImGui draws them.
use super::{Entry, Group};
use crate::{
    Context, Result, Sample,
    camera::Camera,
    draw::{self, Field, Look, Mesh},
    gpu::{self, shader},
    gui::{self, CLASSIC, DARK, Frame, Gui, LIGHT, Paint, Plot, Style},
    input::{Input, button},
    model::floats,
    ui,
};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::f32::consts::TAU;
use glam::{Vec2, Vec3, Vec4};
use ps5_vulkan::{
    Buffer, DescriptorLayout, DescriptorSet, Pipeline, PipelineLayout, Recording, Slot, Stage, vk,
};

pub const ENTRY: Entry = Entry {
    name: "imgui",
    group: Group::Graphics,
    title: "Windows",
    about: "Settings in windows over a 3D scene, as Dear ImGui draws them",
    needs: |_| true,
    whole_pad: true,
    frames: 60,
    controls: "directions choose, Cross uses, Circle goes back, Square folds the window, L1 and R1 \
               change it, the sticks move the camera, Options comes back to this menu",
    create,
};

const CAMERA: Camera = Camera {
    position: Vec3::new(-1.0, 0.0, -4.8),
    rotation: Vec3::new(4.5, -380.0, 0.0),
    angle: 45.0,
    ..Camera::ORBIT
};
const FILES: [&str; 3] = [
    "assets/models/ps5/imgui_background.gltf",
    "assets/models/ps5/imgui_models.gltf",
    "assets/models/ps5/imgui_ring.gltf",
];
/// Two matrices and the light.
const UNIFORM_BYTES: usize = 2 * 64 + 16;
/// The original's windows are this much larger on a 4K screen.
const SCALE: f32 = 2.5 / 2160.0;
const TITLE: &str = "User interfaces with ImGui";
/// What the original says, which is from its version.
const HELLO: &str = "dear imgui says hello. (1.65)";
/// For the parts of the original's demo that are not here.
const MISSING: &str = "Not in the Rust version";
const CURVE: [f32; 7] = [0.6, 0.1, 1.0, 0.5, 0.92, 0.1, 0.2];

/// Frames per second, measured once per second.
struct Speed {
    values: [f32; 50],
    /// The lowest and the highest one.
    limits: Option<[f32; 2]>,
    frames: f32,
    seconds: f32,
}

impl Speed {
    fn step(&mut self, seconds: f32) {
        if self.limits.is_some() {
            self.frames += 1.0;
            self.seconds += seconds;
            if self.seconds < 1.0 {
                return;
            }
        }
        // Zero in the first frame, as in the original.
        let speed = self.frames / self.seconds.max(1.0);
        (self.frames, self.seconds) = (0.0, 0.0);
        self.values.rotate_left(1);
        self.values[49] = speed;
        let [low, high] = self.limits.unwrap_or([speed; 2]);
        self.limits = Some([low.min(speed), high.max(speed)]);
    }
}

/// What the example settings change.
struct Settings {
    /// The background, the models and the ring.
    shown: [bool; 3],
    move_light: bool,
    light_speed: f32,
    palette: usize,
}

/// What the demo window changes.
struct Demo {
    no_title: bool,
    no_scrollbar: bool,
    no_menu: bool,
    no_collapse: bool,
    about: bool,
    metrics: bool,
    clicks: u32,
    check: bool,
    radio: usize,
    counter: i32,
    food: usize,
    value: f32,
    progress: f32,
}

struct Windows {
    aspect: f32,
    meshes: Vec<Mesh>,
    uniforms: Vec<(Buffer, DescriptorSet)>,
    layout: PipelineLayout,
    pipeline: Pipeline,
    camera: Camera,
    light: Vec4,
    light_turns: f32,
    gui: Gui,
    paint: Paint,
    scale: f32,
    device: String,
    settings: Settings,
    demo: Demo,
    speed: Speed,
    pad: Input,
    /// How much the windows drew in the last frame.
    counts: [usize; 2],
    left: bool,
}

/// The colors of a choice in the example settings.
fn palette(choice: usize) -> gui::Palette {
    match choice {
        1 => CLASSIC,
        2 => DARK,
        3 => LIGHT,
        _ => gui::reddened(gui::themed(ui::theme())),
    }
}

/// The measures, with the straight corners of the kit's theme.
fn style(scale: f32) -> Style {
    Style {
        palette: palette(0),
        window_rounding: 0.0,
        window_border: 0.0,
        scrollbar_rounding: 0.0,
        ..Style::new(scale)
    }
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let device = context.device;
    let (vertex, fragment) = (vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT);
    let slot = Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, vertex);
    let slots = DescriptorLayout::new(device, &[slot])?;
    let uniforms = draw::uniform_sets(context, UNIFORM_BYTES, &slots, &[])?;
    let layout = PipelineLayout::new(device, &[&slots], &[])?;
    let look = Look {
        shaders: &[
            Stage::new(vertex, shader!("imgui/scene.vert.spv")),
            Stage::new(fragment, shader!("imgui/scene.frag.spv")),
        ],
        fields: &[Field::Position, Field::Normal, Field::Color],
        cull: vk::CullModeFlags::BACK,
        colors: &[context.color],
        depth: context.depth,
        ..Look::DEFAULT
    };
    // The shaders read these fields and this set.
    let pipeline = unsafe { look.build(&layout) }?;
    let meshes = FILES.iter().map(|path| Mesh::read(context, path));
    let gpu = device.properties();
    let name = gpu.device_name_as_c_str();
    let screen = Vec2::new(context.extent.width as f32, context.extent.height as f32);
    let scale = screen.y * SCALE;
    Ok(Box::new(Windows {
        aspect: context.aspect(),
        meshes: meshes.collect::<Result<_>>()?,
        uniforms,
        layout,
        pipeline,
        camera: CAMERA,
        light: Vec4::ZERO,
        light_turns: 0.0,
        gui: Gui::new(style(scale), screen),
        paint: Paint::new(context)?,
        scale,
        device: name.map_or_else(|_| "GPU".into(), |name| name.to_string_lossy().into()),
        settings: Settings {
            shown: [true; 3],
            move_light: false,
            light_speed: 0.25,
            palette: 0,
        },
        demo: Demo {
            no_title: false,
            no_scrollbar: false,
            no_menu: false,
            no_collapse: false,
            about: false,
            metrics: false,
            clicks: 0,
            check: true,
            radio: 0,
            counter: 0,
            food: 0,
            value: 0.123,
            progress: 0.0,
        },
        speed: Speed {
            values: [0.0; 50],
            limits: None,
            frames: 0.0,
            seconds: 0.0,
        },
        pad: Input::default(),
        counts: [0; 2],
        left: false,
    }))
}

impl Windows {
    fn describe(&mut self) {
        let Self {
            gui,
            scale,
            settings,
            speed,
            ..
        } = self;
        let vec = |x: f32, y: f32| Vec2::new(x, y) * *scale;
        let frame = Frame {
            place: vec(20.0, 20.0),
            size: vec(300.0, 175.0),
            ..Frame::default()
        };
        if gui.window("Debug", frame) {
            gui.text(TITLE);
            gui.text(&self.device);
            // The original's plot has the same height on every screen.
            let height = Some(32.0 * *scale);
            let limits = speed.limits.unwrap_or_default();
            gui.plot("Frame Times", Plot::Lines, &speed.values, limits, height);
        }
        gui.end_window();
        let frame = Frame {
            place: vec(20.0, 360.0),
            size: vec(300.0, 200.0),
            ..frame
        };
        if gui.window("Example settings", frame) {
            let [background, models, ring] = &mut settings.shown;
            gui.checkbox("Render models", models);
            gui.checkbox("Display logos", ring);
            gui.checkbox("Display background", background);
            gui.checkbox("Animate light", &mut settings.move_light);
            gui.slider("Light speed", &mut settings.light_speed, [0.1, 1.0]);
            let names = ["Vulkan", "Classic", "Dark", "Light"];
            if gui.combo("UI style", &mut settings.palette, &names) {
                gui.style.palette = palette(settings.palette);
            }
        }
        gui.end_window();
        self.describe_demo();
        self.describe_help();
    }

    fn describe_demo(&mut self) {
        let vec = |x: f32, y: f32| Vec2::new(x, y) * self.scale;
        let demo = &self.demo;
        let frame = Frame {
            place: vec(260.0, 8.0),
            size: vec(220.0, 272.0),
            menu: !demo.no_menu,
            no_title: demo.no_title,
            no_scrollbar: demo.no_scrollbar,
            no_collapse: demo.no_collapse,
        };
        if self.gui.window("ImGui Demo", frame) {
            self.gui.text(HELLO);
            self.gui.label_space(12.0);
            if frame.menu {
                self.gui.begin_menu();
                self.gui.menu("Menu", &[MISSING]);
                self.gui.menu("Examples", &[MISSING]);
                if let Some(row) = self.gui.menu("Help", &["Metrics", "About Dear ImGui"]) {
                    let window = [&mut self.demo.metrics, &mut self.demo.about];
                    if let Some(open) = window.into_iter().nth(row) {
                        *open = !*open;
                    }
                }
                self.gui.end_menu();
            }
            self.gui.space();
            self.describe_sections();
        }
        self.gui.end_window();
    }

    fn describe_sections(&mut self) {
        let Self {
            gui, demo, scale, ..
        } = self;
        if gui.header("Help") {
            gui.text("USER GUIDE:");
            for line in [
                "Directions choose a widget.",
                "Cross uses it, Circle goes back.",
                "Square folds the window.",
                "L1 and R1 change the window.",
                "On a slider, Cross takes the value\nand the directions change it.",
            ] {
                gui.point(line);
            }
        }
        if gui.header("Configuration") {
            let style = &mut gui.style;
            let mut borders = [style.window_border, style.frame_border].map(|size| size > 0.0);
            let mut rounding = [
                style.window_rounding,
                style.frame_rounding,
                style.grab_rounding,
            ];
            if gui.tree("Style") {
                let most = 14.0 * *scale;
                gui.slider("WindowRounding", &mut rounding[0], [0.0, most]);
                gui.slider("FrameRounding", &mut rounding[1], [0.0, most]);
                gui.slider("GrabRounding", &mut rounding[2], [0.0, most]);
                gui.checkbox("WindowBorder", &mut borders[0]);
                gui.same_line();
                gui.checkbox("FrameBorder", &mut borders[1]);
                gui.end_tree();
            }
            let style = &mut gui.style;
            [style.window_border, style.frame_border] = borders.map(|on| f32::from(u8::from(on)));
            [
                style.window_rounding,
                style.frame_rounding,
                style.grab_rounding,
            ] = rounding;
        }
        if gui.header("Window options") {
            let column = 110.0 * *scale;
            gui.checkbox("No titlebar", &mut demo.no_title);
            gui.same_line_at(column);
            gui.checkbox("No scrollbar", &mut demo.no_scrollbar);
            gui.checkbox("No menu", &mut demo.no_menu);
            gui.same_line_at(column);
            gui.checkbox("No collapse", &mut demo.no_collapse);
        }
        if gui.header("Widgets") {
            if gui.tree("Basic") {
                demo.clicks += u32::from(gui.button("Button"));
                if demo.clicks & 1 != 0 {
                    gui.same_line();
                    gui.text("Thanks for clicking me!");
                }
                gui.checkbox("checkbox", &mut demo.check);
                let radios = ["radio a", "radio b", "radio c"];
                for (choice, label) in radios.into_iter().enumerate() {
                    if choice > 0 {
                        gui.same_line();
                    }
                    gui.radio(label, &mut demo.radio, choice);
                }
                demo.counter -= i32::from(gui.button("-"));
                gui.same_line();
                demo.counter += i32::from(gui.button("+"));
                gui.same_line();
                gui.text(&format!("{}", demo.counter));
                gui.separator();
                let names = ["AAAA", "BBBB", "CCCC", "DDDD", "EEEE", "FFFF"];
                gui.combo("combo", &mut demo.food, &names);
                gui.slider("slider float", &mut demo.value, [0.0, 1.0]);
                gui.end_tree();
            }
            if gui.tree("Plots Widgets") {
                gui.plot("Frame Times", Plot::Lines, &CURVE, [0.1, 1.0], None);
                let height = Some(80.0 * *scale);
                gui.plot("Histogram", Plot::Bars, &CURVE, [0.0, 1.0], height);
                gui.progress(demo.progress);
                gui.same_line();
                gui.text("Progress Bar");
                gui.end_tree();
            }
        }
        for label in ["Layout", "Popups & Modal windows", "Columns", "Filtering"] {
            if gui.header(label) {
                gui.text(MISSING);
            }
        }
        if gui.header("Inputs, Navigation & Focus") {
            let [lx, ly] = self.pad.left;
            let [rx, ry] = self.pad.right;
            gui.text(&format!("Buttons: {:#07x}", self.pad.held));
            gui.text(&format!("Left stick:  {lx:5.2} {ly:5.2}"));
            gui.text(&format!("Right stick: {rx:5.2} {ry:5.2}"));
            for (label, value) in ["L2", "R2"].into_iter().zip(self.pad.triggers) {
                gui.progress(f32::from(value) / 255.0);
                gui.same_line();
                gui.text(label);
            }
        }
    }

    /// The windows of the demo's help menu.
    fn describe_help(&mut self) {
        let (gui, scale) = (&mut self.gui, self.scale);
        let vec = |x: f32, y: f32| Vec2::new(x, y) * scale;
        let frame = Frame {
            place: vec(500.0, 20.0),
            size: vec(300.0, 110.0),
            ..Frame::default()
        };
        if self.demo.metrics {
            if gui.window("ImGui Metrics", frame) {
                let speed = self.speed.values[49];
                gui.text(&format!("{speed:.1} frames per second"));
                let [vertices, indices] = self.counts;
                gui.text(&format!("{vertices} vertices, {indices} indices"));
                gui.text(&format!("{} triangles", indices / 3));
                self.demo.metrics = !gui.button("Close");
            }
            gui.end_window();
        }
        if self.demo.about {
            let frame = Frame {
                place: vec(500.0, 150.0),
                ..frame
            };
            if gui.window("About Dear ImGui", frame) {
                gui.text("Dear ImGui, 1.65");
                gui.separator();
                gui.text("By Omar Cornut and all\ndear imgui contributors.");
                gui.text("A part of it, in Rust.");
                self.demo.about = !gui.button("Close");
            }
            gui.end_window();
        }
    }
}

impl Sample for Windows {
    fn step(&mut self, input: &Input, seconds: f32) {
        self.left |= input.pressed(button::OPTIONS);
        self.pad = *input;
        self.camera.step(input, seconds);
        self.speed.step(seconds);
        // It fills up and starts again.
        self.demo.progress = (self.demo.progress + 0.4 * seconds) % 1.1;
        if self.settings.move_light {
            self.light_turns = (self.light_turns + seconds * self.settings.light_speed) % 1.0;
            let way = Vec2::from_angle(self.light_turns * TAU) * 15.0;
            self.light = Vec4::new(way.y, 0.0, way.x, 0.0);
        }
        self.gui.begin(input, seconds);
        self.describe();
    }

    fn left(&self) -> bool {
        self.left
    }

    fn background(&self) -> [f32; 4] {
        [0.2, 0.2, 0.2, 1.0]
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        let matrices = [self.camera.projection(self.aspect), self.camera.view()];
        let uniforms = floats(&matrices, &[self.light]);
        // The GPU finished the last frame of this slot, and everything matches
        // the layout.
        unsafe {
            let (buffer, set) = &self.uniforms[slot];
            buffer.write(0, gpu::bytes(&uniforms))?;
            frame.bind_pipeline(&self.pipeline, &[]);
            draw::bind(frame, &self.layout, 0, set);
            for (mesh, _) in (self.meshes.iter().zip(self.settings.shown)).filter(|mesh| mesh.1) {
                mesh.draw(frame, 1);
            }
            self.counts = self.paint.draw(frame, slot, self.gui.end())?;
        }
        Ok(())
    }
}
