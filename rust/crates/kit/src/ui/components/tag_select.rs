// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: TagSelect, a wrapping cloud of chips to pick from.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, fit_label, play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::motion::Pulse;
use crate::ui::theme::{SurfaceStyle, Theme};
use crate::ui::widgets::{Look, Painter};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;
use core::cell::RefCell;

#[derive(Clone)]
pub struct TagOption {
    pub label: String,
    /// focusable, but refuses confirm
    pub disabled: bool,
    /// yours
    pub tag: i32,
}

impl TagOption {
    pub fn new(text: String, is_disabled: bool) -> Self {
        Self {
            label: text,
            disabled: is_disabled,
            tag: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TagShape {
    /// what the theme gives its chips
    #[default]
    Theme,
    /// fully round ends, whatever the theme
    Pill,
    /// square corners, whatever the theme
    Square,
}

impl TagShape {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Theme, Self::Pill, Self::Square];
}

#[derive(Clone, Copy)]
pub struct TagSelectStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub chip_height: f32,
    /// left and right of a chip's content
    pub chip_padding: f32,
    /// between chips of a row
    pub gap: f32,
    /// between rows
    pub row_gap: f32,
    /// the mark of a selected chip
    pub check_size: f32,
    /// how a row sits in the bounds
    pub align: Align,
    pub text_size: f32,
    pub title_size: f32,
    /// between the title line and the first row
    pub title_gap: f32,
    pub shape: TagShape,
    /// a selected chip shows a check before its label
    pub check: bool,
    /// "3 of 5" (or "3 selected") at the end of the title line
    pub counter: bool,
    /// title and counter sit on the page, not on a panel
    pub on_page: bool,
    /// more than this many are refused; 0 for no limit
    pub max_selected: i32,
    /// picking one clears the others
    pub single: bool,
    /// right at a row's end goes on to the next row (and back)
    pub flow: bool,
    /// edges that hand the focus back instead of refusing
    pub exits: EdgeExits,
    /// the change cue is higher for on than for off
    pub pitch_by_state: bool,
}

impl Default for TagSelectStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            chip_height: 44.0,
            chip_padding: 18.0,
            gap: 10.0,
            row_gap: 10.0,
            check_size: 16.0,
            align: Align::Left,
            text_size: 20.0,
            title_size: 20.0,
            title_gap: 10.0,
            shape: TagShape::Theme,
            check: true,
            counter: true,
            on_page: false,
            max_selected: 0,
            single: false,
            flow: false,
            exits: EdgeExits::default(),
            pitch_by_state: true,
        }
    }
}

/// Chips that wrap into rows; confirm switches the focused one on or off. The
/// focus moves by position: up and down go to the chip nearest to where the
/// focus was horizontally, and keep that position while they cross rows of
/// other widths.
///
///   ui::TagSelect genres;
///   genres.style.theme = theme;
///   genres.style.max_selected = 5;
///   genres.set_title("Favourite genres");
///   genres.set_options({{"Action"}, {"Puzzle"}, {"Racing"}, {"Strategy"}});
///   genres.set_selected(1, true);
///   genres.set_bounds({96, 300, 560, 200});
///   ...
///   genres.set_active(focused);
///   if (focused && genres.handle(input, feedback) == ui::Event::changed) store(genres.selection());
///   genres.update(dt);
///   genres.draw(canvas);
///
/// The chips are measured with the fonts of the first draw and laid out again
/// whenever they are needed, so the layout follows the style and the bounds.
/// Call layout(fonts) yourself to have real rectangles before the first draw;
/// until then widths are estimated. The fonts must outlive the component.
#[derive(Clone)]
pub struct TagSelect {
    pub style: TagSelectStyle,
    pub counter_text: Option<Rc<dyn Fn(i32, i32) -> String>>,
    options: Vec<TagOption>,
    on: Vec<u8>,
    /// how selected each chip looks, 0..1
    shown: Vec<Spring>,
    title: String,
    bounds: Rect,
    focus: i32,
    /// the horizontal position up and down hold on to
    keep_x: f32,
    active: bool,
    placed: bool,
    exit: Direction,
    highlight: Highlight,
    active_amount: Spring,
    press: Pulse,
    /// the counter flashes when the limit refuses
    limit: Pulse,
    /// The layout: chip rectangles relative to the bounds' corner. It is a
    /// cache of what the fonts, the style and the bounds give, so draw() may
    /// refresh it.
    rects: RefCell<Vec<Rect>>,
    row: RefCell<Vec<i32>>,
    /// the fonts of the last draw or layout()
    fonts: RefCell<Option<Fonts>>,
    measured: Cell<bool>,
}

impl Default for TagSelect {
    fn default() -> Self {
        Self {
            style: TagSelectStyle::default(),
            counter_text: None,
            options: Vec::new(),
            on: Vec::new(),
            shown: Vec::new(),
            title: String::new(),
            bounds: Rect::new(0.0, 0.0, 560.0, 200.0),
            focus: 0,
            keep_x: -1.0,
            active: false,
            placed: false,
            exit: Direction::None,
            highlight: Highlight::default(),
            active_amount: Spring::default(),
            press: Pulse::default(),
            limit: Pulse::default(),
            rects: RefCell::default(),
            row: RefCell::default(),
            fonts: RefCell::default(),
            measured: Cell::new(false),
        }
    }
}

impl TagSelect {
    pub fn set_title(&mut self, title: String) {
        self.title = title;
    }

    pub fn set_options(&mut self, options: Vec<TagOption>) {
        self.options = options;
        self.on = vec![0; self.options.len()];
        self.shown = vec![Spring::default(); self.options.len()];
        self.focus = self
            .focus
            .max(0)
            .min((self.options.len() as i32 - 1).max(0));
        self.rects.borrow_mut().clear();
        self.row.borrow_mut().clear();
        self.measured.set(false);
        self.placed = false;
        self.keep_x = -1.0;
    }

    pub fn options(&self) -> &[TagOption] {
        &self.options
    }

    /// Silent; the chip eases to the new state.
    pub fn set_selected(&mut self, index: i32, selected: bool) {
        if index < 0 || index >= self.options.len() as i32 {
            return;
        }
        self.on[index as usize] = (if selected { 1 } else { 0 }) as u8;
    }

    pub fn selected(&self, index: i32) -> bool {
        self.on[index as usize] != 0
    }

    pub fn selected_count(&self) -> i32 {
        self.on.iter().filter(|&&v| v != 0).count() as i32
    }

    /// The indices of the selected chips, in order.
    pub fn selection(&self) -> Vec<i32> {
        let mut out: Vec<i32> = Vec::new();
        for i in 0..self.on.len() {
            if self.on[i] != 0 {
                out.push(i as i32);
            }
        }
        out
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Measures the chips and wraps them into the bounds' width.
    pub fn layout(&self, fonts: &Fonts) {
        *self.fonts.borrow_mut() = Some(fonts.clone());
        self.ensure_layout();
    }

    /// Where a chip is on screen (after a layout).
    pub fn chip_rect(&self, index: i32) -> Rect {
        self.ensure_layout();
        let r = self.rects.borrow()[index as usize];
        Rect::new(self.bounds.x + r.x, self.bounds.y + r.y, r.w, r.h)
    }

    /// The row a chip is in, and how many rows there are (after a layout).
    pub fn row_of(&self, index: i32) -> i32 {
        self.ensure_layout();
        self.row.borrow()[index as usize]
    }

    pub fn rows(&self) -> i32 {
        self.ensure_layout();
        if self.row.borrow().is_empty() {
            0
        } else {
            self.row.borrow()[self.row.borrow().len() - 1] + 1
        }
    }

    /// The height of the title line and every row (after a layout).
    pub fn preferred_height(&self) -> f32 {
        let count = self.rows();
        self.title_height()
            + count as f32 * self.style.chip_height
            + (count - 1).max(0) as f32 * self.style.row_gap
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn set_focus(&mut self, index: i32, snap: bool) {
        self.focus = index.max(0).min((self.options.len() as i32 - 1).max(0));
        self.keep_x = -1.0;
        if snap {
            self.placed = false;
        }
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// The edge the last handle() left through (style.exits), or none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// Directions move (moved / refused, or none with exit() set); confirm
    /// flips the focused chip (changed, or refused at the limit); back is
    /// cancelled.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        let count = self.options.len() as i32;
        if input.nav != Direction::None {
            let d = input.nav;
            if count == 0 {
                if self.style.exits.allows(d) {
                    self.exit = d;
                }
                return Event::None;
            }
            self.ensure_layout();
            let row = self.row.borrow()[self.focus as usize];
            let mut next: i32 = -1;
            if d == Direction::Left || d == Direction::Right {
                let to = self.focus + (if d == Direction::Right { 1 } else { -1 });
                if to >= 0
                    && to < count
                    && (self.style.flow || self.row.borrow()[to as usize] == row)
                {
                    next = to;
                    self.keep_x = -1.0;
                }
            } else {
                let to = row + (if d == Direction::Down { 1 } else { -1 });
                if to >= 0 && to <= self.row.borrow()[self.row.borrow().len() - 1] {
                    // Hold on to where the column started, so crossing a short
                    // row does not drag the focus sideways for good.
                    if self.keep_x < 0.0 {
                        self.keep_x = self.rects.borrow()[self.focus as usize].cx();
                    }
                    next = self.nearest_in_row(to, self.keep_x);
                }
            }
            let x = self.chip_rect(self.focus).cx();
            if next < 0 {
                if self.style.exits.allows(d) {
                    self.exit = d;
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
            let last_row = self.row.borrow()[self.row.borrow().len() - 1].max(1);
            let along = self.row.borrow()[self.focus as usize] as f32 / last_row as f32;
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.move_,
                self.chip_rect(self.focus).cx(),
                lerp(1.05, 0.95, along),
                1.0,
            );
            return Event::Moved;
        }
        if input.is_pressed(Action::Confirm) && count > 0 {
            let x = self.chip_rect(self.focus).cx();
            let at = self.focus as usize;
            if self.options[at].disabled {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            let turn_on = self.on[at] == 0;
            if turn_on && self.style.single {
                self.on.fill(0);
            } else if turn_on
                && self.style.max_selected > 0
                && self.selected_count() >= self.style.max_selected
            {
                if !input.nav_repeat {
                    self.limit.trigger(1.0);
                }
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            self.on[at] = (if turn_on { 1 } else { 0 }) as u8;
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.change,
                x,
                if self.style.pitch_by_state {
                    if turn_on { 1.06 } else { 0.94 }
                } else {
                    1.0
                },
                1.0,
            );
            return Event::Changed;
        }
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.cancel,
                self.bounds.cx(),
                1.0,
                1.0,
            );
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
        self.limit.update(dt, 4.0);
        if self.options.is_empty() {
            return;
        }
        self.ensure_layout();
        let target = self.rects.borrow()[self.focus as usize];
        self.highlight.target(target);
        if !self.placed {
            self.highlight.snap(target);
        }
        self.highlight.update(dt, &self.style.base);
        let omega = self.style.base.omega().max(14.0) * 1.2;
        for i in 0..self.options.len() {
            self.shown[i].target = if self.on[i] != 0 { 1.0 } else { 0.0 };
            if !self.placed {
                let to = self.shown[i].target;
                self.shown[i].snap(to);
            }
            self.shown[i].update(dt, omega);
        }
        // Until the chips were measured with real fonts the highlight keeps
        // snapping, so the first real layout does not make it glide.
        self.placed = self.measured.get();
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.layout(canvas.fonts);
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let chip_theme = shaped(theme, self.style.shape);
        let chips = Painter::new(list, canvas.fonts, &chip_theme, canvas.glass);
        let quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        // ---- the title line ----
        let mut title_room = self.bounds.w;
        let baseline = self.bounds.y + self.style.title_size * 0.82;
        if self.style.counter {
            let selected = self.selected_count();
            let text = if self.counter_text.is_some() {
                (self.counter_text.as_ref().unwrap())(selected, self.style.max_selected)
            } else {
                let buffer = if self.style.max_selected > 0 {
                    format!("{} of {}", selected, self.style.max_selected)
                } else {
                    format!("{} selected", selected)
                };
                buffer.clone()
            };
            let used = paint.label(
                &text,
                self.bounds.x + self.bounds.w,
                baseline,
                self.style.title_size,
                mix(quiet, theme.warning, clamp01(self.limit.value * 1.5)),
                Align::Right,
            );
            title_room -= used + 20.0;
        }
        if !self.title.is_empty() {
            paint.label(
                &fit_label(
                    &paint,
                    &self.title,
                    self.style.title_size,
                    title_room.max(40.0),
                ),
                self.bounds.x,
                baseline,
                self.style.title_size,
                quiet,
                Align::Left,
            );
        }
        if self.options.is_empty() {
            return;
        }
        let strokes = stroke_only(theme.style);
        let pop = if self.style.base.reduced_motion {
            0.0
        } else {
            self.press.value
        };
        let on_screen = |i: usize| -> Rect {
            let r = self.rects.borrow()[i];
            Rect::new(self.bounds.x + r.x, self.bounds.y + r.y, r.w, r.h)
        };
        // A chip that was just switched pushes in for a moment.
        let begin = |i: usize, chip: Rect| {
            list.push_opacity(if self.options[i].disabled { 0.4 } else { 1.0 });
            let pressed = i as i32 == self.focus;
            list.push_transform(
                if pressed { 1.0 - 0.06 * pop } else { 1.0 },
                chip.cx(),
                chip.cy(),
                0.0,
                0.0,
            );
        };
        let end = || {
            list.pop_transform();
            list.pop_opacity();
        };
        // ---- bodies, then the one gliding ring, then the words ----
        for i in 0..self.options.len() {
            let chip = on_screen(i);
            begin(i, chip);
            chips.chip(chip, "", self.shown[i].value, Look::default());
            end();
        }
        let glide = self.highlight.rect(canvas.time);
        let ring = Rect::new(
            self.bounds.x + glide.x,
            self.bounds.y + glide.y,
            glide.w,
            glide.h,
        );
        chips.focus_ring(
            ring,
            self.chip_radius(&chips, ring),
            self.active_amount.value,
        );
        for i in 0..self.options.len() {
            let chip = on_screen(i);
            let value = clamp01(self.shown[i].value);
            let ink = if strokes {
                mix(theme.text_muted, theme.accent, value)
            } else {
                mix(theme.text, Painter::on(theme.accent), value)
            };
            begin(i, chip);
            // The label is centred while the chip is off; switched on, label and
            // check are centred together, so the label slides aside as the check
            // draws itself and the chip never changes width.
            let mark = if self.style.check {
                self.style.check_size + 8.0
            } else {
                0.0
            };
            // The chip was sized for exactly this label: half a pixel of slack keeps
            // rounding from deciding that it no longer fits.
            let room = (chip.w - 2.0 * self.style.chip_padding - mark).max(10.0) + 0.5;
            let label = fit_label(&paint, &self.options[i].label, self.style.text_size, room);
            let width = paint.label_width(&label, self.style.text_size);
            let cx = chip.cx() + mark * 0.5 * value;
            paint.label(
                &label,
                cx,
                chip.cy() + self.style.text_size * 0.35,
                self.style.text_size,
                ink,
                Align::Center,
            );
            if self.style.check {
                draw_check(
                    list,
                    Rect::new(
                        cx - width * 0.5 - mark,
                        chip.cy() - self.style.check_size * 0.5,
                        self.style.check_size,
                        self.style.check_size,
                    ),
                    value,
                    ink,
                );
            }
            end();
        }
    }

    fn ensure_layout(&self) {
        let count = self.options.len();
        let extra = 2.0 * self.style.chip_padding
            + (if self.style.check {
                self.style.check_size + 8.0
            } else {
                0.0
            });
        let mut widths = vec![0.0; count];
        if let Some(fonts) = &*self.fonts.borrow() {
            let scratch = DrawList::default();
            let paint = Painter::new(&scratch, fonts, &self.style.base.theme, 0);
            for i in 0..count {
                widths[i] = paint.label_width(&self.options[i].label, self.style.text_size) + extra;
            }
            self.measured.set(true);
        } else {
            for i in 0..count {
                widths[i] =
                    self.options[i].label.len() as f32 * self.style.text_size * 0.56 + extra;
            }
        }
        self.wrap(&widths);
    }

    /// Places chips of these widths, row by row.
    fn wrap(&self, widths: &[f32]) {
        let count = widths.len();
        let mut rects = self.rects.borrow_mut();
        let mut rows = self.row.borrow_mut();
        rects.resize_with(count, Default::default);
        rows.resize_with(count, Default::default);
        let finish = |rects: &mut [Rect], used: f32| {
            let spare = (self.bounds.w - used).max(0.0);
            let shift = if self.style.align == Align::Center {
                spare * 0.5
            } else if self.style.align == Align::Right {
                spare
            } else {
                0.0
            };
            for rect in rects {
                rect.x += shift;
            }
        };
        let mut x: f32 = 0.0;
        let mut y = self.title_height();
        let mut row: i32 = 0;
        let mut start: usize = 0;
        for i in 0..count {
            let w = widths[i].min(self.bounds.w.max(1.0));
            if x > 0.0 && x + w > self.bounds.w + 0.5 {
                finish(&mut rects[start..i], x - self.style.gap);
                x = 0.0;
                y += self.style.chip_height + self.style.row_gap;
                row += 1;
                start = i;
            }
            rects[i] = Rect::new(x, y, w, self.style.chip_height);
            rows[i] = row;
            x += w + self.style.gap;
        }
        finish(&mut rects[start..], x - self.style.gap);
    }

    fn chip_radius(&self, paint: &Painter<'_>, chip: Rect) -> f32 {
        if paint.theme().pill_chips {
            chip.h * 0.5
        } else {
            paint.control_radius(chip)
        }
    }

    fn nearest_in_row(&self, row: i32, x: f32) -> i32 {
        let mut best: i32 = -1;
        let mut best_distance: f32 = 0.0;
        for i in 0..self.rects.borrow().len() {
            if self.row.borrow()[i] != row {
                continue;
            }
            let r = self.rects.borrow()[i];
            let distance = if x < r.x {
                r.x - x
            } else if x > r.x + r.w {
                x - r.x - r.w
            } else {
                0.0
            };
            if best < 0 || distance < best_distance {
                best = i as i32;
                best_distance = distance;
            }
        }
        best
    }

    fn title_height(&self) -> f32 {
        if self.title.is_empty() && !self.style.counter {
            0.0
        } else {
            self.style.title_size + self.style.title_gap
        }
    }
}

fn stroke_only(style: SurfaceStyle) -> bool {
    style == SurfaceStyle::Outline || style == SurfaceStyle::Glow
}

/// The check mark of Painter::checkbox, on its own.
fn draw_check(list: &DrawList, r: Rect, value: f32, ink: Color) {
    if value <= 0.01 {
        return;
    }
    let s = r.w;
    let x0 = r.x + s * 0.1;
    let y0 = r.y + s * 0.52;
    let x1 = r.x + s * 0.38;
    let y1 = r.y + s * 0.8;
    let x2 = r.x + s * 0.9;
    let y2 = r.y + s * 0.2;
    let first = clamp01(value * 2.5);
    let second = clamp01((value - 0.4) / 0.6);
    let width = (s * 0.16).max(2.5);
    list.line(
        x0,
        y0,
        x0 + (x1 - x0) * first,
        y0 + (y1 - y0) * first,
        width,
        ink,
    );
    if second > 0.0 {
        list.line(
            x1,
            y1,
            x1 + (x2 - x1) * second,
            y1 + (y2 - y1) * second,
            width,
            ink,
        );
    }
}

/// The theme a chip of this shape is painted with.
fn shaped(theme: &Theme, shape: TagShape) -> Theme {
    let mut out = *theme;
    if shape == TagShape::Pill {
        out.pill_chips = true;
    } else if shape == TagShape::Square {
        out.pill_chips = false;
        out.radius = 0.0;
    }
    out
}
