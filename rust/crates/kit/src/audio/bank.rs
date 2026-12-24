// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! The recordings of the cues, by sound set.
use super::{
    cues::{CUE_COUNT, Cue, CueEvent, SOUND_SET_COUNT, SoundSet, cue_bus, cue_tone, cue_volume},
    mixer::{Clip, PlayParams, Remote},
    wav::decode_wav,
};
use alloc::vec::Vec;

/// The recordings of one cue, which take turns.
#[derive(Default)]
struct Variations {
    clips: Vec<usize>,
    next: usize,
}

/// Recordings by set and cue. Each time the pitch is a little different, so a
/// repeated sound does not seem mechanical.
pub struct SoundBank {
    sets: [[Variations; CUE_COUNT]; SOUND_SET_COUNT],
    clips: Vec<Clip>,
    /// The state of the random numbers.
    jitter: u32,
}

impl Default for SoundBank {
    fn default() -> Self {
        Self {
            sets: core::array::from_fn(|_| core::array::from_fn(|_| Variations::default())),
            clips: Vec::new(),
            jitter: 0x2545_f491,
        }
    }
}

/// The cue of a file "<cue>_NN.wav". The number may be missing.
fn cue_of(file: &str) -> Option<Cue> {
    let name = file.strip_suffix(".wav")?;
    let name = match name.rsplit_once('_') {
        Some((cue, number)) if !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()) => {
            cue
        }
        _ => name,
    };
    Cue::named(name)
}

impl SoundBank {
    /// Adds a recording. The files of a cue take turns in the order they came.
    pub fn add(&mut self, set: SoundSet, name: &str, file: &[u8]) -> Result<(), &'static str> {
        let cue = cue_of(name).ok_or("not a cue name")?;
        let Some(cues) = self.sets.get_mut(set as usize) else {
            return Err("not a sound set");
        };
        cues[cue as usize].clips.push(self.clips.len());
        self.clips.push(decode_wav(file).inspect_err(|_| {
            cues[cue as usize].clips.pop();
        })?);
        Ok(())
    }

    /// Hands over the recordings, for the mixer.
    pub fn take_clips(&mut self) -> Vec<Clip> {
        core::mem::take(&mut self.clips)
    }

    /// Plays a cue with a recording of its set, of another set, or a tone.
    pub fn play(&mut self, remote: &mut Remote, set: SoundSet, event: &CueEvent) {
        if event.cue == Cue::Count {
            return;
        }
        let cue = event.cue as usize;
        let mut how = PlayParams {
            gain: event.gain,
            pitch: event.pitch,
            pan: event.pan,
            bus: cue_bus(event.cue),
        };
        let own = set as usize;
        let has = |at: &usize| self.sets.get(*at).is_some_and(|s| !s[cue].clips.is_empty());
        let Some(at) = [own].into_iter().chain(0..SOUND_SET_COUNT).find(has) else {
            how.gain *= cue_volume(event.cue);
            remote.play_tone(cue_tone(event.cue), how);
            return;
        };
        self.jitter = self
            .jitter
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        how.pitch *= 0.97 + 0.06 * (self.jitter >> 8) as f32 / 16_777_216.0;
        let variations = &mut self.sets[at][cue];
        remote.play_clip(variations.clips[variations.next], how);
        variations.next = (variations.next + 1) % variations.clips.len();
    }
}
