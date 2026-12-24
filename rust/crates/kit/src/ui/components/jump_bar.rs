// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: JumpBar, an alphabet index that jumps a long list to a letter.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{Canvas, ComponentStyle, Event, play_cue, refuse};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::string::String;
use alloc::vec::Vec;
use core::f32::consts::{FRAC_PI_2, PI};

#[derive(Clone)]
pub struct JumpEntry {
    /// a letter, or any short label ("0-9", "New")
    pub label: String,
    /// false: nothing in the list starts with it; dimmed and skipped
    pub enabled: bool,
    /// yours
    pub tag: i32,
}

impl Default for JumpEntry {
    fn default() -> Self {
        Self {
            label: String::new(),
            enabled: true,
            tag: 0,
        }
    }
}

/// Where the bubble with the enlarged label appears, relative to the strip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum JumpBubble {
    /// left of a vertical strip, above a horizontal one
    #[default]
    Before,
    /// right of a vertical strip, below a horizontal one
    After,
    None,
}

impl JumpBubble {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Before, Self::After, Self::None];
}

#[derive(Clone, Copy)]
pub struct JumpBarStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// a column of labels; false lays them out in a row
    pub vertical: bool,
    /// room per label along the strip (less when they do not fit)
    pub item_size: f32,
    /// of the strip, across its direction
    pub thickness: f32,
    /// the current label is drawn this much larger
    pub magnify: f32,
    pub text_size: f32,
    pub bubble: JumpBubble,
    /// its side; it widens for a long label
    pub bubble_size: f32,
    pub bubble_text: f32,
    /// between the strip and the bubble
    pub bubble_gap: f32,
    /// seconds it stays after a step() while the bar is not focused
    pub bubble_hold: f32,
    /// a well behind the labels
    pub track: bool,
    /// the theme's ring round the strip while focused
    pub focus_ring: bool,
    /// without a track: labels use the page's text colours
    pub on_page: bool,
    /// past the last label comes the first
    pub wrap: bool,
    /// edges that hand the focus back instead of refusing
    pub exits: EdgeExits,
    pub pitch_by_position: bool,
}

impl Default for JumpBarStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            vertical: true,
            item_size: 30.0,
            thickness: 44.0,
            magnify: 1.3,
            text_size: 18.0,
            bubble: JumpBubble::Before,
            bubble_size: 76.0,
            bubble_text: 36.0,
            bubble_gap: 16.0,
            bubble_hold: 0.9,
            track: true,
            focus_ring: true,
            on_page: false,
            wrap: false,
            exits: EdgeExits::default(),
            pitch_by_position: true,
        }
    }
}

/// A strip of letters beside (or above) a long list. The current one sits on a
/// marker that glides and is shown enlarged in a bubble. Letters that have no
/// entries are dimmed and stepped over. It reports the chosen label; scrolling
/// the list there is the screen's job.
///
///   ui::JumpBar index;
///   index.style.theme = theme;
///   index.set_entries(ui::JumpBar::alphabet());
///   index.set_enabled(index.find("Q"), false);       // nothing under Q
///   index.set_bounds({1700, 240, 44, 700});
///   ...
///   if (index.handle(input, feedback) == ui::Event::changed)      // it has the focus
///       list.set_focus(first_row_of(index.label()), false);
///   if (input.is_pressed(Action::jump_next))                      // or a shortcut
///       index.step(1, input, feedback);
///   index.set_current(index.find(letter_of(list.focus())));       // follow the list
///   index.update(dt);
///   index.draw(canvas);
#[derive(Clone)]
pub struct JumpBar {
    pub style: JumpBarStyle,
    entries: Vec<JumpEntry>,
    bounds: Rect,
    current: i32,
    focused: bool,
    exit: Direction,
    /// seconds the bubble still shows after a step
    linger: f32,
    /// the current label as an animated number
    position: Bounce,
    /// 0 hidden .. 1 shown
    bubble: Bounce,
    focus_amount: Spring,
    refusal: Pulse,
    /// the marker pops on every step
    tick: Pulse,
}

impl Default for JumpBar {
    fn default() -> Self {
        Self {
            style: JumpBarStyle::default(),
            entries: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 44.0, 600.0),
            current: 0,
            focused: false,
            exit: Direction::None,
            linger: 0.0,
            position: Bounce::default(),
            bubble: Bounce::default(),
            focus_amount: Spring::default(),
            refusal: Pulse::default(),
            tick: Pulse::default(),
        }
    }
}

impl JumpBar {
    /// "A" to "Z".
    pub fn alphabet() -> Vec<JumpEntry> {
        let mut entries: Vec<JumpEntry> = Vec::new();
        {
            let mut letter = b'A';
            while letter <= b'Z' {
                let entry = JumpEntry {
                    label: String::from(letter as char),
                    ..JumpEntry::default()
                };
                entries.push(entry);
                letter += 1;
            }
        }
        entries
    }

    pub fn set_entries(&mut self, entries: Vec<JumpEntry>) {
        self.entries = entries;
        self.current = self
            .current
            .max(0)
            .min((self.entries.len() as i32 - 1).max(0));
        self.position.snap(self.current as f32);
    }

    pub fn entries(&self) -> &[JumpEntry] {
        &self.entries
    }

    pub fn set_enabled(&mut self, index: i32, enabled: bool) {
        if index >= 0 && index < self.entries.len() as i32 {
            self.entries[index as usize].enabled = enabled;
        }
    }

    /// The index of a label, or -1.
    pub fn find(&self, label: &str) -> i32 {
        for i in 0..self.entries.len() {
            if label == self.entries[i].label {
                return i as i32;
            }
        }
        -1
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn current(&self) -> i32 {
        self.current
    }

    /// The current label ("" when there are no entries).
    pub fn label(&self) -> &str {
        if self.entries.is_empty() {
            ""
        } else {
            &self.entries[self.current as usize].label
        }
    }

    /// Makes a label the current one without sound (the list moved by itself).
    /// snap skips the glide.
    pub fn set_current(&mut self, index: i32, snap: bool) {
        if self.entries.is_empty() || index < 0 {
            return;
        }
        self.current = index.min(self.entries.len() as i32 - 1);
        if snap {
            self.position.snap(self.current as f32);
        }
    }

    /// Whether the bar has the screen's focus: it shows the ring and the bubble.
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// The edge the last handle() left through, or Direction::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// Goes to the next enabled label in a direction (1 or -1) with a cue, for
    /// a shortcut button. Event::changed, or Event::refused at an end.
    pub fn step(
        &mut self,
        mut direction: i32,
        input: &InputFrame,
        feedback: &mut Feedback,
    ) -> Event {
        if self.entries.is_empty() || direction == 0 {
            return Event::None;
        }
        let count = self.entries.len() as i32;
        direction = if direction > 0 { 1 } else { -1 };
        let mut next = self.next_enabled(self.current, direction);
        if next < 0 && self.style.wrap && !input.nav_repeat {
            next = self.next_enabled(if direction > 0 { -1 } else { count }, direction);
            if next == self.current {
                next = -1;
            }
        }
        let x = self.strip_rect().cx();
        if next < 0 {
            return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
        }
        self.current = next;
        self.linger = self.style.bubble_hold;
        if !self.style.base.reduced_motion {
            self.tick.trigger(1.0);
        }
        let place = if count > 1 {
            next as f32 / (count - 1) as f32
        } else {
            0.0
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.step,
            if self.style.vertical {
                x
            } else {
                self.item_rect(next).cx()
            },
            if self.style.pitch_by_position {
                lerp(1.08, 0.92, place)
            } else {
                1.0
            },
            1.0,
        );
        Event::Changed
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.entries.is_empty() {
            return Event::None;
        }
        let forward = if self.style.vertical {
            Direction::Down
        } else {
            Direction::Right
        };
        let backward = if self.style.vertical {
            Direction::Up
        } else {
            Direction::Left
        };
        if input.nav == forward || input.nav == backward {
            let direction = if input.nav == forward { 1 } else { -1 };
            // An end that is an exit hands the focus over instead of wrapping.
            if self.next_enabled(self.current, direction) < 0 && self.style.exits.allows(input.nav)
            {
                self.exit = input.nav;
                return Event::None;
            }
            return self.step(direction, input, feedback);
        }
        if input.nav != Direction::None {
            if self.style.exits.allows(input.nav) {
                self.exit = input.nav;
            }
            return Event::None;
        }
        let x = self.strip_rect().cx();
        if input.is_pressed(Action::Confirm) {
            if !self.style.base.reduced_motion {
                self.tick.trigger(1.0);
            }
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            return Event::Activated;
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
        self.position.target = self.current as f32;
        self.position.update(
            dt,
            self.style.base.omega().max(18.0),
            self.style.base.damping().max(0.78),
        );
        self.linger = (self.linger - dt).max(0.0);
        self.bubble.target =
            if self.style.bubble != JumpBubble::None && (self.focused || self.linger > 0.0) {
                1.0
            } else {
                0.0
            };
        self.bubble.update(
            dt,
            self.style.base.omega().max(16.0),
            if self.style.base.reduced_motion {
                1.0
            } else {
                self.style.base.damping().max(0.62)
            },
        );
        self.focus_amount.target = if self.focused { 1.0 } else { 0.0 };
        self.focus_amount.update(dt, 20.0);
        self.refusal.update(dt, 9.0);
        self.tick.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if self.entries.is_empty() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let strip = self.strip_rect();
        let size = self.pitch();
        let radius = theme.radius.min(self.style.thickness * 0.5);
        let count = self.entries.len() as i32;
        if self.style.track {
            paint.well(strip, radius, theme.surface_high);
        }
        // ---- the marker: one plate that glides under the current label ----
        // A refusal nudges it along the strip, toward the end it ran into.
        let nudge = shake(self.refusal.value, canvas.time, 7.0, 9.0);
        let centre = self.along(self.position.value) + nudge;
        let grow = 2.0 * self.tick.value;
        // A framed strip keeps its border clear of the marker.
        let inset = if self.style.track && (chunky(theme) || theme.style == SurfaceStyle::Sketch) {
            theme.border + 3.0
        } else {
            INSET
        };
        let across = self.style.thickness - 2.0 * inset;
        let marker = if self.style.vertical {
            Rect::new(
                strip.x + inset - grow,
                centre - size * 0.5 - 3.0 - grow,
                across + 2.0 * grow,
                size + 6.0 + 2.0 * grow,
            )
        } else {
            Rect::new(
                centre - size * 0.5 - 3.0 - grow,
                strip.y + inset - grow,
                size + 6.0 + 2.0 * grow,
                across + 2.0 * grow,
            )
        };
        let marker_radius = theme.radius.min(marker.w.min(marker.h) * 0.5);
        let tone = theme.accent;
        let mut on_marker = Painter::on(tone);
        if theme.style == SurfaceStyle::Glow {
            // On lit consoles the edge carries the colour, not the fill.
            list.glow(marker, marker_radius, 10.0, tone.with_alpha(0.4));
            paint.fill(marker, marker_radius, theme.surface);
            paint.stroke(marker, marker_radius, 2.0, tone);
            on_marker = tone;
        } else {
            paint.fill(marker, marker_radius, tone);
            if chunky(theme) || theme.style == SurfaceStyle::Sketch {
                paint.stroke(marker, marker_radius, theme.border.min(3.0), theme.outline);
            }
        }
        // ---- the labels ----
        let resting = (if self.style.track || !self.style.on_page {
            theme.text
        } else {
            paint.page_text()
        })
        .with_alpha(0.8);
        for i in 0..count {
            let entry = &self.entries[i as usize];
            let near = clamp01(1.0 - (self.position.value - i as f32).abs());
            let text = self.style.text_size * (1.0 + (self.style.magnify - 1.0) * near);
            let mut ink = mix(resting, on_marker, near);
            if !entry.enabled {
                ink = ink.with_alpha(0.32);
            }
            let cell = self.item_rect(i);
            paint.label(
                &entry.label,
                cell.cx(),
                cell.cy() + text * 0.35,
                text,
                ink,
                Align::Center,
            );
        }
        if self.style.focus_ring {
            paint.focus_ring(strip, radius, self.focus_amount.value);
        }
        // ---- the bubble: the current label, large, beside the strip ----
        let shown = clamp01(self.bubble.value);
        if self.style.bubble == JumpBubble::None || shown <= 0.01 {
            return;
        }
        let label = &self.entries[self.current as usize].label;
        let side = self.style.bubble_size;
        let width = side.max(paint.label_width(label, self.style.bubble_text) + 36.0);
        let before = self.style.bubble == JumpBubble::Before;
        let at = self.along(self.position.value);
        let bubble;
        let tip_x: f32;
        let tip_y: f32;
        let turn: f32; // the pointer's direction: clockwise from "up"
        if self.style.vertical {
            // The bubble follows the letter but stays inside the bar's bounds.
            let cy = at
                .max(self.bounds.y + side * 0.5)
                .min((self.bounds.y + self.bounds.h - side * 0.5).max(self.bounds.y + side * 0.5));
            let x = if before {
                strip.x - self.style.bubble_gap - width
            } else {
                strip.x + strip.w + self.style.bubble_gap
            };
            bubble = Rect::new(x, cy - side * 0.5, width, side);
            tip_x = if before {
                x + width + POINTER * 0.5 - 1.0
            } else {
                x - POINTER * 0.5 + 1.0
            };
            tip_y = at.max(bubble.y + side * 0.3).min(bubble.y + side * 0.7);
            turn = if before { FRAC_PI_2 } else { -FRAC_PI_2 };
        } else {
            let cx = at.max(self.bounds.x + width * 0.5).min(
                (self.bounds.x + self.bounds.w - width * 0.5).max(self.bounds.x + width * 0.5),
            );
            let y = if before {
                strip.y - self.style.bubble_gap - side
            } else {
                strip.y + strip.h + self.style.bubble_gap
            };
            bubble = Rect::new(cx - width * 0.5, y, width, side);
            tip_x = at.max(bubble.x + width * 0.3).min(bubble.x + width * 0.7);
            tip_y = if before {
                y + side + POINTER * 0.5 - 1.0
            } else {
                y - POINTER * 0.5 + 1.0
            };
            turn = if before { PI } else { 0.0 };
        }
        // It grows out of the strip, from the side that faces it.
        let scale = if self.style.base.reduced_motion {
            1.0
        } else {
            lerp(0.6, 1.0, self.bubble.value)
        };
        list.push_opacity(shown);
        list.push_transform(scale, tip_x, tip_y, 0.0, 0.0);
        let fill = theme.primary;
        if plain_fill(theme) {
            list.triangle(
                Rect::new(tip_x - 9.0, tip_y - POINTER * 0.5, 18.0, POINTER),
                Color::new(fill.r, fill.g, fill.b, 1.0),
                0.0,
                turn,
            );
        }
        let bubble_radius = if square_language(theme) {
            theme.radius.min(side * 0.3)
        } else {
            side * 0.5
        };
        let ink = plate(
            &paint,
            bubble,
            bubble_radius,
            Color::new(fill.r, fill.g, fill.b, 1.0),
        );
        paint.label(
            label,
            bubble.cx(),
            bubble.cy() + self.style.bubble_text * 0.35,
            self.style.bubble_text,
            ink,
            Align::Center,
        );
        list.pop_transform();
        list.pop_opacity();
    }

    /// The strip, and where one label sits in it.
    pub fn strip_rect(&self) -> Rect {
        let length = self.pitch() * self.entries.len() as f32 + 2.0 * END;
        if self.style.vertical {
            return Rect::new(
                self.bounds.cx() - self.style.thickness * 0.5,
                self.bounds.cy() - length * 0.5,
                self.style.thickness,
                length,
            );
        }
        Rect::new(
            self.bounds.cx() - length * 0.5,
            self.bounds.cy() - self.style.thickness * 0.5,
            length,
            self.style.thickness,
        )
    }

    pub fn item_rect(&self, index: i32) -> Rect {
        let strip = self.strip_rect();
        let centre = self.along(index as f32);
        let size = self.pitch();
        if self.style.vertical {
            return Rect::new(strip.x, centre - size * 0.5, strip.w, size);
        }
        Rect::new(centre - size * 0.5, strip.y, size, strip.h)
    }

    fn pitch(&self) -> f32 {
        let room = (if self.style.vertical {
            self.bounds.h
        } else {
            self.bounds.w
        }) - 2.0 * END;
        let count = self.entries.len().max(1) as f32;
        self.style.item_size.min(room / count).max(1.0)
    }

    fn along(&self, position: f32) -> f32 {
        let strip = self.strip_rect();
        (if self.style.vertical {
            strip.y
        } else {
            strip.x
        }) + END
            + self.pitch() * (position + 0.5)
    }

    fn next_enabled(&self, from: i32, direction: i32) -> i32 {
        let count = self.entries.len() as i32;
        {
            let mut i = from + direction;
            while i >= 0 && i < count {
                if self.entries[i as usize].enabled {
                    return i;
                }
                i += direction;
            }
        }
        -1
    }
}

/// between the strip's ends and its first and last label
const END: f32 = 8.0;
/// between the strip's sides and the marker
const INSET: f32 = 5.0;
/// how far the bubble's pointer reaches toward the strip
const POINTER: f32 = 9.0;
fn chunky(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Pixel
}

/// Languages whose controls are square: a round bubble would not belong.
fn square_language(theme: &Theme) -> bool {
    theme.corner != Corner::Round
        || theme.radius < 2.0
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Sketch
}

/// Plain fills: the only surfaces a triangle in the same colour can extend.
fn plain_fill(theme: &Theme) -> bool {
    theme.corner == Corner::Round
        && (theme.style == SurfaceStyle::Flat
            || theme.style == SurfaceStyle::Soft
            || theme.style == SurfaceStyle::Outline)
}

/// A filled plate in a colour, built the way the theme builds its main button.
/// Returns the colour that reads on it.
fn plate(paint: &Painter<'_>, r: Rect, radius: f32, tone: Color) -> Color {
    let theme = paint.theme();
    if theme.style == SurfaceStyle::Glow {
        paint.surface(r, radius, theme.surface, tone, 1.0, theme.border.max(2.0));
        return tone;
    }
    let framed = chunky(theme);
    let pen = theme.style == SurfaceStyle::Sketch;
    let line = if theme.button_border < 0.0 {
        theme.border
    } else {
        theme.button_border
    };
    paint.surface(
        r,
        radius,
        tone,
        if framed {
            theme.outline
        } else if pen {
            Painter::on(tone)
        } else {
            tone
        },
        1.0,
        if framed || pen { theme.border } else { line },
    );
    Painter::on(tone)
}
