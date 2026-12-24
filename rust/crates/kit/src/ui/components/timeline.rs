// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Timeline, a vertical activity feed on a rail.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, back_out, clamp01, cubic_out, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_body, fit_label,
    play_cue, refuse,
};
use crate::ui::components::data_common::{
    draw_focus, draw_marker, inks, row_visibility, rule_color, visible_on,
};
use crate::ui::components::overlay::wrap_body;
use crate::ui::components::progress::{Status, status_color};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::motion::{Pulse, Scroller};
use crate::ui::theme::{Corner, Theme};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

#[derive(Clone)]
pub struct TimelineEntry {
    /// "14:02", "Yesterday"
    pub time: String,
    pub title: String,
    /// wraps to style.body_lines lines
    pub body: String,
    /// the node's colour
    pub status: Status,
    /// alpha > 0 overrides status
    pub color: Color,
    /// more than 0 reserves room for the `card` slot
    pub card_height: f32,
    /// a group title ("Today"): only `title` is shown
    pub group: bool,
    /// yours
    pub tag: i32,
}

impl Default for TimelineEntry {
    fn default() -> Self {
        Self {
            time: String::new(),
            title: String::new(),
            body: String::new(),
            status: Status::Primary,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            card_height: 0.0,
            group: false,
            tag: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TimelineTime {
    /// in a column of its own, left of the rail
    #[default]
    Column,
    /// at the end of the title's line
    Line,
    None,
}

impl TimelineTime {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Column, Self::Line, Self::None];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TimelineNode {
    /// a dot in the status colour
    #[default]
    Filled,
    /// a ring in the status colour
    Hollow,
}

impl TimelineNode {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Filled, Self::Hollow];
}

#[derive(Clone, Copy)]
pub struct TimelineStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// TimelineTime::column: the column's width
    pub time_width: f32,
    /// the node's diameter
    pub node_size: f32,
    /// the line's thickness
    pub rail_width: f32,
    /// between the rail and the text
    pub rail_gap: f32,
    /// between entries
    pub entry_gap: f32,
    /// inside an entry, left and right
    pub padding: f32,
    /// above and below an entry's text
    pub padding_y: f32,
    /// a group title
    pub group_height: f32,
    /// between the panel and the entries (panel = true)
    pub panel_padding: f32,
    pub title_size: f32,
    pub body_size: f32,
    pub time_size: f32,
    pub group_size: f32,
    /// 0 leaves the body out
    pub body_lines: i32,
    pub highlight: HighlightStyle,
    pub time: TimelineTime,
    pub node: TimelineNode,
    /// a themed panel behind the feed
    pub panel: bool,
    /// shown only when the entries overflow
    pub scroll_thumb: bool,
    /// seconds the rail takes to draw itself on enter(); 0: at once
    pub draw_in: f32,
    /// edges that hand the focus back to the screen
    pub exits: EdgeExits,
}

impl Default for TimelineStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            time_width: 86.0,
            node_size: 16.0,
            rail_width: 3.0,
            rail_gap: 18.0,
            entry_gap: 6.0,
            padding: 14.0,
            padding_y: 10.0,
            group_height: 40.0,
            panel_padding: 12.0,
            title_size: 22.0,
            body_size: 19.0,
            time_size: 18.0,
            group_size: 17.0,
            body_lines: 2,
            highlight: HighlightStyle::default(),
            time: TimelineTime::Column,
            node: TimelineNode::Filled,
            panel: true,
            scroll_thumb: true,
            draw_in: 0.7,
            exits: EdgeExits::default(),
        }
    }
}

/// What happened, newest first: a rail with one node per entry, coloured by
/// what the entry reports, with the time, a title, a few words and room for a
/// card of yours. The rail draws itself when the feed appears.
///
///   ui::Timeline feed;
///   feed.set_entries({{"", "Today", "", {}, {}, 0, true},
///                     {"14:02", "Trophy earned", "First light", ui::Status::success}});
///   feed.set_bounds({96, 300, 560, 420});
///   feed.enter();
///   ...
///   if (feed.handle(input, feedback) == ui::Event::activated) open(feed.focus());
#[derive(Clone)]
pub struct Timeline {
    pub style: TimelineStyle,
    /// draws a node instead of the dot
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &TimelineEntry, i32, f32)>>,
    /// draws the attached card of entries that reserve room for one
    pub card: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &TimelineEntry, i32, f32)>>,
    entries: Vec<TimelineEntry>,
    /// in content space
    tops: Vec<f32>,
    /// of each entry
    heights: Vec<f32>,
    /// Lines each body takes in the theme's face: noted by draw(), which has
    /// the fonts, and used by the next update(). A measurement, not state.
    lines: Vec<Cell<i32>>,
    bounds: Rect,
    content: f32,
    focus: i32,
    active: bool,
    settle: bool,
    age: f32,
    exit: Direction,
    highlight: Highlight,
    scroll: Scroller,
    active_amount: Spring,
    press: Pulse,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            style: TimelineStyle::default(),
            icon: None,
            card: None,
            entries: Vec::new(),
            tops: Vec::new(),
            heights: Vec::new(),
            lines: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 560.0, 420.0),
            content: 0.0,
            focus: 0,
            active: true,
            settle: true,
            age: 10.0,
            exit: Direction::None,
            highlight: Highlight::default(),
            scroll: Scroller::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            press: Pulse::default(),
        }
    }
}

impl Timeline {
    pub fn set_entries(&mut self, entries: Vec<TimelineEntry>) {
        self.entries = entries;
        self.lines = vec![Cell::new(1); self.entries.len()];
        let count = self.entries.len() as i32;
        self.focus = self.focus.max(0).min((count - 1).max(0));
        if count > 0 && self.entries[self.focus as usize].group {
            let next = self.step(self.focus, 1);
            self.focus = if next >= 0 {
                next
            } else {
                self.step(self.focus, -1).max(0)
            };
        }
        self.relayout();
        self.retarget(true);
        self.settle = true;
    }

    pub fn entries(&self) -> &[TimelineEntry] {
        &self.entries
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.relayout();
        self.retarget(true);
        self.settle = true;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if index < 0 || index >= self.entries.len() as i32 || self.entries[index as usize].group {
            return;
        }
        self.focus = index;
        self.retarget(snap);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance: the rail draws itself and the entries follow it.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    /// Lays the feed out for these fonts now. Optional: wrapped bodies are
    /// measured whenever the feed is drawn and the layout follows on the next
    /// update, so only a feed that must be right on its very first frame needs
    /// this.
    pub fn measure(&mut self, fonts: &Fonts) {
        // A painter only measures here; the list it is given stays empty.
        let scratch = DrawList::default();
        let paint = Painter::new(&scratch, fonts, &self.style.base.theme, 0);
        self.lines = vec![Cell::new(1); self.entries.len()];
        for i in 0..self.entries.len() {
            if self.entries[i].group
                || self.entries[i].body.is_empty()
                || self.style.body_lines <= 0
            {
                continue;
            }
            let lines = wrap_body(
                &paint,
                &self.entries[i].body,
                self.style.body_size,
                self.body_room(),
                self.style.body_lines,
            );
            self.lines[i].set((lines.len() as i32).max(1));
        }
        self.relayout();
        self.retarget(true);
        self.settle = true;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.entries.is_empty() {
            return Event::None;
        }
        let x = self.bounds.cx();
        if input.nav != Direction::None {
            let mut next: i32 = -1;
            if input.nav == Direction::Up || input.nav == Direction::Down {
                next = self.step(
                    self.focus,
                    if input.nav == Direction::Down { 1 } else { -1 },
                );
            }
            if next < 0 {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.focus = next;
            self.retarget(false);
            let along = if self.entries.len() > 1 {
                self.focus as f32 / (self.entries.len() - 1) as f32
            } else {
                0.0
            };
            // Older entries sound lower: the feed runs down into the past.
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
                lerp(1.06, 0.94, along),
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) && !self.entries[self.focus as usize].group {
            self.press.trigger(1.0);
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

    /// The edge the focus left through on the last handle(), or Direction::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.relayout();
        self.retarget(self.settle);
        self.settle = false;
        self.highlight.update(dt, &self.style.base);
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        if self.entries.is_empty() || self.tops.len() != self.entries.len() {
            return;
        }
        let in_ = self.inner();
        let ink = inks(&paint, self.style.panel);
        let count = self.entries.len() as i32;
        let overflow = self.content > in_.h + 0.5;
        let scroll = self.scroll.offset();
        let rail = in_.x + self.rail_x();
        let text_left = rail + self.style.node_size * 0.5 + self.style.rail_gap;
        let right = in_.x + in_.w - self.style.padding;
        let half = self.style.node_size * 0.5;
        // How far down the rail has drawn itself, in content space.
        let plain = self.style.base.reduced_motion || self.style.draw_in <= 0.0;
        let tip = if plain {
            self.content + 100.0
        } else {
            cubic_out(self.age / self.style.draw_in) * (self.content + 40.0)
        };
        let fade = if plain {
            cubic_out(self.age / 0.2)
        } else {
            1.0
        };
        let node_y = |index: i32| -> f32 {
            self.tops[index as usize] + self.style.padding_y + self.title_line() * 0.5
        };
        // An entry appears as the rail's tip reaches its node.
        let appear = |index: i32| -> f32 {
            let at = if self.entries[index as usize].group {
                self.tops[index as usize]
            } else {
                node_y(index)
            };
            clamp01((tip - at) / 36.0) * fade
        };
        let visibility = |r: Rect| -> f32 {
            if overflow {
                row_visibility(r, in_, 0.5)
            } else {
                1.0
            }
        };
        let bleed = if self.style.highlight.kind == HighlightKind::Glow {
            30.0
        } else {
            10.0
        };
        let above = if overflow { 2.0 } else { bleed };
        list.push_clip(Rect::new(
            in_.x - bleed,
            in_.y - above,
            in_.w + 2.0 * bleed,
            in_.h + 2.0 * above,
        ));
        list.push_transform(1.0, 0.0, 0.0, in_.x, in_.y - scroll);
        {
            let mut look = self.style.highlight;
            look.grow -= 2.0 * self.press.value;
            draw_focus(
                canvas,
                &self.style.base,
                &self.highlight,
                look,
                self.active_amount.value,
                appear(self.focus),
            );
        }
        list.pop_transform();
        // The rail: one piece between each pair of neighbouring nodes, so a
        // group title interrupts it and a node never has a line through it.
        let rail_color = ink.muted.with_alpha(0.42 * fade);
        {
            let mut i: i32 = 0;
            while i + 1 < count {
                'next1: {
                    if self.entries[i as usize].group || self.entries[(i + 1) as usize].group {
                        break 'next1;
                    }
                    let from = node_y(i) + half + NODE_GAP;
                    let to = (node_y(i + 1) - half - NODE_GAP).min(tip);
                    if to - from < 1.0 {
                        break 'next1;
                    }
                    let y = in_.y + from - scroll;
                    list.rounded_rect(
                        Rect::new(
                            rail - self.style.rail_width * 0.5,
                            y,
                            self.style.rail_width,
                            to - from,
                        ),
                        if rounded(theme) {
                            self.style.rail_width * 0.5
                        } else {
                            0.0
                        },
                        rail_color,
                    );
                }
                i += 1;
            }
        }
        for i in 0..count {
            let entry = &self.entries[i as usize];
            let r = self.entry_rect(i);
            let shown = appear(i);
            let alpha = visibility(r) * shown;
            if alpha <= 0.0 || r.y > in_.y + in_.h || r.y + r.h < in_.y {
                continue;
            }
            list.push_opacity(alpha);
            if entry.group {
                let baseline = r.y + r.h - 12.0;
                let x = in_.x + self.style.padding;
                let width = paint.label(
                    &fit_label(&paint, &entry.title, self.style.group_size, right - x),
                    x,
                    baseline,
                    self.style.group_size,
                    ink.muted,
                    Align::Left,
                );
                if right - (x + width + 14.0) > 20.0 {
                    list.rounded_rect(
                        Rect::new(
                            x + width + 14.0,
                            baseline - self.style.group_size * 0.35,
                            right - (x + width + 14.0),
                            1.5,
                        ),
                        0.0,
                        rule_color(&paint, self.style.panel, 1.0),
                    );
                }
                list.pop_opacity();
                continue;
            }
            let focus = if i == self.focus {
                self.highlight
                    .coverage(Rect::new(0.0, self.tops[i as usize], in_.w, r.h))
                    * self.active_amount.value
            } else {
                0.0
            };
            let strong = Highlight::text_color_resting(
                &self.style.base,
                self.style.highlight,
                focus,
                ink.text,
            );
            let quiet = mix(ink.muted, strong, focus * 0.6);
            let tone = visible_on(
                theme,
                if entry.color.a > 0.0 {
                    entry.color
                } else {
                    status_color(theme, entry.status)
                },
                self.style.panel,
            );
            // ---- the node ----
            let cy = in_.y + node_y(i) - scroll;
            let pop = if self.style.base.reduced_motion {
                1.0
            } else {
                back_out(shown)
            };
            let radius = half * (1.0 + 0.22 * focus) * pop;
            if self.icon.is_some() {
                (self.icon.as_ref().unwrap())(
                    canvas,
                    Rect::new(rail - radius, cy - radius, 2.0 * radius, 2.0 * radius),
                    entry,
                    i,
                    focus,
                );
            } else {
                if focus > 0.01 {
                    draw_marker(
                        canvas,
                        theme,
                        rail,
                        cy,
                        radius + 5.0,
                        tone.with_alpha(0.28 * focus),
                    );
                }
                if self.style.node == TimelineNode::Filled {
                    draw_marker(canvas, theme, rail, cy, radius, tone);
                } else if rounded(theme) {
                    list.ring(rail, cy, radius, (radius * 0.34).max(3.0), tone);
                } else {
                    list.bordered_rect(
                        Rect::new(rail - radius, cy - radius, 2.0 * radius, 2.0 * radius),
                        0.0,
                        Color::new(tone.r, tone.g, tone.b, 0.0),
                        (radius * 0.34).max(3.0),
                        tone,
                    );
                }
            }
            // ---- the words ----
            let baseline =
                r.y + self.style.padding_y + self.title_line() * 0.5 + self.style.title_size * 0.35;
            let mut title_room = right - text_left;
            if !entry.time.is_empty() && self.style.time == TimelineTime::Column {
                let edge = in_.x + self.style.padding + self.style.time_width;
                paint.body(
                    &fit_body(
                        &paint,
                        &entry.time,
                        self.style.time_size,
                        self.style.time_width,
                    ),
                    edge,
                    baseline - (self.style.title_size - self.style.time_size) * 0.2,
                    self.style.time_size,
                    quiet,
                    Align::Right,
                );
            } else if !entry.time.is_empty() && self.style.time == TimelineTime::Line {
                let width = paint.body(
                    &fit_body(&paint, &entry.time, self.style.time_size, title_room * 0.45),
                    right,
                    baseline,
                    self.style.time_size,
                    quiet,
                    Align::Right,
                );
                title_room -= width + 14.0;
            }
            paint.label(
                &fit_label(
                    &paint,
                    &entry.title,
                    self.style.title_size,
                    title_room.max(30.0),
                ),
                text_left,
                baseline,
                self.style.title_size,
                strong,
                Align::Left,
            );
            let mut y = r.y + self.style.padding_y + self.title_line();
            if self.style.body_lines > 0 && !entry.body.is_empty() {
                let lines = wrap_body(
                    &paint,
                    &entry.body,
                    self.style.body_size,
                    self.body_room(),
                    self.style.body_lines,
                );
                self.lines[i as usize].set((lines.len() as i32).max(1));
                for line in &lines {
                    paint.body(
                        line,
                        text_left,
                        y + self.body_line() * 0.5 + self.style.body_size * 0.35,
                        self.style.body_size,
                        quiet,
                        Align::Left,
                    );
                    y += self.body_line();
                }
            }
            if entry.card_height > 0.0 && self.card.is_some() {
                (self.card.as_ref().unwrap())(
                    canvas,
                    Rect::new(
                        text_left,
                        r.y + r.h - self.style.padding_y - entry.card_height,
                        right - text_left,
                        entry.card_height,
                    ),
                    entry,
                    i,
                    focus,
                );
            }
            list.pop_opacity();
        }
        list.pop_clip();
        if self.style.scroll_thumb && overflow {
            let track = in_.h - 12.0;
            let size = (track * in_.h / self.content).max(30.0);
            let at = scroll / (self.content - in_.h).max(1.0);
            let x = in_.x + in_.w + 3.0;
            list.rounded_rect(
                Rect::new(x, in_.y + 6.0, 4.0, track),
                2.0,
                ink.muted.with_alpha(0.16),
            );
            list.rounded_rect(
                Rect::new(x, in_.y + 6.0 + (track - size) * clamp01(at), 4.0, size),
                2.0,
                ink.muted.with_alpha(0.7),
            );
        }
    }

    /// Where an entry is on screen right now (scroll applied).
    pub fn entry_rect(&self, index: i32) -> Rect {
        let in_ = self.inner();
        if index < 0 || index >= self.tops.len() as i32 {
            return in_;
        }
        let at = index as usize;
        Rect::new(
            in_.x,
            in_.y + self.tops[at] - self.scroll.offset(),
            in_.w,
            self.heights[at],
        )
    }

    fn inner(&self) -> Rect {
        if self.style.panel {
            return self.bounds.inset(self.style.panel_padding);
        }
        // Without a panel's padding the scroll thumb needs room of its own.
        Rect::new(
            self.bounds.x,
            self.bounds.y,
            self.bounds.w - (if self.style.scroll_thumb { 10.0 } else { 0.0 }),
            self.bounds.h,
        )
    }

    fn rail_x(&self) -> f32 {
        let column = if self.style.time == TimelineTime::Column {
            self.style.time_width + TIME_GAP
        } else {
            0.0
        };
        self.style.padding + column + self.style.node_size * 0.5
    }

    fn title_line(&self) -> f32 {
        self.style.title_size * 1.3
    }

    fn body_line(&self) -> f32 {
        self.style.body_size * 1.3
    }

    fn step(&self, from: i32, direction: i32) -> i32 {
        let count = self.entries.len() as i32;
        {
            let mut i = from + direction;
            while i >= 0 && i < count {
                if !self.entries[i as usize].group {
                    return i;
                }
                i += direction;
            }
        }
        -1
    }

    fn body_room(&self) -> f32 {
        let text_left = self.rail_x() + self.style.node_size * 0.5 + self.style.rail_gap;
        (self.inner().w - self.style.padding - text_left).max(20.0)
    }

    fn relayout(&mut self) {
        let count = self.entries.len();
        self.tops.resize_with(count, Default::default);
        self.heights.resize_with(count, Default::default);
        if self.lines.len() != count {
            self.lines = vec![Cell::new(1); count];
        }
        let mut y: f32 = 0.0;
        for i in 0..count {
            let entry = &self.entries[i];
            let mut h = self.style.group_height;
            if !entry.group {
                h = 2.0 * self.style.padding_y + self.title_line();
                if self.style.body_lines > 0 && !entry.body.is_empty() {
                    h += self.lines[i].get().max(1) as f32 * self.body_line();
                }
                if entry.card_height > 0.0 {
                    h += CARD_GAP + entry.card_height;
                }
            }
            self.tops[i] = y;
            self.heights[i] = h;
            y += h + self.style.entry_gap;
        }
        self.content = (y - self.style.entry_gap).max(0.0);
    }

    fn retarget(&mut self, snap: bool) {
        if self.entries.is_empty() {
            return;
        }
        let in_ = self.inner();
        let at = self.focus as usize;
        // Reveal the group title above the first entry of a group too.
        let under_group = self.focus > 0 && self.entries[at - 1].group;
        self.scroll.reveal(
            if under_group {
                self.tops[at - 1]
            } else {
                self.tops[at]
            },
            self.tops[at] + self.heights[at],
            in_.h,
            8.0,
            self.content,
        );
        if snap {
            self.scroll.position.snap(self.scroll.position.target);
        }
        let target = Rect::new(0.0, self.tops[at], in_.w, self.heights[at]);
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
    }
}

/// between an entry's text and its card
const CARD_GAP: f32 = 8.0;
/// the rail stops this far from a node
const NODE_GAP: f32 = 5.0;
/// between the time column and the rail
const TIME_GAP: f32 = 14.0;
fn rounded(theme: &Theme) -> bool {
    theme.corner == Corner::Round && theme.radius >= 2.0
}
