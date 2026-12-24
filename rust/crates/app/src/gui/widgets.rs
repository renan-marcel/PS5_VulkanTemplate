// SPDX-License-Identifier: GPL-3.0-or-later
//! What goes in a window.
use super::{
    Gui, Id, Popup, REPEAT_VALUE, Tint,
    shapes::{Rect, Shapes, corner, text_size},
    written,
};
use crate::input::button;
use alloc::{format, string::String, vec::Vec};
use glam::Vec2;

/// How a plot shows its values.
#[derive(Clone, Copy, PartialEq)]
pub enum Plot {
    Lines,
    Bars,
}

impl Gui {
    fn shapes(&mut self) -> &mut Shapes {
        &mut self.windows[self.at].shapes
    }

    /// Draw with the style at hand.
    fn paint(&mut self, draw: impl FnOnce(&Self, &mut Shapes)) {
        let mut shapes = core::mem::take(self.shapes());
        draw(self, &mut shapes);
        *self.shapes() = shapes;
    }

    /// Leave space for a widget, and start the next line.
    fn advance(&mut self, size: Vec2, text_top: f32) {
        let (place, gap) = (self.windows[self.at].frame.place, self.style.spacing.y);
        let flow = &mut self.flow;
        let height = flow.line[0].max(size.y);
        let text_top = flow.line[1].max(text_top);
        flow.last = Vec2::new(flow.cursor.x + size.x, flow.cursor.y);
        flow.cursor.x = libm::truncf(place.x + flow.indent);
        flow.cursor.y = libm::truncf(flow.cursor.y + height + gap);
        flow.bottom = flow.bottom.max(flow.cursor.y - gap);
        flow.last_line = [height, text_top];
        flow.line = [0.0; 2];
    }

    fn continue_line(&mut self, x: f32) {
        let flow = &mut self.flow;
        flow.cursor = Vec2::new(x, flow.last.y);
        flow.line = flow.last_line;
    }

    /// Put the next widget beside the last one.
    pub fn same_line(&mut self) {
        self.continue_line(self.flow.last.x + self.style.spacing.x);
    }

    /// Put the next widget in the same line, this far from the window's side.
    pub fn same_line_at(&mut self, x: f32) {
        self.continue_line(self.windows[self.at].frame.place.x + x);
    }

    /// Note a widget that can be chosen, and return whether it can be seen.
    fn item(&mut self, id: Id, rect: Rect) -> bool {
        let window = &mut self.windows[self.at];
        window.items.push((id, rect));
        rect.touches(&window.shapes.clip())
    }

    fn seen(&mut self, rect: Rect) -> bool {
        rect.touches(&self.shapes().clip())
    }

    /// The end of the space for widgets.
    fn right(&self) -> f32 {
        let window = &self.windows[self.at];
        let bar = match self.has_scrollbar(window) {
            true => self.style.scrollbar,
            false => 0.0,
        };
        let frame = &window.frame;
        frame.place.x + frame.size.x - bar - self.style.window_padding.x
    }

    /// Leave this many letters for the labels at the right of the widgets.
    pub fn label_space(&mut self, letters: f32) {
        self.flow.width = -self.style.font * letters;
    }

    fn width(&self) -> f32 {
        let width = match self.flow.width {
            width if width < 0.0 => (self.right() - self.flow.cursor.x + width).max(1.0),
            width => width,
        };
        libm::truncf(width)
    }

    pub fn space(&mut self) {
        self.advance(Vec2::ZERO, 0.0);
    }

    fn write(&mut self, place: Vec2, text: &str) {
        let (size, color) = (self.style.font, self.style.color(Tint::Text));
        self.shapes().text(place, size, color, text, None);
    }

    pub fn text(&mut self, text: &str) {
        let top = self.flow.line[1];
        let place = self.flow.cursor + Vec2::new(0.0, top);
        let size = text_size(text, self.style.font);
        self.advance(size, 0.0);
        if self.seen(Rect::sized(place, size)) {
            self.write(place, text);
        }
    }

    /// A text with a point before it.
    pub fn point(&mut self, text: &str) {
        let (font, padding) = (self.style.font, self.style.frame_padding);
        let size = text_size(text, font);
        let height = (self.flow.line[0].min(font + padding.y * 2.0)).max(font);
        let (place, top) = (self.flow.cursor, self.flow.line[1]);
        let wide = font + size.x + padding.x * 2.0;
        let rect = Rect::sized(place, Vec2::new(wide, height.max(size.y)));
        self.advance(rect.size(), 0.0);
        if self.seen(rect) {
            let color = self.style.color(Tint::Text);
            let center = place + Vec2::new(padding.x + font * 0.5, height * 0.5);
            self.shapes().fill_circle(center, font * 0.2, color, 8);
            self.write(place + Vec2::new(font + padding.x * 2.0, top), text);
        }
    }

    /// A line across the window.
    pub fn separator(&mut self) {
        let frame = &self.windows[self.at].frame;
        let (left, right) = (frame.place.x, frame.place.x + frame.size.x);
        let y = self.flow.cursor.y;
        self.advance(Vec2::ZERO, 0.0);
        let (from, to) = (Vec2::new(left, y), Vec2::new(right, y));
        if self.seen(Rect::new(from, to + Vec2::Y)) {
            let color = self.style.color(Tint::Separator);
            self.shapes().line(from, to, color);
        }
    }

    /// Lines around the chosen widget.
    fn mark(&self, shapes: &mut Shapes, rect: Rect, id: Id, thin: bool) {
        if !self.chosen(id) {
            return;
        }
        let (color, rounding) = (self.style.color(Tint::Focus), self.style.frame_rounding);
        let clip = shapes.clip();
        let rect = rect.shared(&clip);
        if thin {
            shapes.rect(rect, color, rounding, 1.0);
            return;
        }
        let around = rect.grown(4.0);
        let cut = !clip.holds(&around);
        if cut {
            shapes.push_clip(around);
        }
        shapes.rect(around.grown(-1.0), color, rounding, 2.0);
        if cut {
            shapes.pop_clip();
        }
    }

    fn frame(&self, shapes: &mut Shapes, rect: Rect, tint: Tint) {
        let rounding = self.style.frame_rounding;
        shapes.fill_rect(rect, self.style.color(tint), rounding, corner::ALL);
        self.border(shapes, rect, rounding, self.style.frame_border);
    }

    /// The color of a frame that can be chosen.
    fn frame_tint(&self, id: Id) -> Tint {
        match self.chosen(id) {
            true => Tint::FrameFocused,
            false => Tint::Frame,
        }
    }

    pub fn button(&mut self, label: &str) -> bool {
        let (id, padding) = (self.id(label), self.style.frame_padding);
        let size = text_size(written(label), self.style.font) + padding * 2.0;
        let rect = Rect::sized(self.flow.cursor, size);
        self.advance(size, padding.y);
        if self.item(id, rect) {
            let tint = match self.chosen(id) {
                true => Tint::ButtonFocused,
                false => Tint::Button,
            };
            self.paint(|gui, shapes| {
                gui.mark(shapes, rect, id, false);
                gui.frame(shapes, rect, tint);
                let text = Rect::new(rect.min + padding, rect.max - padding);
                gui.write_in(shapes, text, written(label), Vec2::splat(0.5), rect);
            });
        }
        self.used(id)
    }

    /// A square or round mark with its label. Returns whether it was used.
    fn mark_box(&mut self, label: &str, on: bool, round: bool) -> bool {
        let (id, style) = (self.id(label), &self.style);
        let (padding, gap) = (style.frame_padding, style.label_gap);
        let text = written(label);
        let size = text_size(text, style.font);
        let side = size.y + padding.y * 2.0 - if round { 1.0 } else { 0.0 };
        let mark = Rect::sized(self.flow.cursor, Vec2::splat(side));
        self.advance(mark.size(), padding.y);
        self.continue_line(self.flow.last.x + gap);
        let label = Rect::sized(self.flow.cursor + Vec2::new(0.0, padding.y), size);
        self.advance(Vec2::new(size.x, side), padding.y);
        let whole = mark.joined(&label);
        if self.item(id, whole) {
            let tint = self.frame_tint(id);
            self.paint(|gui, shapes| {
                gui.mark(shapes, whole, id, false);
                let (color, check) = (gui.style.color(tint), gui.style.color(Tint::Check));
                let inside = libm::truncf(side / 6.0).max(1.0);
                if round {
                    let center = mark.center().trunc() + 0.5;
                    let radius = side * 0.5;
                    shapes.fill_circle(center, radius, color, 16);
                    if on {
                        shapes.fill_circle(center, radius - inside, check, 16);
                    }
                    let border = gui.style.frame_border;
                    if border > 0.0 {
                        let color = gui.style.color(Tint::Shadow);
                        shapes.circle(center + 1.0, radius, color, 16, border);
                        let color = gui.style.color(Tint::Border);
                        shapes.circle(center, radius, color, 16, border);
                    }
                } else {
                    gui.frame(shapes, mark, tint);
                    if on {
                        tick(shapes, mark.min + inside, check, side - inside * 2.0);
                    }
                }
            });
            self.write(label.min, text);
        }
        self.used(id)
    }

    pub fn checkbox(&mut self, label: &str, on: &mut bool) {
        *on ^= self.mark_box(label, *on, false);
    }

    /// One of several choices.
    pub fn radio(&mut self, label: &str, value: &mut usize, choice: usize) {
        if self.mark_box(label, *value == choice, true) {
            *value = choice;
        }
    }

    /// Leave space for a wide widget and its label, and return the widget's place.
    fn wide(&mut self, label: &str, height: f32) -> Rect {
        let (gap, top) = (self.style.label_gap, self.style.frame_padding.y);
        let rect = Rect::sized(self.flow.cursor, Vec2::new(self.width(), height));
        let text = text_size(written(label), self.style.font);
        let more = if text.x > 0.0 { gap + text.x } else { 0.0 };
        self.advance(rect.size() + Vec2::new(more, 0.0), top);
        rect
    }

    fn label(&mut self, rect: Rect, label: &str) {
        let (gap, top) = (self.style.label_gap, self.style.frame_padding.y);
        self.write(
            Vec2::new(rect.max.x + gap, rect.min.y + top),
            written(label),
        );
    }

    /// Cross takes and leaves it, and in between the directional buttons
    /// change the value.
    pub fn slider(&mut self, label: &str, value: &mut f32, [low, high]: [f32; 2]) {
        let id = self.id(label);
        let rect = self.wide(label, self.style.frame_height());
        let seen = self.item(id, rect);
        if self.held == Some(id) {
            let done = button::CROSS | button::CIRCLE;
            if self.input.pressed & done != 0 || !self.chosen(id) {
                self.held = None;
            }
            let more = self.times(button::RIGHT, REPEAT_VALUE) as f32;
            let less = self.times(button::LEFT, REPEAT_VALUE) as f32;
            let part = (*value - low) / (high - low) + (more - less) * 0.01;
            *value = low + (high - low) * part.clamp(0.0, 1.0);
        } else if self.used(id) {
            self.held = Some(id);
        }
        if !seen {
            return;
        }
        let held = self.held == Some(id);
        let part = ((*value - low) / (high - low)).clamp(0.0, 1.0);
        let text = format!("{value:.3}");
        self.paint(|gui, shapes| {
            let style = &gui.style;
            let (frame, grab) = match held {
                true => (Tint::FrameHeld, Tint::GrabHeld),
                false => (Tint::Frame, Tint::Grab),
            };
            gui.mark(shapes, rect, id, false);
            gui.frame(shapes, rect, frame);
            let room = rect.size().x - 4.0;
            let size = style.grab.min(room);
            let left = rect.min.x + 2.0 + (room - size) * part;
            let place = Rect::new(
                Vec2::new(left, rect.min.y + 2.0),
                Vec2::new(left + size, rect.max.y - 2.0),
            );
            shapes.fill_rect(place, style.color(grab), style.grab_rounding, corner::ALL);
            gui.write_in(shapes, rect, &text, Vec2::splat(0.5), rect);
        });
        self.label(rect, label);
    }

    /// A value from 0 to 1 that the user cannot change.
    pub fn progress(&mut self, part: f32) {
        let part = part.clamp(0.0, 1.0);
        let rect = self.wide("", self.style.frame_height());
        if !self.seen(rect) {
            return;
        }
        // As the original, which avoids showing one less.
        let text = format!("{:.0}%", part * 100.0 + 0.01);
        self.paint(|gui, shapes| {
            let style = &gui.style;
            gui.frame(shapes, rect, Tint::Frame);
            let bar = rect.grown(-style.frame_border);
            let color = style.color(Tint::Bar);
            shapes.fill_part(bar, part, color, style.frame_rounding);
            let wide = text_size(&text, style.font).x;
            let end = bar.min.x + bar.size().x * part + style.spacing.x;
            let last = bar.max.x - wide - style.label_gap;
            let left = end.min(last).max(bar.min.x);
            let place = Rect::new(Vec2::new(left, bar.min.y), bar.max);
            gui.write_in(shapes, place, &text, Vec2::new(0.0, 0.5), bar);
        });
    }

    /// Show values between these two. Without a height, it has the one of a line.
    pub fn plot(
        &mut self,
        label: &str,
        kind: Plot,
        values: &[f32],
        [low, high]: [f32; 2],
        height: Option<f32>,
    ) {
        let height = height.unwrap_or(self.style.frame_height());
        let rect = self.wide(label, height);
        if !self.seen(rect) || values.is_empty() {
            return;
        }
        self.paint(|gui, shapes| {
            gui.frame(shapes, rect, Tint::Frame);
            let padding = gui.style.frame_padding;
            let inside = Rect::new(rect.min + padding, rect.max - padding);
            let scale = if low == high { 0.0 } else { 1.0 / (high - low) };
            let at = |x: f32, value: f32| {
                let down = 1.0 - ((value - low) * scale).clamp(0.0, 1.0);
                inside.min + inside.size() * Vec2::new(x, down)
            };
            let count = values.len() - usize::from(kind == Plot::Lines);
            let step = 1.0 / count as f32;
            for (i, pair) in (0..count).zip(values.windows(2).map(Some).chain([None])) {
                let (from, to) = (i as f32 * step, (i + 1) as f32 * step);
                match (kind, pair) {
                    (Plot::Lines, Some(&[a, b])) => {
                        let color = gui.style.color(Tint::Line);
                        shapes.line(at(from, a), at(to, b), color);
                    }
                    _ => {
                        let start = at(from, values[i]);
                        let mut end = at(to, low.max(0.0));
                        if end.x >= start.x + 2.0 {
                            end.x -= 1.0;
                        }
                        let color = gui.style.color(Tint::Bar);
                        shapes.fill_rect(Rect::new(start, end), color, 0.0, corner::ALL);
                    }
                }
            }
        });
        self.label(rect, label);
    }

    /// Choose one of some names.
    pub fn combo(&mut self, label: &str, value: &mut usize, names: &[&str]) -> bool {
        let id = self.id(label);
        let rect = self.wide(label, self.style.frame_height());
        let seen = self.item(id, rect);
        let opened = self.popup.as_ref().is_some_and(|popup| popup.owner == id);
        if seen {
            let tint = self.frame_tint(id);
            let current = names.get(*value).copied().unwrap_or_default();
            let focused = opened || self.chosen(id);
            self.paint(|gui, shapes| {
                let (style, padding) = (&gui.style, gui.style.frame_padding);
                gui.mark(shapes, rect, id, false);
                let middle = rect.max.x - style.frame_height();
                let left = Rect::new(rect.min, Vec2::new(middle, rect.max.y));
                let right = Rect::new(Vec2::new(middle, rect.min.y), rect.max);
                let rounding = style.frame_rounding;
                shapes.fill_rect(left, style.color(tint), rounding, corner::LEFT);
                let tint = match focused {
                    true => Tint::ButtonFocused,
                    false => Tint::Button,
                };
                shapes.fill_rect(right, style.color(tint), rounding, corner::RIGHT);
                gui.arrow(shapes, right.min + padding.y, true, 1.0);
                gui.border(shapes, rect, rounding, style.frame_border);
                let text = Rect::new(rect.min + padding, left.max);
                gui.write_in(shapes, text, current, Vec2::ZERO, text);
            });
            self.label(rect, label);
        }
        if self.used(id) {
            let rows = names.iter().map(|&name| name.into()).collect();
            let place = Vec2::new(rect.min.x, rect.max.y);
            self.open_popup(id, place, rect.size().x, rows, Some(*value));
        }
        match self.answer(id) {
            Some(row) => {
                *value = row;
                true
            }
            None => false,
        }
    }

    fn open_popup(
        &mut self,
        owner: Id,
        place: Vec2,
        width: f32,
        rows: Vec<String>,
        current: Option<usize>,
    ) {
        let chosen = current.unwrap_or_default();
        self.popup = Some(Popup {
            owner,
            place,
            width,
            rows,
            current,
            chosen,
        });
    }

    /// The row that the user chose in the popup of this widget.
    fn answer(&self, id: Id) -> Option<usize> {
        self.answer
            .filter(|answer| answer.0 == id)
            .map(|answer| answer.1)
    }

    /// Start the menu bar of a window that has one.
    pub fn begin_menu(&mut self) {
        let (style, window) = (&self.style, &self.windows[self.at]);
        let frame = &window.frame;
        let [title, menu] = self.bars(frame);
        let min = frame.place + Vec2::new(0.0, title);
        let max = min + Vec2::new(frame.size.x, menu);
        let round = |x: f32, y: f32| (Vec2::new(x, y) + 0.5).floor();
        let clip = Rect::new(
            round(min.x, min.y + style.window_border),
            round((max.x - style.window_rounding).max(min.x), max.y),
        );
        let clip = clip.shared(&self.screen);
        let left = min.x + style.window_padding.x.max(style.spacing.x);
        self.flow.scopes.push(self.id("##menubar"));
        self.shapes().push_clip(clip);
        // The other widgets start where they would without it.
        self.flow.last = self.flow.cursor;
        self.flow.cursor = Vec2::new(left, min.y);
    }

    pub fn end_menu(&mut self) {
        self.flow.cursor = self.flow.last;
        self.flow.scopes.pop();
        self.shapes().pop_clip();
    }

    /// A menu of the bar. Returns the row that the user chose.
    pub fn menu(&mut self, label: &str, rows: &[&str]) -> Option<usize> {
        let (id, style) = (self.id(label), &self.style);
        let half = libm::truncf(style.spacing.x * 0.5);
        let text = Vec2::new(half, style.frame_padding.y);
        let size = text_size(label, style.font);
        let place = self.flow.cursor + text;
        let rect = Rect::sized(place - style.spacing, size + style.spacing * 2.0);
        let below = self.flow.cursor + Vec2::new(-half, style.frame_height());
        let next = half + size.x + style.spacing.x * 2.0 - half;
        self.flow.cursor.x += next;
        if self.item(id, rect) {
            let opened = self.popup.as_ref().is_some_and(|popup| popup.owner == id);
            let tint = match (self.chosen(id), opened) {
                (true, _) => Some(Tint::HeaderFocused),
                (_, true) => Some(Tint::Header),
                _ => None,
            };
            if let Some(tint) = tint {
                let color = self.style.color(tint);
                self.shapes().fill_rect(rect, color, 0.0, corner::ALL);
            }
            self.write(place, label);
        }
        if self.used(id) {
            let rows = rows.iter().map(|&row| row.into()).collect();
            self.open_popup(id, below, 0.0, rows, None);
        }
        self.answer(id)
    }

    /// Open or close a part of the window, and return whether it is open.
    fn fold(&mut self, label: &str, framed: bool) -> bool {
        let (id, style) = (self.id(label), &self.style);
        let (font, text) = (style.font, written(label));
        let padding = match framed {
            true => style.frame_padding,
            false => Vec2::new(style.frame_padding.x, 0.0),
        };
        let size = text_size(text, font);
        let top = self.flow.line[1].max(padding.y);
        let height = self.flow.line[0].min(style.frame_height());
        let height = height.max(size.y + padding.y * 2.0);
        let cursor = self.flow.cursor;
        let mut rect = Rect::new(cursor, Vec2::new(self.right(), cursor.y + height));
        if framed {
            let more = libm::truncf(style.window_padding.x * 0.5) - 1.0;
            rect.min.x -= more;
            rect.max.x += more;
        }
        let text_left = font + padding.x * if framed { 3.0 } else { 2.0 };
        let wide = font + size.x + padding.x * 2.0;
        let mut item = rect;
        if !framed {
            item.max.x = rect.min.x + wide + style.spacing.x * 2.0;
        }
        self.advance(Vec2::new(wide, height), top);
        let seen = self.item(id, item);
        let mut open = self.open.contains(&id);
        if self.used(id) {
            open = !open;
            if open {
                self.open.insert(id);
            } else {
                self.open.remove(&id);
            }
        }
        if !seen {
            return open;
        }
        let chosen = self.chosen(id);
        self.paint(|gui, shapes| {
            let tint = match chosen {
                true => Tint::HeaderFocused,
                false => Tint::Header,
            };
            let place = rect.min + Vec2::new(text_left, top);
            if framed {
                gui.frame(shapes, rect, tint);
                gui.mark(shapes, rect, id, true);
                gui.arrow(shapes, rect.min + Vec2::new(padding.x, top), open, 1.0);
                let room = Rect::new(place, rect.max);
                gui.write_in(shapes, room, text, Vec2::ZERO, room);
            } else {
                if chosen {
                    let (color, rounding) = (gui.style.color(tint), gui.style.frame_rounding);
                    shapes.fill_rect(rect, color, rounding, corner::ALL);
                    gui.mark(shapes, rect, id, true);
                }
                let down = Vec2::new(padding.x, font * 0.15 + top);
                gui.arrow(shapes, rect.min + down, open, 0.7);
                let color = gui.style.color(Tint::Text);
                shapes.text(place, font, color, text, None);
            }
        });
        open
    }

    /// A part of the window that opens and closes.
    pub fn header(&mut self, label: &str) -> bool {
        self.fold(label, true)
    }

    /// The same, inside another one. Call [`Gui::end_tree`] if it is open.
    pub fn tree(&mut self, label: &str) -> bool {
        let open = self.fold(label, false);
        if open {
            self.flow.scopes.push(self.id(label));
            self.indent(self.style.indent);
        }
        open
    }

    pub fn end_tree(&mut self) {
        self.flow.scopes.pop();
        self.indent(-self.style.indent);
    }

    fn indent(&mut self, by: f32) {
        self.flow.indent += by;
        self.flow.cursor.x = self.windows[self.at].frame.place.x + self.flow.indent;
    }

    /// Open a part before the user does.
    #[cfg(test)]
    pub fn open(&mut self, label: &str) {
        self.open.insert(self.id(label));
    }
}

/// A check mark.
fn tick(shapes: &mut Shapes, place: Vec2, color: u32, size: f32) {
    let thickness = (size / 5.0).max(1.0);
    let size = size - thickness * 0.5;
    let place = place + thickness * 0.25;
    let third = size / 3.0;
    let low = Vec2::new(place.x + third, place.y + size - third * 0.5);
    shapes.line_to(low - third);
    shapes.line_to(low);
    shapes.line_to(low + Vec2::new(third, -third) * 2.0);
    shapes.stroke(color, false, thickness);
}
