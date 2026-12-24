// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Sound cues: names, sound sets and requests to play them.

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

static NAMES: [&str; CUE_COUNT] = [
    "focus",
    "select",
    "back",
    "tab",
    "open",
    "modal_open",
    "modal_close",
    "toggle",
    "slider",
    "error",
    "notify",
    "launch",
    "favorite_on",
    "favorite_off",
    "saved",
    "welcome",
    "resume",
    "tick",
    "type",
    "place",
    "mark",
    "erase",
    "rotate",
    "slide",
    "flip",
    "pickup",
    "drop",
    "connect",
    "reveal",
    "cascade",
    "merge",
    "spawn",
    "invalid",
    "undo",
    "redo",
    "new_game",
    "restart",
    "solve",
    "complete",
    "new_record",
    "explode",
    "game_over",
];

pub fn cue_name(cue: Cue) -> &'static str {
    NAMES[cue as usize]
}

pub fn sound_set_name(set: SoundSet) -> &'static str {
    match set {
        SoundSet::Paper => "paper",
        SoundSet::Glass => "glass",
        SoundSet::Count => "",
    }
}
