// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows with widgets that a program describes again in every frame.
//!
//! A small part of Dear ImGui 1.65, by Omar Cornut and others, under the MIT
//! license: the same layout and shapes, for a controller instead of a mouse.
//! The directional buttons choose a widget, Cross uses it, Circle goes back,
//! Square folds the window, and L1 and R1 change it.
mod letters;
mod paint;
mod shapes;
mod style;
#[cfg(test)]
mod tests;
mod widgets;

use crate::input::{Input, button};
use alloc::{collections::BTreeSet, string::String, vec::Vec};
use glam::Vec2;
use shapes::{Rect, Shapes, corner, line_width, text_size};

pub use paint::Paint;
pub use style::{CLASSIC, DARK, LIGHT, Palette, Style, Tint, reddened, themed};
pub use widgets::Plot;

/// The name of a widget, from its label and what it is inside of.
type Id = u32;

/// How long a direction is held before it repeats, and the time between
/// repetitions.
const REPEAT: [f32; 2] = [0.25, 0.06];
/// The same for sliders.
const REPEAT_VALUE: [f32; 2] = [0.2, 0.015];

/// How a window looks. The place and the size count only the first time.
#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub place: Vec2,
    pub size: Vec2,
    pub menu: bool,
    pub no_title: bool,
    pub no_scrollbar: bool,
    pub no_collapse: bool,
}

#[derive(Default)]
struct Window {
    title: String,
    frame: Frame,
    scroll: f32,
    /// Height of everything that it held in the last frame.
    contents: f32,
    folded: bool,
    /// Whether the program described it in this frame.
    shown: bool,
    /// The same for the last frame.
    was_shown: bool,
    shapes: Shapes,
    /// What can be chosen, in the last frame.
    items: Vec<(Id, Rect)>,
    chosen: Option<Id>,
}

/// Where the next widget goes.
#[derive(Default)]
struct Flow {
    cursor: Vec2,
    /// The end of the last line, to continue it.
    last: Vec2,
    /// Height of the line, and how far down its text starts.
    line: [f32; 2],
    last_line: [f32; 2],
    bottom: f32,
    indent: f32,
    width: f32,
    scopes: Vec<Id>,
}

/// A list of choices over the windows.
struct Popup {
    owner: Id,
    place: Vec2,
    width: f32,
    rows: Vec<String>,
    current: Option<usize>,
    chosen: usize,
}

pub struct Gui {
    pub style: Style,
    screen: Rect,
    /// From the back to the front.
    windows: Vec<Window>,
    /// The one that takes the buttons.
    active: String,
    /// The one that the program describes.
    at: usize,
    flow: Flow,
    open: BTreeSet<Id>,
    /// Whether the user chose something with the directional buttons.
    choosing: bool,
    /// The slider that takes the directional buttons.
    held: Option<Id>,
    popup: Option<Popup>,
    popup_shapes: Shapes,
    /// What was chosen in the last popup.
    answer: Option<(Id, usize)>,
    input: Input,
    /// The directional buttons that are held.
    direction: u32,
    /// Seconds since they changed, before and after this frame.
    since: [f32; 2],
}

fn name(label: &str, inside: Id) -> Id {
    let bytes = label.bytes();
    bytes.fold(inside, |id, b| (id ^ Id::from(b)).wrapping_mul(0x0100_0193))
}

/// What is written of a label. The rest only makes its name different.
fn written(label: &str) -> &str {
    label.split("##").next().unwrap_or_default()
}

impl Gui {
    pub fn new(style: Style, screen: Vec2) -> Self {
        Self {
            style,
            screen: Rect::new(Vec2::ZERO, screen),
            windows: Vec::new(),
            active: String::new(),
            at: 0,
            flow: Flow::default(),
            open: BTreeSet::new(),
            choosing: false,
            held: None,
            popup: None,
            popup_shapes: Shapes::default(),
            answer: None,
            input: Input::default(),
            direction: 0,
            since: [0.0; 2],
        }
    }

    /// Start a frame. The widgets answer to this input while the program
    /// describes them.
    pub fn begin(&mut self, input: &Input, seconds: f32) {
        let directions = button::UP | button::DOWN | button::LEFT | button::RIGHT;
        let held = input.held & directions;
        self.since = match held == self.direction && input.pressed & directions == 0 {
            true => [self.since[1], self.since[1] + seconds],
            false => [0.0; 2],
        };
        self.direction = held;
        self.input = *input;
        // The answer had one frame to reach its widget.
        self.answer = None;
        if self.popup.is_some() {
            self.choose_row();
            // The windows behind it get nothing.
            self.input.pressed = 0;
            self.input.held = 0;
        } else if self.held.is_none() {
            self.choose_window();
            self.choose_widget();
        }
        for window in &mut self.windows {
            window.was_shown = core::mem::take(&mut window.shown);
            window.items.clear();
        }
    }

    /// How often a held or pressed button counts in this frame.
    fn times(&self, button: u32, [delay, every]: [f32; 2]) -> u32 {
        if self.input.pressed(button) {
            return 1;
        }
        if self.input.held & button == 0 {
            return 0;
        }
        let count = self
            .since
            .map(|t| ((t - delay) / every + 1.0).max(0.0) as u32);
        count[1] - count[0]
    }

    fn choose_row(&mut self) {
        let down = self.times(button::DOWN, REPEAT) > 0;
        let up = self.times(button::UP, REPEAT) > 0;
        let Some(popup) = &mut self.popup else { return };
        if down && popup.chosen + 1 < popup.rows.len() {
            popup.chosen += 1;
        }
        if up {
            popup.chosen = popup.chosen.saturating_sub(1);
        }
        if self.input.pressed(button::CROSS) {
            self.answer = Some((popup.owner, popup.chosen));
        }
        if self.input.pressed & (button::CROSS | button::CIRCLE) != 0 {
            self.popup = None;
        }
    }

    /// Bring another window to the front, or fold this one.
    fn choose_window(&mut self) {
        let count = self.windows.len();
        let Some(front) = self.position(&self.active) else {
            // The active one is gone. The program closed it.
            if let Some(last) = self.windows.iter().rfind(|window| window.shown) {
                self.active = last.title.clone();
            }
            return;
        };
        if self.input.pressed(button::SQUARE) && !self.windows[front].frame.no_collapse {
            let window = &mut self.windows[front];
            window.folded = !window.folded && !window.frame.no_title;
        }
        let visible = |at: &usize| self.windows[*at].shown;
        let next = if self.input.pressed(button::R1) {
            // The one at the back comes to the front, and so on.
            (0..count).find(visible)
        } else if self.input.pressed(button::L1) {
            // The front one goes to the back.
            self.windows[..=front].rotate_right(1);
            (0..=front).rfind(|at| self.windows[*at].shown)
        } else {
            None
        };
        if let Some(next) = next {
            let window = self.windows.remove(next);
            self.active = window.title.clone();
            self.windows.push(window);
            self.choosing = true;
        }
    }

    fn position(&self, title: &str) -> Option<usize> {
        let found = |window: &Window| window.title == title && window.shown;
        self.windows.iter().position(found)
    }

    /// Move to the nearest widget in the direction that was pressed.
    fn choose_widget(&mut self) {
        let directions = [
            (button::UP, Vec2::NEG_Y),
            (button::DOWN, Vec2::Y),
            (button::LEFT, Vec2::NEG_X),
            (button::RIGHT, Vec2::X),
        ];
        let pressed = |(button, _): &&(u32, Vec2)| self.times(*button, REPEAT) > 0;
        let Some(&(_, way)) = directions.iter().find(pressed) else {
            return;
        };
        let line = self.style.frame_height() + self.style.spacing.y;
        let Some(front) = self.position(&self.active) else {
            return;
        };
        let view = self.inside(front);
        let window = &mut self.windows[front];
        if window.folded {
            return;
        }
        let was_choosing = core::mem::replace(&mut self.choosing, true);
        let here = window
            .items
            .iter()
            .find(|item| Some(item.0) == window.chosen);
        let Some(&(id, here)) = here else {
            // Nothing yet, or it is gone.
            window.chosen = window.items.first().map(|item| item.0);
            return;
        };
        if !was_choosing {
            return;
        }
        let far = |to: &Rect| {
            let step = to.center() - here.center();
            let apart = Vec2::new(
                (to.min.x - here.max.x).max(here.min.x - to.max.x).max(0.0),
                (to.min.y - here.max.y).max(here.min.y - to.max.y).max(0.0),
            );
            // Widgets in the same line are not above or below each other.
            let ahead = match way.y == 0.0 {
                true => step.x * way.x > 0.0 && apart.y == 0.0 && apart.x > 0.0,
                false => step.y * way.y > here.size().y * 0.5,
            };
            let start = (to.min.x - here.min.x).abs();
            ahead.then_some((apart * way.abs()).length() * 100.0 + apart.x + start * 0.01)
        };
        let others = window.items.iter().filter(|item| item.0 != id);
        let ways = others.filter_map(|item| Some((far(&item.1)?, item)));
        let next = ways
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, item)| item);
        if let Some(&(id, rect)) = next {
            window.chosen = Some(id);
            if view.size().y > 0.0 {
                let over = (rect.max.y + line - view.max.y).max(0.0);
                let under = (rect.min.y - line - view.min.y).min(0.0);
                window.scroll += if under < 0.0 { under } else { over };
            }
        } else {
            // There may be more text.
            window.scroll += way.y * line * 2.0;
        }
    }

    /// Whether the user chose this widget with the buttons.
    fn chosen(&self, id: Id) -> bool {
        let window = &self.windows[self.at];
        self.choosing && window.title == self.active && window.chosen == Some(id)
    }

    /// Whether the user pressed Cross on this widget.
    fn used(&self, id: Id) -> bool {
        self.chosen(id) && self.held.is_none() && self.input.pressed(button::CROSS)
    }

    fn id(&self, label: &str) -> Id {
        name(
            label,
            self.flow.scopes.last().copied().unwrap_or(0x811c_9dc5),
        )
    }

    /// Height of the title and of the menu bar.
    fn bars(&self, frame: &Frame) -> [f32; 2] {
        let height = self.style.frame_height();
        let used = |there: bool| if there { height } else { 0.0 };
        [used(!frame.no_title), used(frame.menu)]
    }

    fn has_scrollbar(&self, window: &Window) -> bool {
        window.contents > window.frame.size.y && !window.frame.no_scrollbar
    }

    /// The part of a window where widgets can be seen.
    fn inside(&self, at: usize) -> Rect {
        let (style, window) = (&self.style, &self.windows[at]);
        let (frame, border) = (&window.frame, style.window_border);
        let [title, menu] = self.bars(frame);
        let bar = if self.has_scrollbar(window) {
            style.scrollbar
        } else {
            0.0
        };
        let side = border + (libm::floorf(style.window_padding.x * 0.5 - border)).max(0.0);
        let top = if title + menu > 0.0 {
            style.frame_border
        } else {
            border
        };
        let (min, max) = (frame.place, frame.place + frame.size);
        let round = |v: Vec2| (v + 0.5).floor();
        Rect::new(
            round(Vec2::new(min.x + side, min.y + title + menu + top)),
            round(Vec2::new(max.x - bar - side, max.y - border)),
        )
        .shared(&self.screen)
    }

    /// Start a window, and return whether its contents can be seen. Always
    /// call [`Gui::end_window`] after it.
    pub fn window(&mut self, title: &str, frame: Frame) -> bool {
        let mut known = self.windows.iter().position(|window| window.title == title);
        if let Some(at) = known.filter(|at| !self.windows[*at].was_shown) {
            // It was closed, and comes back to the front.
            let window = self.windows.remove(at);
            self.windows.push(window);
            self.active = title.into();
            known = Some(self.windows.len() - 1);
        }
        self.at = known.unwrap_or_else(|| {
            self.windows.push(Window {
                title: title.into(),
                frame: Frame {
                    place: frame.place.floor(),
                    ..frame
                },
                ..Window::default()
            });
            self.active = title.into();
            self.windows.len() - 1
        });
        let line = self.style.font;
        let window = &mut self.windows[self.at];
        window.frame = Frame {
            place: window.frame.place,
            size: window.frame.size,
            ..frame
        };
        window.shown = true;
        window.folded &= !frame.no_title && !frame.no_collapse;
        let most = (window.contents - window.frame.size.y).max(0.0);
        window.scroll = libm::roundf(window.scroll.clamp(0.0, most));
        let mut shapes = core::mem::take(&mut window.shapes);
        shapes.clear();
        shapes.push_clip(self.screen);
        self.decorate(&mut shapes);

        let style = &self.style;
        let window = &self.windows[self.at];
        let Frame { place, size, .. } = window.frame;
        let [title_height, menu] = self.bars(&window.frame);
        let padding = style.window_padding;
        let top = title_height + menu + padding.y - window.scroll;
        let cursor = place + Vec2::new(padding.x, top);
        self.flow = Flow {
            cursor,
            last: cursor,
            bottom: cursor.y,
            indent: padding.x,
            width: libm::truncf(size.x * 0.65),
            scopes: alloc::vec![name(title, line.to_bits())],
            ..Flow::default()
        };
        shapes.push_clip(self.inside(self.at));
        let open = !window.folded;
        self.windows[self.at].shapes = shapes;
        open
    }

    /// Draw everything of a window but its contents.
    fn decorate(&self, shapes: &mut Shapes) {
        let (style, window) = (&self.style, &self.windows[self.at]);
        let (frame, border) = (&window.frame, style.window_border);
        let [title, menu] = self.bars(frame);
        let (min, max) = (frame.place, frame.place + frame.size);
        let (rounding, active) = (style.window_rounding, window.title == self.active);
        let title_rect = Rect::new(min, Vec2::new(max.x, min.y + title));
        if window.folded {
            let tint = match active && self.choosing {
                true => Tint::TitleActive,
                false => Tint::TitleCollapsed,
            };
            shapes.fill_rect(title_rect, style.color(tint), rounding, corner::ALL);
            self.border(shapes, title_rect, rounding, border);
        } else {
            let below = Rect::new(min + Vec2::new(0.0, title), max);
            let corners = if frame.no_title {
                corner::ALL
            } else {
                corner::BOTTOM
            };
            shapes.fill_rect(below, style.color(Tint::Window), rounding, corners);
            if !frame.no_title {
                let tint = if active {
                    Tint::TitleActive
                } else {
                    Tint::Title
                };
                shapes.fill_rect(title_rect, style.color(tint), rounding, corner::TOP);
            }
            if frame.menu {
                let bar = Rect::sized(below.min, Vec2::new(frame.size.x, menu));
                let round = if frame.no_title { rounding } else { 0.0 };
                shapes.fill_rect(bar, style.color(Tint::MenuBar), round, corner::TOP);
                if style.frame_border > 0.0 {
                    let left = Vec2::new(bar.min.x, bar.max.y);
                    shapes.line(left, bar.max, style.color(Tint::Border));
                }
            }
            self.scrollbar(shapes);
            let grip = style.font * 1.35;
            let grip = libm::floorf(grip.max(rounding + 1.0 + style.font * 0.2));
            shapes.line_to(max - Vec2::new(grip, border));
            shapes.line_to(max - Vec2::new(border, grip));
            shapes.arc_to(max - (rounding + border), rounding, [0, 3]);
            shapes.fill(style.color(Tint::Grip));
            if border > 0.0 {
                let color = style.color(Tint::Border);
                shapes.rect(Rect::new(min, max), color, rounding, border);
            }
            if style.frame_border > 0.0 && !frame.no_title {
                let bottom = title_rect.max.y - 1.0;
                let ends = [min.x + border, max.x - border];
                let [from, to] = ends.map(|x| Vec2::new(x, bottom));
                shapes.line(from, to, style.color(Tint::Border));
            }
        }
        if frame.no_title {
            return;
        }
        let padding = style.frame_padding;
        let mut left = padding.x;
        if !frame.no_collapse {
            self.arrow(shapes, min + padding, !window.folded, 1.0);
            left += style.font + style.label_gap;
        }
        let text = Rect::new(
            Vec2::new(min.x + left, min.y),
            Vec2::new(max.x - padding.x, min.y + title),
        );
        self.write_in(
            shapes,
            text,
            written(&window.title),
            Vec2::new(0.0, 0.5),
            text,
        );
    }

    fn scrollbar(&self, shapes: &mut Shapes) {
        let (style, window) = (&self.style, &self.windows[self.at]);
        if !self.has_scrollbar(window) {
            return;
        }
        let (frame, border) = (&window.frame, style.window_border);
        let [title, menu] = self.bars(frame);
        let (min, max) = (frame.place, frame.place + frame.size);
        let mut track = Rect::new(
            Vec2::new(max.x - style.scrollbar, min.y + border + title + menu),
            max - border,
        );
        let top = frame.no_title && !frame.menu;
        let corners = corner::BOTTOM_RIGHT | if top { corner::TOP_RIGHT } else { 0 };
        let color = style.color(Tint::Track);
        shapes.fill_rect(track, color, style.window_rounding, corners);
        let inside = ((track.size() - 2.0) * 0.5).trunc();
        let inside = inside.clamp(Vec2::ZERO, Vec2::splat(3.0));
        track = Rect::new(track.min + inside, track.max - inside);
        let height = track.size().y;
        let (seen, all) = (frame.size.y, window.contents.max(frame.size.y).max(1.0));
        let thumb = (height * (seen / all))
            .min(height)
            .max(style.grab.min(height));
        let part = (window.scroll / (window.contents - seen).max(1.0)).clamp(0.0, 1.0);
        let top = track.min.y + part * (height - thumb);
        let thumb = Rect::new(
            Vec2::new(track.min.x, top),
            Vec2::new(track.max.x, (top + thumb).min(max.y)),
        );
        let color = style.color(Tint::Thumb);
        shapes.fill_rect(thumb, color, style.scrollbar_rounding, corner::ALL);
    }

    /// End the window of [`Gui::window`].
    pub fn end_window(&mut self) {
        let padding = self.style.window_padding.y;
        let window = &mut self.windows[self.at];
        if !window.folded {
            let height = self.flow.bottom - window.frame.place.y + window.scroll;
            window.contents = libm::truncf(height) + padding;
        }
    }

    /// End the frame, and return what to draw, from the back to the front.
    pub fn end(&mut self) -> impl Iterator<Item = &Shapes> {
        self.popup_shapes.clear();
        if let Some(popup) = &self.popup {
            let mut shapes = core::mem::take(&mut self.popup_shapes);
            self.draw_popup(&mut shapes, popup);
            self.popup_shapes = shapes;
        }
        let shown = self.windows.iter().filter(|window| window.shown);
        shown
            .map(|window| &window.shapes)
            .chain([&self.popup_shapes])
    }

    fn draw_popup(&self, shapes: &mut Shapes, popup: &Popup) {
        let style = &self.style;
        let padding = Vec2::new(style.frame_padding.x, style.window_padding.y);
        let (gap, count) = (style.spacing, popup.rows.len() as f32);
        let rows = popup.rows.iter();
        let wide = rows
            .map(|row| line_width(row, style.font))
            .fold(0.0, f32::max);
        // Every row starts at a whole pixel.
        let line = libm::truncf(style.font + gap.y);
        let height = count * line - gap.y;
        let size = Vec2::new(wide, height) + padding * 2.0;
        let size = size.max(Vec2::new(popup.width, 0.0));
        let place = popup.place.trunc();
        let mut whole = Rect::sized(place, size);
        let over = (whole.max.y - self.screen.max.y).max(0.0);
        whole = Rect::sized(place - Vec2::new(0.0, over), size);
        shapes.push_clip(self.screen);
        shapes.fill_rect(whole, style.color(Tint::Popup), 0.0, corner::ALL);
        shapes.rect(whole, style.color(Tint::Border), 0.0, 1.0);
        let side = 1.0 + (libm::floorf(padding.x * 0.5 - 1.0)).max(0.0);
        let inside = Rect::new(
            whole.min + Vec2::new(side, 1.0),
            whole.max - Vec2::new(side, 1.0),
        );
        shapes.push_clip(inside);
        for (at, row) in popup.rows.iter().enumerate() {
            let y = whole.min.y + padding.y + at as f32 * line;
            let place = Vec2::new(whole.min.x + padding.x, y);
            let before = (gap * 0.5).trunc();
            let end = Vec2::new(whole.max.x, y + style.font + gap.y - before.y);
            let rect = Rect::new(place - before, end);
            let tint = match (at == popup.chosen, Some(at) == popup.current) {
                (true, _) => Some(Tint::HeaderFocused),
                (_, true) => Some(Tint::Header),
                _ => None,
            };
            if let Some(tint) = tint {
                shapes.fill_rect(rect, style.color(tint), 0.0, corner::ALL);
            }
            shapes.text(place, style.font, style.color(Tint::Text), row, None);
        }
    }

    /// Two lines around a widget, if the style has them.
    fn border(&self, shapes: &mut Shapes, rect: Rect, rounding: f32, thickness: f32) {
        if thickness > 0.0 {
            let shadow = Rect::new(rect.min + 1.0, rect.max + 1.0);
            let color = self.style.color(Tint::Shadow);
            shapes.rect(shadow, color, rounding, thickness);
            let color = self.style.color(Tint::Border);
            shapes.rect(rect, color, rounding, thickness);
        }
    }

    /// A triangle that points down or to the right.
    fn arrow(&self, shapes: &mut Shapes, place: Vec2, down: bool, scale: f32) {
        let size = self.style.font;
        let radius = size * 0.4 * scale;
        let center = place + Vec2::new(0.5, 0.5 * scale) * size;
        let points = match down {
            true => [(0.0, 0.75), (-0.866, -0.75), (0.866, -0.75)],
            false => [(0.75, 0.0), (-0.75, 0.866), (-0.75, -0.866)],
        };
        for point in points {
            shapes.line_to(center + Vec2::from(point) * radius);
        }
        shapes.fill(self.style.color(Tint::Text));
    }

    /// Write inside a rectangle. `align` is 0 at its start and 1 at its end.
    /// Letters are cut at `clip`.
    fn write_in(&self, shapes: &mut Shapes, rect: Rect, text: &str, align: Vec2, clip: Rect) {
        let size = text_size(text, self.style.font);
        let end = rect.min + size;
        let cut = end.cmpge(clip.max).any() || rect.min.cmplt(clip.min).any();
        let place = rect.min + ((rect.size() - size) * align).max(Vec2::ZERO);
        let color = self.style.color(Tint::Text);
        shapes.text(place, self.style.font, color, text, cut.then_some(clip));
    }
}
