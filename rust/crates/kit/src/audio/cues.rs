// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Sound cues: names, sound sets and requests to play them.

use super::mixer::{
    Bus::{self, Sfx, Ui},
    Tone,
    Wave::{self, Sine, SoftSquare, Triangle},
};

/// What happened, not which file plays: screens ask for a cue and the sound
/// set of the active design decides how it sounds. A recording is found by
/// name, "assets/audio/sfx/<set>/<cue>_NN.wav" (NN numbers the variations).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cue {
    /// the highlight moved
    #[default]
    Focus,
    /// confirm
    Select,
    /// cancel, or leave a screen
    Back,
    /// switched page, tab or filter
    Tab,
    /// entered a screen or drawer
    Open,
    /// a dialog or pause menu appeared
    ModalOpen,
    /// ... and went away
    ModalClose,
    /// switch flipped
    Toggle,
    /// slider or stepper moved one step
    Slider,
    /// refused: edge of a list, invalid input
    Error,
    /// toast, achievement
    Notify,
    /// started something big
    Launch,
    /// starred
    FavoriteOn,
    /// unstarred
    FavoriteOff,
    /// settings stored
    Saved,
    /// the app, or a design, opened
    Welcome,
    /// back into the content
    Resume,
    /// fine movement: a cursor, a dial detent
    Tick,
    /// a character was entered
    Type,
    /// put something down
    Place,
    /// flagged or noted
    Mark,
    /// removed
    Erase,
    /// turned
    Rotate,
    /// moved along a track
    Slide,
    /// turned over
    Flip,
    /// grabbed
    Pickup,
    /// released
    Drop,
    /// linked two things
    Connect,
    /// uncovered
    Reveal,
    /// a chain of things resolving
    Cascade,
    /// two became one (pitch it up as values grow)
    Merge,
    /// something new appeared
    Spawn,
    /// that move is not allowed
    Invalid,
    /// stepped back
    Undo,
    /// stepped forward
    Redo,
    /// fresh start
    NewGame,
    /// reset
    Restart,
    /// long reveal
    Solve,
    /// success fanfare
    Complete,
    /// personal best
    NewRecord,
    /// failure with weight
    Explode,
    /// the end
    GameOver,
    Count,
}

impl Cue {
    /// Every value, in order.
    pub const ALL: [Self; 43] = [
        Self::Focus,
        Self::Select,
        Self::Back,
        Self::Tab,
        Self::Open,
        Self::ModalOpen,
        Self::ModalClose,
        Self::Toggle,
        Self::Slider,
        Self::Error,
        Self::Notify,
        Self::Launch,
        Self::FavoriteOn,
        Self::FavoriteOff,
        Self::Saved,
        Self::Welcome,
        Self::Resume,
        Self::Tick,
        Self::Type,
        Self::Place,
        Self::Mark,
        Self::Erase,
        Self::Rotate,
        Self::Slide,
        Self::Flip,
        Self::Pickup,
        Self::Drop,
        Self::Connect,
        Self::Reveal,
        Self::Cascade,
        Self::Merge,
        Self::Spawn,
        Self::Invalid,
        Self::Undo,
        Self::Redo,
        Self::NewGame,
        Self::Restart,
        Self::Solve,
        Self::Complete,
        Self::NewRecord,
        Self::Explode,
        Self::GameOver,
        Self::Count,
    ];
}

pub const CUE_COUNT: usize = Cue::Count as usize;
/// A family of recordings that belong together. Every design picks one; a cue
/// its set does not record falls back to the other sets, then to a tone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SoundSet {
    /// warm, wooden, tactile (ProsperoPuzzles)
    #[default]
    Paper,
    /// soft, airy, tuned chimes (ProsperoEden)
    Glass,
    Count,
}

impl SoundSet {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Paper, Self::Glass, Self::Count];
}

pub const SOUND_SET_COUNT: usize = SoundSet::Count as usize;
/// One request to play a cue. pan follows where the thing is on screen
/// (-1 left .. 1 right); pitch rises with progress, value or position.
#[derive(Clone, Copy)]
pub struct CueEvent {
    pub cue: Cue,
    pub pitch: f32,
    pub pan: f32,
    pub gain: f32,
    /// SoundSet::count plays the active design's own set; a sound board or a
    /// preview may name another one.
    pub set: SoundSet,
}

impl CueEvent {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        cue: Cue::Focus,
        pitch: 1.0,
        pan: 0.0,
        gain: 1.0,
        set: SoundSet::Count,
    };
}

impl Default for CueEvent {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// What each cue is: its name, its bus and the tone that replaces it when no set
/// records it.
struct CueInfo {
    name: &'static str,
    bus: Bus,
    wave: Wave,
    /// The frequencies at the start and at the end.
    hz: [f32; 2],
    seconds: f32,
    volume: f32,
}

const fn info(
    name: &'static str,
    bus: Bus,
    wave: Wave,
    hz: [f32; 2],
    seconds: f32,
    volume: f32,
) -> CueInfo {
    CueInfo {
        name,
        bus,
        wave,
        hz,
        seconds,
        volume,
    }
}

static CUES: [CueInfo; CUE_COUNT] = [
    info("focus", Ui, Sine, [660.0, 700.0], 0.035, 0.25),
    info("select", Ui, Triangle, [740.0, 880.0], 0.08, 0.4),
    info("back", Ui, Triangle, [520.0, 420.0], 0.08, 0.35),
    info("tab", Ui, Sine, [560.0, 640.0], 0.06, 0.3),
    info("open", Ui, Sine, [420.0, 640.0], 0.12, 0.3),
    info("modal_open", Ui, Triangle, [440.0, 560.0], 0.12, 0.3),
    info("modal_close", Ui, Triangle, [560.0, 440.0], 0.12, 0.3),
    info("toggle", Ui, Triangle, [700.0, 700.0], 0.05, 0.3),
    info("slider", Ui, Sine, [900.0, 900.0], 0.03, 0.2),
    info("error", Ui, SoftSquare, [200.0, 160.0], 0.14, 0.3),
    info("notify", Ui, Sine, [660.0, 990.0], 0.3, 0.35),
    info("launch", Ui, Sine, [300.0, 900.0], 0.35, 0.35),
    info("favorite_on", Ui, Sine, [880.0, 1320.0], 0.22, 0.35),
    info("favorite_off", Ui, Sine, [660.0, 440.0], 0.12, 0.3),
    info("saved", Ui, Sine, [700.0, 1050.0], 0.2, 0.3),
    info("welcome", Ui, Sine, [440.0, 880.0], 0.5, 0.3),
    info("resume", Ui, Sine, [500.0, 750.0], 0.2, 0.3),
    info("tick", Sfx, Sine, [360.0, 380.0], 0.03, 0.18),
    info("type", Sfx, Triangle, [640.0, 660.0], 0.06, 0.35),
    info("place", Sfx, Triangle, [590.0, 620.0], 0.07, 0.4),
    info("mark", Sfx, Triangle, [420.0, 400.0], 0.07, 0.35),
    info("erase", Sfx, Sine, [500.0, 300.0], 0.07, 0.3),
    info("rotate", Sfx, Triangle, [330.0, 400.0], 0.09, 0.35),
    info("slide", Sfx, Triangle, [360.0, 300.0], 0.08, 0.35),
    info("flip", Sfx, Sine, [520.0, 780.0], 0.07, 0.35),
    info("pickup", Sfx, Sine, [480.0, 620.0], 0.06, 0.3),
    info("drop", Sfx, Sine, [620.0, 440.0], 0.07, 0.3),
    info("connect", Sfx, Sine, [660.0, 990.0], 0.16, 0.35),
    info("reveal", Sfx, Triangle, [700.0, 760.0], 0.05, 0.3),
    info("cascade", Sfx, Sine, [500.0, 1100.0], 0.3, 0.35),
    info("merge", Sfx, Triangle, [460.0, 520.0], 0.115, 0.45),
    info("spawn", Sfx, Sine, [900.0, 1000.0], 0.06, 0.25),
    info("invalid", Sfx, SoftSquare, [220.0, 200.0], 0.12, 0.3),
    info("undo", Sfx, Sine, [300.0, 260.0], 0.08, 0.3),
    info("redo", Sfx, Sine, [260.0, 300.0], 0.08, 0.3),
    info("new_game", Sfx, Sine, [440.0, 880.0], 0.3, 0.35),
    info("restart", Sfx, Sine, [600.0, 400.0], 0.25, 0.3),
    info("solve", Sfx, Sine, [523.0, 1046.0], 0.6, 0.3),
    info("complete", Sfx, Triangle, [523.0, 1046.0], 0.9, 0.45),
    info("new_record", Sfx, Sine, [784.0, 1568.0], 0.7, 0.4),
    info("explode", Sfx, SoftSquare, [120.0, 40.0], 0.9, 0.5),
    info("game_over", Sfx, Triangle, [300.0, 150.0], 0.8, 0.4),
];

impl Cue {
    /// The cue with this name.
    pub fn named(name: &str) -> Option<Self> {
        let at = CUES.iter().position(|info| info.name == name)?;
        Some(Self::ALL[at])
    }
}

pub fn cue_name(cue: Cue) -> &'static str {
    CUES[cue as usize].name
}

pub fn cue_bus(cue: Cue) -> Bus {
    CUES[cue as usize].bus
}

/// The volume of the tone that replaces a cue.
pub fn cue_volume(cue: Cue) -> f32 {
    CUES[cue as usize].volume
}

/// The tone that replaces a cue without a recording.
pub fn cue_tone(cue: Cue) -> Tone {
    let info = &CUES[cue as usize];
    Tone {
        wave: info.wave,
        start_hz: info.hz[0],
        end_hz: info.hz[1],
        seconds: info.seconds,
        attack: (info.seconds * 0.2).min(0.006),
        release: (info.seconds * 0.5).min(0.12),
    }
}

pub fn sound_set_name(set: SoundSet) -> &'static str {
    match set {
        SoundSet::Paper => "paper",
        SoundSet::Glass => "glass",
        SoundSet::Count => "",
    }
}
