// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! A queue of stereo samples between two threads, without locks.
use alloc::{boxed::Box, sync::Arc};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

struct Shared {
    /// The bits of the samples, left and right.
    samples: Box<[[AtomicU32; 2]]>,
    /// Frames written since the start, by the writer alone.
    written: AtomicUsize,
    /// Frames read since the start, by the reader alone.
    read: AtomicUsize,
}

impl Shared {
    fn waiting(&self) -> usize {
        let written = self.written.load(Ordering::Acquire);
        written.wrapping_sub(self.read.load(Ordering::Acquire))
    }
}

/// The side that adds samples.
pub struct Writer(Arc<Shared>);

/// The side that takes them out.
pub struct Reader(Arc<Shared>);

/// Makes a queue for this many frames, which must be a power of two.
pub fn ring(frames: usize) -> (Writer, Reader) {
    assert!(frames.is_power_of_two());
    let shared = Arc::new(Shared {
        samples: (0..frames).map(|_| Default::default()).collect(),
        written: AtomicUsize::new(0),
        read: AtomicUsize::new(0),
    });
    (Writer(shared.clone()), Reader(shared))
}

impl Writer {
    /// Frames that were not read yet.
    pub fn waiting(&self) -> usize {
        self.0.waiting()
    }

    /// Frames that fit now.
    pub fn space(&self) -> usize {
        self.0.samples.len() - self.0.waiting()
    }

    /// Adds as many of the frames as fit, and returns how many.
    pub fn write(&mut self, frames: &[[f32; 2]]) -> usize {
        let count = frames.len().min(self.space());
        let shared = &self.0;
        let start = shared.written.load(Ordering::Relaxed);
        for (i, frame) in frames[..count].iter().enumerate() {
            let place = &shared.samples[start.wrapping_add(i) & (shared.samples.len() - 1)];
            for (to, from) in place.iter().zip(frame) {
                to.store(from.to_bits(), Ordering::Relaxed);
            }
        }
        // The reader sees the samples once it sees this.
        shared
            .written
            .store(start.wrapping_add(count), Ordering::Release);
        count
    }
}

impl Reader {
    /// Takes as many frames as there are, and returns how many.
    pub fn read(&mut self, frames: &mut [[f32; 2]]) -> usize {
        let shared = &self.0;
        let count = frames.len().min(shared.waiting());
        let start = shared.read.load(Ordering::Relaxed);
        for (i, frame) in frames[..count].iter_mut().enumerate() {
            let place = &shared.samples[start.wrapping_add(i) & (shared.samples.len() - 1)];
            *frame = place
                .each_ref()
                .map(|bits| f32::from_bits(bits.load(Ordering::Relaxed)));
        }
        shared
            .read
            .store(start.wrapping_add(count), Ordering::Release);
        count
    }
}
