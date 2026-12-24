// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Now Playing": a living-room music player.
//!
//! A now-playing screen: large artwork, the track, a spectrum visualizer, a
//! scrubber, a transport row and a frosted queue. It plays no audio (a design
//! has no access to the music player); it keeps its own playback clock, which
//! is all a UI reference needs. What makes it feel finished:
//!
//!   - rhythm: one pseudo-spectrum drives the visualizer bars, the breathing
//!     glow behind the artwork, the play button's halo and the tiny equalizer
//!     in the queue, so the whole screen appears to listen to the same music;
//!   - the artwork is the play state: it rests at 94 % and dims when paused and
//!     grows back on play, and on a track change the cover and the text slide
//!     through in the direction of travel, title first;
//!   - one focus ring glides between the transport buttons and locks onto the
//!     scrubber's thumb; in the queue a highlight springs between the rows;
//!   - the scrubber is a spring chasing the playback clock, so seeks glide and a
//!     track change sweeps back instead of jumping; seek ticks rise in pitch
//!     with the position and are panned to where the thumb is;
//!   - the backdrop, the bars and every accent take the palette of the current
//!     album, eased; the queue is real glass over all of it and the layout
//!     re-centres itself when the queue slides away.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, Timer, clamp01, cubic_in, lerp, quint_out, smoothstep, stagger};
use crate::demo::catalog::Item;
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::text;
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_button, draw_hints};
use crate::ui::motion::{Pulse, Scroller, SpringColor, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::f32::consts::PI;

const WHITE: Color = Color::rgb(0xffffff, 1.0);
/// icons on the white play button
const INK: Color = Color::rgb(0x0b0d16, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
/// the favourite star
const GOLD: Color = Color::rgb(0xffd166, 1.0);
const MARGIN: f32 = 96.0;
/// artwork size while playing
const ART: f32 = 520.0;
const ART_Y: f32 = 172.0;
const ART_RADIUS: f32 = 40.0;
/// the paused artwork cue
const PAUSED_SCALE: f32 = 0.94;
/// artwork to text column
const COLUMN_GAP: f32 = 84.0;
/// side margin when the queue is hidden
const WIDE_MARGIN: f32 = 218.0;
const BARS: i32 = 32;
/// the line the bars stand on
const BARS_BASE: f32 = 640.0;
const BARS_HEIGHT: f32 = 204.0;
const SCRUB_Y: f32 = 772.0;
const TRANSPORT_Y: f32 = 888.0;
const PLAY_RADIUS: f32 = 46.0;
const BUTTON_RADIUS: f32 = 32.0;
const QUEUE_X: f32 = 1404.0;
const QUEUE_Y: f32 = 96.0;
const QUEUE_W: f32 = 420.0;
const QUEUE_H: f32 = 856.0;
const QUEUE_RADIUS: f32 = 36.0;
/// from the panel's top to the first row
const QUEUE_LIST_TOP: f32 = 104.0;
const QUEUE_ROW: f32 = 66.0;
/// left / right on the scrubber
const SEEK_STEP: f32 = 5.0;
/// L2 / R2 from anywhere
const SEEK_JUMP: f32 = 15.0;
/// "previous" restarts a track after this
const RESTART_AFTER: f32 = 3.0;
/// spring omega of the large, soft moves
const SOFT: f32 = 10.0;
static TECHNIQUES: [&str; 6] = [
    "One pseudo-spectrum (sines + a beat, fast attack, slow decay) drives bars, glow and icons",
    "Artwork as play state: 94 % and dimmed when paused, slide-through on track change",
    "A focus ring that glides between round buttons and locks onto the scrubber thumb",
    "Spring-chased scrubber with pitched, panned seek ticks; hold to repeat",
    "Frosted queue (Frame::glass) that slides away while the layout re-centres",
    "Backdrop and accents eased from the current album's palette (ui::SpringColor)",
];
static TOUR: [TourStep; 21] = [
    TourStep {
        wait: 0.8,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.34,
        press: 0,
        nav: Direction::None,
        capture: "track-change",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.4,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "paused",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        capture: "scrub",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "queue",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.2,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "wide",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: 0,
        nav: Direction::None,
        ..TourStep::DEFAULT
    },
];
/// Invented track names. Every album's soundtrack is this table rotated by the
/// album's position in the catalogue, so the content is stable between runs.
#[derive(Clone, Copy, Default)]
struct Song {
    title: &'static str,
    seconds: i32,
}

static SONGS: [Song; 12] = [
    Song {
        title: "First Light",
        seconds: 214,
    },
    Song {
        title: "Open Road",
        seconds: 187,
    },
    Song {
        title: "Low Clouds",
        seconds: 242,
    },
    Song {
        title: "Paper Boats",
        seconds: 163,
    },
    Song {
        title: "Night Market",
        seconds: 228,
    },
    Song {
        title: "Slow Current",
        seconds: 271,
    },
    Song {
        title: "Far Shore",
        seconds: 196,
    },
    Song {
        title: "Homeward",
        seconds: 254,
    },
    Song {
        title: "Hidden Rooms",
        seconds: 205,
    },
    Song {
        title: "Small Hours",
        seconds: 289,
    },
    Song {
        title: "Morning Run",
        seconds: 176,
    },
    Song {
        title: "Last Lantern",
        seconds: 233,
    },
];
const SONG_COUNT: i32 = SONGS.len() as i32;
/// the playlist: one track from each of twelve albums
const QUEUE_COUNT: i32 = SONG_COUNT;
#[derive(Clone, Copy)]
struct Track {
    /// catalogue index
    album: i32,
    /// position on that album
    number: i32,
    title: &'static str,
    seconds: i32,
    /// tempo of the pretend music: sets the visualizer's beat
    bpm: f32,
}

impl Track {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        album: 0,
        number: 1,
        title: "",
        seconds: 0,
        bpm: 100.0,
    };
}

impl Default for Track {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Track `number` (0-based) of an album's soundtrack.
fn album_track(album: i32, number: i32) -> Track {
    let song = (album * 5 + number) % SONG_COUNT;
    Track {
        album,
        number: number + 1,
        title: SONGS[song as usize].title,
        seconds: SONGS[song as usize].seconds + album % 4 * 3,
        bpm: 92.0 + (song * 7 % 36) as f32,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Zone {
    #[default]
    Scrubber,
    Transport,
    Queue,
}

const SHUFFLE: i32 = 0;
const PREVIOUS: i32 = 1;
const PLAY: i32 = 2;
const NEXT: i32 = 3;
const REPEAT: i32 = 4;
const CONTROLS: i32 = 5;
static CONTROL_OFFSET: [f32; 5] = [-212.0, -114.0, 0.0, 114.0, 212.0];
fn format_time(seconds: f32) -> String {
    let whole = (seconds as i32).max(0);
    format!("{}:{:02}", whole / 60, whole % 60)
}

/// A triangle pointing left (dir -1) or right (dir 1), `size` tall. The kit's
/// triangle only points up and polygons are not anti-aliased, so this is three
/// capsule lines thick enough to close the middle: smooth edges, soft corners.
fn side_triangle(list: &DrawList, cx: f32, cy: f32, size: f32, dir: f32, color: Color) {
    let stroke = size * 0.4;
    let half = size * 0.3;
    let back = cx - dir * size * 0.22;
    let tip = cx + dir * size * 0.3;
    list.line(back, cy - half, back, cy + half, stroke, color);
    list.line(back, cy - half, tip, cy, stroke, color);
    list.line(back, cy + half, tip, cy, stroke, color);
}

/// Where the main block sits. With the queue open it keeps to the left;
/// when the queue slides away the block widens and re-centres.
#[derive(Clone, Copy, Default)]
struct PlayerLayout {
    /// left edge of the artwork, the scrubber and the header
    x: f32,
    /// width of the scrubber
    w: f32,
    /// centre of the transport row
    cx: f32,
    art: Rect,
    /// the text and the visualizer
    column_x: f32,
    column_w: f32,
}

struct Player {
    context: Context,
    tracks: [Track; QUEUE_COUNT as usize],
    favorite: [bool; QUEUE_COUNT as usize],
    total_minutes: i32,
    /// the track that is playing
    index: i32,
    /// seconds into it
    position: f32,
    playing: bool,
    shuffle: bool,
    repeat: bool,
    shuffle_state: u32,
    zone: Zone,
    button: i32,
    queue_open: bool,
    queue_row_index: i32,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running, for idle motion
    clock: f32,
    /// backdrop time; stands still with reduced motion
    drift: f32,
    /// the spectrum, smoothed
    levels: [f32; BARS as usize],
    /// peak caps
    peaks: [f32; BARS as usize],
    /// mean of the bass bars
    energy: f32,
    /// ... eased: the artwork's breath
    glow: Spring,
    /// scrubber fraction chasing the clock
    shown: Spring,
    /// 1 playing, 0 paused: artwork scale and light
    play: Spring,
    /// the play / pause icon
    morph: Spring,
    /// 1 open, 0 hidden: panel slide and layout
    queue: Spring,
    /// track change cross-fade
    swap: Timer,
    /// the track that is leaving
    previous: i32,
    /// 1 forward, -1 back
    travel: f32,
    palette: [SpringColor; 4],
    accent: SpringColor,
    body: SpringColor,
    scrub_focus: Spring,
    queue_focus: Spring,
    ring: SpringRect,
    queue_row: Spring,
    queue_scroll: Scroller,
    nudge: Pulse,
    /// -1 / 1 sideways, 0 vertical
    nudge_direction: f32,
    /// the thumb's bump on a seek
    seek: Pulse,
    /// seconds the time bubble stays after a seek
    seek_hold: f32,
    bubble: Spring,
    star: Pulse,
    volume_flash: Pulse,
    volume_hold: f32,
    press: [Pulse; 5],
    hints: Timer,
    hinted_zone: Zone,
}

impl Player {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            tracks: [Track::DEFAULT; 12],
            favorite: [false; 12],
            total_minutes: 0,
            index: 2,
            position: 47.0,
            playing: true,
            shuffle: false,
            repeat: false,
            shuffle_state: 0x51f15eed,
            zone: Zone::Transport,
            button: PLAY,
            queue_open: true,
            queue_row_index: 2,
            age: 0.0,
            clock: 0.0,
            drift: 0.0,
            levels: [0.0; 32],
            peaks: [0.0; 32],
            energy: 0.0,
            glow: Spring::default(),
            shown: Spring::default(),
            play: Spring::default(),
            morph: Spring::default(),
            queue: Spring::default(),
            swap: Timer::default(),
            previous: 0,
            travel: 1.0,
            palette: [SpringColor::DEFAULT; 4],
            accent: SpringColor::default(),
            body: SpringColor::default(),
            scrub_focus: Spring::default(),
            queue_focus: Spring::default(),
            ring: SpringRect::default(),
            queue_row: Spring::default(),
            queue_scroll: Scroller::default(),
            nudge: Pulse::default(),
            nudge_direction: 0.0,
            seek: Pulse::default(),
            seek_hold: 0.0,
            bubble: Spring::default(),
            star: Pulse::default(),
            volume_flash: Pulse::default(),
            volume_hold: 0.0,
            press: [Pulse::DEFAULT; 5],
            hints: Timer::default(),
            hinted_zone: Zone::Transport,
        };
        // The playlist takes one track from every other album, so each track
        // change brings a new cover and a new palette.
        let albums = context.catalog.size() as i32;
        let mut total: i32 = 0;
        for i in 0..QUEUE_COUNT {
            let album = (i * 2 + 1) % albums.max(1);
            let number = ((i - album * 5) % SONG_COUNT + SONG_COUNT) % SONG_COUNT;
            this.tracks[i as usize] = album_track(album, number);
            total += this.tracks[i as usize].seconds;
        }
        this.total_minutes = (total + 30) / 60;
        this.favorite.fill(false);
        this.favorite[4] = true;
        this.previous = this.index;
        this.apply_palette(true);
        this.shown.snap(this.position / this.duration());
        this.play.snap(1.0);
        this.morph.snap(1.0);
        this.queue.snap(1.0);
        this.queue_row.snap(this.index as f32);
        let ring = this.ring_target();
        this.ring.snap(ring);
        this
    }

    fn layout(&self) -> PlayerLayout {
        let q = self.queue.value;
        let mut l = PlayerLayout::default();
        l.x = lerp(WIDE_MARGIN, MARGIN, q);
        l.w = lerp(
            VIRTUAL_WIDTH - 2.0 * WIDE_MARGIN,
            QUEUE_X - 64.0 - MARGIN,
            q,
        );
        l.cx = l.x + l.w * 0.5;
        l.art = Rect::new(l.x, ART_Y, ART, ART);
        l.column_x = l.x + ART + COLUMN_GAP;
        l.column_w = l.w - ART - COLUMN_GAP;
        l
    }

    fn track(&self, index: i32) -> Track {
        self.tracks[index as usize]
    }

    fn album(&self, index: i32) -> &Item {
        self.context.catalog.at(self.track(index).album as usize)
    }

    fn duration(&self) -> f32 {
        self.track(self.index).seconds as f32
    }

    fn appear(&self, order: i32) -> f32 {
        stagger(self.age, order, 0.07, 0.55)
    }

    /// Entrance slides are decoration: with reduced motion parts only fade in.
    fn slide(&self, in_: f32, distance: f32) -> f32 {
        if self.context.settings.get().reduced_motion {
            0.0
        } else {
            distance * (1.0 - in_)
        }
    }

    fn queue_view_height(&self) -> f32 {
        QUEUE_H - QUEUE_LIST_TOP - 20.0
    }

    fn control_x(&self, l: &PlayerLayout, control: i32) -> f32 {
        l.cx + CONTROL_OFFSET[control as usize]
    }

    fn thumb_x(&self, l: &PlayerLayout) -> f32 {
        l.x + clamp01(self.shown.value) * l.w
    }

    /// The focus ring's target, as a circle: x and y hold the centre (x relative
    /// to the row's centre, so the ring rides along when the layout re-centres)
    /// and w the diameter.
    fn ring_target(&self) -> Rect {
        if self.zone == Zone::Scrubber {
            let l = self.layout();
            return Rect::new(
                (self.position / self.duration() - 0.5) * l.w,
                SCRUB_Y,
                52.0,
                52.0,
            );
        }
        let radius = (if self.button == PLAY {
            PLAY_RADIUS
        } else {
            BUTTON_RADIUS
        }) + 9.0;
        Rect::new(
            CONTROL_OFFSET[self.button as usize],
            TRANSPORT_Y,
            radius * 2.0,
            radius * 2.0,
        )
    }

    /// The backdrop and the accents come from the album that is playing.
    fn apply_palette(&mut self, snap: bool) {
        let item = *self.album(self.index);
        let targets = [
            mix(item.dark, Color::rgb(0x05060c, 1.0), 0.45),
            mix(item.dark, item.mid, 0.3),
            item.mid,
            mix(item.mid, item.accent, 0.6),
        ];
        for i in 0_i32..4 {
            if snap {
                self.palette[i as usize].snap(targets[i as usize]);
            } else {
                self.palette[i as usize].target(targets[i as usize]);
            }
        }
        if snap {
            self.accent.snap(item.accent);
            self.body.snap(item.mid);
        } else {
            self.accent.target(item.accent);
            self.body.target(item.mid);
        }
    }

    fn refuse(&mut self, feedback: &mut Feedback, direction: f32) {
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
        self.nudge.trigger(1.0);
        self.nudge_direction = direction;
    }

    fn set_zone(&mut self, zone: Zone, feedback: &mut Feedback) {
        self.zone = zone;
        let l = self.layout();
        match zone {
            Zone::Scrubber => {
                feedback.play(Cue::Focus, 1.1, pan_for_x(self.thumb_x(&l)), 1.0);
            }
            Zone::Transport => {
                feedback.play(
                    Cue::Focus,
                    1.0,
                    pan_for_x(self.control_x(&l, self.button)),
                    1.0,
                );
            }
            Zone::Queue => {
                self.queue_row_index = self.index;
                self.queue_row.snap(self.index as f32);
                feedback.play(Cue::Focus, 0.94, pan_for_x(QUEUE_X + QUEUE_W * 0.5), 1.0);
            }
        }
    }

    /// Buttons that work from every zone.
    fn update_shortcuts(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        if input.is_pressed(Action::North) {
            let i = self.index as usize;
            self.favorite[i] = !self.favorite[i];
            feedback.play(
                if self.favorite[i] {
                    Cue::FavoriteOn
                } else {
                    Cue::FavoriteOff
                },
                1.0,
                0.0,
                1.0,
            );
            if self.favorite[i] {
                self.star.trigger(1.0);
            }
        }
        if input.is_pressed(Action::West) {
            self.queue_open = !self.queue_open;
            feedback.play(
                if self.queue_open {
                    Cue::Open
                } else {
                    Cue::ModalClose
                },
                1.0,
                0.4,
                1.0,
            );
            if !self.queue_open && self.zone == Zone::Queue {
                self.zone = Zone::Transport;
            } // the focus never stays on something hidden
        }
        if input.is_pressed(Action::JumpPrev) {
            self.seek(-SEEK_JUMP, false, feedback);
        }
        if input.is_pressed(Action::JumpNext) {
            self.seek(SEEK_JUMP, false, feedback);
        }
        // The right stick steps the app's real music volume: the one thing on
        // this screen that is not simulated.
        if input.stick2_y.abs() > 0.5 {
            self.volume_hold -= dt;
            if self.volume_hold <= 0.0 {
                self.volume_hold = 0.14;
                let next = self.context.settings.get().music_volume
                    + (if input.stick2_y < 0.0 { 1 } else { -1 });
                if (0..=10).contains(&next) {
                    self.context.change(|settings| settings.music_volume = next);
                    self.context.settings_changed.set(true);
                    feedback.play(Cue::Slider, 0.8 + 0.04 * next as f32, 0.3, 1.0);
                }
                self.volume_flash.trigger(1.0);
            }
        } else {
            self.volume_hold = 0.0;
        }
    }

    fn update_transport(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        match input.nav {
            Direction::Left | Direction::Right => {
                let step = if input.nav == Direction::Right { 1 } else { -1 };
                let next = self.button + step;
                if (0..CONTROLS).contains(&next) {
                    self.button = next;
                    feedback.play(
                        Cue::Focus,
                        1.0,
                        pan_for_x(self.control_x(&self.layout(), next)),
                        1.0,
                    );
                } else if !input.nav_repeat {
                    // Past the last button lies the queue, when it is showing.
                    if step > 0 && self.queue_open {
                        self.set_zone(Zone::Queue, feedback);
                    } else {
                        self.refuse(feedback, step as f32);
                    }
                }
            }
            Direction::Up => {
                self.set_zone(Zone::Scrubber, feedback);
            }
            Direction::Down => {
                if self.queue_open {
                    self.set_zone(Zone::Queue, feedback);
                } else if !input.nav_repeat {
                    self.refuse(feedback, 0.0);
                }
            }
            Direction::None => {}
        }
        if input.is_pressed(Action::Confirm) {
            self.activate(self.button, feedback);
        }
    }

    fn update_scrubber(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        match input.nav {
            Direction::Left => {
                self.seek(-SEEK_STEP, input.nav_repeat, feedback);
            }
            Direction::Right => {
                self.seek(SEEK_STEP, input.nav_repeat, feedback);
            }
            Direction::Down => {
                self.set_zone(Zone::Transport, feedback);
            }
            Direction::Up => {
                if !input.nav_repeat {
                    self.refuse(feedback, 0.0);
                }
            }
            Direction::None => {}
        }
        if input.is_pressed(Action::Confirm) {
            self.activate(PLAY, feedback);
        }
        if input.is_pressed(Action::Back) {
            self.zone = Zone::Transport;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        }
    }

    fn update_queue(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        match input.nav {
            Direction::Up | Direction::Down => {
                let next =
                    self.queue_row_index + (if input.nav == Direction::Down { 1 } else { -1 });
                if (0..QUEUE_COUNT).contains(&next) {
                    self.queue_row_index = next;
                    // Rows lower in the list sound a little lower.
                    feedback.play(
                        Cue::Focus,
                        1.08 - 0.012 * next as f32,
                        pan_for_x(QUEUE_X + QUEUE_W * 0.5),
                        1.0,
                    );
                } else if !input.nav_repeat {
                    self.refuse(feedback, 0.0);
                }
            }
            Direction::Left => {
                self.set_zone(Zone::Transport, feedback);
            }
            Direction::Right => {
                if !input.nav_repeat {
                    self.refuse(feedback, 1.0);
                }
            }
            Direction::None => {}
        }
        if input.is_pressed(Action::Confirm) {
            // Choosing the track that is playing starts it again.
            let row = self.queue_row_index;
            if row == self.index {
                self.position = 0.0;
            } else {
                self.change_track(row, if row > self.index { 1 } else { -1 });
            }
            self.playing = true;
            feedback.play(Cue::Select, 1.0, pan_for_x(QUEUE_X + QUEUE_W * 0.5), 1.0);
        }
        if input.is_pressed(Action::Back) {
            self.zone = Zone::Transport;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        }
    }

    fn activate(&mut self, control: i32, feedback: &mut Feedback) {
        let pan = pan_for_x(self.control_x(&self.layout(), control));
        self.press[control as usize].trigger(1.0);
        match control {
            SHUFFLE => {
                self.shuffle = !self.shuffle;
                feedback.play(
                    Cue::Toggle,
                    if self.shuffle { 1.06 } else { 0.94 },
                    pan,
                    1.0,
                );
            }
            REPEAT => {
                self.repeat = !self.repeat;
                feedback.play(Cue::Toggle, if self.repeat { 1.06 } else { 0.94 }, pan, 1.0);
            }
            PLAY => {
                self.playing = !self.playing;
                if self.playing && self.position >= self.duration() - 0.01 {
                    self.position = 0.0;
                }
                feedback.play(Cue::Select, if self.playing { 1.0 } else { 0.9 }, pan, 1.0);
            }
            PREVIOUS => {
                if self.position > RESTART_AFTER {
                    self.position = 0.0;
                    feedback.play(Cue::Tab, 0.94, -0.4, 1.0);
                } else if self.index > 0 || self.repeat {
                    self.change_track((self.index + QUEUE_COUNT - 1) % QUEUE_COUNT, -1);
                    feedback.play(Cue::Tab, 0.94, -0.4, 1.0);
                } else {
                    self.refuse(feedback, -1.0);
                }
            }
            NEXT => {
                let next = self.following_track();
                if next >= 0 {
                    self.change_track(next, 1);
                    feedback.play(Cue::Tab, 1.0, 0.4, 1.0);
                } else {
                    self.refuse(feedback, 1.0);
                }
            }
            _ => {}
        }
    }

    /// The track after this one, or -1 at the end of the list without repeat.
    fn following_track(&mut self) -> i32 {
        if self.shuffle {
            // Any other track: a small generator keeps the order repeatable.
            self.shuffle_state = self.shuffle_state.wrapping_mul(1664525) + 1013904223;
            let hop = 1 + ((self.shuffle_state >> 16) % (QUEUE_COUNT - 1) as u32) as i32;
            return (self.index + hop) % QUEUE_COUNT;
        }
        if self.index + 1 < QUEUE_COUNT {
            return self.index + 1;
        }
        if self.repeat { 0 } else { -1 }
    }

    fn change_track(&mut self, index: i32, travel: i32) {
        self.previous = self.index;
        self.index = index;
        self.travel = travel as f32;
        self.position = 0.0;
        self.swap
            .start(if self.context.settings.get().reduced_motion {
                0.14
            } else {
                0.6
            });
        self.apply_palette(false);
    }

    /// The clock reached the end of the track: carry on, or stop at the end of
    /// the list. Nobody pressed anything, so no sound is played.
    fn finish_track(&mut self) {
        let next = self.following_track();
        if next >= 0 {
            self.change_track(next, 1);
        } else {
            self.position = self.duration();
            self.playing = false;
        }
    }

    fn seek(&mut self, delta: f32, repeat: bool, feedback: &mut Feedback) {
        let target = (self.position + delta).max(0.0).min(self.duration() - 0.25);
        if (target - self.position).abs() < 0.5 {
            // Already at that end of the track.
            if !repeat {
                self.refuse(feedback, if delta > 0.0 { 1.0 } else { -1.0 });
            }
            return;
        }
        self.position = target;
        let fraction = self.position / self.duration();
        let l = self.layout();
        // The tick rises as the track fills and sits where the thumb is.
        feedback.play(
            Cue::Slider,
            0.85 + 0.4 * fraction,
            pan_for_x(l.x + fraction * l.w),
            1.0,
        );
        self.seek.trigger(1.0);
        self.seek_hold = 1.1;
    }

    /// A believable spectrum without audio: every bar sums a few sines of
    /// different speeds, bass bars are taller, and a beat at the track's tempo
    /// kicks the low end (with a softer off-beat in the mids). Each bar then
    /// rises fast and falls slowly, like a real meter, and carries a peak cap
    /// that hangs for a moment before it drops.
    fn update_spectrum(&mut self, dt: f32) {
        let now = self.track(self.index);
        let t = self.position;
        let seed = self.index as f32 * 1.7;
        let beat = t * now.bpm / 60.0;
        let kick = (-5.0 * (beat - beat.floor())).exp();
        let off = beat + 0.5;
        let snare = (-7.0 * (off - off.floor())).exp();
        let mut bass: f32 = 0.0;
        for i in 0..BARS {
            let fi = i as f32;
            let u = fi / (BARS - 1) as f32;
            let mut wanted: f32 = 0.0;
            if self.playing {
                let shape = 1.0 - 0.62 * u.powf(0.7);
                let slow = 0.5 + 0.5 * (t * (1.9 + 0.31 * fi) + fi * 1.7 + seed).sin();
                let fast = 0.5 + 0.5 * (t * (5.3 + 0.17 * fi) + fi * 0.6).sin();
                let air = 0.5 + 0.5 * (t * (10.0 + 0.9 * (fi % 5.0)) + fi * 2.3 + seed).sin();
                let low = clamp01(1.0 - u * 3.2);
                let mid = (-(u - 0.45) * (u - 0.45) / 0.03).exp();
                wanted = clamp01(
                    shape * (0.12 + 0.46 * slow + 0.34 * fast * air)
                        + 0.42 * kick * low
                        + 0.22 * snare * mid,
                );
            }
            let level = &mut self.levels[i as usize];
            let rate = if wanted > *level { 30.0 } else { 7.0 }; // fast attack, slow decay
            *level += (wanted - *level) * (1.0 - (-rate * dt).exp());
            let peak = &mut self.peaks[i as usize];
            *peak = (*level).max(*peak - 0.7 * dt);
            if i < 6 {
                bass += *level;
            }
        }
        self.energy = bass / 6.0;
    }

    fn draw_header(&self, list: &DrawList, l: &PlayerLayout) {
        let fonts = &self.context.fonts;
        let in_ = self.appear(0);
        list.push_opacity(in_);
        let y = 116.0 - self.slide(in_, 12.0);
        let w = text(
            list,
            &fonts.display,
            "Soundtrack Mix",
            l.x,
            y,
            32.0,
            WHITE,
            Align::Left,
            0.0,
        );
        let words = format!("{} tracks  ·  {} min", QUEUE_COUNT, self.total_minutes);
        text(
            list,
            &fonts.regular,
            &words,
            l.x + w + 24.0,
            y,
            22.0,
            WHITE.with_alpha(0.6),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    /// One cover with its shadow, as a unit, so two of them can pass each other.
    fn draw_cover(&self, list: &DrawList, art: Rect, index: i32, alpha: f32, dx: f32, live: f32) {
        if alpha <= 0.01 {
            return;
        }
        let r = Rect::new(art.x + dx, art.y, art.w, art.h);
        list.push_opacity(alpha);
        list.shadow(
            Rect::new(r.x, r.y + 28.0, r.w, r.h),
            ART_RADIUS,
            50.0,
            Color::rgb(0x000000, 0.5),
        );
        // Paused artwork also loses a little light.
        let tint = mix(Color::rgb(0xb9bcc8, 1.0), WHITE, live);
        list.image(self.album(index).cover, r, CANVAS_UV, tint, ART_RADIUS);
        list.bordered_rect(r, ART_RADIUS, CLEAR, 2.0, WHITE.with_alpha(0.16));
        list.pop_opacity();
    }

    fn draw_artwork(&self, list: &DrawList, l: &PlayerLayout) {
        let reduced = self.context.settings.get().reduced_motion;
        let in_ = self.appear(1);
        let live = self.play.value;
        let pulse = self.glow.value;
        let mut art = l.art;
        art.x -= self.slide(in_, 36.0);
        // Paused: 94 %. Playing: full size, plus a breath of the bass.
        let scale = lerp(PAUSED_SCALE, 1.0, live) + (if reduced { 0.0 } else { 0.008 * pulse });
        list.push_opacity(in_);
        list.push_transform(scale, art.cx(), art.cy(), 0.0, 0.0);
        // The glow is the album's accent, spilling further on every beat and
        // sinking back when the music stops.
        let lit = (0.14 + 0.36 * pulse) * (0.3 + 0.7 * live);
        list.glow(
            art.inset(-4.0),
            ART_RADIUS + 4.0,
            90.0 + 60.0 * pulse,
            mix(self.accent.value(1.0), self.body.value(1.0), 0.25).with_alpha(lit),
        );
        if self.swap.running {
            // The old cover leaves in the direction of travel, the new one
            // follows it in from the other side.
            let t = self.swap.progress();
            let leave = clamp01(t * 2.3);
            let arrive = clamp01((t - 0.2) / 0.8);
            let distance = if reduced { 0.0 } else { 150.0 };
            self.draw_cover(
                list,
                art,
                self.previous,
                1.0 - smoothstep(leave),
                -self.travel * distance * cubic_in(leave),
                live,
            );
            self.draw_cover(
                list,
                art,
                self.index,
                smoothstep(arrive * 1.6),
                self.travel * distance * (1.0 - quint_out(arrive)),
                live,
            );
        } else {
            self.draw_cover(list, art, self.index, 1.0, 0.0, live);
        }
        list.pop_transform();
        list.pop_opacity();
    }

    /// The track's title, artist and album, at an opacity and an offset so two
    /// tracks can cross-fade.
    fn draw_track_text(&self, list: &DrawList, l: &PlayerLayout, index: i32, alpha: f32, dx: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let tr = self.track(index);
        let item = self.album(index);
        let x = l.column_x + dx;
        list.push_opacity(alpha);
        // A long title first drops a size, then takes an ellipsis.
        let size = if fonts.display.measure(tr.title, 76.0, 0.0) <= l.column_w {
            76.0
        } else {
            60.0
        };
        text(
            list,
            &fonts.display,
            &fonts.display.font.fit(tr.title, size, l.column_w, 0.0),
            x - 3.0,
            306.0,
            size,
            WHITE,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.semibold,
            &fonts.semibold.font.fit(item.studio, 30.0, l.column_w, 0.0),
            x,
            356.0,
            30.0,
            WHITE.with_alpha(0.92),
            Align::Left,
            0.0,
        );
        let words = format!(
            "{} – Original Soundtrack  ·  Track {}",
            item.title, tr.number
        );
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(&words, 24.0, l.column_w, 0.0),
            x,
            396.0,
            24.0,
            WHITE.with_alpha(0.62),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    fn draw_info(&self, list: &DrawList, l: &PlayerLayout) {
        let fonts = &self.context.fonts;
        let in_ = self.appear(2);
        let live = self.play.value;
        let accent = mix(self.accent.value(1.0), WHITE, 0.3);
        list.push_opacity(in_);
        let enter = self.slide(in_, 30.0);
        // The state line: the two words trade places with a small vertical slide.
        let label_y: f32 = 206.0;
        let x = l.column_x + enter;
        if live > 0.01 {
            text(
                list,
                &fonts.semibold,
                "NOW PLAYING",
                x,
                label_y + 8.0 * (1.0 - live),
                18.0,
                accent.with_alpha(live),
                Align::Left,
                4.0,
            );
        }
        if live < 0.99 {
            text(
                list,
                &fonts.semibold,
                "PAUSED",
                x,
                label_y - 8.0 * live,
                18.0,
                WHITE.with_alpha(0.7 * (1.0 - live)),
                Align::Left,
                4.0,
            );
        }
        let words = format!("{:02} / {:02}", self.index + 1, QUEUE_COUNT);
        text(
            list,
            &fonts.mono,
            &words,
            l.column_x + l.column_w + enter,
            label_y,
            20.0,
            WHITE.with_alpha(0.6),
            Align::Right,
            0.0,
        );
        if self.swap.running {
            // The old lines leave quickly; the new ones land a beat later.
            let t = self.swap.progress();
            let distance = if self.context.settings.get().reduced_motion {
                0.0
            } else {
                1.0
            };
            let leave = clamp01(t * 3.2);
            let arrive = clamp01((t - 0.26) / 0.74);
            self.draw_track_text(
                list,
                l,
                self.previous,
                1.0 - smoothstep(leave),
                -self.travel * 40.0 * distance * cubic_in(leave),
            );
            self.draw_track_text(
                list,
                l,
                self.index,
                smoothstep(arrive),
                self.travel * 56.0 * distance * (1.0 - quint_out(arrive)),
            );
        } else {
            self.draw_track_text(list, l, self.index, 1.0, enter);
        }
        list.pop_opacity();
    }

    fn draw_visualizer(&self, list: &DrawList, l: &PlayerLayout) {
        let in_ = self.appear(3);
        let top = mix(self.accent.value(1.0), WHITE, 0.4);
        let bottom = mix(self.body.value(1.0), self.accent.value(1.0), 0.45);
        let width = l.column_w / BARS as f32 * 0.56;
        let pitch = (l.column_w - width) / (BARS - 1) as f32;
        list.push_opacity(in_);
        for i in 0..BARS {
            // The bars also rise from the line one after another on entrance.
            let grow = stagger(self.age, i, 0.012, 0.5);
            let level = self.levels[i as usize] * grow;
            let h = width + level * (BARS_HEIGHT - width);
            let x = l.column_x + i as f32 * pitch;
            // Colour runs from the album's body tone at the foot to its accent
            // at full height, so a tall bar is also a brighter one.
            let tip = mix(bottom, top, 0.35 + 0.65 * level);
            list.gradient_rect(
                Rect::new(x, BARS_BASE - h, width, h),
                width * 0.5,
                tip,
                bottom,
            );
            // The floor is a mirror: a short, fading copy below the line.
            let mirror = width + (h - width) * 0.42;
            list.gradient_rect(
                Rect::new(x, BARS_BASE + 8.0, width, mirror),
                width * 0.5,
                bottom.with_alpha(0.3),
                bottom.with_alpha(0.0),
            );
            // Peak cap: hangs above the bar for a moment, then falls. It
            // belongs to the music, so it goes out with it.
            let peak = self.peaks[i as usize] * grow;
            let lifted = peak - level;
            if lifted > 0.02 {
                let y = BARS_BASE - width - peak * (BARS_HEIGHT - width) - 8.0;
                list.rounded_rect(
                    Rect::new(x, y, width, 3.0),
                    1.5,
                    top.with_alpha(clamp01(lifted * 8.0) * 0.55 * self.play.value),
                );
            }
        }
        list.pop_opacity();
    }

    fn draw_scrubber(&self, list: &DrawList, l: &PlayerLayout) {
        let fonts = &self.context.fonts;
        let in_ = self.appear(4);
        let focus = self.scrub_focus.value;
        let thumb = self.thumb_x(l);
        let accent = mix(self.accent.value(1.0), WHITE, 0.25);
        list.push_opacity(in_);
        let y = SCRUB_Y + self.slide(in_, 24.0);
        // The track thickens when the scrubber has the focus.
        let thick = 8.0 + 4.0 * focus;
        let bar = Rect::new(l.x, y - thick * 0.5, l.w, thick);
        list.rounded_rect(bar, thick * 0.5, WHITE.with_alpha(0.16 + 0.06 * focus));
        let filled = thick.max(thumb - l.x);
        list.glow(
            Rect::new(bar.x, bar.y, filled, bar.h),
            thick * 0.5,
            10.0 + 8.0 * focus,
            accent.with_alpha(0.22 + 0.2 * focus),
        );
        list.gradient_rect_h(
            Rect::new(bar.x, bar.y, filled, bar.h),
            thick * 0.5,
            mix(self.body.value(1.0), accent, 0.5),
            accent,
        );
        // ... and the thumb grows.
        let radius = 9.0 + 6.0 * focus + 3.0 * self.seek.value;
        list.shadow(
            Rect::new(thumb - radius, y - radius + 4.0, radius * 2.0, radius * 2.0),
            radius,
            10.0,
            Color::rgb(0x000000, 0.45),
        );
        list.circle(thumb, y, radius, WHITE);
        let words = format_time(self.position);
        text(
            list,
            &fonts.mono,
            &words,
            l.x,
            y + 46.0,
            22.0,
            WHITE.with_alpha(0.86),
            Align::Left,
            0.0,
        );
        let words = format_time(self.duration());
        text(
            list,
            &fonts.mono,
            &words,
            l.x + l.w,
            y + 46.0,
            22.0,
            WHITE.with_alpha(0.6),
            Align::Right,
            0.0,
        );
        // While scrubbing, the time rides above the thumb.
        let bubble = clamp01(self.bubble.value);
        if bubble > 0.01 {
            let cx = thumb.max(l.x + 44.0).min(l.x + l.w - 44.0);
            let pill = Rect::new(cx - 44.0, y - 66.0 + 8.0 * (1.0 - bubble), 88.0, 36.0);
            list.push_opacity(bubble);
            list.shadow(
                Rect::new(pill.x, pill.y + 6.0, pill.w, pill.h),
                18.0,
                14.0,
                Color::rgb(0x000000, 0.4),
            );
            list.rounded_rect(pill, 18.0, WHITE);
            let words = format_time(self.shown.value * self.duration() + 0.5);
            text(
                list,
                &fonts.mono,
                &words,
                pill.cx(),
                pill.cy() + 8.0,
                22.0,
                INK,
                Align::Center,
                0.0,
            );
            list.pop_opacity();
        }
        list.pop_opacity();
    }

    fn draw_shuffle_icon(&self, list: &DrawList, cx: f32, cy: f32, c: Color) {
        // Two paths that cross, each ending in an arrow head on the right.
        const T: f32 = 3.5;
        for i in 0_i32..2 {
            let s = if i == 0 { 1.0 } else { -1.0 }; // the second path is the first, mirrored
            list.line(cx - 15.0, cy - 8.0 * s, cx - 7.0, cy - 8.0 * s, T, c);
            list.line(cx - 7.0, cy - 8.0 * s, cx + 5.0, cy + 8.0 * s, T, c);
            list.line(cx + 5.0, cy + 8.0 * s, cx + 14.0, cy + 8.0 * s, T, c);
            list.line(cx + 14.0, cy + 8.0 * s, cx + 9.0, cy + 8.0 * s - 5.0, T, c);
            list.line(cx + 14.0, cy + 8.0 * s, cx + 9.0, cy + 8.0 * s + 5.0, T, c);
        }
    }

    fn draw_repeat_icon(&self, list: &DrawList, cx: f32, cy: f32, c: Color) {
        // Two arcs chasing each other round a circle, each ending in an arrow
        // head laid along the tangent at its tip.
        const T: f32 = 3.5;
        const RADIUS: f32 = 12.5; // to the middle of the stroke
        const BARB: f32 = 5.5;
        const SWEEP: f32 = 2.25;
        for i in 0_i32..2 {
            let start = -0.95 + PI * i as f32;
            list.arc(cx, cy, RADIUS + T * 0.5, T, start, SWEEP, c, true);
            let a = start + SWEEP;
            // Angles run clockwise from 12 o'clock: n points outward, d along the arc.
            let nx = a.sin();
            let ny = -a.cos();
            let dx = a.cos();
            let dy = a.sin();
            let px = cx + nx * RADIUS + dx * 2.0;
            let py = cy + ny * RADIUS + dy * 2.0;
            list.line(px, py, px - (dx + nx) * BARB, py - (dy + ny) * BARB, T, c);
            list.line(px, py, px - (dx - nx) * BARB, py - (dy - ny) * BARB, T, c);
        }
    }

    fn draw_skip_icon(&self, list: &DrawList, cx: f32, cy: f32, dir: f32, c: Color) {
        side_triangle(list, cx - dir * 6.0, cy, 24.0, dir, c);
        list.line(cx + dir * 12.0, cy - 9.0, cx + dir * 12.0, cy + 9.0, 4.5, c);
    }

    fn draw_transport(&self, list: &DrawList, l: &PlayerLayout) {
        let fonts = &self.context.fonts;
        let in_ = self.appear(5);
        let accent = mix(self.accent.value(1.0), WHITE, 0.3);
        list.push_opacity(in_);
        let y = TRANSPORT_Y + self.slide(in_, 28.0);
        for i in 0..CONTROLS {
            let cx = self.control_x(l, i);
            let focused = self.zone == Zone::Transport && i == self.button;
            list.push_transform(1.0 - 0.08 * self.press[i as usize].value, cx, y, 0.0, 0.0);
            if i == PLAY {
                // The primary button: a white disc whose halo keeps the beat.
                let live = self.play.value;
                list.glow(
                    Rect::new(
                        cx - PLAY_RADIUS,
                        y - PLAY_RADIUS,
                        PLAY_RADIUS * 2.0,
                        PLAY_RADIUS * 2.0,
                    ),
                    PLAY_RADIUS,
                    22.0 + 14.0 * self.glow.value,
                    accent.with_alpha(0.2 + 0.3 * self.glow.value * live),
                );
                list.shadow(
                    Rect::new(
                        cx - PLAY_RADIUS,
                        y - PLAY_RADIUS + 8.0,
                        PLAY_RADIUS * 2.0,
                        PLAY_RADIUS * 2.0,
                    ),
                    PLAY_RADIUS,
                    18.0,
                    Color::rgb(0x000000, 0.4),
                );
                list.circle(cx, y, PLAY_RADIUS, WHITE);
                // Play and pause trade places: each shrinks as it fades. The
                // fade is done in colour (toward the disc's white), so the
                // overlapping strokes of an icon never show through.
                let m = self.morph.value; // 1: playing, so the pause bars show
                if m < 0.99 {
                    let s = 0.6 + 0.4 * (1.0 - m);
                    side_triangle(list, cx + 2.0, y, 38.0 * s, 1.0, mix(INK, WHITE, m));
                }
                if m > 0.01 {
                    let s = 0.6 + 0.4 * m;
                    let c = mix(WHITE, INK, m);
                    list.rounded_rect(
                        Rect::new(cx - 15.0 * s, y - 17.0 * s, 10.0 * s, 34.0 * s),
                        4.0 * s,
                        c,
                    );
                    list.rounded_rect(
                        Rect::new(cx + 5.0 * s, y - 17.0 * s, 10.0 * s, 34.0 * s),
                        4.0 * s,
                        c,
                    );
                }
            } else {
                let lit = i == SHUFFLE && self.shuffle || i == REPEAT && self.repeat;
                list.circle(
                    cx,
                    y,
                    BUTTON_RADIUS,
                    WHITE.with_alpha(if focused { 0.18 } else { 0.08 }),
                );
                list.ring(cx, y, BUTTON_RADIUS, 1.5, WHITE.with_alpha(0.16));
                // Opaque on purpose: an icon is several strokes that overlap,
                // and a translucent ink would show every crossing.
                let c = if lit {
                    accent
                } else if focused {
                    WHITE
                } else {
                    Color::rgb(0xd4d7e2, 1.0)
                };
                if i == SHUFFLE {
                    self.draw_shuffle_icon(list, cx, y, c);
                } else if i == REPEAT {
                    self.draw_repeat_icon(list, cx, y, c);
                } else {
                    self.draw_skip_icon(list, cx, y, if i == NEXT { 1.0 } else { -1.0 }, c);
                }
                // A toggle that is on carries a small lit dot.
                if lit {
                    list.glow(
                        Rect::new(cx - 4.0, y + BUTTON_RADIUS + 10.0, 8.0, 8.0),
                        4.0,
                        8.0,
                        accent.with_alpha(0.6),
                    );
                    list.circle(cx, y + BUTTON_RADIUS + 14.0, 4.0, accent);
                }
            }
            list.pop_transform();
        }
        // Left end of the row: the favourite star and the button that sets it.
        let style = GlyphStyle::dark();
        let starred = self.favorite[self.index as usize];
        draw_button(list, fonts, &style, Button::Triangle, l.x, y, 34.0);
        list.star(
            l.x + 66.0,
            y - 1.0,
            15.0 + 9.0 * self.star.value,
            if starred { GOLD } else { WHITE.with_alpha(0.8) },
            if starred { 0.0 } else { 2.5 },
        );
        // Right end: the music volume, a ramp of ten steps on the right stick.
        let volume = self.context.settings.get().music_volume.clamp(0, 10);
        let right = l.x + l.w;
        for i in 0_i32..10 {
            let h = 8.0 + 2.0 * i as f32;
            let x = right - 106.0 + i as f32 * 11.0;
            list.rounded_rect(
                Rect::new(x, y + 13.0 - h, 6.0, h),
                3.0,
                if i < volume {
                    mix(WHITE, accent, self.volume_flash.value)
                } else {
                    WHITE.with_alpha(0.2)
                },
            );
        }
        draw_button(
            list,
            fonts,
            &style,
            Button::RightStick,
            right - 106.0 - 48.0,
            y,
            34.0,
        );
        list.pop_opacity();
    }

    /// One ring for the scrubber and the transport row. On the buttons it is a
    /// plain spring; on the scrubber it locks onto the thumb, so the two never
    /// drift apart during a seek.
    fn draw_focus_ring(&self, list: &DrawList, l: &PlayerLayout, light: bool) {
        let alpha = self.appear(5) * (1.0 - self.queue_focus.value);
        if alpha <= 0.01 {
            return;
        }
        let ring = self.ring.value();
        let lock = self.scrub_focus.value;
        let sideways = self.nudge_direction != 0.0;
        let cx = lerp(l.cx + ring.x, self.thumb_x(l), lock)
            + (if sideways {
                shake(self.nudge.value, self.clock, 12.0, 9.0) * self.nudge_direction
            } else {
                0.0
            });
        let cy = ring.y
            + self.slide(self.appear(5), 28.0)
            + (if sideways {
                0.0
            } else {
                shake(self.nudge.value, self.clock, 8.0, 9.0)
            });
        let radius = ring.w * 0.5;
        list.push_opacity(alpha);
        if light {
            let accent = mix(self.accent.value(1.0), WHITE, 0.3);
            list.glow(
                Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0),
                radius,
                18.0,
                accent.with_alpha(0.34 + 0.2 * breathe(self.clock, 2.4)),
            );
        } else {
            list.ring(cx, cy, radius, 3.5, WHITE);
        }
        list.pop_opacity();
    }

    /// The three-bar equalizer that marks the playing row: it reads three bars
    /// of the real spectrum, so it moves with the big visualizer.
    fn draw_equalizer(&self, list: &DrawList, cx: f32, cy: f32, color: Color) {
        const SOURCE: [i32; 3] = [2, 9, 17];
        for i in 0_i32..3 {
            let h = 5.0 + 17.0 * self.levels[SOURCE[i as usize] as usize];
            list.rounded_rect(
                Rect::new(cx - 10.0 + i as f32 * 8.0, cy + 10.0 - h, 5.0, h),
                2.5,
                color,
            );
        }
    }

    fn draw_queue(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let in_ = self.appear(6);
        let open = self.queue.value
            * (if self.context.settings.get().reduced_motion {
                1.0
            } else {
                in_
            });
        let accent = mix(self.accent.value(1.0), WHITE, 0.3);
        let mut words;
        // The panel slides in from beyond the right edge.
        let panel = Rect::new(
            QUEUE_X + (1.0 - open) * (QUEUE_W + MARGIN + 60.0),
            QUEUE_Y,
            QUEUE_W,
            QUEUE_H,
        );
        list.push_opacity(clamp01(self.queue.value * 1.5) * in_);
        list.shadow(
            Rect::new(panel.x, panel.y + 20.0, panel.w, panel.h),
            QUEUE_RADIUS,
            56.0,
            Color::rgb(0x000000, 0.42),
        );
        // Frosted glass: the blurred screen, a tint in the album's dark tone,
        // then a hairline of light.
        list.glass(glass, panel, QUEUE_RADIUS, WHITE);
        list.rounded_rect(
            panel,
            QUEUE_RADIUS,
            mix(self.palette[0].value(1.0), Color::rgb(0x0b0d16, 1.0), 0.4).with_alpha(0.5),
        );
        list.bordered_rect(panel, QUEUE_RADIUS, CLEAR, 1.5, WHITE.with_alpha(0.2));
        text(
            list,
            &fonts.semibold,
            "QUEUE",
            panel.x + 32.0,
            panel.y + 56.0,
            18.0,
            accent,
            Align::Left,
            4.0,
        );
        let after = QUEUE_COUNT - 1 - self.index;
        if self.shuffle {
            words = String::from("Shuffled");
        } else if after > 0 {
            words = format!("{} up next", after);
        } else if self.repeat {
            words = String::from("Repeats");
        } else {
            words = String::from("Last track");
        }
        text(
            list,
            &fonts.regular,
            &words,
            panel.x + panel.w - 32.0,
            panel.y + 56.0,
            20.0,
            WHITE.with_alpha(0.6),
            Align::Right,
            0.0,
        );
        list.rounded_rect(
            Rect::new(panel.x + 32.0, panel.y + 84.0, panel.w - 64.0, 1.5),
            0.75,
            WHITE.with_alpha(0.12),
        );
        let top = panel.y + QUEUE_LIST_TOP - 20.0;
        let view = self.queue_view_height() + 20.0;
        let clip = Rect::new(panel.x, top, panel.w, view);
        let origin = panel.y + QUEUE_LIST_TOP - self.queue_scroll.offset();
        list.push_clip(clip);
        // The highlight springs between rows; it is there only while the
        // queue has the focus. The playing row keeps a faint plate of its own.
        let inset: f32 = 14.0;
        let focus = self.queue_focus.value;
        let playing = Rect::new(
            panel.x + inset,
            origin + self.index as f32 * QUEUE_ROW + 3.0,
            panel.w - 2.0 * inset,
            QUEUE_ROW - 6.0,
        );
        list.rounded_rect(playing, 18.0, WHITE.with_alpha(0.07));
        if focus > 0.01 {
            let mut row = Rect::new(
                panel.x + inset,
                origin + self.queue_row.value * QUEUE_ROW + 3.0,
                panel.w - 2.0 * inset,
                QUEUE_ROW - 6.0,
            );
            row.x += shake(self.nudge.value, self.clock, 10.0, 9.0) * self.nudge_direction;
            row.y += if self.nudge_direction == 0.0 {
                shake(self.nudge.value, self.clock, 7.0, 9.0)
            } else {
                0.0
            };
            list.glow(row, 18.0, 14.0, accent.with_alpha(0.22 * focus));
            list.rounded_rect(row, 18.0, WHITE.with_alpha(0.16 * focus));
            list.bordered_rect(row, 18.0, CLEAR, 2.5, WHITE.with_alpha(focus));
        }
        // Rows fade as they pass under the edges of the list instead of being
        // cut by the clip, and arrive one after another on entrance.
        let row_alpha = |i: i32| -> f32 {
            let y = origin + i as f32 * QUEUE_ROW;
            clamp01((y - top + 24.0) / 36.0)
                * clamp01((top + view - (y + QUEUE_ROW) + 24.0) / 36.0)
                * stagger(self.age, i, 0.03, 0.4)
        };
        // Two passes, one per font: text of one face shares a draw call, so
        // twelve rows cost two calls instead of three dozen.
        for i in 0..QUEUE_COUNT {
            let alpha = row_alpha(i);
            if alpha <= 0.01 {
                continue;
            }
            let current = i == self.index;
            let cy = origin + (i as f32 + 0.5) * QUEUE_ROW;
            list.push_opacity(alpha);
            if current {
                self.draw_equalizer(list, panel.x + 50.0, cy, accent);
            } else {
                words = format!("{:02}", i + 1);
                text(
                    list,
                    &fonts.mono,
                    &words,
                    panel.x + 50.0,
                    cy + 7.0,
                    20.0,
                    WHITE.with_alpha(0.5),
                    Align::Center,
                    0.0,
                );
            }
            if self.favorite[i as usize] {
                list.star(panel.x + panel.w - 112.0, cy, 8.0, GOLD, 0.0);
            }
            words = format_time(self.track(i).seconds as f32);
            text(
                list,
                &fonts.mono,
                &words,
                panel.x + panel.w - 34.0,
                cy + 7.0,
                20.0,
                WHITE.with_alpha(if current { 0.9 } else { 0.6 }),
                Align::Right,
                0.0,
            );
            list.pop_opacity();
        }
        for i in 0..QUEUE_COUNT {
            let alpha = row_alpha(i);
            if alpha <= 0.01 {
                continue;
            }
            let current = i == self.index;
            let focused = self.zone == Zone::Queue && i == self.queue_row_index;
            let cy = origin + (i as f32 + 0.5) * QUEUE_ROW;
            let room =
                panel.w - 84.0 - 108.0 - (if self.favorite[i as usize] { 26.0 } else { 0.0 });
            let face = if current {
                &fonts.semibold
            } else {
                &fonts.regular
            };
            text(
                list,
                face,
                &face.font.fit(self.track(i).title, 24.0, room, 0.0),
                panel.x + 84.0,
                cy + 8.0,
                24.0,
                WHITE.with_alpha(alpha * (if current || focused { 1.0 } else { 0.8 })),
                Align::Left,
                0.0,
            );
        }
        list.pop_clip();
        list.pop_opacity();
    }

    fn draw_hints(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        const LABELS: [&str; 5] = ["Shuffle", "Previous", "Play", "Next", "Repeat"];
        let play = if self.playing { "Pause" } else { "Play" };
        let queue = if self.queue_open {
            "Hide queue"
        } else {
            "Show queue"
        };
        // The row fades back in whenever the zone, and so its meaning, changes.
        list.push_opacity(
            self.appear(8)
                * (if self.hints.running {
                    smoothstep(self.hints.progress())
                } else {
                    1.0
                }),
        );
        match self.zone {
            Zone::Scrubber => {
                let hints = [
                    Hint {
                        button: Button::Dpad,
                        label: "Seek 5 s",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Cross,
                        label: play,
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Square,
                        label: queue,
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::L2,
                        label: "Seek 15 s",
                        second: Button::R2,
                    },
                ];
                draw_hints(
                    list,
                    fonts,
                    &style,
                    &hints,
                    4,
                    1824.0,
                    true,
                    HintLayout::default(),
                );
            }
            Zone::Transport => {
                let hints = [
                    Hint {
                        button: Button::Cross,
                        label: if self.button == PLAY {
                            play
                        } else {
                            LABELS[self.button as usize]
                        },
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Square,
                        label: queue,
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::L2,
                        label: "Seek 15 s",
                        second: Button::R2,
                    },
                ];
                draw_hints(
                    list,
                    fonts,
                    &style,
                    &hints,
                    3,
                    1824.0,
                    true,
                    HintLayout::default(),
                );
            }
            Zone::Queue => {
                let hints = [
                    Hint {
                        button: Button::Cross,
                        label: "Play track",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Circle,
                        label: "Back",
                        ..Hint::default()
                    },
                    Hint {
                        button: Button::Square,
                        label: queue,
                        ..Hint::default()
                    },
                ];
                draw_hints(
                    list,
                    fonts,
                    &style,
                    &hints,
                    3,
                    1824.0,
                    true,
                    HintLayout::default(),
                );
            }
        }
        list.pop_opacity();
    }
}

impl Concept for Player {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "player",
            name: "Now Playing",
            tagline: "A music player: breathing artwork, a visualizer, a scrubber and a glass queue",
            source: "src/concepts/player.rs",
            sounds: SoundSet::Glass,
            accent: Color::rgb(0xff8fb1, 1.0),
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0; // the playback state stays: coming back finds the music where it was
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        let reduced = self.context.settings.get().reduced_motion;
        if !reduced {
            self.drift += dt;
        }
        self.update_shortcuts(input, dt, feedback);
        match self.zone {
            Zone::Scrubber => {
                self.update_scrubber(input, feedback);
            }
            Zone::Transport => {
                self.update_transport(input, feedback);
            }
            Zone::Queue => {
                self.update_queue(input, feedback);
            }
        }
        // ---- the playback clock ----
        if self.playing {
            self.position += dt;
            if self.position >= self.duration() {
                self.finish_track();
            }
        }
        // ---- animation state ----
        self.update_spectrum(dt);
        let glide = if reduced { 40.0 } else { SOFT };
        self.shown.target = self.position / self.duration();
        self.shown.update(dt, 14.0);
        self.play.target = if self.playing { 1.0 } else { 0.0 };
        self.play.update(dt, glide);
        self.morph.target = self.play.target;
        self.morph.update(dt, if reduced { 40.0 } else { 16.0 });
        // The glow follows the bass, but softly: it should breathe, not blink.
        self.glow.target = self.energy;
        self.glow.update(dt, 9.0);
        self.queue.target = if self.queue_open { 1.0 } else { 0.0 };
        self.queue.update(dt, if reduced { 40.0 } else { 11.0 });
        self.swap.update(dt);
        for colour in &mut self.palette {
            colour.update(dt, 3.5);
        }
        self.accent.update(dt, 4.0);
        self.body.update(dt, 4.0);
        self.scrub_focus.target = if self.zone == Zone::Scrubber {
            1.0
        } else {
            0.0
        };
        self.scrub_focus.update(dt, 16.0);
        self.queue_focus.target = if self.zone == Zone::Queue { 1.0 } else { 0.0 };
        self.queue_focus.update(dt, 16.0);
        self.ring.target(self.ring_target());
        self.ring.update(dt, 18.0);
        self.queue_row.target = self.queue_row_index as f32;
        self.queue_row.update(dt, 18.0);
        // The list keeps the focused row in view; left alone it follows the
        // track that is playing.
        let row = (if self.zone == Zone::Queue {
            self.queue_row_index
        } else {
            self.index
        }) as f32;
        self.queue_scroll.reveal(
            row * QUEUE_ROW,
            (row + 1.0) * QUEUE_ROW,
            self.queue_view_height(),
            QUEUE_ROW,
            QUEUE_COUNT as f32 * QUEUE_ROW,
        );
        self.queue_scroll.update(dt, 12.0);
        self.nudge.update(dt, 9.0);
        self.seek.update(dt, 6.0);
        // The time bubble stays up while the scrubber has the focus, and for a
        // moment after a seek made from elsewhere (L2 / R2).
        self.seek_hold = (self.seek_hold - dt).max(0.0);
        self.bubble.target = if self.zone == Zone::Scrubber || self.seek_hold > 0.0 {
            1.0
        } else {
            0.0
        };
        self.bubble.update(dt, 16.0);
        self.star.update(dt, 5.0);
        self.volume_flash.update(dt, 1.2);
        for press in &mut self.press {
            press.update(dt, 10.0);
        }
        self.hints.update(dt);
        if self.zone != self.hinted_zone {
            self.hinted_zone = self.zone;
            self.hints.start(0.22);
        }
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Bokeh;
        frame.backdrop.colors[0] = self.palette[0].value(1.0);
        frame.backdrop.colors[1] = self.palette[1].value(1.0);
        frame.backdrop.colors[2] = self.palette[2].value(1.0);
        frame.backdrop.colors[3] = self.palette[3].value(1.0);
        frame.backdrop.time = self.drift;
        let l = self.layout();
        let list = &frame.scene;
        self.draw_header(list, &l);
        self.draw_artwork(list, &l);
        self.draw_info(list, &l);
        self.draw_visualizer(list, &l);
        // The ring's light goes under the controls and its line over them, so
        // the glow never tints the white play button or the thumb.
        self.draw_focus_ring(list, &l, true);
        self.draw_scrubber(list, &l);
        self.draw_transport(list, &l);
        self.draw_focus_ring(list, &l, false);
        self.draw_hints(list);
        if self.queue.value > 0.01 {
            frame.glass = true;
            self.draw_queue(&frame.overlay, frame.glass_texture);
        }
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_player(context: &Context) -> Box<dyn Concept> {
    Box::new(Player::new(context))
}
