// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: ListView, a scrolling list with a gliding highlight.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_body, fit_label,
    play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::upper;
use crate::ui::motion::{Pulse, Scroller};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone)]
pub struct ListItem {
    pub title: String,
    /// second line; empty for a one-line row
    pub subtitle: String,
    /// right-aligned text
    pub value: String,
    /// a small pill before the value ("NEW", "3")
    pub badge: String,
    /// a leading dot, when alpha > 0
    pub swatch: Color,
    /// "this opens something"
    pub chevron: bool,
    /// focusable, but refuses confirm
    pub disabled: bool,
    /// a section title: skipped by the focus
    pub header: bool,
    /// yours
    pub tag: i32,
}

impl Default for ListItem {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            value: String::new(),
            badge: String::new(),
            swatch: Color::new(0.0, 0.0, 0.0, 0.0),
            chevron: false,
            disabled: false,
            header: false,
            tag: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct ListStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub row_height: f32,
    pub header_height: f32,
    /// between rows
    pub gap: f32,
    /// inside a row, left and right
    pub padding: f32,
    /// room reserved for the `leading` slot
    pub leading_width: f32,
    /// between the panel and the rows (panel = true)
    pub panel_padding: f32,
    pub title_size: f32,
    pub subtitle_size: f32,
    pub value_size: f32,
    pub header_size: f32,
    pub highlight: HighlightStyle,
    /// a themed panel behind the whole list
    pub panel: bool,
    /// every row is a themed surface of its own
    pub cards: bool,
    /// hairlines between rows
    pub dividers: bool,
    /// shown only when the list overflows
    pub scroll_thumb: bool,
    /// past the last row comes the first
    pub wrap: bool,
    /// the focused row's text moves this far right
    pub focus_shift: f32,
    /// rows fade over this share of a row at the clip edges
    pub edge_fade: f32,
    /// seconds between rows arriving; 0 for none
    pub entrance_step: f32,
    pub pitch_by_position: bool,
}

impl Default for ListStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            row_height: 76.0,
            header_height: 52.0,
            gap: 6.0,
            padding: 26.0,
            leading_width: 0.0,
            panel_padding: 14.0,
            title_size: 28.0,
            subtitle_size: 20.0,
            value_size: 24.0,
            header_size: 18.0,
            highlight: HighlightStyle::default(),
            panel: false,
            cards: false,
            dividers: false,
            scroll_thumb: true,
            wrap: false,
            focus_shift: 8.0,
            edge_fade: 0.8,
            entrance_step: 0.03,
            pitch_by_position: true,
        }
    }
}

/// A vertical list: one focus that glides, spring scrolling that follows it,
/// rows that fade at the edges, soft refusals at both ends.
///
///   ui::ListView list;
///   list.style.theme = theme;                       // any ui::Theme
///   list.style.highlight.kind = ui::HighlightKind::bar;
///   list.set_items({{"Continue"}, {"Options", "Sound, display, controller"}});
///   list.set_bounds({96, 240, 720, 600});
///   ...
///   if (list.handle(input, feedback) == ui::Event::activated) open(list.focus());
///   list.update(dt);
///   list.draw(canvas);
#[derive(Clone)]
pub struct ListView {
    pub style: ListStyle,
    /// draws into the first style.leading_width pixels of a row
    pub leading: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &ListItem, i32, f32)>>,
    /// replaces the value, badge and chevron
    pub trailing: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &ListItem, i32, f32)>>,
    /// replaces everything inside a row (the highlight stays)
    pub content: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &ListItem, i32, f32)>>,
    items: Vec<ListItem>,
    tops: Vec<f32>,
    bounds: Rect,
    focus: i32,
    active: bool,
    age: f32,
    highlight: Highlight,
    scroll: Scroller,
    active_amount: Spring,
    press: Pulse,
}

impl Default for ListView {
    fn default() -> Self {
        Self {
            style: ListStyle::default(),
            leading: None,
            trailing: None,
            content: None,
            items: Vec::new(),
            tops: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 600.0, 400.0),
            focus: 0,
            active: true,
            age: 10.0,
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

impl ListView {
    pub fn set_items(&mut self, items: Vec<ListItem>) {
        self.items = items;
        self.tops.clear();
        let mut y: f32 = 0.0;
        for i in 0..self.items.len() {
            self.tops.push(y);
            y += self.row_size(i as i32) + self.style.gap;
        }
        let count = self.items.len() as i32;
        self.focus = self.focus.max(0).min((count - 1).max(0));
        if count > 0 && self.items[self.focus as usize].header {
            self.focus = self.step(self.focus, 1).max(0);
        }
        self.retarget(true);
    }

    pub fn items(&self) -> &[ListItem] {
        &self.items
    }

    pub fn item(&mut self, index: i32) -> &mut ListItem {
        &mut self.items[index as usize]
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.retarget(true);
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    /// Moves the focus without sound; snap skips the glide (use it on open).
    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.items.is_empty() {
            return;
        }
        self.focus = index.max(0).min(self.items.len() as i32 - 1);
        self.retarget(snap);
    }

    /// An inactive list keeps a faint highlight and ignores nothing by itself:
    /// simply do not call handle() while another component has the focus.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if self.items.is_empty() {
            return Event::None;
        }
        let x = self.bounds.cx();
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let direction = if input.nav == Direction::Down { 1 } else { -1 };
            let mut next = self.step(self.focus, direction);
            if next < 0 && self.style.wrap && !input.nav_repeat {
                next = self.step(
                    if direction > 0 {
                        -1
                    } else {
                        self.items.len() as i32
                    },
                    direction,
                );
            }
            if next < 0 || next == self.focus {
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
            let along = if self.items.len() > 1 {
                self.focus as f32 / (self.items.len() - 1) as f32
            } else {
                0.0
            };
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                x,
                if self.style.pitch_by_position {
                    lerp(1.05, 0.95, along)
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) {
            if self.items[self.focus as usize].disabled {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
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

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.highlight.update(dt, &self.style.base);
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_with(
            canvas,
            self.content.as_deref(),
            self.leading.as_deref(),
            self.trailing.as_deref(),
        );
    }

    /// draw() with callbacks for this call only, so they may borrow the caller.
    pub fn draw_with(
        &self,
        canvas: &Canvas<'_>,
        content: Option<&dyn Fn(&Canvas<'_>, Rect, &ListItem, i32, f32)>,
        leading: Option<&dyn Fn(&Canvas<'_>, Rect, &ListItem, i32, f32)>,
        trailing: Option<&dyn Fn(&Canvas<'_>, Rect, &ListItem, i32, f32)>,
    ) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        if self.items.is_empty() {
            return;
        }
        let in_ = self.inner();
        let scroll = self.scroll.offset();
        let overflow = self.content_height() > in_.h + 0.5;
        // The clip is a little taller than the rows so a ring or a glow around
        // the first and last row is not cut.
        let bleed = if self.style.highlight.kind == HighlightKind::Glow {
            30.0_f32
        } else {
            10.0
        };
        // A list that scrolls keeps a smaller margin: enough for a ring, and the
        // rows passing through it are already faded.
        let above = if overflow { bleed.min(9.0) } else { bleed };
        list.push_clip(Rect::new(
            in_.x - bleed,
            in_.y - above,
            in_.w + 2.0 * bleed,
            in_.h + 2.0 * above,
        ));
        // How visible a row is: 1 inside the view, fading as it is cut.
        let visibility = |row: Rect| -> f32 {
            if !overflow || self.style.edge_fade <= 0.0 {
                return 1.0;
            }
            // A row is invisible until a fifth of it shows, so a sliver of its
            // second line never peeks over the edge.
            let shown = (row.y + row.h - in_.y).min(in_.y + in_.h - row.y);
            clamp01((shown - row.h * 0.2) / (row.h * self.style.edge_fade))
        };
        let entrance = |index: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || self.style.base.reduced_motion {
                return cubic_out(self.age / 0.2);
            }
            stagger(self.age, index, self.style.entrance_step, 0.32)
        };
        let count = self.items.len() as i32;
        if self.style.cards || self.style.dividers {
            for i in 0..count {
                let item = &self.items[i as usize];
                let row = self.row_rect(i);
                let alpha = visibility(row) * entrance(i);
                if item.header || alpha <= 0.0 {
                    continue;
                }
                list.push_opacity(alpha);
                if self.style.cards {
                    paint.surface(
                        row,
                        paint.control_radius(row),
                        theme.surface_high,
                        theme.outline,
                        1.0,
                        -1.0,
                    );
                } else if i + 1 < count && !self.items[(i + 1) as usize].header {
                    list.rounded_rect(
                        Rect::new(
                            row.x + self.style.padding,
                            row.y + row.h + self.style.gap * 0.5 - 0.75,
                            row.w - 2.0 * self.style.padding,
                            1.5,
                        ),
                        0.0,
                        theme.text_muted.with_alpha(0.22),
                    );
                }
                list.pop_opacity();
            }
        }
        // The highlight is kept in content space; bring it to the screen here.
        list.push_transform(1.0, 0.0, 0.0, in_.x, in_.y - scroll);
        let amount = (0.35 + 0.65 * self.active_amount.value) * entrance(self.focus);
        {
            let mut look = self.style.highlight;
            look.grow -= 2.0 * self.press.value; // a press pushes it in for a moment
            self.highlight.draw(canvas, &self.style.base, look, amount);
        }
        list.pop_transform();
        for i in 0..count {
            let item = &self.items[i as usize];
            let row = self.row_rect(i);
            let in_amount = entrance(i);
            let alpha = visibility(row) * in_amount;
            if alpha <= 0.0 || row.y > in_.y + in_.h || row.y + row.h < in_.y {
                continue;
            }
            list.push_opacity(alpha);
            let slide = if self.style.base.reduced_motion {
                0.0
            } else {
                18.0 * (1.0 - in_amount)
            };
            list.push_transform(1.0, 0.0, 0.0, 0.0, slide);
            if item.header {
                paint.label(
                    &upper(&item.title),
                    row.x + self.style.padding,
                    row.y + row.h - 14.0,
                    self.style.header_size,
                    if self.style.panel || self.style.cards {
                        theme.text_muted
                    } else {
                        paint.page_text_muted()
                    },
                    Align::Left,
                );
            } else {
                let focus = self
                    .highlight
                    .coverage(Rect::new(0.0, self.row_top(i), in_.w, row.h))
                    * self.active_amount.value;
                if let Some(content) = content {
                    content(canvas, row, item, i, focus);
                } else {
                    // Rows without a surface of their own sit on the page, and a
                    // theme may use other text colours there.
                    let on_page = !self.style.panel && !self.style.cards;
                    let mut ink = Highlight::text_color_resting(
                        &self.style.base,
                        self.style.highlight,
                        focus,
                        if on_page {
                            paint.page_text()
                        } else {
                            theme.text
                        },
                    );
                    let mut quiet = mix(
                        if on_page {
                            paint.page_text_muted()
                        } else {
                            theme.text_muted
                        },
                        ink,
                        focus * 0.6,
                    );
                    if item.disabled {
                        ink = ink.with_alpha(0.42);
                        quiet = quiet.with_alpha(0.42);
                    }
                    let mut left = row.x + self.style.padding;
                    let mut right = row.x + row.w - self.style.padding;
                    if self.style.leading_width > 0.0 {
                        if let Some(leading) = leading {
                            leading(
                                canvas,
                                Rect::new(left, row.y, self.style.leading_width, row.h),
                                item,
                                i,
                                focus,
                            );
                        }
                        left += self.style.leading_width + 18.0;
                    } else if item.swatch.a > 0.0 {
                        list.circle(left + 8.0, row.cy(), 8.0, item.swatch);
                        left += 34.0;
                    }
                    left += if self.style.base.reduced_motion {
                        0.0
                    } else {
                        self.style.focus_shift * focus
                    };
                    if let Some(trailing) = trailing {
                        trailing(canvas, row, item, i, focus);
                        right -= row.h; // a square at the end is the slot's to use
                    } else {
                        if item.chevron {
                            let cx = right - 7.0 + 4.0 * focus;
                            list.line(cx - 5.0, row.cy() - 9.0, cx + 4.0, row.cy(), 2.5, quiet);
                            list.line(cx + 4.0, row.cy(), cx - 5.0, row.cy() + 9.0, 2.5, quiet);
                            right -= 30.0;
                        }
                        if !item.value.is_empty() {
                            right -= paint.label(
                                &item.value,
                                right,
                                row.cy() + self.style.value_size * 0.34,
                                self.style.value_size,
                                quiet,
                                Align::Right,
                            );
                            right -= 18.0;
                        }
                        if !item.badge.is_empty() {
                            let size = self.style.subtitle_size * 0.9;
                            let width = paint.label_width(&item.badge, size) + 24.0;
                            let pill = Rect::new(right - width, row.cy() - 15.0, width, 30.0);
                            paint.fill(
                                pill,
                                if theme.pill_chips {
                                    15.0
                                } else {
                                    theme.radius.min(15.0)
                                },
                                theme.accent,
                            );
                            paint.label(
                                &item.badge,
                                pill.cx(),
                                pill.cy() + size * 0.34,
                                size,
                                Painter::on(theme.accent),
                                Align::Center,
                            );
                            right -= width + 18.0;
                        }
                    }
                    let room = (right - left).max(40.0);
                    if item.subtitle.is_empty() {
                        paint.label(
                            &fit_label(&paint, &item.title, self.style.title_size, room),
                            left,
                            row.cy() + self.style.title_size * 0.34,
                            self.style.title_size,
                            ink,
                            Align::Left,
                        );
                    } else {
                        let block = self.style.title_size + self.style.subtitle_size * 1.25;
                        let first = row.cy() - block * 0.5 + self.style.title_size * 0.84;
                        paint.label(
                            &fit_label(&paint, &item.title, self.style.title_size, room),
                            left,
                            first,
                            self.style.title_size,
                            ink,
                            Align::Left,
                        );
                        paint.body(
                            &fit_body(&paint, &item.subtitle, self.style.subtitle_size, room),
                            left,
                            first + self.style.subtitle_size * 1.3,
                            self.style.subtitle_size,
                            quiet,
                            Align::Left,
                        );
                    }
                }
            }
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_clip();
        if self.style.scroll_thumb && overflow {
            let track = in_.h - 16.0;
            let size = (track * in_.h / self.content_height()).max(36.0);
            let travel = track - size;
            let at = scroll / (self.content_height() - in_.h).max(1.0);
            let x = in_.x + in_.w + 8.0;
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0, 4.0, track),
                2.0,
                theme.text_muted.with_alpha(0.16),
            );
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0 + travel * clamp01(at), 4.0, size),
                2.0,
                theme.text_muted.with_alpha(0.7),
            );
        }
    }

    /// Where a row is on screen right now (scroll applied).
    pub fn row_rect(&self, index: i32) -> Rect {
        let in_ = self.inner();
        Rect::new(
            in_.x,
            in_.y + self.row_top(index) - self.scroll.offset(),
            in_.w,
            self.row_size(index),
        )
    }

    fn inner(&self) -> Rect {
        if self.style.panel {
            self.bounds.inset(self.style.panel_padding)
        } else {
            self.bounds
        }
    }

    fn row_top(&self, index: i32) -> f32 {
        self.tops[index as usize]
    }

    fn row_size(&self, index: i32) -> f32 {
        if self.items[index as usize].header {
            self.style.header_height
        } else {
            self.style.row_height
        }
    }

    fn content_height(&self) -> f32 {
        if self.items.is_empty() {
            return 0.0;
        }
        let last = self.items.len() as i32 - 1;
        self.row_top(last) + self.row_size(last)
    }

    fn step(&self, from: i32, direction: i32) -> i32 {
        let count = self.items.len() as i32;
        {
            let mut i = from + direction;
            while i >= 0 && i < count {
                if !self.items[i as usize].header {
                    return i;
                }
                i += direction;
            }
        }
        -1
    }

    fn retarget(&mut self, snap: bool) {
        if self.items.is_empty() {
            return;
        }
        let in_ = self.inner();
        let top = self.row_top(self.focus);
        // Reveal the section header above the first row of a section too.
        let under_header = self.focus > 0 && self.items[(self.focus - 1) as usize].header;
        self.scroll.reveal(
            if under_header {
                self.row_top(self.focus - 1)
            } else {
                top
            },
            top + self.row_size(self.focus),
            in_.h,
            self.style.row_height * 0.5,
            self.content_height(),
        );
        if snap {
            self.scroll.position.snap(self.scroll.position.target);
        }
        // The highlight lives in content space: scrolling must not make it lag.
        let target = Rect::new(0.0, top, in_.w, self.row_size(self.focus));
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
    }
}
