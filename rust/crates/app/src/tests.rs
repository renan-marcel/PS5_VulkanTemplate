// SPDX-License-Identifier: GPL-3.0-or-later
//! The whole program against a simulated driver.
use crate::{
    Error, Platform, Settings, input::PadSample, input::button, run, samples, settings, tests,
};
use alloc::{string::String, vec::Vec};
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
    /// Hold Options for [`HELD`] questions to the controller from this one on, and
    /// again after every [`CYCLE`]: the first goes to the menu, and the second
    /// leaves it.
    leave: Option<u32>,
    /// Hold these buttons at every fourth question before that.
    often: u32,
    asked: Cell<u32>,
    full: bool,
    model: Option<String>,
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
                None => include_bytes!("../fixtures/small.gltf"),
            },
            "bin" if path.contains("font") => include_bytes!("../fixtures/font.bin"),
            "bin" => include_bytes!("../fixtures/small.bin"),
            "ktx" if path.contains("array") => include_bytes!("../fixtures/small-array.ktx"),
            "ktx" if path.contains("hdr") => include_bytes!("../fixtures/small-hdr.ktx"),
            "ktx" if path.contains("cube") => include_bytes!("../fixtures/small-cube.ktx"),
            "ktx" if path.contains("rough") => include_bytes!("../fixtures/small-grey.ktx"),
            "ktx" => include_bytes!("../fixtures/small.ktx"),
            "huifont" => return Some(letters()),
            "png" => include_bytes!("../fixtures/small.png"),
            _ => return None,
        };
        Some(file.into())
    }

    fn write(&self, path: &str, bytes: &[u8]) -> bool {
        self.files.borrow_mut().push((path.into(), bytes.len()));
        !self.full
    }

    fn pad(&self, samples: &mut [PadSample]) -> usize {
        let n = self.asked.get();
        self.asked.set(n + 1);
        samples[0] = PadSample {
            buttons: if self
                .leave
                .is_some_and(|at| n >= at && (n - at) % CYCLE < HELD)
            {
                button::OPTIONS
            } else if n % 4 == 3 && self.leave.is_none_or(|at| n < at) {
                self.often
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
        // One frame of ten, and the picture. Particles need all of them.
        let frames = match entry.name {
            "computeparticles" => entry.frames,
            _ => (entry.frames - 1).div_ceil(10) + 1,
        };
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

/// Cross opens the first sample, and Options goes back and then leaves.
#[test]
fn the_menu_opens_samples() {
    let desk = Desk {
        often: button::CROSS,
        leave: Some(6),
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
        let settings = counted(entry.name, 3, true);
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
