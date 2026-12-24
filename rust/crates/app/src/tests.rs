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
    /// Press Options at this question to the controller.
    leave: Option<u32>,
    asked: Cell<u32>,
    full: bool,
    model: Option<String>,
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
            "bin" => include_bytes!("../fixtures/small.bin"),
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
            buttons: if self.leave == Some(n) {
                button::OPTIONS
            } else {
                0
            },
            connected: 1,
            ..PadSample::default()
        };
        1
    }
}

fn counted(name: &str, frames: u32, screenshot: bool) -> settings::Settings {
    Settings {
        sample: Some(name.into()),
        frames: Some(frames),
        screenshot,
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
    for entry in samples::ALL {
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
            assert!(desk.lines.borrow().last().unwrap().starts_with(&end));
        }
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
    for entry in samples::ALL {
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
