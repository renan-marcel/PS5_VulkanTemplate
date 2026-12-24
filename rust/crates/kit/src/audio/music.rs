// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Background music: songs in a shuffled order, with a short silence between
//! them, for as long as the program runs.
use super::{
    mixer::{Remote, SAMPLE_RATE},
    ring::Writer,
    vorbis::Decoder,
};
use alloc::{string::String, vec, vec::Vec};

/// The music stays behind everything else, before the volume in the settings.
const BASE_GAIN: f32 = 0.4;
/// Under a fanfare the music is 6 dB lower for a moment.
const DUCK_SECONDS: f32 = 2.5;
const DUCK_GAIN: f32 = 0.5;
/// The silence between two songs, in frames.
const GAP: usize = SAMPLE_RATE as usize * 3 / 2;
/// Frames decoded before they are needed, about 0.7 s.
const AHEAD: usize = 32_768;
/// Frames decoded at once.
const CHUNK: usize = 2048;

/// Decodes the songs ahead of the audio thread, on the thread that calls it.
pub struct MusicPlayer {
    writer: Writer,
    /// Files in the order they play.
    songs: Vec<String>,
    next: usize,
    song: Option<Decoder>,
    /// Frames of silence still to write.
    gap: usize,
    /// Songs in a row that could not be played.
    failures: usize,
    /// Seconds that the music stays lower.
    duck: f32,
    buffer: Vec<[f32; 2]>,
}

/// The next number of a sequence that a seed starts (splitmix64).
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

impl MusicPlayer {
    /// Shuffles the files. The queue must have room for more than 32,768 frames.
    pub fn new(mut songs: Vec<String>, seed: u64, writer: Writer, remote: &mut Remote) -> Self {
        // Sorted first, so the order depends on the seed alone.
        songs.sort();
        let mut state = seed;
        for i in (1..songs.len()).rev() {
            songs.swap(i, (random(&mut state) % (i as u64 + 1)) as usize);
        }
        remote.set_music_gain(BASE_GAIN, 0.0);
        Self {
            writer,
            songs,
            next: 0,
            song: None,
            gap: 0,
            failures: 0,
            duck: 0.0,
            buffer: vec![[0.0; 2]; CHUNK],
        }
    }

    /// The files in the order they play.
    pub fn songs(&self) -> &[String] {
        &self.songs
    }

    /// Lowers the music for a moment.
    pub fn duck(&mut self, remote: &mut Remote) {
        self.duck = DUCK_SECONDS;
        remote.set_music_gain(BASE_GAIN * DUCK_GAIN, 0.15);
    }

    /// Opens the next song that can be played.
    fn open(&mut self, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Decoder> {
        while self.failures < self.songs.len() {
            let name = &self.songs[self.next];
            self.next = (self.next + 1) % self.songs.len();
            let song = read(name).and_then(|file| Decoder::open(file).ok());
            match song.filter(|song| song.rate() == SAMPLE_RATE) {
                Some(song) => {
                    self.failures = 0;
                    return Some(song);
                }
                None => self.failures += 1,
            }
        }
        None
    }

    /// Decodes what the audio thread will need. Call it often.
    pub fn step(
        &mut self,
        seconds: f32,
        remote: &mut Remote,
        read: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) {
        if self.duck > 0.0 {
            self.duck -= seconds;
            if self.duck <= 0.0 {
                remote.set_music_gain(BASE_GAIN, 0.8);
            }
        }
        while self.writer.waiting() < AHEAD {
            if self.gap > 0 {
                let count = self.gap.min(CHUNK);
                self.buffer[..count].fill([0.0; 2]);
                self.gap -= self.writer.write(&self.buffer[..count]);
                continue;
            }
            if self.song.is_none() {
                self.song = self.open(read);
            }
            let Some(song) = &mut self.song else {
                return;
            };
            let got = song.read(&mut self.buffer);
            self.writer.write(&self.buffer[..got]);
            if got < CHUNK {
                self.song = None;
                self.gap = GAP;
            }
        }
    }
}
