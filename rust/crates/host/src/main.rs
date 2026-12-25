// SPDX-License-Identifier: GPL-3.0-or-later
//! Runs a sample on a PC without a window, up to the moment of the original
//! demo's picture, and saves that frame.
//!
//! `host SAMPLE OUTPUT_FOLDER [SETTING...]`, from the `rust` folder. `all` runs
//! every sample, and `check` compares what the GPU does with what the CPU expects.
//! With the setting `benchmark` it saves measurements instead, and with `frames N`
//! it draws as many as for a user. The
//! settings are more lines of a `test-run.txt`.
mod threads;

use app::{
    Platform, Settings,
    crew::{Crew, Handle},
    input::PadSample,
};
use ps5_vulkan::{Output, vk};
use std::{ffi::c_char, fmt, fs, path::PathBuf, process::ExitCode, sync::OnceLock, time::Instant};

#[link(name = "vulkan")]
unsafe extern "system" {
    fn vkGetInstanceProcAddr(instance: vk::Instance, name: *const c_char)
    -> vk::PFN_vkVoidFunction;
}

/// Nanoseconds since the first call.
fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

struct Desk {
    output: PathBuf,
}

impl Platform for Desk {
    fn log(&self, line: fmt::Arguments<'_>) {
        println!("{line}");
    }

    fn now(&self) -> u64 {
        now()
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(path).ok()
    }

    fn write(&self, path: &str, bytes: &[u8]) -> bool {
        let path = self.output.join(path);
        path.parent().is_some_and(|p| fs::create_dir_all(p).is_ok())
            && fs::write(path, bytes).is_ok()
    }

    fn clock(&self) -> Option<fn() -> u64> {
        Some(now)
    }

    fn crew(&self, size: usize) -> Option<Box<dyn Crew>> {
        Some(Box::new(threads::crew(size)))
    }

    fn sleep(&self, nanoseconds: u64) {
        std::thread::sleep(std::time::Duration::from_nanos(nanoseconds));
    }

    fn patrol(&self, look: app::Patrol) -> Option<Box<dyn Handle>> {
        threads::patrol(look)
    }

    fn stored(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(self.output.join(path)).ok()
    }

    fn pad(&self, _: &mut [PadSample]) -> usize {
        0
    }
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [sample, output, more @ ..] = &words[..] else {
        eprintln!("usage: host SAMPLE OUTPUT_FOLDER [SETTING...]");
        return ExitCode::from(2);
    };
    let own = |line: &String| line.starts_with("benchmark") || line.starts_with("frames");
    let length = match more.iter().any(own) {
        true => "",
        false => "reference",
    };
    let settings = match sample.as_str() {
        "check" => "check".into(),
        _ => format!("sample {sample}\n{length}\n{}", more.join("\n")),
    };
    let desk = Desk {
        output: output.into(),
    };
    let result = Settings::parse(settings.as_bytes()).and_then(|settings| {
        // The loader stays linked for the whole process.
        unsafe { app::run(vkGetInstanceProcAddr, Output::Headless, &desk, &settings) }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("failed: {error}");
            ExitCode::FAILURE
        }
    }
}
