// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! The mixer: 48 kHz, stereo, in real time.
//!
//! The thread of the interface has the [`Remote`] and the audio thread has the
//! [`Mixer`]. Orders go through a queue that never blocks and never allocates;
//! an order that does not fit is dropped.
use super::ring::Reader;
use crate::math::Math;
use alloc::{boxed::Box, sync::Arc, vec, vec::Vec};
use core::{
    f32::consts::{FRAC_PI_4, SQRT_2},
    f64::consts::TAU,
    sync::atomic::{AtomicU32, AtomicUsize, Ordering},
};

pub const SAMPLE_RATE: u32 = 48_000;
const RATE: f64 = SAMPLE_RATE as f64;
const VOICES: usize = 32;
/// Orders that can wait.
const QUEUE: usize = 256;
/// Frames mixed at once.
const GRAIN: usize = 1024;
/// How much of the way to a new volume each sample goes: about 5 ms in all, or
/// it would crackle.
const SMOOTHING: f32 = 0.004;
/// The mix is untouched up to here.
const KNEE: f32 = 0.7;
/// The mix never gets louder than this, -1 dB.
const CEILING: f32 = 0.891;

/// Sounds whose volume changes together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bus {
    Ui,
    #[default]
    Sfx,
    Music,
}

const BUSES: [Bus; 3] = [Bus::Ui, Bus::Sfx, Bus::Music];

/// A recording.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    /// Left and right, -1..1.
    pub frames: Vec<[f32; 2]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wave {
    #[default]
    Sine,
    Triangle,
    SoftSquare,
}

const WAVES: [Wave; 3] = [Wave::Sine, Wave::Triangle, Wave::SoftSquare];

/// A sound made of one wave that slides from a frequency to another.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tone {
    pub wave: Wave,
    pub start_hz: f32,
    pub end_hz: f32,
    pub seconds: f32,
    /// Seconds until it has its full volume.
    pub attack: f32,
    /// Seconds that it fades at its end.
    pub release: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayParams {
    pub gain: f32,
    /// Times the speed of a clip, or the frequency of a tone.
    pub pitch: f32,
    /// -1 left .. 1 right
    pub pan: f32,
    pub bus: Bus,
}

impl Default for PlayParams {
    fn default() -> Self {
        Self {
            gain: 1.0,
            pitch: 1.0,
            pan: 0.0,
            bus: Bus::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    /// The place of a clip.
    Clip(usize),
    Tone(Tone),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Order {
    Play(Source, PlayParams),
    BusGain(Bus, f32),
    /// The music's own volume, and the seconds to get there.
    MusicGain(f32, f32),
}

/// An order as numbers, which atomics can hold.
type Words = [u32; 9];

impl Order {
    fn pack(self) -> Words {
        let bits = f32::to_bits;
        match self {
            Self::Play(source, how) => {
                let [gain, pitch, pan] = [how.gain, how.pitch, how.pan].map(bits);
                let bus = (how.bus as u32) << 8;
                match source {
                    Source::Clip(clip) => [bus, gain, pitch, pan, clip as u32, 0, 0, 0, 0],
                    Source::Tone(tone) => [
                        1 | bus | (tone.wave as u32) << 16,
                        gain,
                        pitch,
                        pan,
                        bits(tone.start_hz),
                        bits(tone.end_hz),
                        bits(tone.seconds),
                        bits(tone.attack),
                        bits(tone.release),
                    ],
                }
            }
            Self::BusGain(bus, gain) => [2 | (bus as u32) << 8, bits(gain), 0, 0, 0, 0, 0, 0, 0],
            Self::MusicGain(gain, seconds) => [3, bits(gain), bits(seconds), 0, 0, 0, 0, 0, 0],
        }
    }

    fn unpack(words: Words) -> Self {
        let number = |at: usize| f32::from_bits(words[at]);
        let [kind, bus, wave, _] = words[0].to_le_bytes().map(usize::from);
        let bus = BUSES[bus % BUSES.len()];
        let source = match kind {
            0 => Source::Clip(words[4] as usize),
            1 => Source::Tone(Tone {
                wave: WAVES[wave % WAVES.len()],
                start_hz: number(4),
                end_hz: number(5),
                seconds: number(6),
                attack: number(7),
                release: number(8),
            }),
            2 => return Self::BusGain(bus, number(1)),
            _ => return Self::MusicGain(number(1), number(2)),
        };
        let how = PlayParams {
            gain: number(1),
            pitch: number(2),
            pan: number(3),
            bus,
        };
        Self::Play(source, how)
    }
}

struct Shared {
    orders: Box<[[AtomicU32; 9]]>,
    /// The place of the next order, moved by the remote alone.
    head: AtomicUsize,
    /// The place of the oldest order, moved by the mixer alone.
    tail: AtomicUsize,
    /// Voices that sound now.
    active: AtomicUsize,
    /// Times that the music came too late.
    gaps: AtomicUsize,
}

/// Makes a mixer for these recordings, and what controls it.
pub fn mixer(clips: Vec<Clip>, music: Option<Reader>) -> (Remote, Mixer) {
    let shared = Arc::new(Shared {
        orders: (0..QUEUE).map(|_| Default::default()).collect(),
        head: AtomicUsize::new(0),
        tail: AtomicUsize::new(0),
        active: AtomicUsize::new(0),
        gaps: AtomicUsize::new(0),
    });
    let mixer = Mixer {
        shared: shared.clone(),
        clips,
        voices: [Voice::default(); VOICES],
        clock: 0,
        gain: [1.0; BUSES.len()],
        target: [1.0; BUSES.len()],
        music,
        music_gain: 0.0,
        music_target: 0.0,
        music_step: 0.0,
        buffer: vec![[0.0; 2]; GRAIN],
    };
    (Remote(shared), mixer)
}

/// Gives orders to the mixer. Each returns whether there was room for it.
pub struct Remote(Arc<Shared>);

impl Remote {
    fn send(&mut self, order: Order) -> bool {
        let shared = &self.0;
        let head = shared.head.load(Ordering::Relaxed);
        let next = (head + 1) % QUEUE;
        if next == shared.tail.load(Ordering::Acquire) {
            return false;
        }
        for (to, from) in shared.orders[head].iter().zip(order.pack()) {
            to.store(from, Ordering::Relaxed);
        }
        // The mixer sees the order once it sees this.
        shared.head.store(next, Ordering::Release);
        true
    }

    /// Plays the recording at this place.
    pub fn play_clip(&mut self, clip: usize, how: PlayParams) -> bool {
        self.send(Order::Play(Source::Clip(clip), how))
    }

    pub fn play_tone(&mut self, tone: Tone, how: PlayParams) -> bool {
        self.send(Order::Play(Source::Tone(tone), how))
    }

    /// Changes the volume of a bus, 0..1.
    pub fn set_bus_gain(&mut self, bus: Bus, gain: f32) -> bool {
        self.send(Order::BusGain(bus, gain))
    }

    /// Moves the volume of the music, 0..1, in this many seconds.
    pub fn set_music_gain(&mut self, gain: f32, seconds: f32) -> bool {
        self.send(Order::MusicGain(gain, seconds))
    }

    /// Voices that sound now.
    pub fn voices(&self) -> usize {
        self.0.active.load(Ordering::Relaxed)
    }

    /// Times that the music came too late.
    pub fn gaps(&self) -> usize {
        self.0.gaps.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    source: Option<Source>,
    how: PlayParams,
    /// Frames of a clip, or seconds of a tone.
    position: f64,
    phase: f64,
    /// The gains of the two sides.
    sides: [f32; 2],
    age: u32,
}

/// Mixes the sounds. It belongs to the audio thread.
pub struct Mixer {
    shared: Arc<Shared>,
    clips: Vec<Clip>,
    voices: [Voice; VOICES],
    /// Voices started since the start.
    clock: u32,
    /// The volumes of the buses, and where they are going.
    gain: [f32; BUSES.len()],
    target: [f32; BUSES.len()],
    music: Option<Reader>,
    music_gain: f32,
    music_target: f32,
    music_step: f32,
    buffer: Vec<[f32; 2]>,
}

/// The two gains that keep a sound equally loud wherever it is.
fn sides(pan: f32) -> [f32; 2] {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    [angle.cos() * SQRT_2, angle.sin() * SQRT_2]
}

/// Softens what is too loud: the same up to the knee, never above the ceiling.
fn limit(sample: f32) -> f32 {
    let size = sample.abs();
    if size <= KNEE {
        return sample;
    }
    let range = CEILING - KNEE;
    (KNEE + range * ((size - KNEE) / range).tanh()).copysign(sample)
}

impl Voice {
    /// The next sample of a tone, or nothing after its end.
    fn tone(&mut self, tone: &Tone) -> Option<f32> {
        let (at, seconds) = (self.position, f64::from(tone.seconds));
        if at >= seconds {
            return None;
        }
        let [start, end] = [tone.start_hz, tone.end_hz].map(f64::from);
        let hz = (start + (end - start) * (at / seconds)) * f64::from(self.how.pitch);
        self.phase += hz / RATE;
        self.phase -= self.phase.floor();
        let value = match tone.wave {
            Wave::Sine => (TAU * self.phase).sin(),
            Wave::Triangle => 4.0 * (self.phase - 0.5).abs() - 1.0,
            Wave::SoftSquare => (3.0 * (TAU * self.phase).sin()).tanh() * 0.8,
        };
        let mut envelope = 1.0;
        let [attack, release] = [tone.attack, tone.release].map(f64::from);
        if attack > 0.0 && at < attack {
            envelope = at / attack;
        }
        let left = seconds - at;
        if release > 0.0 && left < release {
            envelope = envelope.min(left / release);
        }
        self.position += 1.0 / RATE;
        Some((value * envelope) as f32)
    }

    /// The next frame, or nothing after the end.
    fn next(&mut self, clips: &[Clip]) -> Option<[f32; 2]> {
        match self.source? {
            Source::Tone(tone) => self.tone(&tone).map(|value| [value; 2]),
            Source::Clip(clip) => {
                let index = self.position as usize;
                let &[from, to] = clips.get(clip)?.frames.get(index..index + 2)? else {
                    return None;
                };
                let part = (self.position - index as f64) as f32;
                self.position += f64::from(self.how.pitch);
                Some([0, 1].map(|side| from[side] + (to[side] - from[side]) * part))
            }
        }
    }
}

impl Mixer {
    fn obey(&mut self, order: Order) {
        match order {
            Order::Play(source, how) => {
                self.clock += 1;
                let voice = Voice {
                    source: Some(source),
                    how,
                    sides: sides(how.pan),
                    age: self.clock,
                    ..Voice::default()
                };
                // A free place, or the one of the oldest sound.
                let place = self
                    .voices
                    .iter_mut()
                    .min_by_key(|old| (old.source.is_some(), old.age));
                if let Some(place) = place {
                    *place = voice;
                }
            }
            Order::BusGain(bus, gain) => self.target[bus as usize] = gain.clamp(0.0, 1.0),
            Order::MusicGain(gain, seconds) => {
                self.music_target = gain.clamp(0.0, 1.0);
                let way = (self.music_target - self.music_gain).abs();
                self.music_step = match seconds > 0.0 {
                    true => way / (seconds * SAMPLE_RATE as f32),
                    false => way,
                };
            }
        }
    }

    /// Fills in the next frames, left and right.
    pub fn render(&mut self, out: &mut [[i16; 2]]) {
        let shared = self.shared.clone();
        let mut tail = shared.tail.load(Ordering::Relaxed);
        let head = shared.head.load(Ordering::Acquire);
        while tail != head {
            let words = shared.orders[tail].each_ref();
            self.obey(Order::unpack(words.map(|w| w.load(Ordering::Relaxed))));
            tail = (tail + 1) % QUEUE;
        }
        shared.tail.store(tail, Ordering::Release);
        for grain in out.chunks_mut(GRAIN) {
            self.mix(grain);
        }
        let active = self.voices.iter().filter(|v| v.source.is_some()).count();
        shared.active.store(active, Ordering::Relaxed);
    }

    fn mix(&mut self, out: &mut [[i16; 2]]) {
        let music = &mut self.buffer[..out.len()];
        let got = self.music.as_mut().map_or(0, |reader| reader.read(music));
        if got < music.len() {
            music[got..].fill([0.0; 2]);
            if self.music.is_some() && self.music_gain > 0.0 {
                self.shared.gaps.fetch_add(1, Ordering::Relaxed);
            }
        }
        for (out, music) in out.iter_mut().zip(music) {
            for (gain, target) in self.gain.iter_mut().zip(self.target) {
                *gain += (target - *gain) * SMOOTHING;
            }
            let mut sum = [0.0_f32; 2];
            for voice in &mut self.voices {
                if voice.source.is_none() {
                    continue;
                }
                let Some(frame) = voice.next(&self.clips) else {
                    voice.source = None;
                    continue;
                };
                let gain = voice.how.gain * self.gain[voice.how.bus as usize];
                for side in 0..2 {
                    sum[side] += frame[side] * gain * voice.sides[side];
                }
            }
            let (target, step) = (self.music_target, self.music_step);
            self.music_gain = match self.music_gain < target {
                true => (self.music_gain + step).min(target),
                false => (self.music_gain - step).max(target),
            };
            let gain = self.music_gain * self.gain[Bus::Music as usize];
            for side in 0..2 {
                let whole = limit(sum[side] + music[side] * gain) * 32_767.0;
                out[side] = libm::rintf(whole) as i16;
            }
        }
    }
}
