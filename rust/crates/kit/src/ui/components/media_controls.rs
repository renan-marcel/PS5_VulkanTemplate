// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: MediaControls, the transport of an audio or video player.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::overlay::draw_overlay_panel;
use crate::ui::components::progress::{LabelPlacement, ProgressBar, ProgressMode};
use crate::ui::feedback::Feedback;
use crate::ui::motion::Pulse;
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::f32::consts::{FRAC_PI_2, PI};

/// What the player asked for in the last handle().
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MediaCommand {
    #[default]
    None,
    /// activated: start playing, then set_playing(true)
    Play,
    /// activated
    Pause,
    /// activated: the previous track or chapter
    Previous,
    /// activated
    Next,
    /// activated: seek_position() is style.skip_seconds earlier
    Rewind,
    /// activated
    Forward,
    /// changed: the scrubber moved to seek_position()
    Seek,
    /// changed: read shuffle()
    Shuffle,
    /// changed: read repeat()
    Repeat,
    /// changed: read volume()
    Volume,
    /// changed: read muted()
    Mute,
}

impl MediaCommand {
    /// Every value, in order.
    pub const ALL: [Self; 12] = [
        Self::None,
        Self::Play,
        Self::Pause,
        Self::Previous,
        Self::Next,
        Self::Rewind,
        Self::Forward,
        Self::Seek,
        Self::Shuffle,
        Self::Repeat,
        Self::Volume,
        Self::Mute,
    ];
}

/// The things the focus can be on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MediaControl {
    #[default]
    Shuffle,
    Previous,
    Rewind,
    Play,
    Forward,
    Next,
    Repeat,
    Volume,
    Scrubber,
}

impl MediaControl {
    /// Every value, in order.
    pub const ALL: [Self; 9] = [
        Self::Shuffle,
        Self::Previous,
        Self::Rewind,
        Self::Play,
        Self::Forward,
        Self::Next,
        Self::Repeat,
        Self::Volume,
        Self::Scrubber,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MediaLayout {
    /// artwork, title and artist, the scrubber with both times, the buttons
    #[default]
    Full,
    /// one row of buttons and text under a scrubber line: a video overlay
    Compact,
}

impl MediaLayout {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Full, Self::Compact];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MediaButtons {
    /// the theme's buttons: play is the primary one
    #[default]
    Surface,
    /// icons only
    Ghost,
}

impl MediaButtons {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Surface, Self::Ghost];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MediaRepeat {
    #[default]
    Off,
    All,
    One,
}

impl MediaRepeat {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Off, Self::All, Self::One];
}

#[derive(Clone, Default)]
pub struct MediaChapter {
    /// seconds from the start
    pub time: f32,
    pub title: String,
}

#[derive(Clone, Copy)]
pub struct MediaControlsStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub layout: MediaLayout,
    pub buttons: MediaButtons,
    /// between the bounds and the content
    pub padding: f32,
    /// every button but play
    pub button_size: f32,
    /// the play button
    pub play_size: f32,
    /// between buttons
    pub button_gap: f32,
    /// the scrubber's track (framed themes add their border)
    pub track_height: f32,
    /// the scrubber's thumb at full focus
    pub thumb_size: f32,
    /// the level bar beside the volume button
    pub volume_width: f32,
    /// between the artwork and the rest (full)
    pub art_gap: f32,
    pub title_size: f32,
    pub artist_size: f32,
    /// both times and the bubble, in tabular digits
    pub time_size: f32,
    /// a themed panel behind the controls
    pub panel: bool,
    /// full: the artwork square (the `art` slot draws into it)
    pub show_art: bool,
    pub show_shuffle: bool,
    pub show_repeat: bool,
    /// rewind and forward
    pub show_skip: bool,
    /// previous and next
    pub show_tracks: bool,
    pub show_volume: bool,
    /// full: the right-hand time counts down ("-3:12")
    pub remaining: bool,
    /// ticks over the track at the chapters
    pub chapter_marks: bool,
    /// the time above the thumb while scrubbing
    pub bubble: bool,
    /// rewind and forward
    pub skip_seconds: f32,
    /// one press of left or right on the scrubber
    pub seek_step: f32,
    /// each repeat of a held direction seeks this much further
    pub seek_growth: f32,
    /// ... up to this many seconds a step
    pub seek_max: f32,
    /// one press while the volume is being set
    pub volume_step: f32,
    /// seconds without input before it hides; 0 never hides
    pub auto_hide: f32,
    /// hide while paused as well
    pub hide_paused: bool,
    /// up: from the scrubber; down, left and right: from the button row. Hand
    /// the focus on instead of refusing.
    pub exits: EdgeExits,
}

impl Default for MediaControlsStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            layout: MediaLayout::Full,
            buttons: MediaButtons::Surface,
            padding: 22.0,
            button_size: 56.0,
            play_size: 68.0,
            button_gap: 12.0,
            track_height: 8.0,
            thumb_size: 24.0,
            volume_width: 110.0,
            art_gap: 24.0,
            title_size: 28.0,
            artist_size: 21.0,
            time_size: 21.0,
            panel: true,
            show_art: true,
            show_shuffle: true,
            show_repeat: true,
            show_skip: true,
            show_tracks: true,
            show_volume: true,
            remaining: true,
            chapter_marks: true,
            bubble: true,
            skip_seconds: 10.0,
            seek_step: 5.0,
            seek_growth: 1.3,
            seek_max: 60.0,
            volume_step: 0.05,
            auto_hide: 0.0,
            hide_paused: false,
            exits: EdgeExits::default(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct MediaControlsGeometry {
    pub inner: Rect,
    /// w == 0: none
    pub art: Rect,
    /// title and artist
    pub text: Rect,
    pub track: Rect,
    pub volume_track: Rect,
    /// w == 0: not shown
    pub button: [Rect; 8],
    /// the elapsed time starts here
    pub time_left: f32,
    /// the other one ends here (full)
    pub time_right: f32,
    pub time_baseline: f32,
    pub row_cy: f32,
}

impl MediaControlsGeometry {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        inner: Rect::DEFAULT,
        art: Rect::DEFAULT,
        text: Rect::DEFAULT,
        track: Rect::DEFAULT,
        volume_track: Rect::DEFAULT,
        button: [Rect::DEFAULT; 8],
        time_left: 0.0,
        time_right: 0.0,
        time_baseline: 0.0,
        row_cy: 0.0,
    };
}

/// The controls of a player. It owns what is on screen (the focus, the thumb,
/// the toggles, the volume) and nothing of the playback: it reports what the
/// player asked for and the screen feeds it the clock.
///
///   ui::MediaControls controls;
///   controls.style.theme = theme;
///   controls.title = "Lantern Pass";
///   controls.artist = "Ninefold";
///   controls.set_duration(234.0f);
///   controls.set_bounds({776, 700, 1048, 236});
///   ...
///   const ui::Event event = controls.handle(input, feedback);
///   if (event != ui::Event::none)
///       switch (controls.command())
///       {
///       case ui::MediaCommand::play:  player.play();  break;
///       case ui::MediaCommand::pause: player.pause(); break;
///       case ui::MediaCommand::seek:
///       case ui::MediaCommand::rewind:
///       case ui::MediaCommand::forward: player.seek(controls.seek_position()); break;
///       default: break;
///       }
///   controls.set_playing(player.playing());
///   controls.set_position(player.position());
///   controls.update(dt);
///   controls.draw(canvas);
#[derive(Clone)]
pub struct MediaControls {
    pub style: MediaControlsStyle,
    pub title: String,
    pub artist: String,
    /// draws the artwork; without it a placeholder is drawn
    pub art: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32)>>,
    bounds: Rect,
    active: bool,
    focus: MediaControl,
    /// where down from the scrubber returns to
    row_focus: MediaControl,
    pressed: MediaControl,
    command: MediaCommand,
    exit: Direction,
    adjusting: bool,
    duration: f32,
    position: f32,
    buffered: f32,
    seek_position: f32,
    playing: bool,
    shuffle: bool,
    repeat: MediaRepeat,
    volume: f32,
    muted: bool,
    chapters: Vec<MediaChapter>,
    /// repeats of a held seek, for the acceleration
    streak: i32,
    /// seconds the bubble stays after a seek
    linger: f32,
    /// seconds since the last input, for auto-hide
    idle: f32,
    ring: Highlight,
    ring_set: bool,
    /// the thumb, 0..1, chasing the clock
    shown: Spring,
    /// 0 play icon .. 1 pause icon
    morph: Spring,
    /// the track thickens, the thumb grows
    scrub_focus: Spring,
    bubble: Spring,
    /// the volume bar
    level: Spring,
    /// the volume bar's thumb appears
    adjust: Spring,
    shuffle_on: Spring,
    repeat_on: Spring,
    visible: Spring,
    active_amount: Spring,
    press: Pulse,
}

impl Default for MediaControls {
    fn default() -> Self {
        Self {
            style: MediaControlsStyle::default(),
            title: String::new(),
            artist: String::new(),
            art: None,
            bounds: Rect::new(0.0, 0.0, 960.0, 236.0),
            active: true,
            focus: MediaControl::Play,
            row_focus: MediaControl::Play,
            pressed: MediaControl::Play,
            command: MediaCommand::None,
            exit: Direction::None,
            adjusting: false,
            duration: 0.0,
            position: 0.0,
            buffered: 0.0,
            seek_position: 0.0,
            playing: false,
            shuffle: false,
            repeat: MediaRepeat::Off,
            volume: 0.7,
            muted: false,
            chapters: Vec::new(),
            streak: 0,
            linger: 0.0,
            idle: 0.0,
            ring: Highlight::default(),
            ring_set: false,
            shown: Spring::default(),
            morph: Spring::default(),
            scrub_focus: Spring::default(),
            bubble: Spring::default(),
            level: Spring {
                value: 0.7,
                velocity: 0.0,
                target: 0.7,
            },
            adjust: Spring::default(),
            shuffle_on: Spring::default(),
            repeat_on: Spring::default(),
            visible: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            press: Pulse::default(),
        }
    }
}

impl MediaControls {
    const BUTTONS: i32 = 8;

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.ring_set = false; // the ring is placed afresh, not flown in from the old layout
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The height the layout needs with the current style.
    pub fn preferred_height(&self) -> f32 {
        let row = self.style.button_size.max(self.style.play_size);
        if self.style.layout == MediaLayout::Compact {
            return self.style.padding * 1.2 + self.style.thumb_size + 6.0 + row;
        }
        2.0 * self.style.padding
            + self.style.title_size * 1.2
            + self.style.artist_size * 1.35
            + 18.0
            + self.style.thumb_size.max(self.style.time_size * 1.3)
            + 18.0
            + row
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn set_duration(&mut self, seconds: f32) {
        self.duration = seconds.max(0.0);
        self.position = self.position.min(self.duration);
        self.buffered = self.buffered.min(self.duration);
    }

    /// snap skips the thumb's glide (a new track).
    pub fn set_position(&mut self, seconds: f32, snap: bool) {
        self.position = seconds.max(0.0).min(self.duration);
        if snap {
            self.shown.snap(if self.duration > 0.0 {
                self.position / self.duration
            } else {
                0.0
            });
        }
    }

    pub fn set_buffered(&mut self, seconds: f32) {
        self.buffered = seconds.max(0.0).min(self.duration);
    }

    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
    }

    pub fn set_chapters(&mut self, chapters: Vec<MediaChapter>) {
        self.chapters = chapters;
    }

    pub fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on;
    }

    pub fn set_repeat(&mut self, mode: MediaRepeat) {
        self.repeat = mode;
    }

    pub fn set_volume(&mut self, level: f32, muted: bool) {
        self.volume = clamp01(level);
        self.muted = muted;
    }

    pub fn duration(&self) -> f32 {
        self.duration
    }

    pub fn position(&self) -> f32 {
        self.position
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> MediaRepeat {
        self.repeat
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    /// The chapter a time falls in, or -1.
    pub fn chapter_at(&self, seconds: f32) -> i32 {
        let mut found: i32 = -1;
        for i in 0..self.chapters.len() {
            if self.chapters[i].time <= seconds + 0.001 {
                found = i as i32;
            }
        }
        found
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        self.command = MediaCommand::None;
        if input.nav != Direction::None || input.pressed != 0 {
            // The first press on hidden controls only brings them back.
            let was_hidden = self.hidden();
            self.idle = 0.0;
            if was_hidden {
                return Event::None;
            }
        }
        if !self.shown(self.focus) {
            self.focus = MediaControl::Play;
        }
        let g = self.geometry();
        if self.adjusting {
            if input.nav == Direction::Left || input.nav == Direction::Down {
                return self.adjust_volume(-1, input, feedback);
            }
            if input.nav == Direction::Right || input.nav == Direction::Up {
                return self.adjust_volume(1, input, feedback);
            }
            if input.is_pressed(Action::Confirm) || input.is_pressed(Action::Back) {
                self.adjusting = false;
                play_cue(
                    feedback,
                    &self.style.base,
                    if input.is_pressed(Action::Back) {
                        self.style.base.sounds.cancel
                    } else {
                        self.style.base.sounds.activate
                    },
                    g.volume_track.cx(),
                    1.0,
                    1.0,
                );
            }
            return Event::None;
        }
        let x = self.focus_rect(&g).cx();
        if self.focus == MediaControl::Scrubber {
            if input.nav == Direction::Left || input.nav == Direction::Right {
                return self.seek(
                    if input.nav == Direction::Right { 1 } else { -1 },
                    input,
                    feedback,
                );
            }
            if input.nav == Direction::Up {
                return self.leave(Direction::Up, input, feedback, x);
            }
            if input.nav == Direction::Down {
                self.focus = if self.shown(self.row_focus) {
                    self.row_focus
                } else {
                    MediaControl::Play
                };
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.move_,
                    self.focus_rect(&g).cx(),
                    1.0,
                    1.0,
                );
                return Event::Moved;
            }
        } else if input.nav == Direction::Left || input.nav == Direction::Right {
            let mut order: [MediaControl; 8] = [MediaControl::Shuffle; 8];
            let count = self.stops(&mut order);
            let mut at: i32 = 0;
            for i in 0..count {
                if order[i as usize] == self.focus {
                    at = i;
                }
            }
            let next = at + (if input.nav == Direction::Right { 1 } else { -1 });
            if next < 0 || next >= count {
                return self.leave(input.nav, input, feedback, x);
            }
            let value = order[next as usize];
            self.row_focus = value;
            self.focus = value;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.focus_rect(&g).cx(),
                1.0,
                1.0,
            );
            return Event::Moved;
        } else if input.nav == Direction::Up {
            self.row_focus = self.focus;
            self.focus = MediaControl::Scrubber;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.thumb_rect(&g).cx(),
                1.05,
                1.0,
            );
            return Event::Moved;
        } else if input.nav == Direction::Down {
            return self.leave(Direction::Down, input, feedback, x);
        }
        if input.is_pressed(Action::Confirm) {
            return self.activate(self.focus, input, feedback);
        }
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.cancel,
                x,
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        let counting = self.style.auto_hide > 0.0
            && (self.playing || self.style.hide_paused)
            && !self.adjusting;
        self.idle = if counting { self.idle + dt } else { 0.0 };
        self.visible.target = if self.hidden() { 0.0 } else { 1.0 };
        // Leaving is unhurried; coming back is immediate.
        self.visible
            .update(dt, if self.hidden() { 7.0 } else { 18.0 });
        self.shown.target = if self.duration > 0.0 {
            clamp01(self.position / self.duration)
        } else {
            0.0
        };
        self.shown.update(dt, self.style.base.omega().max(16.0));
        self.morph.target = if self.playing { 1.0 } else { 0.0 };
        self.morph.update(dt, self.style.base.omega().max(16.0));
        let scrubbing = self.focus == MediaControl::Scrubber && self.active && !self.adjusting;
        self.scrub_focus.target = if scrubbing { 1.0 } else { 0.0 };
        self.scrub_focus.update(dt, 16.0);
        self.linger = (self.linger - dt).max(0.0);
        self.bubble.target = if self.style.bubble && (scrubbing || self.linger > 0.0) {
            1.0
        } else {
            0.0
        };
        self.bubble.update(dt, 16.0);
        self.level.target = if self.muted { 0.0 } else { self.volume };
        self.level.update(dt, 20.0);
        self.adjust.target = if self.adjusting { 1.0 } else { 0.0 };
        self.adjust.update(dt, 18.0);
        self.shuffle_on.target = if self.shuffle { 1.0 } else { 0.0 };
        self.shuffle_on.update(dt, 16.0);
        self.repeat_on.target = if self.repeat != MediaRepeat::Off {
            1.0
        } else {
            0.0
        };
        self.repeat_on.update(dt, 16.0);
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
        let target = self.focus_rect(&self.geometry());
        self.ring.target(target);
        if !self.ring_set {
            self.ring.snap(target);
        }
        self.ring_set = true;
        self.ring.update(dt, &self.style.base);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let visible = self.visibility();
        if visible <= 0.01 {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let g = self.geometry();
        let ink = if self.style.panel {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if self.style.panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        list.push_opacity(visible);
        list.push_transform(
            1.0,
            0.0,
            0.0,
            0.0,
            if self.style.base.reduced_motion {
                0.0
            } else {
                18.0 * (1.0 - visible)
            },
        );
        if self.style.panel {
            paint.panel(self.bounds);
        }
        let mut elapsed = String::new();
        let mut other = String::new();
        format_time(&mut elapsed, self.position, self.hours());
        let size = self.style.time_size;
        if self.style.layout == MediaLayout::Compact {
            // "0:42 / 3:54", then the title and the artist on the same line.
            let mut total = String::new();
            format_time(&mut total, self.duration, self.hours());
            other = format!(" / {}", total);
            let taken = draw_tabular(
                &paint,
                &elapsed,
                g.time_left,
                g.time_baseline,
                size,
                ink,
                Align::Left,
            );
            draw_tabular(
                &paint,
                &other,
                g.time_left + taken,
                g.time_baseline,
                size,
                quiet,
                Align::Left,
            );
            if g.text.w > 60.0 && !self.title.is_empty() {
                let baseline = g.row_cy + self.style.title_size * 0.35;
                let used = paint.label(
                    &fit_label(&paint, &self.title, self.style.title_size, g.text.w),
                    g.text.x,
                    baseline,
                    self.style.title_size,
                    ink,
                    Align::Left,
                );
                let room = g.text.w - used - 18.0;
                if !self.artist.is_empty() && room > 90.0 {
                    paint.body(
                        &fit_body(&paint, &self.artist, self.style.artist_size, room),
                        g.text.x + used + 18.0,
                        baseline,
                        self.style.artist_size,
                        quiet,
                        Align::Left,
                    );
                }
            }
        } else {
            if g.art.w > 0.0 {
                self.draw_art(canvas, &paint, g.art);
            }
            let first = g.text.y + self.style.title_size * 0.92;
            let name = fit_label(&paint, &self.title, self.style.title_size, g.text.w);
            let by = fit_body(&paint, &self.artist, self.style.artist_size, g.text.w);
            // Near the start of a track the time bubble comes down over these
            // words: they step back for it instead of showing through its edges.
            let mut covered: f32 = 0.0;
            let plate = self.bubble_plate(&paint, &g);
            if plate.w > 0.0 && plate.y < first + self.style.artist_size * 1.4 + 8.0 {
                let end = g.text.x
                    + paint
                        .label_width(&name, self.style.title_size)
                        .max(paint.body_width(&by, self.style.artist_size));
                covered = clamp01(self.bubble.value) * clamp01((end + 28.0 - plate.x) / 20.0);
            }
            list.push_opacity(1.0 - 0.88 * covered);
            paint.label(
                &name,
                g.text.x,
                first,
                self.style.title_size,
                ink,
                Align::Left,
            );
            paint.body(
                &by,
                g.text.x,
                first + self.style.artist_size * 1.4,
                self.style.artist_size,
                quiet,
                Align::Left,
            );
            list.pop_opacity();
            draw_tabular(
                &paint,
                &elapsed,
                g.time_left,
                g.time_baseline,
                size,
                ink,
                Align::Left,
            );
            if self.style.remaining {
                let mut left = String::new();
                format_time(
                    &mut left,
                    (self.duration - self.position).max(0.0),
                    self.hours(),
                );
                other = format!("-{}", left);
            } else {
                format_time(&mut other, self.duration, self.hours());
            }
            draw_tabular(
                &paint,
                &other,
                g.time_right,
                g.time_baseline,
                size,
                quiet,
                Align::Right,
            );
        }
        self.draw_scrubber(canvas, &paint, &g);
        for i in 0..MediaControls::BUTTONS {
            if g.button[i as usize].w > 0.0 {
                self.draw_button(
                    canvas,
                    &paint,
                    MediaControl::ALL[i as usize],
                    g.button[i as usize],
                );
            }
        }
        if self.style.show_volume {
            let mut track = g.volume_track;
            let thick = if framed(theme) {
                track.h + 2.0 * theme.border
            } else {
                track.h
            };
            track = Rect::new(track.x, track.cy() - thick * 0.5, track.w, thick);
            let mut level = ProgressBar::default();
            level.style.base.theme = *theme;
            level.style.height = thick;
            level.style.placement = LabelPlacement::None;
            level.style.percent = false;
            level.style.finish_flash = false;
            level.set_bounds(track);
            level.set_value(self.level.value, true);
            level.draw(canvas);
            let shown = clamp01(self.adjust.value);
            if shown > 0.01 {
                let half = 8.0 * shown;
                let cx = track.x + track.w * clamp01(self.level.value);
                paint.fill(
                    Rect::new(cx - half, track.cy() - half, 2.0 * half, 2.0 * half),
                    theme.radius.min(half),
                    opaque(theme.accent),
                );
            }
        }
        // One ring for the whole component. On the scrubber it locks onto the
        // thumb, so the two never drift apart while the clock moves it.
        if self.active_amount.value > 0.01 && self.ring_set {
            let lock = if self.adjusting {
                0.0
            } else {
                clamp01(self.scrub_focus.value)
            };
            let glide = self.ring.rect(canvas.time);
            let thumb = self.thumb_rect(&g);
            let r = Rect::new(
                lerp(glide.x, thumb.x, lock),
                lerp(glide.y, thumb.y, lock),
                lerp(glide.w, thumb.w, lock),
                lerp(glide.h, thumb.h, lock),
            );
            paint.focus_ring(r, paint.control_radius(r), self.active_amount.value);
        }
        self.draw_bubble(canvas, &paint, &g);
        list.pop_transform();
        list.pop_opacity();
    }

    /// What the last handle() asked for; none when it returned none, moved,
    /// refused or cancelled.
    pub fn command(&self) -> MediaCommand {
        self.command
    }

    /// Where seek, rewind and forward want the playback to be, in seconds. The
    /// component has already moved its own thumb there.
    pub fn seek_position(&self) -> f32 {
        self.seek_position
    }

    /// For a screen that binds mute to a button of its own.
    pub fn toggle_mute(&mut self, feedback: &mut Feedback) -> Event {
        self.muted = !self.muted;
        self.idle = 0.0;
        self.command = MediaCommand::Mute;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            self.geometry().volume_track.cx(),
            if self.muted { 0.94 } else { 1.06 },
            1.0,
        );
        Event::Changed
    }

    pub fn focus(&self) -> MediaControl {
        self.focus
    }

    /// Without sound. A control the style hides is replaced by play.
    pub fn set_focus(&mut self, control: MediaControl) {
        self.focus = if self.shown(control) {
            control
        } else {
            MediaControl::Play
        };
        if self.focus != MediaControl::Scrubber {
            self.row_focus = self.focus;
        }
        self.adjusting = false;
    }

    /// True while confirm on the volume button has captured left and right.
    pub fn adjusting(&self) -> bool {
        self.adjusting
    }

    /// 0 hidden .. 1 shown, eased. Dim your own chrome with it.
    pub fn visibility(&self) -> f32 {
        clamp01(self.visible.value)
    }

    pub fn hidden(&self) -> bool {
        self.style.auto_hide > 0.0 && self.idle >= self.style.auto_hide
    }

    /// Shows the controls again and restarts the countdown.
    pub fn wake(&mut self) {
        self.idle = 0.0;
    }

    /// The edge the focus asked to leave through in the last handle() (see
    /// MediaControlsStyle::exits), or Direction::none. handle() returned none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// Where a control is on screen (the scrubber: its thumb).
    pub fn control_rect(&self, control: MediaControl) -> Rect {
        let g = self.geometry();
        if control == MediaControl::Scrubber {
            return self.thumb_rect(&g);
        }
        g.button[control as i32 as usize]
    }

    fn leave(
        &mut self,
        edge: Direction,
        input: &InputFrame,
        feedback: &mut Feedback,
        x: f32,
    ) -> Event {
        if self.style.exits.allows(edge) {
            self.exit = edge;
            return Event::None;
        }
        refuse(feedback, &self.style.base, input, self.ring.refusal(), x)
    }

    fn geometry(&self) -> MediaControlsGeometry {
        let mut g = MediaControlsGeometry::default();
        let size = self.style.button_size;
        let play = self.style.play_size;
        let gap = self.style.button_gap;
        let row = size.max(play);
        let thick = self.track_thickness();
        let width_of = |control: MediaControl| -> f32 {
            if control == MediaControl::Play {
                play
            } else {
                size
            }
        };
        // Lays `count` buttons out from x, centred on cy; returns where they end.
        let place =
            |button: &mut [Rect], order: &[MediaControl], count: i32, mut x: f32, cy: f32| -> f32 {
                for i in 0..count {
                    let w = width_of(order[i as usize]);
                    button[order[i as usize] as i32 as usize] = Rect::new(x, cy - w * 0.5, w, w);
                    x += w + gap;
                }
                if count > 0 { x - gap } else { x }
            };
        let span = |order: &[MediaControl], count: i32| -> f32 {
            let mut total: f32 = 0.0;
            for i in 0..count {
                total += width_of(order[i as usize]) + (if i > 0 { gap } else { 0.0 });
            }
            total
        };
        let mut order: [MediaControl; 8] = [MediaControl::Shuffle; 8];
        let count = self.stops(&mut order);
        // The volume button always closes the row; the bar beside it is its own.
        let volume = self.style.show_volume;
        let transport = if volume { count - 1 } else { count };
        if self.style.layout == MediaLayout::Compact {
            g.inner = Rect::new(
                self.bounds.x + self.style.padding,
                self.bounds.y + self.style.padding * 0.6,
                self.bounds.w - 2.0 * self.style.padding,
                self.bounds.h - self.style.padding * 1.2,
            );
            let in_ = g.inner;
            g.track = Rect::new(
                in_.x,
                in_.y + self.style.thumb_size * 0.5 - thick * 0.5,
                in_.w,
                thick,
            );
            let top = in_.y + self.style.thumb_size + 6.0;
            g.row_cy = top + (in_.y + in_.h - top) * 0.5;
            // Transport on the left, the toggles and the volume on the right.
            let mut left: i32 = 0;
            while left < transport
                && order[left as usize] != MediaControl::Shuffle
                && order[left as usize] != MediaControl::Repeat
            {
                left += 1;
            }
            let after = place(&mut g.button, &order, left, in_.x, g.row_cy);
            let mut right = in_.x + in_.w;
            if volume {
                g.volume_track = Rect::new(
                    right - self.style.volume_width,
                    g.row_cy - 3.0,
                    self.style.volume_width,
                    6.0,
                );
                right -= self.style.volume_width + 10.0;
            }
            let tail = span(&order[left as usize..], count - left);
            place(
                &mut g.button,
                &order[left as usize..],
                count - left,
                right - tail,
                g.row_cy,
            );
            g.time_left = after + 20.0;
            g.time_baseline = g.row_cy + self.style.time_size * 0.35;
            let times = self.style.time_size * (if self.hours() { 10.6 } else { 7.6 });
            let text_x = g.time_left + times + 16.0;
            g.text = Rect::new(
                text_x,
                top,
                (right - tail - 20.0 - text_x).max(0.0),
                in_.y + in_.h - top,
            );
            g.time_right = g.time_left + times;
            return g;
        }
        g.inner = self.bounds.inset(self.style.padding);
        let in_ = g.inner;
        let mut x0 = in_.x;
        if self.style.show_art {
            let side = in_.h.min(in_.w * 0.3);
            g.art = Rect::new(in_.x, in_.y, side, side);
            x0 += side + self.style.art_gap;
        }
        let right = in_.x + in_.w;
        let width = right - x0;
        let info = self.style.title_size * 1.2 + self.style.artist_size * 1.35;
        g.text = Rect::new(x0, in_.y, width, info);
        let row_top = in_.y + in_.h - row;
        g.row_cy = row_top + row * 0.5;
        let mut limit = right;
        if volume {
            g.volume_track = Rect::new(
                right - self.style.volume_width,
                g.row_cy - 3.0,
                self.style.volume_width,
                6.0,
            );
            let bx = right - self.style.volume_width - 10.0 - size;
            g.button[MediaControl::Volume as i32 as usize] =
                Rect::new(bx, g.row_cy - size * 0.5, size, size);
            limit = bx - 16.0;
        }
        // The transport is centred on the row unless the volume is in its way.
        let group = span(&order, transport);
        let gx = x0.max((x0 + (width - group) * 0.5).min(limit - group));
        place(&mut g.button, &order, transport, gx, g.row_cy);
        let mid = (in_.y + info + row_top) * 0.5;
        let room = self.style.time_size * (if self.hours() { 5.4 } else { 3.9 });
        g.track = Rect::new(
            x0 + room,
            mid - thick * 0.5,
            (width - 2.0 * room).max(40.0),
            thick,
        );
        g.time_left = x0;
        g.time_right = right;
        g.time_baseline = mid + self.style.time_size * 0.35;
        g
    }

    fn shown(&self, control: MediaControl) -> bool {
        match control {
            MediaControl::Shuffle => {
                return self.style.show_shuffle;
            }
            MediaControl::Repeat => {
                return self.style.show_repeat;
            }
            MediaControl::Previous | MediaControl::Next => {
                return self.style.show_tracks;
            }
            MediaControl::Rewind | MediaControl::Forward => {
                return self.style.show_skip;
            }
            MediaControl::Volume => {
                return self.style.show_volume;
            }
            MediaControl::Play | MediaControl::Scrubber => {}
        }
        true
    }

    fn stops(&self, out: &mut [MediaControl]) -> i32 {
        const FULL: [MediaControl; 8] = [
            MediaControl::Shuffle,
            MediaControl::Previous,
            MediaControl::Rewind,
            MediaControl::Play,
            MediaControl::Forward,
            MediaControl::Next,
            MediaControl::Repeat,
            MediaControl::Volume,
        ];
        const COMPACT: [MediaControl; 8] = [
            MediaControl::Previous,
            MediaControl::Rewind,
            MediaControl::Play,
            MediaControl::Forward,
            MediaControl::Next,
            MediaControl::Shuffle,
            MediaControl::Repeat,
            MediaControl::Volume,
        ];
        let order = if self.style.layout == MediaLayout::Compact {
            COMPACT
        } else {
            FULL
        };
        let mut count: i32 = 0;
        for i in 0..MediaControls::BUTTONS {
            if self.shown(order[i as usize]) {
                out[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = order[i as usize];
            }
        }
        count
    }

    fn track_thickness(&self) -> f32 {
        if framed(&self.style.base.theme) {
            self.style.track_height + 2.0 * self.style.base.theme.border
        } else {
            self.style.track_height
        }
    }

    fn thumb_rect(&self, g: &MediaControlsGeometry) -> Rect {
        let size = self.style.thumb_size * (0.7 + 0.3 * self.scrub_focus.value);
        let cx = g.track.x + g.track.w * clamp01(self.shown.value);
        Rect::new(cx - size * 0.5, g.track.cy() - size * 0.5, size, size)
    }

    fn focus_rect(&self, g: &MediaControlsGeometry) -> Rect {
        if self.adjusting {
            let cx = g.volume_track.x + g.volume_track.w * clamp01(self.level.value);
            return Rect::new(cx - 9.0, g.volume_track.cy() - 9.0, 18.0, 18.0);
        }
        if self.focus == MediaControl::Scrubber {
            return self.thumb_rect(g);
        }
        g.button[self.focus as i32 as usize]
    }

    fn hours(&self) -> bool {
        self.duration >= 3600.0
    }

    fn seek(&mut self, direction: i32, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let g = self.geometry();
        if self.duration <= 0.0 {
            return refuse(
                feedback,
                &self.style.base,
                input,
                self.ring.refusal(),
                g.track.cx(),
            );
        }
        // Holding the direction covers ground: every repeat seeks further.
        self.streak = if input.nav_repeat { self.streak + 1 } else { 0 };
        let step = (self.style.seek_step
            * self.style.seek_growth.max(1.0).powf(self.streak as f32))
        .min(self.style.seek_max.max(self.style.seek_step));
        let target = (self.position + step * direction as f32)
            .max(0.0)
            .min(self.duration);
        if (target - self.position).abs() < 0.01 {
            let at = self.thumb_rect(&g).cx();
            return refuse(feedback, &self.style.base, input, self.ring.refusal(), at);
        }
        self.position = target;
        self.seek_position = target;
        self.command = MediaCommand::Seek;
        self.linger = 1.0;
        let along = target / self.duration;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.step,
            g.track.x + g.track.w * along,
            lerp(0.9, 1.2, along),
            1.0,
        );
        Event::Changed
    }

    fn activate(
        &mut self,
        mut control: MediaControl,
        input: &InputFrame,
        feedback: &mut Feedback,
    ) -> Event {
        let g = self.geometry();
        let x = if control == MediaControl::Scrubber {
            self.thumb_rect(&g).cx()
        } else {
            g.button[control as i32 as usize].cx()
        };
        // Confirm on the scrubber is play / pause: the thumb is where the eyes are.
        if control == MediaControl::Scrubber {
            control = MediaControl::Play;
        }
        self.pressed = control;
        self.press.trigger(1.0);
        match control {
            MediaControl::Play => {
                self.command = if self.playing {
                    MediaCommand::Pause
                } else {
                    MediaCommand::Play
                };
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.activate,
                    x,
                    1.0,
                    1.0,
                );
                if self.style.base.sounds.rumble > 0.0 {
                    feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
                }
                return Event::Activated;
            }
            MediaControl::Previous | MediaControl::Next => {
                self.command = if control == MediaControl::Next {
                    MediaCommand::Next
                } else {
                    MediaCommand::Previous
                };
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.page,
                    x,
                    if control == MediaControl::Next {
                        1.04
                    } else {
                        0.96
                    },
                    1.0,
                );
                return Event::Activated;
            }
            MediaControl::Rewind | MediaControl::Forward => {
                let sign = if control == MediaControl::Forward {
                    1.0
                } else {
                    -1.0
                };
                let target = (self.position + sign * self.style.skip_seconds)
                    .max(0.0)
                    .min(self.duration);
                if self.duration <= 0.0 || (target - self.position).abs() < 0.01 {
                    return refuse(feedback, &self.style.base, input, self.ring.refusal(), x);
                }
                self.position = target;
                self.seek_position = target;
                self.linger = 1.0;
                self.command = if sign > 0.0 {
                    MediaCommand::Forward
                } else {
                    MediaCommand::Rewind
                };
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.step,
                    x,
                    lerp(0.9, 1.2, target / self.duration),
                    1.0,
                );
                return Event::Activated;
            }
            MediaControl::Shuffle => {
                self.shuffle = !self.shuffle;
                self.command = MediaCommand::Shuffle;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    if self.shuffle { 1.06 } else { 0.94 },
                    1.0,
                );
                return Event::Changed;
            }
            MediaControl::Repeat => {
                self.repeat = if self.repeat == MediaRepeat::Off {
                    MediaRepeat::All
                } else if self.repeat == MediaRepeat::All {
                    MediaRepeat::One
                } else {
                    MediaRepeat::Off
                };
                self.command = MediaCommand::Repeat;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    if self.repeat == MediaRepeat::Off {
                        0.94
                    } else if self.repeat == MediaRepeat::All {
                        1.0
                    } else {
                        1.06
                    },
                    1.0,
                );
                return Event::Changed;
            }
            MediaControl::Volume => {
                self.adjusting = true;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.activate,
                    x,
                    1.0,
                    1.0,
                );
                return Event::None;
            }
            MediaControl::Scrubber => {}
        }
        Event::None
    }

    fn adjust_volume(
        &mut self,
        direction: i32,
        input: &InputFrame,
        feedback: &mut Feedback,
    ) -> Event {
        let g = self.geometry();
        let next = clamp01(self.volume + self.style.volume_step * direction as f32);
        let unmute = self.muted && direction > 0;
        if (next - self.volume).abs() < 0.0001 && !unmute {
            return refuse(
                feedback,
                &self.style.base,
                input,
                self.ring.refusal(),
                g.volume_track.cx(),
            );
        }
        self.volume = next;
        if unmute {
            self.muted = false;
        }
        self.command = MediaCommand::Volume;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.step,
            g.volume_track.cx(),
            lerp(0.85, 1.25, self.volume),
            1.0,
        );
        Event::Changed
    }

    fn draw_button(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        control: MediaControl,
        r: Rect,
    ) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let press = if self.pressed == control {
            clamp01(self.press.value)
        } else {
            0.0
        };
        let toggle = control == MediaControl::Shuffle
            || control == MediaControl::Repeat
            || control == MediaControl::Volume;
        let primary = control == MediaControl::Play;
        let surfaced = self.style.buttons == MediaButtons::Surface && !toggle;
        let round = round_theme(theme);
        let resting = if self.style.panel {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if self.style.panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let mut cx = r.cx();
        let mut cy = r.cy();
        let mut ink = opaque(resting);
        if surfaced {
            let look = Look {
                press,
                ..Look::default()
            };
            paint.button(
                r,
                "",
                if primary {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                },
                look,
            );
            if primary {
                ink = if theme.style == SurfaceStyle::Glow {
                    theme.primary
                } else {
                    theme.on_primary
                };
            } else {
                ink = theme.on_secondary;
            }
            ink = opaque(ink);
            // The icon rides on the body the way the painter's label does.
            if theme.style == SurfaceStyle::Hard {
                cx += theme.shadow_offset * press;
                cy += theme.shadow_offset * press;
            } else if theme.style == SurfaceStyle::Bevel && press > 0.5 {
                cx += 2.0;
                cy += 2.0;
            } else if theme.style == SurfaceStyle::Sketch {
                cy += 2.0 * press;
            }
        }
        let mut on: f32 = 0.0;
        if control == MediaControl::Shuffle {
            on = self.shuffle_on.value;
        } else if control == MediaControl::Repeat {
            on = self.repeat_on.value;
        } else if control == MediaControl::Volume {
            on = self.adjust.value;
        }
        if toggle {
            // On is said three ways, since colour alone is not enough: a tinted
            // plate, the accent ink and a dot under the icon.
            let accent = opaque(theme.accent);
            ink = mix(opaque(quiet), accent, clamp01(on));
            if control == MediaControl::Volume {
                ink = mix(opaque(resting), accent, clamp01(on));
            }
            if on > 0.01 {
                let plate = r.inset(4.0);
                paint.fill(
                    plate,
                    paint.control_radius(plate),
                    accent.with_alpha(0.16 * on),
                );
                if control != MediaControl::Volume {
                    let dot = 3.0 * clamp01(on);
                    if round {
                        list.circle(cx, r.y + r.h - 7.0, dot, accent);
                    } else {
                        list.rounded_rect(
                            Rect::new(cx - dot, r.y + r.h - 7.0 - dot, dot * 2.0, dot * 2.0),
                            0.0,
                            accent,
                        );
                    }
                }
            }
        }
        let k = r.w / 56.0 * (if surfaced { 1.0 } else { 1.12 });
        list.push_transform(1.0 - 0.08 * press, cx, cy, 0.0, 0.0);
        match control {
            MediaControl::Play => {
                // Play and pause trade places, each shrinking as it fades.
                let m = clamp01(self.morph.value);
                if m < 0.99 {
                    icon_triangle(
                        list,
                        cx + 2.0 * k,
                        cy,
                        24.0 * k * (0.6 + 0.4 * (1.0 - m)),
                        1.0,
                        ink.with_alpha(1.0 - m),
                    );
                }
                if m > 0.01 {
                    icon_pause(list, cx, cy, k * (0.6 + 0.4 * m), round, ink.with_alpha(m));
                }
            }
            MediaControl::Previous => {
                icon_track(list, cx, cy, k, -1.0, round, ink);
            }
            MediaControl::Next => {
                icon_track(list, cx, cy, k, 1.0, round, ink);
            }
            MediaControl::Rewind => {
                icon_skip(list, cx, cy, k, -1.0, ink);
            }
            MediaControl::Forward => {
                icon_skip(list, cx, cy, k, 1.0, ink);
            }
            MediaControl::Shuffle => {
                icon_shuffle(list, cx, cy, k, ink);
            }
            MediaControl::Repeat => {
                icon_repeat(list, cx, cy, k, self.repeat == MediaRepeat::One, ink);
            }
            MediaControl::Volume => {
                icon_volume(list, cx, cy, k, self.volume, self.muted, round, ink);
            }
            MediaControl::Scrubber => {}
        }
        list.pop_transform();
    }

    fn draw_scrubber(&self, canvas: &Canvas<'_>, paint: &Painter<'_>, g: &MediaControlsGeometry) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let quiet = if self.style.panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        // The track is the library's own buffered bar: it already knows how every
        // theme builds a well and a fill.
        let mut bar = ProgressBar::default();
        bar.style.base.theme = *theme;
        bar.style.base.reduced_motion = self.style.base.reduced_motion;
        bar.style.mode = ProgressMode::Buffered;
        bar.style.height = g.track.h;
        bar.style.placement = LabelPlacement::None;
        bar.style.percent = false;
        bar.style.finish_flash = false;
        bar.set_bounds(g.track);
        bar.set_value(self.shown.value, true);
        bar.set_buffer(
            if self.duration > 0.0 {
                self.buffered / self.duration
            } else {
                0.0
            },
            true,
        );
        bar.draw(canvas);
        if self.style.chapter_marks && self.duration > 0.0 {
            for chapter in &self.chapters {
                if chapter.time <= 0.0 || chapter.time >= self.duration {
                    continue;
                }
                let x = g.track.x + g.track.w * chapter.time / self.duration;
                list.rounded_rect(
                    Rect::new(x - 1.5, g.track.y - 8.0, 3.0, 5.0),
                    0.0,
                    quiet.with_alpha(0.8),
                );
            }
        }
        let thumb = self.thumb_rect(g);
        let corner = theme.radius.min(thumb.w * 0.5);
        match theme.style {
            SurfaceStyle::Outline | SurfaceStyle::Glow => {
                paint.fill(thumb, corner, theme.accent);
            }
            SurfaceStyle::Hard | SurfaceStyle::Pixel | SurfaceStyle::Sketch => {
                paint.fill(thumb, corner, THUMB);
                paint.stroke(thumb, corner, theme.border.min(4.0), theme.outline);
            }
            SurfaceStyle::Neumorphic | SurfaceStyle::Bevel | SurfaceStyle::Gloss => {
                paint.surface(thumb, corner, theme.surface, theme.outline, 1.0, -1.0);
            }
            _ => {
                list.shadow(
                    Rect::new(thumb.x, thumb.y + 3.0, thumb.w, thumb.h),
                    corner,
                    7.0,
                    if theme.shadow.a > 0.0 {
                        theme.shadow
                    } else {
                        quiet.with_alpha(0.4)
                    },
                );
                paint.fill(thumb, corner, THUMB);
                paint.stroke(thumb, corner, 3.0, theme.accent);
            }
        }
    }

    fn bubble_plate(&self, paint: &Painter<'_>, g: &MediaControlsGeometry) -> Rect {
        let amount = clamp01(self.bubble.value);
        if amount <= 0.01 || self.duration <= 0.0 {
            return Rect::new(0.0, 0.0, 0.0, 0.0);
        }
        let mut text = String::new();
        format_time(&mut text, self.position, self.hours());
        let size = self.style.time_size + 1.0;
        let chapter = self.chapter_at(self.position);
        let mut name: f32 = 0.0;
        if chapter >= 0 {
            name = paint
                .body_width(&self.chapters[chapter as usize].title, 20.0)
                .min(260.0);
        }
        let width = tabular_width(paint, &text, size).max(name) + 30.0;
        let height = size + 18.0 + (if name > 0.0 { 27.0 } else { 0.0 });
        let thumb = self.thumb_rect(g);
        let lo = g.inner.x + width * 0.5;
        let hi = g.inner.x + g.inner.w - width * 0.5;
        let cx = if lo < hi {
            thumb.cx().max(lo).min(hi)
        } else {
            g.inner.cx()
        };
        let rise = if self.style.base.reduced_motion {
            0.0
        } else {
            8.0 * (1.0 - amount)
        };
        Rect::new(
            cx - width * 0.5,
            thumb.y - 14.0 - height + rise,
            width,
            height,
        )
    }

    fn draw_bubble(&self, canvas: &Canvas<'_>, paint: &Painter<'_>, g: &MediaControlsGeometry) {
        let plate = self.bubble_plate(paint, g);
        if plate.w <= 0.0 {
            return;
        }
        let amount = clamp01(self.bubble.value);
        let theme = &self.style.base.theme;
        let mut text = String::new();
        format_time(&mut text, self.position, self.hours());
        let size = self.style.time_size + 1.0;
        let chapter = self.chapter_at(self.position);
        let mut name = String::new();
        if chapter >= 0 {
            name = fit_body(paint, &self.chapters[chapter as usize].title, 20.0, 260.0);
        }
        canvas.list.push_opacity(amount);
        draw_overlay_panel(canvas, theme, plate, false, 0.55, theme.radius.min(12.0));
        draw_tabular(
            paint,
            &text,
            plate.cx(),
            plate.y + 9.0 + size * 0.84,
            size,
            theme.text,
            Align::Center,
        );
        if !name.is_empty() {
            paint.body(
                &name,
                plate.cx(),
                plate.y + plate.h - 12.0,
                20.0,
                theme.text_muted,
                Align::Center,
            );
        }
        canvas.list.pop_opacity();
    }

    fn draw_art(&self, canvas: &Canvas<'_>, paint: &Painter<'_>, box_: Rect) {
        let theme = &self.style.base.theme;
        let corner = if theme.corner == Corner::Round {
            theme.radius_card.min(16.0)
        } else {
            0.0
        };
        if self.art.is_some() {
            (self.art.as_ref().unwrap())(canvas, box_, corner);
            return;
        }
        // No artwork: a note on a sunken plate.
        paint.well(box_, corner, theme.surface_high);
        let list = canvas.list;
        let s = box_.w * 0.2;
        let ink = opaque(theme.text_muted);
        let cx = box_.cx() - s * 0.4;
        let cy = box_.cy() + s * 0.2;
        list.circle(cx - s * 0.45, cy + s * 0.8, s * 0.42, ink);
        list.circle(cx + s * 1.05, cy + s * 0.5, s * 0.42, ink);
        list.line(
            cx - s * 0.12,
            cy + s * 0.8,
            cx - s * 0.12,
            cy - s * 0.9,
            s * 0.18,
            ink,
        );
        list.line(
            cx + s * 1.38,
            cy + s * 0.5,
            cx + s * 1.38,
            cy - s * 1.2,
            s * 0.18,
            ink,
        );
        list.line(
            cx - s * 0.12,
            cy - s * 0.9,
            cx + s * 1.38,
            cy - s * 1.2,
            s * 0.32,
            ink,
        );
    }
}

const QUARTER: f32 = FRAC_PI_2;
/// The white thumb every web slider has (Painter::slider draws the same one).
const THUMB: Color = Color::new(1.0, 1.0, 1.0, 1.0);
fn round_theme(theme: &Theme) -> bool {
    theme.corner == Corner::Round && theme.radius >= 2.0
}

/// Themes whose wells have a thick frame: a bar needs room inside it.
fn framed(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Pixel
}

fn opaque(c: Color) -> Color {
    Color::new(c.r, c.g, c.b, 1.0)
}

fn format_time(out: &mut String, seconds: f32, hours: bool) {
    let whole = (seconds as i32).max(0);
    if hours {
        *out = format!("{}:{:02}:{:02}", whole / 3600, whole / 60 % 60, whole % 60);
    } else {
        *out = format!("{}:{:02}", whole / 60, whole % 60);
    }
}

/// A running clock must not jitter as its digits change width, and the theme's
/// label face is rarely monospaced: every digit is set in a cell as wide as the
/// widest one, so the text keeps the theme's face and still stands still.
fn digit_cell(paint: &Painter<'_>, size: f32) -> f32 {
    let mut widest: f32 = 0.0;
    for digit in ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"] {
        widest = widest.max(paint.label_width(digit, size));
    }
    widest
}

fn tabular_width(paint: &Painter<'_>, text: &str, size: f32) -> f32 {
    let cell = digit_cell(paint, size);
    let mut width: f32 = 0.0;
    for c in text.chars() {
        width += if c.is_ascii_digit() {
            cell
        } else {
            paint.label_width(c.encode_utf8(&mut [0; 4]), size)
        };
    }
    width
}

fn draw_tabular(
    paint: &Painter<'_>,
    text: &str,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
    align: Align,
) -> f32 {
    let width = tabular_width(paint, text, size);
    let cell = digit_cell(paint, size);
    let mut at = if align == Align::Right {
        x - width
    } else if align == Align::Center {
        x - width * 0.5
    } else {
        x
    };
    for c in text.chars() {
        let mut bytes = [0; 4];
        let one: &str = c.encode_utf8(&mut bytes);
        if c.is_ascii_digit() {
            paint.label(one, at + cell * 0.5, baseline, size, color, Align::Center);
            at += cell;
        } else {
            at += paint.label(one, at, baseline, size, color, Align::Left);
        }
    }
    width
}

/// k scales an icon designed for a 56 pixel button. Triangles are single
/// shapes, so they can fade; the stroked icons are drawn in opaque ink because
/// overlapping strokes would show through each other.
fn icon_triangle(list: &DrawList, cx: f32, cy: f32, size: f32, dir: f32, c: Color) {
    list.triangle(
        Rect::new(cx - size * 0.5, cy - size * 0.5, size, size),
        c,
        0.0,
        QUARTER * dir,
    );
}

fn icon_pause(list: &DrawList, cx: f32, cy: f32, k: f32, round: bool, c: Color) {
    let corner = if round { 2.5 * k } else { 0.0 };
    list.rounded_rect(
        Rect::new(cx - 9.5 * k, cy - 11.0 * k, 7.0 * k, 22.0 * k),
        corner,
        c,
    );
    list.rounded_rect(
        Rect::new(cx + 2.5 * k, cy - 11.0 * k, 7.0 * k, 22.0 * k),
        corner,
        c,
    );
}

fn icon_track(list: &DrawList, cx: f32, cy: f32, k: f32, dir: f32, round: bool, c: Color) {
    icon_triangle(list, cx - dir * 3.0 * k, cy, 18.0 * k, dir, c);
    list.rounded_rect(
        Rect::new(
            cx + dir * 8.0 * k - 2.0 * k,
            cy - 9.0 * k,
            4.0 * k,
            18.0 * k,
        ),
        if round { 2.0 * k } else { 0.0 },
        c,
    );
}

fn icon_skip(list: &DrawList, cx: f32, cy: f32, k: f32, dir: f32, c: Color) {
    icon_triangle(list, cx - dir * 6.5 * k, cy, 15.0 * k, dir, c);
    icon_triangle(list, cx + dir * 6.5 * k, cy, 15.0 * k, dir, c);
}

fn icon_shuffle(list: &DrawList, cx: f32, cy: f32, k: f32, c: Color) {
    // Two paths that cross, each ending in an arrow head on the right.
    let t = 3.2 * k;
    for i in 0_i32..2 {
        let s = if i == 0 { 1.0 } else { -1.0 };
        let y0 = cy - 7.0 * k * s;
        let y1 = cy + 7.0 * k * s;
        list.line(cx - 13.0 * k, y0, cx - 6.0 * k, y0, t, c);
        list.line(cx - 6.0 * k, y0, cx + 4.0 * k, y1, t, c);
        list.line(cx + 4.0 * k, y1, cx + 12.0 * k, y1, t, c);
        list.line(cx + 12.0 * k, y1, cx + 8.0 * k, y1 - 4.5 * k, t, c);
        list.line(cx + 12.0 * k, y1, cx + 8.0 * k, y1 + 4.5 * k, t, c);
    }
}

fn icon_repeat(list: &DrawList, cx: f32, cy: f32, k: f32, one: bool, c: Color) {
    // Two arcs chasing each other round a circle, each ending in an arrow
    // head laid along the tangent at its tip.
    let t = 3.2 * k;
    let radius = 11.0 * k; // to the middle of the stroke
    let barb = 5.0 * k;
    const SWEEP: f32 = 2.25;
    for i in 0_i32..2 {
        let start = -0.95 + PI * i as f32;
        list.arc(cx, cy, radius + t * 0.5, t, start, SWEEP, c, true);
        let a = start + SWEEP;
        // Angles run clockwise from 12 o'clock: n points outward, d along the arc.
        let nx = a.sin();
        let ny = -a.cos();
        let dx = a.cos();
        let dy = a.sin();
        let px = cx + nx * radius + dx * 2.0 * k;
        let py = cy + ny * radius + dy * 2.0 * k;
        list.line(px, py, px - (dx + nx) * barb, py - (dy + ny) * barb, t, c);
        list.line(px, py, px - (dx - nx) * barb, py - (dy - ny) * barb, t, c);
    }
    if one {
        // "Repeat one": a 1 in the middle of the loop.
        list.line(
            cx + 0.5 * k,
            cy - 4.5 * k,
            cx + 0.5 * k,
            cy + 5.0 * k,
            2.6 * k,
            c,
        );
        list.line(
            cx - 2.5 * k,
            cy - 2.5 * k,
            cx + 0.5 * k,
            cy - 4.5 * k,
            2.6 * k,
            c,
        );
    }
}

fn icon_volume(
    list: &DrawList,
    cx: f32,
    cy: f32,
    k: f32,
    level: f32,
    muted: bool,
    round: bool,
    c: Color,
) {
    // The speaker: a box and a cone opening to the right.
    list.rounded_rect(
        Rect::new(cx - 13.0 * k, cy - 4.5 * k, 7.0 * k, 9.0 * k),
        if round { 1.5 * k } else { 0.0 },
        c,
    );
    icon_triangle(list, cx - 6.0 * k, cy, 18.0 * k, -1.0, c);
    let t = 2.8 * k;
    if muted || level <= 0.001 {
        list.line(
            cx + 5.0 * k,
            cy - 4.5 * k,
            cx + 13.0 * k,
            cy + 4.5 * k,
            t,
            c,
        );
        list.line(
            cx + 13.0 * k,
            cy - 4.5 * k,
            cx + 5.0 * k,
            cy + 4.5 * k,
            t,
            c,
        );
        return;
    }
    // One wave for a low level, two for a high one.
    list.arc(cx + 1.0 * k, cy, 7.0 * k, t, 0.75, 1.64, c, true);
    if level > 0.5 {
        list.arc(cx + 1.0 * k, cy, 12.5 * k, t, 0.75, 1.64, c, true);
    }
}
