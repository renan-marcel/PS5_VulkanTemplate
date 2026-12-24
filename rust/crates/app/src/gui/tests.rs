// SPDX-License-Identifier: GPL-3.0-or-later
//! The windows against what Dear ImGui 1.65 draws for the same program.
use super::{DARK, Frame, Gui, LIGHT, Plot, Style, reddened, shapes::Shapes};
use crate::input::{Input, button};
use alloc::{format, vec::Vec};
use glam::Vec2;

const STEP: f32 = 1.0 / 60.0;
const VALUES: [f32; 7] = [0.6, 0.1, 1.0, 0.5, 0.92, 0.1, 0.2];

/// The windows of the original sample. The last one is `scene`.
fn describe(gui: &mut Gui, scene: &str, scale: f32) {
    let vec = |x: f32, y: f32| Vec2::new(x, y) * scale;
    let part = scale / 2.5;
    let frame = |place: Vec2, size: Vec2| Frame {
        place,
        size,
        ..Frame::default()
    };
    gui.window("Debug", frame(vec(20.0, 20.0), vec(300.0, 175.0)));
    gui.text("User interfaces with ImGui");
    gui.text("Some GPU");
    gui.plot("Frame Times", Plot::Lines, &[0.0; 50], [0.0; 2], Some(80.0));
    gui.end_window();
    gui.window(
        "Example settings",
        frame(vec(20.0, 360.0), vec(300.0, 200.0)),
    );
    for (label, mut on) in [
        ("Render models", true),
        ("Display logos", true),
        ("Display background", true),
        ("Animate light", false),
    ] {
        gui.checkbox(label, &mut on);
    }
    gui.slider("Light speed", &mut 0.25, [0.1, 1.0]);
    gui.combo("UI style", &mut 0, &["Vulkan", "Classic", "Dark", "Light"]);
    gui.end_window();
    if matches!(scene, "sample" | "popup" | "nav") {
        let place = Vec2::new(650.0, 20.0) * part;
        let frame = Frame {
            menu: true,
            ..frame(place, Vec2::new(550.0, 680.0) * part)
        };
        gui.window("ImGui Demo", frame);
        gui.text("dear imgui says hello. (1.65)");
        gui.begin_menu();
        for label in ["Menu", "Examples", "Help"] {
            gui.menu(label, &[]);
        }
        gui.end_menu();
        gui.space();
        for label in [
            "Help",
            "Configuration",
            "Window options",
            "Widgets",
            "Layout",
            "Popups & Modal windows",
            "Columns",
            "Filtering",
            "Inputs, Navigation & Focus",
        ] {
            gui.header(label);
        }
        gui.end_window();
        return;
    }
    let place = Vec2::new(900.0, 40.0) * part;
    let frame = Frame {
        menu: scene != "scroll",
        ..frame(place, Vec2::new(900.0, 1500.0) * part)
    };
    gui.window("Widgets", frame);
    gui.label_space(12.0);
    if frame.menu {
        gui.begin_menu();
        gui.menu("Menu", &[]);
        gui.menu("Examples", &[]);
        gui.end_menu();
    }
    gui.space();
    gui.open("Open header");
    if gui.header("Open header") {
        gui.text("PROGRAMMER GUIDE:");
        gui.point("Bullet one");
        gui.point("Two\nlines");
        gui.separator();
    }
    gui.open("Basic");
    if gui.tree("Basic") {
        gui.button("Button");
        gui.same_line();
        gui.text("Thanks for clicking me!");
        gui.checkbox("checkbox", &mut true);
        for (choice, label) in ["radio a", "radio b", "radio c"].into_iter().enumerate() {
            if choice > 0 {
                gui.same_line();
            }
            gui.radio(label, &mut 1, choice);
        }
        gui.checkbox("No titlebar", &mut false);
        gui.same_line_at(150.0 * scale);
        gui.checkbox("No menu", &mut false);
        gui.slider("slider float", &mut 0.123, [0.0, 1.0]);
        gui.progress(0.4);
        gui.same_line();
        gui.text("Progress Bar");
        let limits = [0.1, 1.0];
        gui.plot("Curve", Plot::Lines, &VALUES, limits, None);
        let height = Some(80.0 * scale);
        gui.plot("Histogram", Plot::Bars, &VALUES, [0.0, 1.0], height);
        if gui.tree("Closed") {
            gui.end_tree();
        }
        gui.end_tree();
    }
    if scene == "scroll" {
        for line in 0..40 {
            gui.text(&format!("Line {line}"));
        }
    }
    gui.end_window();
}

fn draw(scene: &str, scale: f32) -> Vec<Vec<[f32; 3]>> {
    let mut style = Style::new(scale);
    match scene {
        "widgets2" | "light2" => {
            (style.frame_rounding, style.grab_rounding) = (8.0, 5.0);
            (style.frame_border, style.window_rounding) = (1.0, 0.0);
        }
        "widgets3" => (style.window_border, style.frame_rounding) = (0.0, 3.0),
        _ => {}
    }
    style.palette = match scene.starts_with("light") {
        true => LIGHT,
        false => reddened(DARK),
    };
    let mut gui = Gui::new(style, Vec2::new(1536.0, 864.0) * scale);
    for frame in 0..8 {
        gui.begin(&Input::default(), STEP);
        if frame == 5 && matches!(scene, "nav" | "popup") {
            // The original also starts from the window that came last.
            let at = 1;
            gui.active = gui.windows[at].title.clone();
            gui.windows[at].chosen = Some(super::name(
                if scene == "nav" {
                    "Animate light"
                } else {
                    "UI style"
                },
                super::name("Example settings", gui.style.font.to_bits()),
            ));
            gui.choosing = true;
            if scene == "popup" {
                let window = gui.windows.remove(at);
                gui.windows.push(window);
                gui.input.pressed = button::CROSS;
            }
        }
        if frame == 6 && scene == "popup" {
            // The original has no chosen row before a direction is pressed.
            gui.choosing = false;
            gui.popup.as_mut().unwrap().chosen = usize::MAX;
        }
        if scene == "scroll" && frame > 5 {
            gui.windows[2].scroll = 300.0;
        }
        describe(&mut gui, scene, scale);
        if frame < 7 {
            gui.end().for_each(drop);
        }
    }
    gui.end().map(dump).collect()
}

fn dump(shapes: &Shapes) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    let mut first = 0;
    for run in &shapes.runs {
        for &index in &shapes.indices[first..first + run.count as usize] {
            let [x, y, _, _, color] = shapes.vertices[index as usize];
            out.push([f32::from_bits(x), f32::from_bits(y), f32::from_bits(color)]);
        }
        first += run.count as usize;
    }
    out
}

/// For each window of a scene: the number of indices, the middle of their
/// vertices, and the sum of the bytes of their colors.
type Windows = &'static [(usize, f64, f64, u32)];

/// What the C++ library gives for the same scenes, at these scales.
#[rustfmt::skip]
const ORIGINAL: &[(&str, f32, Windows)] = &[
    ("sample", 2.5, &[
        (1293, 360.4162, 245.9870, 796743),
        (1182, 340.9306, 1117.8582, 842430),
        (1584, 866.0165, 362.7891, 1289358),
    ]),
    ("widgets", 2.5, &[
        (1293, 360.4162, 245.9870, 796743),
        (1182, 340.9306, 1117.8582, 842430),
        (2574, 1205.3045, 559.7726, 1829196),
    ]),
    ("widgets2", 2.5, &[
        (1302, 326.6290, 237.9023, 808341),
        (2967, 208.0482, 1127.1005, 1564002),
        (6009, 1162.1521, 576.4944, 3218568),
    ]),
    ("widgets3", 2.5, &[
        (1233, 343.3964, 241.5833, 760515),
        (1806, 256.0891, 1121.0778, 1044060),
        (3648, 1173.1078, 567.5047, 2206674),
    ]),
    ("light", 2.5, &[
        (1293, 360.4162, 245.9870, 518454),
        (1182, 340.9306, 1117.8582, 456624),
        (2574, 1205.3045, 559.7726, 1154709),
    ]),
    ("light2", 2.5, &[
        (1302, 326.6290, 237.9023, 486096),
        (2967, 208.0482, 1127.1005, 1142208),
        (6009, 1162.1521, 576.4944, 2208933),
    ]),
    ("scroll", 2.5, &[
        (1293, 360.4162, 245.9870, 796743),
        (1182, 340.9306, 1117.8582, 842430),
        (2853, 1222.0173, 590.4261, 2009859),
    ]),
    ("popup", 2.5, &[
        (1293, 360.4162, 245.9870, 796743),
        (1584, 866.0165, 362.7891, 1286604),
        (1182, 340.9306, 1117.8582, 846102),
        (192, 187.3828, 1386.7266, 158358),
    ]),
    ("nav", 2.5, &[
        (1293, 360.4162, 245.9870, 796743),
        (1254, 333.4561, 1120.1773, 892134),
        (1584, 866.0165, 362.7891, 1286604),
    ]),
    ("widgets", 1.25, &[
        (1293, 180.1803, 140.7266, 796743),
        (1182, 170.0839, 556.6575, 842430),
        (2574, 601.9210, 274.8058, 1829196),
    ]),
    ("widgets2", 1.25, &[
        (1302, 163.2312, 141.0390, 808341),
        (2967, 103.6398, 559.5593, 1564002),
        (6009, 580.5143, 281.3461, 3218568),
    ]),
    ("scroll", 1.25, &[
        (1293, 180.1803, 140.7266, 796743),
        (1182, 170.0839, 556.6575, 842430),
        (1941, 598.1779, 385.3995, 1514847),
    ]),
];

#[test]
fn windows_are_drawn_as_the_original() {
    for &(scene, scale, windows) in ORIGINAL {
        let drawn = draw(scene, scale);
        let drawn: Vec<_> = drawn.iter().filter(|list| !list.is_empty()).collect();
        assert_eq!(drawn.len(), windows.len(), "{scene}");
        for (list, &(count, x, y, color)) in drawn.into_iter().zip(windows) {
            assert_eq!(list.len(), count, "{scene}");
            let middle = |axis: usize| {
                let sum: f64 = list.iter().map(|vertex| f64::from(vertex[axis])).sum();
                sum / count as f64
            };
            let far = (middle(0) - x).abs().max((middle(1) - y).abs());
            assert!(far < 0.002, "{scene} at {scale}: {far}");
            let bytes = list
                .iter()
                .flat_map(|vertex| vertex[2].to_bits().to_le_bytes());
            assert_eq!(bytes.map(u32::from).sum::<u32>(), color, "{scene}");
        }
    }
}

/// A program with every kind of widget, and what the user changed.
#[derive(Default)]
struct Desk {
    on: bool,
    value: f32,
    palette: usize,
    clicks: u32,
    row: Option<usize>,
}

impl Desk {
    fn frame(&mut self, gui: &mut Gui, pressed: u32, held: u32) {
        let input = Input {
            pressed,
            held: held | pressed,
            ..Input::default()
        };
        gui.begin(&input, STEP);
        let frame = Frame {
            size: Vec2::splat(300.0),
            menu: true,
            ..Frame::default()
        };
        gui.window("Back", frame);
        gui.end_window();
        if gui.window("Front", frame) {
            gui.begin_menu();
            self.row = gui.menu("Menu", &["one", "two"]).or(self.row);
            gui.end_menu();
            gui.checkbox("on", &mut self.on);
            gui.slider("value", &mut self.value, [0.0, 1.0]);
            gui.combo("palette", &mut self.palette, &["a", "b", "c"]);
            if gui.header("more") {
                for line in 0..40 {
                    gui.text(&format!("{line}"));
                }
                self.clicks += u32::from(gui.button("last"));
            }
        }
        gui.end_window();
        gui.end().for_each(drop);
    }

    fn press(&mut self, gui: &mut Gui, buttons: &[u32]) {
        for &button in buttons {
            self.frame(gui, button, 0);
            self.frame(gui, 0, 0);
        }
    }
}

#[test]
fn the_controller_uses_every_widget() {
    use button::{CIRCLE, CROSS, DOWN, L1, R1, RIGHT, SQUARE, UP};
    let mut gui = Gui::new(Style::new(1.0), Vec2::new(1920.0, 1080.0));
    let mut desk = Desk::default();
    desk.press(&mut gui, &[CROSS]);
    assert!(!desk.on, "nothing is chosen yet");
    // The menu bar comes first.
    desk.press(&mut gui, &[DOWN, CROSS, DOWN, CROSS]);
    assert_eq!(desk.row, Some(1));
    desk.press(&mut gui, &[DOWN, CROSS]);
    assert!(desk.on);

    // A held direction repeats on a slider, up to its end.
    desk.press(&mut gui, &[DOWN, CROSS, RIGHT]);
    assert!((desk.value - 0.01).abs() < 1e-4);
    for _ in 0..200 {
        desk.frame(&mut gui, 0, RIGHT);
    }
    assert!((desk.value - 1.0).abs() < 1e-4);
    desk.press(&mut gui, &[CIRCLE]);

    // Circle leaves the list without a change.
    desk.press(&mut gui, &[DOWN, CROSS, DOWN, CIRCLE]);
    assert_eq!(desk.palette, 0);
    desk.press(&mut gui, &[CROSS, DOWN, DOWN, DOWN, CROSS]);
    assert_eq!(desk.palette, 2);

    // The window follows to what is far below.
    desk.press(&mut gui, &[DOWN, CROSS, DOWN]);
    assert!(gui.windows[1].scroll > 0.0);
    desk.press(&mut gui, &[CROSS, UP]);
    assert_eq!(desk.clicks, 1);

    // A folded window takes nothing, and another one can come to the front.
    desk.press(&mut gui, &[SQUARE, CROSS]);
    assert!(gui.windows[1].folded);
    desk.press(&mut gui, &[R1]);
    assert_eq!(gui.active, "Back");
    desk.press(&mut gui, &[L1, SQUARE]);
    assert_eq!(gui.active, "Front");
    assert!(!gui.windows[1].folded);
}

#[test]
fn a_window_that_opens_again_comes_to_the_front() {
    let mut gui = Gui::new(Style::new(1.0), Vec2::new(1920.0, 1080.0));
    let mut frame = |titles: &[&str]| {
        gui.begin(&Input::default(), STEP);
        for title in titles {
            gui.window(title, Frame::default());
            gui.end_window();
        }
        gui.end().for_each(drop);
        (
            gui.active.clone(),
            gui.windows.last().unwrap().title.clone(),
        )
    };
    let front = |title: &str| (title.into(), title.into());
    assert_eq!(frame(&["About", "Main"]), front("Main"));
    frame(&["Main"]);
    assert_eq!(frame(&["About", "Main"]), front("About"));
    // It loses the buttons when it closes.
    frame(&["Main"]);
    assert_eq!(frame(&["Main"]).0, "Main");
}
