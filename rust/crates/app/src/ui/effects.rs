// SPDX-License-Identifier: GPL-3.0-or-later
//! What an interface does beside its picture: sounds, music, vibration, the
//! controller's light, and the saved settings.
use crate::{Context, Platform};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use kit::{
    audio::{
        bank::SoundBank,
        cues::{Cue, SoundSet, sound_set_name},
        mixer::{Bus, Remote, mixer},
        music::MusicPlayer,
        ring::ring,
    },
    core::settings::{Settings, decode_settings, encode_settings},
    gfx::draw_list::Color,
    ui::feedback::Feedback,
};

const FOLDER: &str = "assets/hui/audio";
const SETTINGS: &str = "ui-settings.bin";
/// Seconds from the last change of the settings until they are saved.
const SAVE_DELAY: f32 = 1.0;
/// Frames of music that can wait for the audio thread, about 1.4 s.
const MUSIC: usize = 1 << 16;

/// The interface's side of the mixer.
struct Sound {
    bank: SoundBank,
    remote: Remote,
    music: MusicPlayer,
    /// The volumes in the settings: music, effects and interface.
    volumes: [i32; 3],
    /// Whether the music came too late once.
    late: bool,
}

fn song(platform: &dyn Platform, name: &str) -> Option<Vec<u8>> {
    platform.read(&format!("{FOLDER}/{name}"))
}

impl Sound {
    /// Loads the sounds and starts them, if the system can play any.
    fn new(platform: &dyn Platform, music: bool) -> Option<Self> {
        let mut bank = SoundBank::default();
        let mut songs = Vec::new();
        // A folder cannot be listed everywhere, so a file has the names.
        let index = platform.read(&format!("{FOLDER}/index.txt"));
        let index = String::from_utf8(index.unwrap_or_default()).unwrap_or_default();
        for path in index.lines() {
            if path.starts_with("music/") {
                if music {
                    songs.push(path.into());
                }
                continue;
            }
            let named = |set: &SoundSet| {
                let rest = path
                    .strip_prefix("sfx/")?
                    .strip_prefix(sound_set_name(*set))?;
                rest.strip_prefix('/')
            };
            let sets = [SoundSet::Paper, SoundSet::Glass];
            let found = sets.iter().find_map(|set| Some((*set, named(set)?)));
            let added = match (found, platform.read(&format!("{FOLDER}/{path}"))) {
                (Some((set, name)), Some(file)) => bank.add(set, name, &file),
                _ => Err("no such file or sound set"),
            };
            if let Err(reason) = added {
                platform.log(format_args!("sound {path}: {reason}"));
            }
        }
        let clips = bank.take_clips();
        platform.log(format_args!(
            "{} sounds, {} songs",
            clips.len(),
            songs.len()
        ));
        let (writer, reader) = ring(MUSIC);
        let (mut remote, mut mixer) = mixer(clips, Some(reader));
        let mut music = MusicPlayer::new(songs, platform.now(), writer, &mut remote);
        // The first song opens now, while nothing moves.
        music.step(0.0, &mut remote, &|name| song(platform, name));
        platform
            .play(Box::new(move |out| mixer.render(out)))
            .then_some(Self {
                bank,
                remote,
                music,
                volumes: [-1; 3],
                late: false,
            })
    }

    fn step(&mut self, platform: &dyn Platform, settings: &Settings, seconds: f32) {
        let volumes = [
            settings.music_volume,
            settings.sfx_volume,
            settings.ui_volume,
        ];
        if self.volumes != volumes {
            self.volumes = volumes;
            for (bus, volume) in [Bus::Music, Bus::Sfx, Bus::Ui].into_iter().zip(volumes) {
                self.remote.set_bus_gain(bus, Settings::gain(volume));
            }
        }
        self.music
            .step(seconds, &mut self.remote, &|name| song(platform, name));
        if !self.late && self.remote.gaps() > 0 {
            self.late = true;
            platform.log(format_args!("the music came too late"));
        }
    }

    fn play(&mut self, feedback: &Feedback, set: SoundSet) {
        for event in &feedback.cues {
            let set = match event.set {
                SoundSet::Count => set,
                own => own,
            };
            self.bank.play(&mut self.remote, set, event);
            if matches!(event.cue, Cue::Complete | Cue::Welcome) {
                self.music.duck(&mut self.remote);
            }
        }
    }
}

/// Settings in a file.
struct Store {
    saved: [u8; 12],
    /// The settings in the last step, and how long they are the same.
    last: [u8; 12],
    calm: f32,
}

/// Everything beside the picture. Test runs have none of it.
#[derive(Default)]
pub struct Effects {
    live: bool,
    sound: Option<Sound>,
    store: Option<Store>,
    /// Seconds until the vibration ends.
    rumble: f32,
    light: Option<[u8; 3]>,
}

impl Effects {
    pub fn new(context: &Context<'_>, music: bool) -> Self {
        let sound = context.live.then(|| Sound::new(context.platform, music));
        Self {
            live: context.live,
            sound: sound.flatten(),
            ..Self::default()
        }
    }

    /// Reads the saved settings, and saves their changes from here on.
    pub fn open_settings(&mut self, platform: &dyn Platform) -> Settings {
        let file = platform.read(SETTINGS);
        let settings = file.as_deref().and_then(decode_settings);
        if file.is_some() && settings.is_none() {
            platform.log(format_args!("{SETTINGS} is damaged"));
        }
        let settings = settings.unwrap_or_default();
        let saved = encode_settings(&settings);
        self.store = Some(Store {
            saved,
            last: saved,
            calm: 0.0,
        });
        settings
    }

    /// Sounds that play now.
    pub fn voices(&self) -> usize {
        self.sound.as_ref().map_or(0, |sound| sound.remote.voices())
    }

    /// Does what the last step asked for. `accent` is the color for the
    /// controller's light, and `leaving` tells that no other step follows.
    pub fn step(
        &mut self,
        platform: &dyn Platform,
        settings: &Settings,
        feedback: &Feedback,
        (set, accent): (SoundSet, Option<Color>),
        (seconds, leaving): (f32, bool),
    ) {
        if !self.live {
            return;
        }
        if let Some(sound) = &mut self.sound {
            sound.step(platform, settings, seconds);
            sound.play(feedback, set);
        }

        if self.rumble > 0.0 {
            self.rumble -= seconds;
            if self.rumble <= 0.0 {
                platform.vibrate([0; 2]);
            }
        }
        let strength = feedback.rumble_strength.min(1.0);
        if settings.haptics && strength > 0.0 && feedback.rumble_seconds > 0.0 {
            // The large motor joins in for the strong ones.
            let motors = [((strength - 0.6) * 2.5).max(0.0), strength];
            platform.vibrate(motors.map(|motor| (motor * 255.0) as u8));
            self.rumble = feedback.rumble_seconds;
        }

        let light = accent
            .filter(|_| settings.light_bar)
            .map(|c| [c.r, c.g, c.b].map(|part| (part.clamp(0.0, 1.0) * 255.0) as u8));
        if self.light != light {
            self.light = light;
            platform.light(light);
        }

        if let Some(store) = &mut self.store {
            let now = encode_settings(settings);
            store.calm = if store.last == now {
                store.calm + seconds
            } else {
                0.0
            };
            store.last = now;
            if store.saved != now && (leaving || store.calm >= SAVE_DELAY) {
                store.saved = now;
                if !platform.write(SETTINGS, &now) {
                    platform.log(format_args!("cannot write {SETTINGS}"));
                }
            }
        }
    }
}
