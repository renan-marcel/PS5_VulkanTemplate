// SPDX-License-Identifier: GPL-3.0-or-later
//! The samples, without anything that belongs to one platform.
//!
//! A [`Platform`] lends time, files, the log and the controller. [`run`] opens
//! the display, draws one sample until it ends, and releases everything.
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod air;
mod arena;
mod bake;
mod bench;
mod camera;
mod cascades;
mod checks;
mod clock;
mod cloth;
pub mod crew;
mod crowd;
mod culling;
mod denoise;
mod draw;
mod geometry;
mod gpu;
mod gui;
mod history;
mod hiz;
mod hybrid;
pub mod input;
mod ktx;
mod lab;
mod metrics;
mod mirror;
mod model;
mod motion;
mod occlusion;
mod openness;
mod pace;
mod picture;
mod radiance;
mod random;
mod rays;
mod reflections;
mod run;
pub mod samples;
mod scenarios;
mod settings;
mod shapes;
mod shelf;
mod signals;
mod station;
mod temporal;
#[cfg(test)]
mod tests;
mod title;
mod traced;
mod ui;
mod watch;
mod window;

use alloc::{boxed::Box, string::String, vec::Vec};
use core::fmt;

pub use bench::Protocol;
pub use run::{Context, Extras, Sample, run};
pub use settings::Settings;

/// Frames that the CPU prepares while the GPU draws another.
pub const SLOTS: usize = 2;

/// Fills in the next samples of the sound, left and right, on a thread of the
/// system.
pub type Fill = Box<dyn FnMut(&mut [[i16; 2]]) + Send>;

/// Looks at the program from another thread.
pub type Patrol = Box<dyn FnMut(&dyn Fn(&str)) + Send>;

/// What the program needs from the system.
pub trait Platform {
    /// Write one line to the log.
    fn log(&self, line: fmt::Arguments<'_>);
    /// Monotonic nanoseconds.
    fn now(&self) -> u64;
    /// The same clock as [`Platform::now`], for other threads. `None` without one.
    fn clock(&self) -> Option<fn() -> u64> {
        None
    }
    /// Up to `size` threads to share work with. `None` if there are none.
    fn crew(&self, _size: usize) -> Option<Box<dyn crew::Crew>> {
        None
    }
    /// Let the system do something else for about this many nanoseconds.
    fn sleep(&self, _nanoseconds: u64) {}
    /// Call `look` about ten times a second on a thread of its own, until the
    /// handle is dropped. `look` gets a way to write to the log from there.
    fn patrol(&self, _look: Patrol) -> Option<Box<dyn crew::Handle>> {
        None
    }
    /// Read a file of the program's folder.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// Replace a file of the program's folder.
    fn write(&self, path: &str, bytes: &[u8]) -> bool;
    /// Read a file that [`Platform::write`] made, now or in an earlier run.
    fn stored(&self, path: &str) -> Option<Vec<u8>> {
        self.read(path)
    }
    /// Fill in the controller's samples since the last call, oldest first, and
    /// return how many there are.
    fn pad(&self, samples: &mut [input::PadSample]) -> usize;
    /// Play sound at 48 kHz until [`Platform::quiet`]. Returns whether it plays.
    fn play(&self, _: Fill) -> bool {
        false
    }
    /// Turn the large and the small motor of the controller at these speeds.
    fn vibrate(&self, _: [u8; 2]) {}
    /// Give the controller's light a color, or its own one back.
    fn light(&self, _: Option<[u8; 3]>) {}
    /// End the sound, the vibration and the color of the light.
    fn quiet(&self) {}
}

/// Why the program stopped.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// From the Vulkan layer.
    Vulkan(ps5_vulkan::Error),
    /// A file is missing or cannot be read or written.
    File(String),
    /// A file has contents that the program does not understand.
    Data(&'static str),
    /// No sample has this name, or this GPU cannot run it.
    Sample(String),
}

/// Result of the operations in this crate.
pub type Result<T> = core::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vulkan(error) => error.fmt(f),
            Self::File(path) => write!(f, "cannot access {path}"),
            Self::Data(what) => write!(f, "invalid data: {what}"),
            Self::Sample(name) => write!(f, "unknown sample {name}"),
        }
    }
}

impl From<ps5_vulkan::Error> for Error {
    fn from(error: ps5_vulkan::Error) -> Self {
        Self::Vulkan(error)
    }
}

impl<T> From<ps5_vulkan::Failed<T>> for Error {
    fn from(failed: ps5_vulkan::Failed<T>) -> Self {
        Self::Vulkan(failed.error)
    }
}
