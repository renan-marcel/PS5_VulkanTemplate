// SPDX-License-Identifier: GPL-3.0-or-later
//! The sounds, from the files to the mix.
use kit::audio::{
    bank::SoundBank,
    cues::{CUE_COUNT, Cue, CueEvent, SoundSet, cue_name, cue_tone},
    mixer::{Bus, Clip, Mixer, PlayParams, Remote, SAMPLE_RATE, mixer},
    music::MusicPlayer,
    ring::ring,
    vorbis::Decoder,
    wav::decode_wav,
};
use std::f64::consts::TAU;

/// 0.2 s: 440 Hz at the left and 1000 Hz at the right, half as loud.
const SONG: &[u8] = include_bytes!("../fixtures/tone.ogg");
/// The left side of the song.
const MONO: &[u8] = include_bytes!("../fixtures/tone-mono.ogg");
/// The first 0.05 s before they were encoded.
const SOUND: &[u8] = include_bytes!("../fixtures/tone.wav");
const FRAMES: usize = 9600;

fn tone(i: usize) -> [f64; 2] {
    let edge = i.min(FRAMES - i) as f64 / 480.0;
    let wave = |hz: f64| (TAU * hz * i as f64 / 48_000.0).sin() * edge.min(1.0);
    [0.5 * wave(440.0), 0.25 * wave(1000.0)]
}

fn decode(file: &[u8]) -> Result<Vec<[f32; 2]>, &'static str> {
    let mut song = Decoder::open(file.into())?;
    let mut frames = Vec::new();
    let mut some = [[0.0; 2]; 700];
    loop {
        let count = song.read(&mut some);
        frames.extend_from_slice(&some[..count]);
        if count < some.len() {
            return Ok(frames);
        }
    }
}

#[test]
fn songs_sound_like_what_was_encoded() {
    for (file, sides) in [(SONG, [0, 1]), (MONO, [0, 0])] {
        let frames = decode(file).unwrap();
        assert_eq!(frames.len(), FRAMES);
        for (i, frame) in frames.iter().enumerate() {
            for (value, side) in frame.iter().zip(sides) {
                let error = f64::from(*value) - tone(i)[side];
                assert!(error.abs() < 0.01, "frame {i}: {error}");
            }
        }
    }
    assert_eq!(Decoder::open(SONG.into()).unwrap().rate(), SAMPLE_RATE);
}

/// Damaged songs are refused or sound wrong, but they never panic and they end.
#[test]
fn damaged_songs_are_safe() {
    assert!(decode(b"").is_err());
    assert!(decode(SOUND).is_err());
    let mut state = 1_u32;
    let mut random = |below: usize| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as usize % below
    };
    let mut opened = 0;
    for run in 0..3000 {
        let mut file = SONG.to_vec();
        for _ in 0..=random(4) {
            file[random(SONG.len())] ^= 1 << random(8);
        }
        if run % 4 == 0 {
            file.truncate(random(SONG.len()));
        }
        opened += usize::from(decode(&file).is_ok());
    }
    assert!(opened > 100);
}

#[test]
fn only_known_recordings_are_read() {
    let clip = decode_wav(SOUND).unwrap();
    assert_eq!(clip.frames.len(), 2400);
    for (i, frame) in clip.frames.iter().enumerate() {
        for (value, expected) in frame.iter().zip(tone(i)) {
            assert!((f64::from(*value) - expected).abs() < 1e-4);
        }
    }
    let changed = |at: usize, value: u8| {
        let mut file = SOUND.to_vec();
        file[at] = value;
        decode_wav(&file)
    };
    assert_eq!(changed(0, 0), Err("not a RIFF/WAVE file"));
    assert_eq!(changed(20, 3), Err("not PCM"));
    assert_eq!(changed(22, 3), Err("must be mono or stereo"));
    assert_eq!(changed(24, 0), Err("sample rate must be 48000 Hz"));
    assert_eq!(changed(34, 8), Err("must be 16- or 24-bit"));
    for end in 0..SOUND.len() {
        assert!(decode_wav(&SOUND[..end]).is_err());
    }
}

/// Mixes this many frames, and returns them.
fn hear(mixer: &mut Mixer, frames: usize) -> Vec<[i16; 2]> {
    let mut out = vec![[0; 2]; frames];
    mixer.render(&mut out);
    out
}

fn peak(frames: &[[i16; 2]], side: usize) -> u16 {
    let sizes = frames.iter().map(|frame| frame[side].unsigned_abs());
    sizes.max().unwrap_or(0)
}

fn flat(value: f32) -> Clip {
    Clip {
        frames: vec![[value; 2]; 48_000],
    }
}

#[test]
fn sounds_keep_to_their_side_and_volume() {
    let (mut remote, mut mixer) = mixer(vec![flat(0.25)], None);
    let how = |pan, bus| PlayParams {
        pan,
        bus,
        ..PlayParams::default()
    };
    remote.play_clip(0, how(-1.0, Bus::Ui));
    let out = hear(&mut mixer, 480);
    // At one side it is louder there, so it seems the same.
    assert_eq!((peak(&out, 0), peak(&out, 1)), (11585, 0));
    assert_eq!(remote.voices(), 1);
    remote.set_bus_gain(Bus::Ui, 0.0);
    let out = hear(&mut mixer, 4800);
    // The volume moves smoothly.
    assert!(out.windows(2).all(|two| two[0][0].abs_diff(two[1][0]) < 60));
    assert!(peak(&out[4000..], 0) < 2);
    // Another bus is as loud as before. A sound that does not exist is silent.
    remote.play_clip(0, how(1.0, Bus::Sfx));
    remote.play_clip(7, how(1.0, Bus::Sfx));
    assert_eq!(peak(&hear(&mut mixer, 480), 1), 11585);
    hear(&mut mixer, 48_000);
    assert_eq!(remote.voices(), 0);
}

#[test]
fn many_loud_sounds_stay_below_the_limit() {
    let (mut remote, mut mixer) = mixer(vec![flat(1.0)], None);
    let sent = (0..300).filter(|_| remote.play_clip(0, PlayParams::default()));
    // One place of the queue stays free.
    assert_eq!(sent.count(), 255);
    let out = hear(&mut mixer, 480);
    assert!((29_000..29_200).contains(&peak(&out, 0)));
    assert_eq!(remote.voices(), 32);
}

fn bank_with(name: &str) -> (SoundBank, Remote, Mixer) {
    let mut bank = SoundBank::default();
    bank.add(SoundSet::Glass, name, SOUND).unwrap();
    let (remote, mixer) = mixer(bank.take_clips(), None);
    (bank, remote, mixer)
}

#[test]
fn every_cue_is_heard_without_recordings() {
    let mut bank = SoundBank::default();
    for &cue in &Cue::ALL[..CUE_COUNT] {
        let (mut remote, mut mixer) = mixer(Vec::new(), None);
        let event = CueEvent {
            cue,
            ..CueEvent::DEFAULT
        };
        bank.play(&mut remote, SoundSet::Paper, &event);
        let seconds = cue_tone(cue).seconds;
        let out = hear(&mut mixer, (seconds * 48_000.0) as usize + 2);
        assert!(peak(&out, 0) > 300, "{}", cue_name(cue));
        assert_eq!(remote.voices(), 0);
        assert_eq!(Cue::named(cue_name(cue)), Some(cue));
    }
}

#[test]
fn a_set_borrows_what_it_lacks() {
    let (mut bank, mut remote, mut mixer) = bank_with("slide_01.wav");
    let event = CueEvent {
        cue: Cue::Slide,
        ..CueEvent::DEFAULT
    };
    bank.play(&mut remote, SoundSet::Paper, &event);
    hear(&mut mixer, 480);
    // The recording ends after 0.05 s, give or take its pitch.
    assert_eq!(remote.voices(), 1);
    hear(&mut mixer, 2100);
    assert_eq!(remote.voices(), 0);
    assert!(bank.add(SoundSet::Glass, "slid_01.wav", SOUND).is_err());
    assert!(bank.add(SoundSet::Glass, "slide_02.wav", b"RIFF").is_err());
    assert!(bank.add(SoundSet::Count, "slide_02.wav", SOUND).is_err());
}

#[test]
fn music_goes_on_and_makes_room() {
    let names = ["a", "b", "bad", "c"].map(String::from).to_vec();
    let play = |seed| {
        let (writer, reader) = ring(1 << 16);
        let (mut remote, mixer) = mixer(Vec::new(), Some(reader));
        let player = MusicPlayer::new(names.clone(), seed, writer, &mut remote);
        (player, remote, mixer)
    };
    let orders: Vec<_> = (0..20).map(|seed| play(seed).0.songs().to_vec()).collect();
    assert!(orders.iter().any(|order| *order != orders[0]));
    assert_eq!(orders[3], play(3).0.songs());

    let read = |name: &str| (name != "bad").then(|| SONG.to_vec());
    let (mut player, mut remote, mut mixer) = play(1);
    let mut songs = 0;
    let mut silent = true;
    let mut duck = [0; 2];
    for step in 0..1200 {
        player.step(1.0 / 60.0, &mut remote, &read);
        let out = hear(&mut mixer, 800);
        let loud = peak(&out, 0) > 100;
        songs += usize::from(loud && silent);
        silent = !loud;
        let half = usize::from(step >= 600);
        duck[half] = duck[half].max(peak(&out, 0));
        if step >= 600 && step % 100 == 0 {
            player.duck(&mut remote);
        }
    }
    // Each song and its silence are 1.7 s of the 20.
    assert_eq!(songs, 12);
    assert_eq!(remote.gaps(), 0);
    // 0.5 at the volume of the music.
    assert!((6400..6700).contains(&duck[0]), "{duck:?}");
    assert!(duck[1] < duck[0]);

    // Without a song that can be read it stays silent, and asks only once.
    let (mut player, mut remote, mut mixer) = play(1);
    let asked = std::cell::Cell::new(0);
    for _ in 0..10 {
        player.step(1.0 / 60.0, &mut remote, &|_| {
            asked.set(asked.get() + 1);
            None
        });
        assert_eq!(peak(&hear(&mut mixer, 800), 0), 0);
    }
    assert_eq!(asked.get(), 4);
}

#[test]
fn a_ring_keeps_the_order_across_threads() {
    let (mut writer, mut reader) = ring(64);
    let thread = std::thread::spawn(move || {
        let mut next = 0;
        while next < 20_000 {
            let some: Vec<_> = (next..next + 13).map(|i| [i as f32, -(i as f32)]).collect();
            next += writer.write(&some);
            std::thread::yield_now();
        }
    });
    let mut next = 0;
    while next < 20_000 {
        let mut some = [[0.0; 2]; 17];
        let count = reader.read(&mut some);
        for frame in &some[..count] {
            assert_eq!(*frame, [next as f32, -(next as f32)]);
            next += 1;
        }
        std::thread::yield_now();
    }
    // The writer may still wait for room.
    while !thread.is_finished() {
        reader.read(&mut [[0.0; 2]; 64]);
    }
    thread.join().unwrap();
}
