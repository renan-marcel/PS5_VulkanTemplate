// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Feedback: the sounds and rumble a screen asks for this frame.

use crate::audio::cues::{Cue, CueEvent, SoundSet};
use alloc::vec::Vec;

/// What a screen or a component asks the platform to do this frame besides
/// drawing. The owner of the frame loop plays the cues and starts the rumble.
#[derive(Clone, Default)]
pub struct Feedback {
    pub cues: Vec<CueEvent>,
    pub rumble_strength: f32,
    pub rumble_seconds: f32,
}

impl Feedback {
    pub fn play(&mut self, cue: Cue, pitch: f32, pan: f32, gain: f32) {
        self.cues.push(CueEvent {
            cue,
            pitch,
            pan,
            gain,
            set: SoundSet::Count,
        });
    }

    /// strength 0..1; keep UI rumbles short (0.04-0.15 s).
    pub fn rumble(&mut self, strength: f32, seconds: f32) {
        if strength >= self.rumble_strength {
            self.rumble_strength = strength;
            self.rumble_seconds = seconds;
        }
    }

    pub fn clear(&mut self) {
        self.cues.clear();
        self.rumble_strength = 0.0;
        self.rumble_seconds = 0.0;
    }
}
