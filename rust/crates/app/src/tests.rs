// SPDX-License-Identifier: GPL-3.0-or-later
//! The whole program against a simulated driver.
use crate::{
    Error, Extras, Fill, Platform, Settings, input::PadSample, input::button, run, samples,
    samples::Group, settings, tests,
};
use alloc::{
    collections::BTreeMap,
    string::{String, ToString},
    vec::Vec,
};
use core::{cell::Cell, cell::RefCell, fmt};
use mock_driver::{Plan, lookup, report, reset};
use ps5_vulkan::{Output, vk};
use std::{format, vec};

/// A computer whose clock advances 1/60 s per question.
#[derive(Default)]
pub struct Desk {
    time: Cell<u64>,
    lines: RefCell<Vec<String>>,
    files: RefCell<Vec<(String, usize)>>,
    /// The last results of each benchmark.
    results: RefCell<BTreeMap<String, String>>,
    /// Hold Options for [`HELD`] questions to the controller from this one on, and
    /// again after every [`CYCLE`]: the first goes to the menu, and the second
    /// leaves it.
    leave: Option<u32>,
    /// Hold these buttons at every fourth question before that.
    often: u32,
    /// Hold each of these once before that, also at every fourth question.
    first: &'static [u32],
    asked: Cell<u32>,
    full: bool,
    /// What the sound does, if it can play.
    sound: Option<RefCell<Heard>>,
    model: Option<String>,
}

/// What came out beside the picture.
#[derive(Default)]
struct Heard {
    fill: Option<Fill>,
    /// The loudest sample.
    peak: u16,
    motors: Vec<[u8; 2]>,
    lights: Vec<Option<[u8; 3]>>,
    quiet: usize,
}

/// Longer than the second that leaves an interface.
const HELD: u32 = 70;
const CYCLE: u32 = 80;

/// A font whose letters are all the same box.
fn letters() -> Vec<u8> {
    let characters = 32..127_u32;
    let mut file = Vec::new();
    let mut words = |words: &[u32]| file.extend(words.iter().flat_map(|w| w.to_le_bytes()));
    let real = f32::to_bits;
    // The mark, the version and the size of the picture, 4 by 4.
    words(&[u32::from_le_bytes(*b"PZPF"), 1, 4 | 4 << 16]);
    words(&[32.0, 4.0, 30.0, -8.0, 0.0].map(real));
    words(&[characters.len() as u32, 0]);
    for character in characters {
        words(&[character, 1 | 1 << 16, 2 | 2 << 16]);
        words(&[0.0, -20.0, 18.0].map(real));
    }
    file.extend([200; 16]);
    file
}

/// A picture of the texture laboratory, with one pixel or block.
fn blocks(path: &str) -> Vec<u8> {
    let name = path.rsplit('/').next().unwrap_or_default();
    let mut parts = name.split('.');
    let (pattern, kind) = (parts.next(), parts.next());
    let plain = kind == Some("ktx") || name.contains(".plain.");
    let (format, bytes) = match (plain, pattern, kind) {
        (true, Some("mask"), _) => (0x8229, 4),
        (true, Some("normals"), _) => (0x822B, 4),
        (true, Some("hdr"), _) => (0x881A, 8),
        (true, ..) => (0x8058, 4),
        (_, _, Some("bc1")) => (0x83F1, 8),
        (_, _, Some("bc3")) => (0x83F3, 16),
        (_, _, Some("bc4")) => (0x8DBB, 8),
        (_, _, Some("bc5")) => (0x8DBD, 16),
        (_, _, Some("bc6h")) => (0x8E8F, 16),
        _ => (0x8E8C, 16),
    };
    let mut file = b"\xabKTX 11\xbb\r\n\x1a\n".to_vec();
    for word in [0x0403_0201, 0, 1, 0, format, 0, 1, 1, 0, 0, 1, 1, 0, bytes] {
        file.extend(u32::to_le_bytes(word));
    }
    file.resize(file.len() + bytes as usize, 90);
    file
}

impl Desk {
    /// Serve this text as every glTF file.
    pub fn with(model: &str) -> Self {
        Self {
            model: Some(model.into()),
            ..Self::default()
        }
    }
}

impl Platform for Desk {
    fn log(&self, line: fmt::Arguments<'_>) {
        self.lines.borrow_mut().push(format!("{line}"));
    }

    fn now(&self) -> u64 {
        self.time.set(self.time.get() + 16_666_667);
        self.time.get()
    }

    /// Every model is the small one of the fixtures.
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let file = match path.rsplit_once('.')?.1 {
            "gltf" => match &self.model {
                Some(text) => text.as_bytes(),
                None if path.contains("robot") => include_bytes!("../fixtures/arm.gltf"),
                None => include_bytes!("../fixtures/small.gltf"),
            },
            "bin" => include_bytes!("../fixtures/small.bin"),
            "ktx" if path.contains("blocks") => return Some(blocks(path)),
            "ktx" if path.contains("array") => include_bytes!("../fixtures/small-array.ktx"),
            "ktx" if path.contains("hdr") => include_bytes!("../fixtures/small-hdr.ktx"),
            "ktx" if path.contains("cube") => include_bytes!("../fixtures/small-cube.ktx"),
            "ktx" if path.contains("rough") => include_bytes!("../fixtures/small-grey.ktx"),
            "ktx" => include_bytes!("../fixtures/small.ktx"),
            "huifont" => return Some(letters()),
            "txt" => b"sfx/glass/focus_01.wav\nsfx/glass/none.wav\nmusic/a.ogg\n",
            "wav" => include_bytes!("../../kit/fixtures/tone.wav"),
            "ogg" => include_bytes!("../../kit/fixtures/tone.ogg"),
            "png" => include_bytes!("../fixtures/small.png"),
            _ => return None,
        };
        Some(file.into())
    }

    fn write(&self, path: &str, bytes: &[u8]) -> bool {
        // This storage forgets them.
        if !path.starts_with("cache/") {
            self.files.borrow_mut().push((path.into(), bytes.len()));
        }
        if path.starts_with("benchmarks/") {
            let text = String::from_utf8_lossy(bytes).into();
            self.results.borrow_mut().insert(path.into(), text);
        }
        !self.full
    }

    fn stored(&self, path: &str) -> Option<Vec<u8>> {
        match self.results.borrow().get(path) {
            Some(text) => Some(text.clone().into()),
            None if path.starts_with("benchmarks/") => None,
            None => self.read(path),
        }
    }

    fn play(&self, fill: Fill) -> bool {
        let Some(heard) = &self.sound else {
            return false;
        };
        heard.borrow_mut().fill = Some(fill);
        true
    }

    fn vibrate(&self, motors: [u8; 2]) {
        if let Some(heard) = &self.sound {
            heard.borrow_mut().motors.push(motors);
        }
    }

    fn light(&self, color: Option<[u8; 3]>) {
        if let Some(heard) = &self.sound {
            heard.borrow_mut().lights.push(color);
        }
    }

    fn quiet(&self) {
        if let Some(heard) = &self.sound {
            let mut heard = heard.borrow_mut();
            heard.fill = None;
            heard.quiet += 1;
        }
    }

    fn pad(&self, samples: &mut [PadSample]) -> usize {
        let n = self.asked.get();
        self.asked.set(n + 1);
        if let Some(heard) = &self.sound {
            let mut heard = heard.borrow_mut();
            let mut out = [[0; 2]; 800];
            if let Some(fill) = &mut heard.fill {
                fill(&mut out);
            }
            let peak = out.iter().flatten().map(|v| v.unsigned_abs()).max();
            heard.peak = heard.peak.max(peak.unwrap_or(0));
        }
        samples[0] = PadSample {
            buttons: if self
                .leave
                .is_some_and(|at| n >= at && (n - at) % CYCLE < HELD)
            {
                button::OPTIONS
            } else if n % 4 == 3 && self.leave.is_none_or(|at| n < at) {
                let at = (n / 4) as usize;
                self.first.get(at).copied().unwrap_or(self.often)
            } else {
                0
            },
            connected: 1,
            ..PadSample::default()
        };
        1
    }
}

/// The samples and the menu.
fn everything() -> impl Iterator<Item = &'static samples::Entry> {
    samples::ALL.iter().chain([&samples::menu::ENTRY])
}

fn counted(name: &str, frames: u32, screenshot: bool) -> settings::Settings {
    Settings {
        sample: Some(name.into()),
        frames: Some(frames),
        screenshot,
        ..Settings::default()
    }
}

fn go(plan: Plan, desk: &Desk, output: Output, settings: &Settings) -> Result<(), Error> {
    reset(plan);
    unsafe { run(lookup, output, desk, settings) }
}

fn clean(at: &str) {
    let r = report();
    assert!(r.live.is_empty(), "{at}: {:?}", r.live);
    assert!(r.problems.is_empty(), "{at}: {:?}", r.problems);
}

#[test]
fn counted_runs_draw_and_save_every_sample() {
    for entry in everything() {
        for output in [Output::Headless, Output::Display] {
            let desk = Desk::default();
            let settings = counted(entry.name, 7, true);
            assert_eq!(go(Plan::default(), &desk, output, &settings), Ok(()));
            // Uploads are submissions too.
            assert!(report().submissions >= 7);
            clean(entry.name);
            let picture = (
                format!("screenshots/{}.ppm", entry.name),
                16 - 1 + 960 * 540 * 3,
            );
            assert_eq!(*desk.files.borrow(), [picture]);
            let end = format!("sample {}: ok, 7 frames", entry.name);
            assert!(desk.lines.borrow().iter().any(|l| l.starts_with(&end)));
            let last = desk.lines.borrow().last().cloned();
            assert_eq!(last.as_deref(), Some("everything was released"));
        }
    }
}

#[test]
fn reference_runs_save_every_sample() {
    let desk = Desk::default();
    let settings = Settings::parse(b"sample all\nreference\nbrief\nlarge").unwrap();
    assert_eq!(
        go(Plan::default(), &desk, Output::Display, &settings),
        Ok(())
    );
    clean("reference");
    let files = desk.files.borrow();
    let all: Vec<_> = samples::ALL.iter().collect();
    let choices: Vec<_> = samples::choices(&all).collect();
    assert_eq!(files.len(), choices.len());
    for ((at, variant), (path, _)) in choices.into_iter().zip(files.iter()) {
        let entry = all[at];
        let name = samples::full_name(entry, variant);
        assert_eq!(*path, format!("screenshots/{name}.ppm"));
        // One frame of ten, and those that the picture is made of. What the GPU moves
        // needs all.
        let needs = match (entry.name, variant) {
            (
                "computeparticles"
                | "computecloth"
                | "memorystress"
                | "pipelinecache"
                | "multithreadrecording"
                | "freezediagnostic"
                | "descriptorbenchmark"
                | "geometrybenchmark"
                | "pathtracing",
                _,
            ) => entry.frames,
            ("temporalupscale", "native" | "bilinear" | "cut") | ("reprojection", _) => 3,
            ("orbitalstation", "balanced" | "quality") => 48,
            ("orbitalstation", "extreme") => 24,
            ("temporalupscale" | "orbitalstation", _) => 96,
            ("raytracingdenoiser", "clean" | "cleanopen" | "cleanmirrors") => 1,
            ("raytracingdenoiser", _) => 61,
            ("raytracinggi", "raw") => 1,
            ("raytracinggi", "sum" | "sumone") => entry.frames,
            ("raytracinggi", "off") => 50,
            ("raytracinggi", _) => 40,
            _ => 1,
        };
        let drawn = |step: &u32| step.is_multiple_of(10) || entry.frames - step <= needs;
        let frames = (0..entry.frames).filter(drawn).count();
        let end = format!("sample {name}: ok, {frames} frames");
        assert!(desk.lines.borrow().iter().any(|l| l.starts_with(&end)));
    }
}

#[test]
fn shoulder_buttons_change_the_sample() {
    let names = |often, leave| {
        let desk = Desk {
            often,
            leave: Some(leave),
            ..Desk::default()
        };
        let settings = Settings {
            sample: Some(samples::ALL[0].name.into()),
            ..Settings::default()
        };
        assert_eq!(
            go(Plan::default(), &desk, Output::Display, &settings),
            Ok(())
        );
        clean("change");
        let lines = desk.lines.borrow();
        assert!(lines[lines.len() - 2].starts_with("sample menu: ok"));
        let ends = (lines[..lines.len() - 2].iter()).filter_map(|l| l.split_once(": ok"));
        ends.map(|(name, _)| name.replace("sample ", ""))
            .collect::<Vec<_>>()
    };
    let all: Vec<_> = samples::ALL.iter().map(|e| e.name).collect();
    let count = all.len();
    // The first complete interface uses these buttons itself.
    let first = samples::ALL.iter().position(|e| e.whole_pad).unwrap();
    let forward = &all[..=first];
    assert_eq!(names(button::R1, count as u32 * 4 + 1), forward);
    assert_eq!(names(button::L1, 5), [all[0], all[count - 1]]);
}

/// Each button of each sample, one after the other.
#[test]
fn every_button_is_safe() {
    for entry in everything() {
        for often in [
            button::CROSS,
            button::SQUARE,
            button::TRIANGLE,
            button::CIRCLE,
            button::DOWN,
            button::RIGHT,
            button::R3,
        ] {
            let desk = Desk {
                often,
                leave: Some(30),
                ..Desk::default()
            };
            let settings = Settings {
                sample: Some(entry.name.into()),
                ..Settings::default()
            };
            assert_eq!(
                go(Plan::default(), &desk, Output::Display, &settings),
                Ok(())
            );
            clean(entry.name);
        }
    }
}

/// Choose each row of a window, and change it in every way.
const ROWS: [u32; 40] = {
    let mut rows = [button::DOWN; 40];
    let mut at = 0;
    while at < rows.len() {
        rows[at + 1] = button::RIGHT;
        rows[at + 2] = button::LEFT;
        rows[at + 3] = button::CROSS;
        at += 4;
    }
    rows
};

/// Each setting in the window of each sample. Two of them hide it until the user
/// presses the touchpad.
#[test]
fn every_setting_is_safe() {
    for entry in samples::ALL.iter().filter(|entry| !entry.whole_pad) {
        let desk = Desk {
            first: &ROWS,
            leave: Some(4 * ROWS.len() as u32),
            ..Desk::default()
        };
        let settings = Settings {
            sample: Some(entry.name.into()),
            ..Settings::default()
        };
        let result = go(Plan::default(), &desk, Output::Display, &settings);
        assert_eq!(result, Ok(()), "{}", entry.name);
        clean(entry.name);
        // Every window ends with a setting of the title, which is stored.
        let files = desk.files.borrow();
        let saved = files.iter().any(|(path, _)| path == "title-settings.txt");
        let hidden = ["framepacing", "texturecompression"].contains(&entry.name);
        assert_eq!(saved, !hidden, "{}", entry.name);
    }
}

/// The touchpad shows a window that was hidden.
#[test]
fn the_touchpad_shows_the_window() {
    let run = |first| {
        let desk = Desk {
            first,
            leave: Some(12),
            ..Desk::default()
        };
        let settings = Settings {
            sample: Some("framepacing".into()),
            ..Settings::default()
        };
        let result = go(Plan::default(), &desk, Output::Display, &settings);
        assert_eq!(result, Ok(()));
        !desk.files.borrow().is_empty()
    };
    // The last row is the title's.
    assert!(run(&[button::TOUCHPAD, button::UP, button::CROSS]));
    assert!(!run(&[button::R3, button::UP, button::CROSS]));
}

/// Test runs show the window only if they ask for it, and change nothing.
#[test]
fn counted_runs_can_show_the_window() {
    let calls = |text: &[u8]| {
        let desk = Desk::default();
        let settings = Settings::parse(text).unwrap();
        let result = go(Plan::default(), &desk, Output::Display, &settings);
        assert_eq!(result, Ok(()));
        clean("window");
        assert_eq!(desk.files.borrow().len(), 1);
        report().calls.len()
    };
    let plain = calls(b"sample starter\nframes 7\nscreenshot");
    let window = calls(b"sample starter\nframes 7\nscreenshot\nwindow");
    assert!(window > plain);
    assert!(Settings::parse(b"sample starter\nwindow").is_err());
}

/// A test run may name a screen of the menu.
#[test]
fn screens_of_the_menu_have_names() {
    for screen in samples::menu::VARIANTS {
        let desk = Desk::default();
        let name = format!("menu.{screen}");
        let settings = counted(&name, 7, true);
        let result = go(Plan::default(), &desk, Output::Display, &settings);
        assert_eq!(result, Ok(()));
        clean(&name);
        assert_eq!(desk.files.borrow()[0].0, format!("screenshots/{name}.ppm"));
    }
}

/// What the user chooses in the menu is stored.
#[test]
fn the_menu_stores_the_settings() {
    for (first, stored) in [
        // Down to the buttons, open the settings, and change the first.
        (&[button::DOWN, button::CROSS, button::CROSS][..], true),
        // Right to the themes, and use the one after.
        (
            &[
                button::RIGHT,
                button::RIGHT,
                button::CROSS,
                button::DOWN,
                button::CROSS,
            ],
            true,
        ),
        (&[button::DOWN, button::CROSS, button::CIRCLE], false),
    ] {
        let desk = Desk {
            first,
            leave: Some(4 * first.len() as u32),
            ..Desk::default()
        };
        let settings = Settings::default();
        let result = go(Plan::default(), &desk, Output::Display, &settings);
        assert_eq!(result, Ok(()));
        clean("settings");
        let files = desk.files.borrow();
        let saved = files.iter().any(|(path, _)| path == "title-settings.txt");
        assert_eq!(saved, stored);
    }
}

/// The interfaces sound and light the controller, and are quiet after they end.
#[test]
fn interfaces_are_heard_and_felt() {
    for (name, often) in [
        ("uikit", button::R1),
        ("uiscreen", button::RIGHT),
        ("uioverlay", button::CROSS),
    ] {
        let desk = Desk {
            often,
            leave: Some(90),
            sound: Some(RefCell::default()),
            ..Desk::default()
        };
        let settings = Settings {
            sample: Some(name.into()),
            ..Settings::default()
        };
        let result = go(Plan::default(), &desk, Output::Display, &settings);
        assert_eq!(result, Ok(()));
        let heard = desk.sound.as_ref().unwrap().borrow();
        assert!(heard.peak > 1000, "{name}: {}", heard.peak);
        assert!(heard.fill.is_none());
        assert!(heard.quiet >= 1);
        assert_eq!(heard.lights.is_empty(), name == "uioverlay");
        // Only the gallery has settings, and its design is one of them.
        let files = desk.files.borrow();
        let saved = files.iter().filter(|(path, _)| path == "ui-settings.bin");
        assert_eq!(saved.count() > 0, name == "uikit");
    }
}

/// A hit in the pause menu shakes the controller for a moment.
#[test]
fn a_hit_is_felt() {
    let desk = Desk {
        first: &[button::OPTIONS, button::DOWN, button::DOWN, button::CROSS],
        leave: Some(60),
        sound: Some(RefCell::default()),
        ..Desk::default()
    };
    let settings = Settings {
        sample: Some("uioverlay".into()),
        ..Settings::default()
    };
    let result = go(Plan::default(), &desk, Output::Display, &settings);
    assert_eq!(result, Ok(()));
    let heard = desk.sound.as_ref().unwrap().borrow();
    assert_eq!(heard.motors, [[63, 178], [0, 0]]);
}

/// Cross opens the list and then its first sample. Options goes back each time, and
/// leaves from the start.
#[test]
fn the_menu_opens_samples() {
    let desk = Desk {
        often: button::CROSS,
        leave: Some(10),
        ..Desk::default()
    };
    let result = go(
        Plan::default(),
        &desk,
        Output::Display,
        &Settings::default(),
    );
    assert_eq!(result, Ok(()));
    clean("menu");
    let lines = desk.lines.borrow();
    let ends = lines.iter().filter_map(|l| l.split_once(": ok"));
    let names: Vec<_> = ends.map(|(name, _)| name).collect();
    let first = format!("sample {}", samples::ALL[0].name);
    assert_eq!(names, ["sample menu", &first, "sample menu"]);
}

/// A shortcut opens the same sample, and the menu comes back to its page.
#[test]
fn the_menu_remembers_the_page() {
    let desk = Desk {
        first: &[button::CROSS, button::R1, button::UP, button::CROSS],
        leave: Some(20),
        ..Desk::default()
    };
    let result = go(
        Plan::default(),
        &desk,
        Output::Display,
        &Settings::default(),
    );
    assert_eq!(result, Ok(()));
    clean("pages");
    let ran = |desk: &Desk| {
        let lines = desk.lines.borrow();
        let ends = lines.iter().filter_map(|l| l.split_once(": ok"));
        ends.map(|(name, _)| name.replace("sample ", ""))
            .collect::<Vec<_>>()
    };
    assert_eq!(ran(&desk), ["menu", "foundation", "menu"]);
    // Cross opens the shortcut again after Options came back.
    let desk = Desk {
        first: &[
            button::CROSS,
            button::R1,
            button::UP,
            button::CROSS,
            button::OPTIONS,
            button::CROSS,
        ],
        leave: Some(28),
        ..Desk::default()
    };
    let result = go(
        Plan::default(),
        &desk,
        Output::Display,
        &Settings::default(),
    );
    assert_eq!(result, Ok(()));
    let expected = ["menu", "foundation", "menu", "foundation", "menu"];
    assert_eq!(ran(&desk), expected);
}

/// Measured runs log each pass. The driver's passes take 1 ms each.
#[test]
fn frames_are_measured() {
    let settings = Settings::parse(b"sample bloom\nframes 9\nmeasure\noverlay").unwrap();
    let run = |plan| {
        let desk = Desk::default();
        assert_eq!(go(plan, &desk, Output::Display, &settings), Ok(()));
        clean("measured");
        desk.lines.take()
    };
    let has = |lines: &[String], start: &str| lines.iter().any(|l| l.starts_with(start));
    let lines = run(Plan::default());
    for line in [
        "glow: 1.000 ms, p95 1.000",
        "blur down: 1.000 ms",
        "screen: 1.000 ms",
        "GPU: 3.000 ms",
        "frame: ",
        "CPU: ",
        "waiting: ",
        "memory: ",
    ] {
        assert!(has(&lines, line), "{line} {lines:?}");
    }
    // Without a clock the times are absent, not zero.
    let lines = run(Plan {
        timeless: true,
        ..Plan::default()
    });
    for line in ["glow: unavailable", "GPU: unavailable"] {
        assert!(has(&lines, line), "{line} {lines:?}");
    }
    assert!(has(&lines, "CPU: ") && !has(&lines, "CPU: unavailable"));
}

/// Steps without a frame count for the time between frames.
#[test]
fn brief_runs_are_measured() {
    let settings = Settings::parse(b"sample starter\nframes 40\nbrief\nmeasure").unwrap();
    let desk = Desk::default();
    let result = go(Plan::default(), &desk, Output::Display, &settings);
    assert_eq!(result, Ok(()));
    let lines = desk.lines.borrow();
    let line = lines.iter().find(|l| l.starts_with("frame: ")).unwrap();
    let middle = line["frame: ".len()..].split(' ').next().unwrap();
    // The clock of the desk advances 16.7 ms at least once per step.
    assert!(middle.parse::<f64>().unwrap() > 160.0, "{line}");
}

/// Each benchmark saves a document and a table, and says what it left out.
#[test]
fn benchmarks_are_saved() {
    let settings = Settings::parse(b"sample all\nbenchmark 2 5 3").unwrap();
    let desk = Desk::default();
    let plan = Plan {
        without: Some(c"VK_EXT_mesh_shader"),
        ..Plan::default()
    };
    assert_eq!(go(plan, &desk, Output::Display, &settings), Ok(()));
    clean("benchmark");
    let files = desk.files.borrow();
    let all: Vec<_> = samples::ALL.iter().collect();
    let names = samples::choices(&all).map(|(at, v)| samples::full_name(all[at], v));
    for name in names {
        for kind in ["json", "csv"] {
            let path = format!("benchmarks/{name}.{kind}");
            let sizes: Vec<_> = files.iter().filter(|(p, _)| *p == path).collect();
            // What a crash would leave comes first.
            let times = if name == "meshshader" { 1 } else { 2 };
            assert_eq!(sizes.len(), times, "{path}");
            let sizes = &sizes[times - 1..];
            // 21 frames, or only the reason or the names of the columns.
            let least = if name == "meshshader" { 80 } else { 900 };
            assert!(
                sizes[0].1 >= least && (least > 80 || sizes[0].1 < 700),
                "{path}"
            );
        }
    }
    let lines = desk.lines.borrow();
    let runs = lines
        .iter()
        .filter(|l| l.starts_with("sample starter: ok, 7 frames"));
    assert_eq!(runs.count(), 3);
    // Alone, it is also left out instead of failing.
    let settings = Settings::parse(b"sample meshshader\nbenchmark 2 5 3").unwrap();
    let desk = Desk::default();
    let plan = Plan {
        without: Some(c"VK_EXT_mesh_shader"),
        ..Plan::default()
    };
    assert_eq!(go(plan, &desk, Output::Display, &settings), Ok(()));
    assert_eq!(desk.files.borrow().len(), 2);
    // A user who leaves gets what was complete.
    let settings = Settings::parse(b"sample starter\nbenchmark 2 5 3").unwrap();
    let desk = Desk {
        leave: Some(12),
        ..Desk::default()
    };
    assert_eq!(
        go(Plan::default(), &desk, Output::Display, &settings),
        Ok(())
    );
    clean("benchmark left");
    let left = &desk.results.borrow()["benchmarks/starter.json"];
    assert!(left.contains(r#""failure":"the user left""#), "{left}");
    assert!(left.contains(r#""complete":false"#), "{left}");
}

/// The list has results for each line, also without rays, and goes on later.
#[test]
fn scenarios_are_compared() {
    let settings =
        Settings::parse(b"sample scenarios\nbenchmark 1 2 2\nconsole pro 13.60\nresume").unwrap();
    let names = || {
        let all = crate::scenarios::all().into_iter();
        all.map(|s| (samples::full_name(s.entry, s.variant), s))
    };
    let ran = |desk: &Desk| {
        let lines = desk.lines.borrow();
        (lines.iter())
            .filter(|l| l.starts_with("sample ") && l.contains(": ok, "))
            .count()
    };
    for without in [None, Some(c"VK_KHR_ray_query")] {
        let desk = Desk::default();
        let plan = || Plan {
            without,
            ..Plan::default()
        };
        assert_eq!(go(plan(), &desk, Output::Display, &settings), Ok(()));
        clean("scenarios");
        let mut used = 0;
        for (name, scenario) in names() {
            let results = desk.results.borrow();
            let result = &results[&format!("benchmarks/{name}.json")];
            let omitted = !result.contains(r#""omitted":null"#);
            assert!(result.contains(r#""failure":null"#), "{name}");
            assert!(result.contains(r#""model":"pro""#), "{name}");
            assert_eq!(result.contains(r#""complete":true"#), !omitted, "{name}");
            let extras = crate::Extras {
                rays: without.is_none(),
                tracing: true,
                ..crate::Extras::default()
            };
            assert_eq!(omitted, !scenario.usable(&extras), "{name}");
            used += usize::from(!omitted);
        }
        assert_eq!(ran(&desk), 2 * used);
        // Nothing is left to do, and then only what lost its file.
        assert_eq!(go(plan(), &desk, Output::Display, &settings), Ok(()));
        assert_eq!(ran(&desk), 2 * used);
        desk.results.borrow_mut().remove("benchmarks/water.json");
        assert_eq!(go(plan(), &desk, Output::Display, &settings), Ok(()));
        assert_eq!(ran(&desk), 2 * used + 2);
        clean("scenarios again");
    }
}

/// An error ends the run, and the results say which.
#[test]
fn a_failed_benchmark_says_why() {
    let settings = Settings::parse(b"sample starter\nbenchmark 2 5 3").unwrap();
    let desk = Desk::default();
    let plan = Plan {
        lost_after: Some(12),
        ..Plan::default()
    };
    let error = go(plan, &desk, Output::Display, &settings).unwrap_err();
    let result = &desk.results.borrow()["benchmarks/starter.json"];
    let reason = format!(r#""failure":"{error}""#);
    assert!(result.contains(&reason), "{reason} {result}");
    assert!(result.contains(r#""complete":false"#));
}

/// Marks and passes are as many in every sample, with any button.
#[test]
fn every_pass_has_a_name() {
    for entry in everything() {
        let name = entry.name;
        let text = format!("sample {name}\nframes 5\nmeasure");
        let settings = Settings::parse(text.as_bytes()).unwrap();
        let desk = Desk::default();
        let result = go(Plan::default(), &desk, Output::Display, &settings);
        assert_eq!(result, Ok(()), "{name}");
        let lines = desk.lines.borrow();
        let time = |line: &String| {
            let (_, rest) = line.split_once(": ")?;
            rest.split_once(" ms, p95")?.0.parse::<f64>().ok()
        };
        let at = lines.iter().position(|l| l.starts_with("GPU: ")).unwrap();
        let passes: Vec<_> = lines[at + 1..].iter().map_while(time).collect();
        assert_eq!(time(&lines[at]), Some(passes.iter().sum()), "{name}");
        assert!(passes.iter().all(|&ms| ms == 1.0), "{name} {passes:?}");
        // Results keep the times by name.
        let title = |line: &String| line.split(": ").next().unwrap().to_string();
        let mut titles: Vec<_> = lines[at + 1..][..passes.len()].iter().map(title).collect();
        titles.sort();
        titles.dedup();
        assert_eq!(titles.len(), passes.len(), "{name} {titles:?}");
    }
}

/// Holding Options since before the first frame is not a press.
#[test]
fn old_presses_are_ignored() {
    let desk = Desk {
        leave: Some(0),
        ..Desk::default()
    };
    let settings = counted(samples::ALL[0].name, 4, true);
    let result = go(Plan::default(), &desk, Output::Display, &settings);
    assert_eq!(result, Ok(()));
    assert_eq!(desk.files.borrow().len(), 1);
}

#[test]
fn options_leaves() {
    let desk = Desk {
        leave: Some(5),
        ..Desk::default()
    };
    let result = go(
        Plan::default(),
        &desk,
        Output::Display,
        &Settings::default(),
    );
    assert_eq!(result, Ok(()));
    assert_eq!(desk.asked.get(), 6);
    clean("options");
    // Leaving early saves no picture.
    let desk = Desk {
        leave: Some(2),
        ..Desk::default()
    };
    let settings = counted(samples::ALL[0].name, 9, true);
    assert_eq!(
        go(Plan::default(), &desk, Output::Display, &settings),
        Ok(())
    );
    assert!(desk.files.borrow().is_empty());
}

/// Fail each Vulkan call in turn. The program must stop with that error, and
/// release everything unless the GPU may still be busy.
#[test]
fn every_call_can_fail() {
    for entry in everything() {
        let settings = Settings {
            measure: true,
            // The same for all, so once is enough.
            overlay: entry.name == samples::ALL[0].name,
            ..counted(entry.name, 3, true)
        };
        let desk = Desk::default();
        go(Plan::default(), &desk, Output::Display, &settings).unwrap();
        let calls = report().calls;
        for (i, name) in calls.iter().enumerate() {
            let code = vk::Result::ERROR_OUT_OF_DEVICE_MEMORY;
            let plan = Plan {
                fail: Some((i, code)),
                ..Plan::default()
            };
            let at = format!("{} call {i} {name}", entry.name);
            let error = go(plan, &tests::Desk::default(), Output::Display, &settings).unwrap_err();
            let expected = ps5_vulkan::Error::Vulkan {
                call: name,
                result: code,
            };
            // The wait inside the release of the swapchain comes last.
            if (i, *name) == (calls.len() - 1, "vkDeviceWaitIdle") {
                assert_eq!(error, Error::Data("the GPU did not finish"));
            } else {
                assert_eq!(error, Error::Vulkan(expected), "{at}");
            }
            let r = report();
            assert!(r.problems.is_empty(), "{at}: {:?}", r.problems);
            if !r.live.is_empty() {
                // Kept on purpose: an image was acquired, or work was pending.
                assert!(
                    calls[..=i].contains(&"vkAcquireNextImageKHR") || *name == "vkWaitForFences",
                    "{at}: {:?}",
                    r.live
                );
            }
        }
    }
}

#[test]
fn broken_surroundings_are_reported() {
    let screenshot = counted(samples::ALL[0].name, 2, true);
    let desk = Desk {
        full: true,
        ..Desk::default()
    };
    let result = go(Plan::default(), &desk, Output::Display, &screenshot);
    assert!(matches!(result, Err(Error::File(_))));
    clean("full disk");
    let plan = Plan {
        refresh: 120_000,
        ..Plan::default()
    };
    let result = go(plan, &Desk::default(), Output::Display, &screenshot);
    let expected = ps5_vulkan::Error::Unsupported("display modes");
    assert_eq!(result, Err(Error::Vulkan(expected)));
    clean("display modes");
    let unknown = counted("nothing", 1, false);
    let result = go(Plan::default(), &Desk::default(), Output::Display, &unknown);
    assert_eq!(result, Err(Error::Sample("nothing".into())));
    let plan = Plan {
        hang: true,
        ..Plan::default()
    };
    let result = go(plan, &Desk::default(), Output::Display, &screenshot);
    let expected = ps5_vulkan::Error::Timeout("vkWaitForFences");
    assert_eq!(result, Err(Error::Vulkan(expected)));
    assert!(vec!["Instance"] != report().live && report().problems.is_empty());
}

/// Each way of tracing rays can be missing alone. The rest stays, and the log
/// says what is missing.
#[test]
fn rays_may_be_missing() {
    use ps5_vulkan::ash::khr;
    let (query, pipeline) = ("ray queries", "ray tracing pipelines");
    for (without, lacks) in [
        (None, [].as_slice()),
        (Some(khr::ray_query::NAME), &[query]),
        (Some(khr::ray_tracing_pipeline::NAME), &[pipeline]),
        (Some(khr::acceleration_structure::NAME), &[query, pipeline]),
    ] {
        let plan = || Plan {
            without,
            ..Plan::default()
        };
        let desk = Desk::default();
        let result = go(
            plan(),
            &desk,
            Output::Display,
            &counted("starter", 2, false),
        );
        assert_eq!(result, Ok(()), "{without:?}");
        clean("starter without rays");
        let lines = desk.lines.borrow();
        let line = lines.iter().find(|l| l.starts_with("this GPU has no "));
        for name in [query, pipeline] {
            let said = line.is_some_and(|line| line.contains(name));
            assert_eq!(said, lacks.contains(&name), "{without:?} {line:?}");
        }
        for entry in samples::ALL
            .iter()
            .filter(|e| e.group == Group::Rays || e.name == "rayquery")
        {
            let extras = Extras {
                rays: !lacks.contains(&query),
                tracing: !lacks.contains(&pipeline),
                ..Extras::default()
            };
            let result = go(
                plan(),
                &Desk::default(),
                Output::Display,
                &counted(entry.name, 2, false),
            );
            let wanted = match (entry.needs)(&extras) {
                true => Ok(()),
                false => Err(Error::Sample(entry.name.into())),
            };
            assert_eq!(result, wanted, "{} {without:?}", entry.name);
            clean("rays");
        }
    }
}
