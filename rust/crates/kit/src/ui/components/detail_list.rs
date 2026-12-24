// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: DetailList, labelled values in three layouts.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_body, fit_label,
    play_cue, refuse,
};
use crate::ui::components::data_common::{
    draw_focus, draw_number, fit_number, inks, row_visibility, rule_color, visible_on,
};
use crate::ui::components::overlay::wrap_body;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::motion::{Pulse, Scroller};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

#[derive(Clone)]
pub struct DetailItem {
    pub label: String,
    pub value: String,
    /// a section title: only `label` is shown
    pub header: bool,
    /// takes the focus; confirm returns activated
    pub focusable: bool,
    /// the value is set in the number face (one line)
    pub numeric: bool,
    /// the value's colour; alpha 0: the text colour
    pub color: Color,
    /// yours
    pub tag: i32,
}

impl Default for DetailItem {
    fn default() -> Self {
        Self {
            label: String::new(),
            value: String::new(),
            header: false,
            focusable: false,
            numeric: false,
            color: Color::new(0.0, 0.0, 0.0, 0.0),
            tag: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DetailLayout {
    /// label left, value right, one pair per row
    #[default]
    Rows,
    /// label above its value
    Stacked,
    /// `columns` columns of stacked pairs
    Grid,
}

impl DetailLayout {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Rows, Self::Stacked, Self::Grid];
}

#[derive(Clone, Copy)]
pub struct DetailListStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub layout: DetailLayout,
    /// DetailLayout::grid
    pub columns: i32,
    /// the least height of a pair in the rows layout
    pub row_height: f32,
    /// a section title
    pub header_height: f32,
    /// inside a pair, left and right
    pub padding: f32,
    /// above and below the text of a pair
    pub padding_y: f32,
    /// between pairs
    pub gap: f32,
    /// between grid columns
    pub column_gap: f32,
    /// between the panel and the pairs (panel = true)
    pub panel_padding: f32,
    /// rows layout: the label's share of the width
    pub label_share: f32,
    /// stacked and grid: between a label and its value
    pub stack_gap: f32,
    pub label_size: f32,
    pub value_size: f32,
    pub header_size: f32,
    /// of a value: 1 cuts it with "...", more wraps it
    pub max_lines: i32,
    pub highlight: HighlightStyle,
    /// a themed panel behind the list
    pub panel: bool,
    /// hairlines between pairs (rows and stacked layouts)
    pub dividers: bool,
    /// shown only when the pairs overflow
    pub scroll_thumb: bool,
    /// edges that hand the focus back to the screen
    pub exits: EdgeExits,
}

impl Default for DetailListStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            layout: DetailLayout::Rows,
            columns: 2,
            row_height: 46.0,
            header_height: 44.0,
            padding: 16.0,
            padding_y: 9.0,
            gap: 2.0,
            column_gap: 20.0,
            panel_padding: 12.0,
            label_share: 0.4,
            stack_gap: 4.0,
            label_size: 19.0,
            value_size: 22.0,
            header_size: 17.0,
            max_lines: 2,
            highlight: HighlightStyle::default(),
            panel: true,
            dividers: true,
            scroll_thumb: true,
            exits: EdgeExits::default(),
        }
    }
}

/// Key and value pairs: an "About" page, a spec sheet, the details of a save.
/// Sections have titles, long values wrap or are cut, and rows marked
/// focusable can be confirmed (to copy a value, to open what it names).
///
///   ui::DetailList about;
///   about.style.layout = ui::DetailLayout::grid;
///   about.set_items({{"System", "", true}, {"Version", "1.4.2"}, {"Build", "8841", false, true}});
///   about.set_bounds({96, 300, 640, 320});
///   ...
///   if (about.handle(input, feedback) == ui::Event::activated) copy(about.focus());
#[derive(Clone)]
pub struct DetailList {
    pub style: DetailListStyle,
    /// draws a value instead of its text (the slot gets one line's height)
    pub value: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &DetailItem, i32, f32)>>,
    items: Vec<DetailItem>,
    /// in content space
    rects: Vec<Rect>,
    /// How many lines each value takes in the theme's face. Only drawing has
    /// the fonts, so draw() notes the counts and the next update() lays the
    /// list out with them. A measurement, not state.
    lines: Vec<Cell<i32>>,
    bounds: Rect,
    content: f32,
    focus: i32,
    active: bool,
    /// the next layout places the highlight without a glide
    settle: bool,
    age: f32,
    exit: Direction,
    highlight: Highlight,
    scroll: Scroller,
    active_amount: Spring,
    press: Pulse,
}

impl Default for DetailList {
    fn default() -> Self {
        Self {
            style: DetailListStyle::default(),
            value: None,
            items: Vec::new(),
            rects: Vec::new(),
            lines: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 560.0, 360.0),
            content: 0.0,
            focus: -1,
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

impl DetailList {
    pub fn set_items(&mut self, items: Vec<DetailItem>) {
        self.items = items;
        self.lines = vec![Cell::new(1); self.items.len()];
        let count = self.items.len() as i32;
        if self.focus >= count || self.focus >= 0 && !self.items[self.focus as usize].focusable {
            self.focus = -1;
        }
        if self.focus < 0 {
            for i in 0..count {
                if self.items[i as usize].focusable && !self.items[i as usize].header {
                    self.focus = i;
                    break;
                }
            }
        }
        self.relayout();
        self.retarget(true);
        self.settle = true;
    }

    pub fn items(&self) -> &[DetailItem] {
        &self.items
    }

    pub fn item(&mut self, index: i32) -> &mut DetailItem {
        &mut self.items[index as usize]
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

    /// The focused item, or -1 when nothing is focusable.
    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if index < 0 || index >= self.items.len() as i32 || !self.items[index as usize].focusable {
            return;
        }
        self.focus = index;
        self.retarget(snap);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    /// Lays the list out for these fonts now. Optional: wrapped values are
    /// measured whenever the list is drawn and the layout follows on the next
    /// update, so only a list that must be right on its very first frame (or
    /// that is laid out without being drawn) needs this.
    pub fn measure(&mut self, fonts: &Fonts) {
        // A painter only measures here; the list it is given stays empty.
        let scratch = DrawList::default();
        self.relayout(); // the widths, which do not depend on the line counts
        let theme = self.style.base.theme;
        let paint = Painter::new(&scratch, fonts, &theme, 0);
        for i in 0..self.items.len() {
            self.lines[i].set(self.count_lines(&paint, i as i32));
        }
        self.relayout();
        self.retarget(true);
        self.settle = true;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.items.is_empty() {
            return Event::None;
        }
        let x = self.bounds.cx();
        if input.nav != Direction::None {
            let leave = |list: &mut Self, feedback: &mut Feedback| -> Event {
                if list.style.exits.allows(input.nav) {
                    list.exit = input.nav;
                    return Event::None;
                }
                refuse(
                    feedback,
                    &list.style.base,
                    input,
                    list.highlight.refusal(),
                    x,
                )
            };
            if self.focus < 0 {
                // Nothing to focus: up and down read the sheet by scrolling it.
                if input.nav != Direction::Up && input.nav != Direction::Down {
                    return leave(self, feedback);
                }
                let limit = (self.content - self.inner().h).max(0.0);
                let step = self.style.row_height * 1.5;
                let wanted = (self.scroll.position.target
                    + (if input.nav == Direction::Down {
                        step
                    } else {
                        -step
                    }))
                .max(0.0)
                .min(limit);
                if (wanted - self.scroll.position.target).abs() < 1.0 {
                    return leave(self, feedback);
                }
                self.scroll.position.target = wanted;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.move_,
                    x,
                    1.0,
                    0.7,
                );
                return Event::Moved;
            }
            let next = self.neighbour(input.nav);
            if next < 0 {
                return leave(self, feedback);
            }
            self.focus = next;
            self.retarget(false);
            let along = if self.content > 0.0 {
                self.rects[self.focus as usize].y / self.content
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
                lerp(1.05, 0.95, along),
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) && self.focus >= 0 {
            self.press.trigger(1.0);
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

    /// The edge the focus left through on the last handle(), or Direction::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        // Line counts noted by the last draw may have changed the heights.
        self.relayout();
        self.retarget(self.settle);
        self.settle = false;
        self.highlight.update(dt, &self.style.base);
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 5.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        if self.items.is_empty() || self.rects.len() != self.items.len() {
            return;
        }
        let in_ = self.inner();
        let ink = inks(&paint, self.style.panel);
        let overflow = self.content > in_.h + 0.5;
        let rows = self.style.layout == DetailLayout::Rows;
        let lh = self.line_height();
        let count = self.items.len() as i32;
        let mark = visible_on(
            theme,
            if theme.focus.a > 0.6 {
                theme.focus
            } else {
                theme.primary
            },
            self.style.panel,
        );
        let entrance = |index: i32| -> f32 {
            if self.style.base.reduced_motion {
                return cubic_out(self.age / 0.2);
            }
            stagger(self.age, index, 0.025, 0.32)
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
        if self.focus >= 0 {
            list.push_transform(1.0, 0.0, 0.0, in_.x, in_.y - self.scroll.offset());
            let mut look = self.style.highlight;
            look.grow -= 2.0 * (self.press.value * 2.0).min(1.0);
            draw_focus(
                canvas,
                &self.style.base,
                &self.highlight,
                look,
                self.active_amount.value,
                entrance(self.focus),
            );
            list.pop_transform();
        }
        for i in 0..count {
            let item = &self.items[i as usize];
            let r = self.item_rect(i);
            let shown = entrance(i);
            let alpha = visibility(r) * shown;
            if alpha <= 0.0 || r.y > in_.y + in_.h || r.y + r.h < in_.y {
                continue;
            }
            list.push_opacity(alpha);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if self.style.base.reduced_motion {
                    0.0
                } else {
                    12.0 * (1.0 - shown)
                },
            );
            if item.header {
                let baseline = r.y + r.h - 14.0;
                let width = paint.label(
                    &fit_label(
                        &paint,
                        &item.label,
                        self.style.header_size,
                        r.w - 2.0 * self.style.padding,
                    ),
                    r.x + self.style.padding,
                    baseline,
                    self.style.header_size,
                    ink.muted,
                    Align::Left,
                );
                let from = r.x + self.style.padding + width + 14.0;
                let to = r.x + r.w - self.style.padding;
                if to - from > 20.0 {
                    list.rounded_rect(
                        Rect::new(
                            from,
                            baseline - self.style.header_size * 0.35,
                            to - from,
                            1.5,
                        ),
                        0.0,
                        rule_color(&paint, self.style.panel, 1.0),
                    );
                }
                list.pop_transform();
                list.pop_opacity();
                continue;
            }
            let slot = self.rects[i as usize];
            let focus = if self.focus == i {
                self.highlight.coverage(slot) * self.active_amount.value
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
            let flash = if self.focus == i {
                (self.press.value * 1.6).min(1.0)
            } else {
                0.0
            };
            let mut value_ink = if item.color.a > 0.0 {
                visible_on(theme, item.color, self.style.panel)
            } else {
                strong
            };
            if self.style.highlight.kind == HighlightKind::Fill {
                value_ink = mix(value_ink, strong, focus);
            } else {
                value_ink = mix(value_ink, mark, flash);
            }
            let left = r.x + self.style.padding;
            let mut right = r.x + r.w - self.style.padding;
            if item.focusable {
                let cy = if rows {
                    r.cy()
                } else {
                    r.y + self.style.padding_y + self.style.label_size * 0.5
                };
                draw_copy_mark(
                    list,
                    right - 9.0,
                    cy,
                    mix(quiet.with_alpha(0.7), mark, flash),
                );
                if rows {
                    right -= COPY_MARK;
                }
            }
            // Where the value goes, and how wide it may be.
            let label_room = if rows {
                (r.w - 2.0 * self.style.padding) * self.style.label_share
            } else {
                right - left - (if item.focusable { COPY_MARK } else { 0.0 })
            };
            let room = self.value_room(i);
            let value_left = if rows { right - room } else { left };
            let one_line = item.numeric || self.style.max_lines <= 1 || self.value.is_some();
            let mut lines: Vec<String> = Vec::new();
            if !one_line {
                lines = wrap_body(
                    &paint,
                    &item.value,
                    self.style.value_size,
                    room,
                    self.style.max_lines,
                );
            }
            let line_count = if one_line {
                1
            } else {
                (lines.len() as i32).max(1)
            };
            self.lines[i as usize].set(line_count);
            let text_h = line_count as f32 * lh;
            let first: f32; // baseline of the value's first line
            if rows {
                first = r.cy() - text_h * 0.5 + lh * 0.5 + self.style.value_size * 0.35;
                paint.label(
                    &fit_label(&paint, &item.label, self.style.label_size, label_room),
                    left,
                    r.cy() - text_h * 0.5 + lh * 0.5 + self.style.label_size * 0.35,
                    self.style.label_size,
                    quiet,
                    Align::Left,
                );
            } else {
                let top = r.y + self.style.padding_y;
                paint.label(
                    &fit_label(&paint, &item.label, self.style.label_size, label_room),
                    left,
                    top + self.style.label_size * 0.86,
                    self.style.label_size,
                    quiet,
                    Align::Left,
                );
                first = top
                    + self.style.label_size * 1.15
                    + self.style.stack_gap
                    + lh * 0.5
                    + self.style.value_size * 0.35;
            }
            let align = if rows { Align::Right } else { Align::Left };
            let at = if rows { right } else { value_left };
            if self.value.is_some() {
                (self.value.as_ref().unwrap())(
                    canvas,
                    Rect::new(
                        value_left,
                        first - self.style.value_size * 0.35 - lh * 0.5,
                        room,
                        lh,
                    ),
                    item,
                    i,
                    focus,
                );
            } else if item.numeric {
                draw_number(
                    &paint,
                    list,
                    &fit_number(&paint, &item.value, self.style.value_size, room),
                    at,
                    first,
                    self.style.value_size,
                    value_ink,
                    align,
                );
            } else if one_line {
                paint.body(
                    &fit_body(&paint, &item.value, self.style.value_size, room),
                    at,
                    first,
                    self.style.value_size,
                    value_ink,
                    align,
                );
            } else {
                for k in 0..lines.len() {
                    paint.body(
                        &lines[k],
                        at,
                        first + k as f32 * lh,
                        self.style.value_size,
                        value_ink,
                        align,
                    );
                }
            }
            let last = i + 1 >= count || self.items[(i + 1) as usize].header;
            if self.style.dividers && self.style.layout != DetailLayout::Grid && !last {
                list.rounded_rect(
                    Rect::new(
                        r.x + self.style.padding,
                        r.y + r.h + self.style.gap * 0.5 - 0.75,
                        r.w - 2.0 * self.style.padding,
                        1.5,
                    ),
                    0.0,
                    rule_color(&paint, self.style.panel, 1.0),
                );
            }
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_clip();
        if self.style.scroll_thumb && overflow {
            let track = in_.h - 12.0;
            let size = (track * in_.h / self.content).max(30.0);
            let at = self.scroll.offset() / (self.content - in_.h).max(1.0);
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

    /// Where an item is on screen right now (scroll applied).
    pub fn item_rect(&self, index: i32) -> Rect {
        let in_ = self.inner();
        if index < 0 || index >= self.rects.len() as i32 {
            return in_;
        }
        let r = self.rects[index as usize];
        Rect::new(in_.x + r.x, in_.y + r.y - self.scroll.offset(), r.w, r.h)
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

    fn relayout(&mut self) {
        let in_ = self.inner();
        let count = self.items.len();
        self.rects.resize_with(count, Default::default);
        if self.lines.len() != count {
            self.lines = vec![Cell::new(1); count];
        }
        let line_height = self.line_height();
        let (style, lines) = (&self.style, &self.lines);
        let height = |i: usize| -> f32 {
            let text = lines[i].get().max(1) as f32 * line_height;
            if style.layout == DetailLayout::Rows {
                return style.row_height.max(text + 2.0 * style.padding_y);
            }
            style.label_size * 1.15 + style.stack_gap + text + 2.0 * style.padding_y
        };
        let mut y: f32 = 0.0;
        if self.style.layout == DetailLayout::Grid {
            let columns = self.style.columns.max(1);
            let width = (in_.w - self.style.column_gap * (columns - 1) as f32) / columns as f32;
            let mut i: usize = 0;
            while i < count {
                if self.items[i].header {
                    self.rects[i] = Rect::new(0.0, y, in_.w, self.style.header_height);
                    y += self.style.header_height + self.style.gap;
                    i += 1;
                    continue;
                }
                // One row of the grid is as tall as its tallest pair.
                let mut end = i;
                let mut tallest: f32 = 0.0;
                while end < count && !self.items[end].header && end - i < columns as usize {
                    tallest = tallest.max(height(end));
                    end += 1;
                }
                for k in i..end {
                    self.rects[k] = Rect::new(
                        (k - i) as f32 * (width + self.style.column_gap),
                        y,
                        width,
                        tallest,
                    );
                }
                y += tallest + self.style.gap;
                i = end;
            }
        } else {
            for i in 0..count {
                let h = if self.items[i].header {
                    self.style.header_height
                } else {
                    height(i)
                };
                self.rects[i] = Rect::new(0.0, y, in_.w, h);
                y += h + self.style.gap;
            }
        }
        self.content = (y - self.style.gap).max(0.0);
    }

    fn retarget(&mut self, snap: bool) {
        let in_ = self.inner();
        if self.focus >= 0 && self.focus < self.rects.len() as i32 {
            let r = self.rects[self.focus as usize];
            // Reveal the section title above the first pair of a section too.
            let under_header = self.focus > 0 && self.items[(self.focus - 1) as usize].header;
            let top = if under_header {
                self.rects[(self.focus - 1) as usize].y
            } else {
                r.y
            };
            self.scroll.reveal(top, r.y + r.h, in_.h, 6.0, self.content);
            self.highlight.target(r);
            if snap {
                self.highlight.snap(r);
            }
        } else {
            self.scroll.position.target = self
                .scroll
                .position
                .target
                .max(0.0)
                .min((self.content - in_.h).max(0.0));
        }
        if snap {
            self.scroll.position.snap(self.scroll.position.target);
        }
    }

    fn neighbour(&self, direction: Direction) -> i32 {
        if self.focus < 0 {
            return -1;
        }
        let from = self.rects[self.focus as usize];
        let mut best: i32 = -1;
        let mut best_score: f32 = 0.0;
        for i in 0..self.items.len() {
            if i as i32 == self.focus || !self.items[i].focusable || self.items[i].header {
                continue;
            }
            let to = self.rects[i];
            let along: f32;
            let across: f32 = match direction {
                Direction::Up => {
                    along = from.y - (to.y + to.h);
                    (to.cx() - from.cx()).abs()
                }
                Direction::Down => {
                    along = to.y - (from.y + from.h);
                    (to.cx() - from.cx()).abs()
                }
                Direction::Left => {
                    along = from.x - (to.x + to.w);
                    (to.cy() - from.cy()).abs()
                }
                Direction::Right => {
                    along = to.x - (from.x + from.w);
                    (to.cy() - from.cy()).abs()
                }
                Direction::None => {
                    return -1;
                }
            };
            // Sideways moves stay in their row; a pair that overlaps the focused
            // one along the axis of travel is not "in that direction".
            let sideways = direction == Direction::Left || direction == Direction::Right;
            if along < -0.5 || sideways && across > 1.0 {
                continue;
            }
            let score = along + 3.0 * across;
            if best < 0 || score < best_score {
                best = i as i32;
                best_score = score;
            }
        }
        best
    }

    fn line_height(&self) -> f32 {
        self.style.value_size * 1.26
    }

    fn value_room(&self, index: i32) -> f32 {
        let item = &self.items[index as usize];
        let inside = self.rects[index as usize].w - 2.0 * self.style.padding;
        if self.style.layout != DetailLayout::Rows {
            return inside.max(20.0);
        }
        let mark = if item.focusable { COPY_MARK } else { 0.0 };
        (inside - mark - inside * self.style.label_share - 14.0).max(20.0)
    }

    fn count_lines(&self, paint: &Painter<'_>, index: i32) -> i32 {
        let item = &self.items[index as usize];
        if item.header || item.numeric || self.style.max_lines <= 1 || self.value.is_some() {
            return 1;
        }
        let lines = wrap_body(
            paint,
            &item.value,
            self.style.value_size,
            self.value_room(index),
            self.style.max_lines,
        );
        (lines.len() as i32).max(1)
    }
}

/// room a focusable pair keeps for its mark
const COPY_MARK: f32 = 26.0;
/// Two offset squares: "this value can be taken".
fn draw_copy_mark(list: &DrawList, cx: f32, cy: f32, color: Color) {
    let clear = Color::new(color.r, color.g, color.b, 0.0);
    list.bordered_rect(
        Rect::new(cx - 7.0, cy - 7.0, 10.0, 10.0),
        2.0,
        clear,
        1.5,
        color,
    );
    list.bordered_rect(
        Rect::new(cx - 3.0, cy - 3.0, 10.0, 10.0),
        2.0,
        clear,
        1.5,
        color,
    );
}
