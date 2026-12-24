// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Keyboard, an on-screen keyboard for a controller.

use crate::audio::cues::Cue;
use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, DrawList, Rect};
use crate::gfx::font::Align;
use crate::ui::components::action_glyph::{action_glyph_width, draw_action_glyph};
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, play_cue, refuse,
};
use crate::ui::components::progress::RadiusSource;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::text;
use crate::ui::motion::Pulse;
use crate::ui::theme::{FontRole, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeyKind {
    /// types `text` (or `shifted`)
    #[default]
    Character,
    Space,
    Shift,
    Backspace,
    /// switches to the next layout
    Layout,
    Done,
}

impl KeyKind {
    /// Every value, in order.
    pub const ALL: [Self; 6] = [
        Self::Character,
        Self::Space,
        Self::Shift,
        Self::Backspace,
        Self::Layout,
        Self::Done,
    ];
}

#[derive(Clone)]
pub struct KeyboardKey {
    pub kind: KeyKind,
    /// what it types, UTF-8; may be several characters (".com")
    pub text: String,
    /// what it types while shift is on; empty: the same
    pub shifted: String,
    /// columns it covers
    pub span: i32,
    /// shown instead of the text or the default word
    pub label: String,
}

impl Default for KeyboardKey {
    fn default() -> Self {
        Self {
            kind: KeyKind::Character,
            text: String::new(),
            shifted: String::new(),
            span: 1,
            label: String::new(),
        }
    }
}

/// A layout is data: rows of keys on a grid of `columns`. A row that covers
/// fewer columns than the grid is centred.
#[derive(Clone)]
pub struct KeyboardLayout {
    /// shown on the key that switches to it ("abc", "#+=")
    pub name: String,
    pub columns: i32,
    pub rows: Vec<Vec<KeyboardKey>>,
}

impl Default for KeyboardLayout {
    fn default() -> Self {
        Self {
            name: String::new(),
            columns: 10,
            rows: Vec::new(),
        }
    }
}

impl KeyboardLayout {
    /// One key per ASCII character; letters get their capital as `shifted`.
    pub fn add_row(&mut self, characters: &str) -> &mut KeyboardLayout {
        let mut row: Vec<KeyboardKey> = Vec::new();
        for c in characters.chars() {
            let mut key = KeyboardKey {
                text: c.to_string(),
                ..KeyboardKey::default()
            };
            if c.is_ascii_lowercase() {
                key.shifted = c.to_ascii_uppercase().to_string();
            }
            row.push(key);
        }
        self.rows.push(row);
        self
    }

    pub fn add_row_keys(&mut self, keys: Vec<KeyboardKey>) -> &mut KeyboardLayout {
        self.rows.push(keys);
        self
    }

    pub fn letters() -> KeyboardLayout {
        let mut layout = KeyboardLayout {
            name: "abc".to_string(),
            columns: 10,
            ..KeyboardLayout::default()
        };
        layout
            .add_row("1234567890")
            .add_row("qwertyuiop")
            .add_row("asdfghjkl'")
            .add_row("zxcvbnm,.?");
        // Punctuation doubles up under shift, as on a physical keyboard.
        layout.rows[2][9].shifted = "\"".to_string();
        layout.rows[3][7].shifted = ";".to_string();
        layout.rows[3][8].shifted = ":".to_string();
        layout.rows[3][9].shifted = "!".to_string();
        layout.add_row_keys(vec![
            wide(KeyKind::Shift, 2),
            wide(KeyKind::Layout, 1),
            wide(KeyKind::Space, 3),
            wide(KeyKind::Backspace, 2),
            wide(KeyKind::Done, 2),
        ]);
        layout
    }

    pub fn symbols() -> KeyboardLayout {
        let mut layout = KeyboardLayout {
            name: "#+=".to_string(),
            columns: 10,
            ..KeyboardLayout::default()
        };
        layout
            .add_row("1234567890")
            .add_row("!@#$%^&*()")
            .add_row("-_=+[]{}<>");
        layout.add_row("/\\|:;\"'~`?");
        layout.add_row_keys(vec![
            wide(KeyKind::Layout, 3),
            wide(KeyKind::Space, 3),
            wide(KeyKind::Backspace, 2),
            wide(KeyKind::Done, 2),
        ]);
        layout
    }

    pub fn numeric() -> KeyboardLayout {
        let mut layout = KeyboardLayout {
            name: "123".to_string(),
            columns: 3,
            ..KeyboardLayout::default()
        };
        layout.add_row("123").add_row("456").add_row("789");
        layout.add_row_keys(vec![
            wide(KeyKind::Backspace, 1),
            text_key("0", 1),
            wide(KeyKind::Done, 1),
        ]);
        layout
    }

    pub fn email() -> KeyboardLayout {
        let mut layout = KeyboardLayout {
            name: "abc".to_string(),
            columns: 10,
            ..KeyboardLayout::default()
        };
        layout
            .add_row("1234567890")
            .add_row("qwertyuiop")
            .add_row("asdfghjkl@")
            .add_row("zxcvbnm._-");
        layout.add_row_keys(vec![
            wide(KeyKind::Shift, 2),
            wide(KeyKind::Layout, 1),
            wide(KeyKind::Space, 2),
            text_key(".com", 1),
            wide(KeyKind::Backspace, 2),
            wide(KeyKind::Done, 2),
        ]);
        layout
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeyboardShift {
    #[default]
    Off,
    /// the next letter only
    Once,
    /// until it is pressed again
    Lock,
}

impl KeyboardShift {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Off, Self::Once, Self::Lock];
}

/// The buttons that act without moving the focus. Action::count means "none".
/// Nothing is bound by default, so the keyboard never takes a button a screen
/// uses for something else; standard() is the mapping players know.
#[derive(Clone, Copy)]
pub struct KeyboardBindings {
    /// repeats while held
    pub backspace: Action,
    pub space: Action,
    pub shift: Action,
    pub layout: Action,
    pub done: Action,
}

impl KeyboardBindings {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        backspace: Action::Count,
        space: Action::Count,
        shift: Action::Count,
        layout: Action::Count,
        done: Action::Count,
    };
}

impl Default for KeyboardBindings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl KeyboardBindings {
    /// Square deletes, Triangle is space, L2 is shift, R2 switches to symbols.
    pub fn standard() -> KeyboardBindings {
        KeyboardBindings {
            backspace: Action::West,
            space: Action::North,
            shift: Action::JumpPrev,
            layout: Action::JumpNext,
            ..KeyboardBindings::default()
        }
    }
}

#[derive(Clone)]
pub struct KeyboardStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// one column; 0: the columns share the bounds' width
    pub key_width: f32,
    /// one row; 0: the rows share the bounds' height
    pub key_height: f32,
    /// between keys
    pub gap: f32,
    pub radius_source: RadiusSource,
    /// RadiusSource::custom
    pub radius: f32,
    /// between the panel and the keys (panel = true)
    pub panel_padding: f32,
    /// the symbols of shift, backspace, space and done
    pub icon_size: f32,
    /// the controller glyph of a bound key
    pub glyph_size: f32,
    /// characters
    pub label_size: f32,
    /// the words on wide keys
    pub wide_label_size: f32,
    /// fill by default
    pub highlight: HighlightStyle,
    /// every key is a themed surface; false: flat caps
    pub surfaces: bool,
    /// a themed panel behind the keys
    pub panel: bool,
    /// a bound key shows its controller button
    pub binding_glyphs: bool,
    /// wide keys show a word beside their symbol when it fits
    pub wide_labels: bool,
    pub space_label: String,
    pub done_label: String,
    /// left / right leave through one edge and enter by the other
    pub wrap: bool,
    /// up and down return to the column the player left
    pub column_memory: bool,
    /// edges that hand the focus back; an exit beats the wrap
    pub exits: EdgeExits,
    /// a second press of shift locks it
    pub shift_lock: bool,
    /// arm shift while the text is empty (needs set_length)
    pub auto_capital: bool,
    /// refuse characters from here on; 0: no limit (needs set_length)
    pub max_length: i32,
    pub bindings: KeyboardBindings,
    /// a held backspace waits this long ...
    pub repeat_delay: f32,
    /// ... then deletes once per interval
    pub repeat_interval: f32,
    /// a pressed key shrinks by this share
    pub press_dip: f32,
    /// seconds between rows arriving; 0 for none
    pub entrance_step: f32,
    /// keys to the right sound a little higher
    pub pitch_by_column: bool,
    /// a character went out
    pub type_: Cue,
    /// a backspace went out
    pub erase: Cue,
}

impl Default for KeyboardStyle {
    fn default() -> Self {
        let mut this = Self {
            base: ComponentStyle::default(),
            key_width: 0.0,
            key_height: 0.0,
            gap: 8.0,
            radius_source: RadiusSource::Theme,
            radius: 10.0,
            panel_padding: 16.0,
            icon_size: 26.0,
            glyph_size: 30.0,
            label_size: 28.0,
            wide_label_size: 21.0,
            highlight: HighlightStyle::default(),
            surfaces: true,
            panel: true,
            binding_glyphs: true,
            wide_labels: true,
            space_label: "Space".to_string(),
            done_label: "Done".to_string(),
            wrap: true,
            column_memory: true,
            exits: EdgeExits::default(),
            shift_lock: true,
            auto_capital: false,
            max_length: 0,
            bindings: KeyboardBindings::default(),
            repeat_delay: 0.42,
            repeat_interval: 0.09,
            press_dip: 0.06,
            entrance_step: 0.04,
            pitch_by_column: true,
            type_: Cue::Type,
            erase: Cue::Erase,
        };
        // A filled plate is what players know from console keyboards.
        this.highlight.kind = HighlightKind::Fill;
        this
    }
}

#[derive(Clone, Copy, Default)]
pub struct KeyboardMetrics {
    /// the keys' own rectangle
    pub board: Rect,
    pub unit_w: f32,
    pub unit_h: f32,
}

impl KeyboardMetrics {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        board: Rect::DEFAULT,
        unit_w: 0.0,
        unit_h: 0.0,
    };
}

/// An on-screen keyboard: a grid of keys under one gliding highlight. It does
/// not own the text. Every character goes out through on_text (and typed()),
/// every deletion through on_backspace (and erased()), so it can feed a
/// TextField, a SearchField, a PinEntry or your own buffer.
///
///   ui::Keyboard keys;
///   keys.style.theme = theme;
///   keys.style.bindings = ui::KeyboardBindings::standard();
///   keys.style.max_length = 12;
///   keys.set_bounds({560, 520, 800, 360});
///   keys.on_text = [&](std::string_view utf8) { name.insert(utf8); };
///   keys.on_backspace = [&] { name.backspace(); };
///   ...
///   keys.set_length(name.length());            // lets it refuse at the limit
///   const ui::Event event = keys.handle(input, feedback);
///   if (event == ui::Event::activated) accept(name.text());   // the Done key
///   if (event == ui::Event::cancelled) close();
///   keys.update(dt);
///   keys.draw(canvas);
#[derive(Clone)]
pub struct Keyboard {
    pub style: KeyboardStyle,
    pub on_text: Option<Rc<dyn Fn(&str)>>,
    pub on_backspace: Option<Rc<dyn Fn()>>,
    pub on_done: Option<Rc<dyn Fn()>>,
    layouts: Vec<KeyboardLayout>,
    layout: i32,
    bounds: Rect,
    row: i32,
    key: i32,
    /// where the player really is, in columns
    column: f32,
    shift: KeyboardShift,
    length: i32,
    armed_for_empty: bool,
    active: bool,
    exit: Direction,
    typed: String,
    erased: i32,
    /// A held backspace: handle() notes it, update() counts the time.
    holding: bool,
    hold: f32,
    /// Animation.
    age: f32,
    layout_age: f32,
    highlight: Highlight,
    /// the highlight leaving through an edge while it wraps
    ghost: Highlight,
    wrap: Pulse,
    press: Pulse,
    press_row: i32,
    press_key: i32,
    shift_blend: Spring,
    lock_blend: Spring,
    active_amount: Spring,
}

impl Default for Keyboard {
    fn default() -> Self {
        let mut this = Self {
            style: KeyboardStyle::default(),
            on_text: None,
            on_backspace: None,
            on_done: None,
            layouts: Vec::new(),
            layout: 0,
            bounds: Rect::new(0.0, 0.0, 800.0, 360.0),
            row: 0,
            key: 0,
            column: 0.5,
            shift: KeyboardShift::Off,
            length: -1,
            armed_for_empty: false,
            active: true,
            exit: Direction::None,
            typed: String::new(),
            erased: 0,
            holding: false,
            hold: 0.0,
            age: 10.0,
            layout_age: 10.0,
            highlight: Highlight::default(),
            ghost: Highlight::default(),
            wrap: Pulse::default(),
            press: Pulse::default(),
            press_row: -1,
            press_key: -1,
            shift_blend: Spring::default(),
            lock_blend: Spring::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
        };
        this.set_layouts(vec![KeyboardLayout::letters(), KeyboardLayout::symbols()]);
        this
    }
}

impl Keyboard {
    pub fn set_layouts(&mut self, layouts: Vec<KeyboardLayout>) {
        self.layouts = layouts;
        for layout in &mut self.layouts {
            // A row without keys has nothing to focus: drop it here once instead
            // of guarding every loop.
            layout.rows.retain(|row| !row.is_empty());
            layout.columns = layout.columns.max(1);
        }
        self.layouts.retain(|layout| !(layout.rows.is_empty()));
        self.layout = self
            .layout
            .max(0)
            .min((self.layouts.len() as i32 - 1).max(0));
        self.layout_age = 0.0;
        self.relocate();
        self.retarget(true);
    }

    pub fn layouts(&self) -> &[KeyboardLayout] {
        &self.layouts
    }

    pub fn layout(&self) -> i32 {
        self.layout
    }

    /// Silent; the focus stays as near as the new layout allows.
    pub fn set_layout(&mut self, index: i32) {
        if self.layouts.is_empty() {
            return;
        }
        let next = index.max(0).min(self.layouts.len() as i32 - 1);
        if next == self.layout {
            return;
        }
        self.layout = next;
        self.layout_age = 0.0;
        self.relocate();
        self.retarget(false);
    }

    pub fn shift(&self) -> KeyboardShift {
        self.shift
    }

    pub fn set_shift(&mut self, shift: KeyboardShift) {
        self.shift = shift;
    }

    /// How long the text it feeds is, in characters: lets the keyboard refuse
    /// at max_length and on an empty text, and arm shift for a first capital.
    /// It keeps count of what it emits; call this when the text changed some
    /// other way. A negative length means "unknown": nothing is refused.
    pub fn set_length(&mut self, length: i32) {
        self.length = length;
    }

    pub fn length(&self) -> i32 {
        self.length
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        // A parent may place the keyboard every frame: only a real change snaps
        // the highlight, or it would never glide.
        let changed = bounds.x != self.bounds.x
            || bounds.y != self.bounds.y
            || bounds.w != self.bounds.w
            || bounds.h != self.bounds.h;
        self.bounds = bounds;
        if changed {
            self.retarget(true);
        }
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The size the current layout needs with key_width and key_height (72 by
    /// 64 where the style leaves them at 0).
    pub fn preferred_width(&self) -> f32 {
        let columns = if self.empty() {
            10.0
        } else {
            self.current().columns as f32
        };
        let key = if self.style.key_width > 0.0 {
            self.style.key_width
        } else {
            DEFAULT_KEY_WIDTH
        };
        columns * key
            + (columns - 1.0) * self.style.gap
            + (if self.style.panel {
                2.0 * self.style.panel_padding
            } else {
                0.0
            })
    }

    pub fn preferred_height(&self) -> f32 {
        let rows = if self.empty() {
            5.0
        } else {
            self.current().rows.len() as f32
        };
        let key = if self.style.key_height > 0.0 {
            self.style.key_height
        } else {
            DEFAULT_KEY_HEIGHT
        };
        rows * key
            + (rows - 1.0) * self.style.gap
            + (if self.style.panel {
                2.0 * self.style.panel_padding
            } else {
                0.0
            })
    }

    /// An inactive keyboard keeps a faint highlight.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.typed.clear();
        self.erased = 0;
        self.exit = Direction::None;
        if self.empty() {
            return Event::None;
        }
        let bound = self.style.bindings;
        let pressed =
            |action: Action| -> bool { action != Action::Count && input.is_pressed(action) };
        let held = |action: Action| -> bool { action != Action::Count && input.is_held(action) };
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
        let mut result = Event::None;
        if input.nav != Direction::None {
            result = self.move_(input, feedback);
        }
        // The shortcuts press their key on screen too, so the player learns
        // which key each button stands for.
        if pressed(bound.shift) {
            self.toggle_shift(feedback);
        }
        if pressed(bound.layout) {
            self.cycle_layout(feedback);
        }
        if pressed(bound.space) {
            result = self.space(feedback);
        }
        // Backspace repeats while it is held, from its shortcut or from confirm
        // on its key. The input model repeats directions only, so the time is
        // counted in update() and spent here.
        let confirm = input.is_pressed(Action::Confirm);
        let on_erase = self.focused().kind == KeyKind::Backspace;
        if pressed(bound.backspace) || on_erase && confirm {
            result = self.erase(false, feedback);
            self.hold = 0.0;
            self.holding = true;
        } else if held(bound.backspace) || on_erase && input.is_held(Action::Confirm) {
            let interval = self.style.repeat_interval.max(0.02);
            while self.hold >= self.style.repeat_delay {
                self.hold -= interval;
                result = self.erase(true, feedback);
            }
            self.holding = true;
        }
        if confirm && !on_erase {
            result = self.activate(self.row, self.key, feedback);
        }
        if pressed(bound.done) {
            result = self.done(feedback);
        }
        result
    }

    pub fn update(&mut self, dt: f32) {
        self.age += dt;
        self.layout_age += dt;
        self.hold = if self.holding { self.hold + dt } else { 0.0 };
        self.holding = false;
        // A text that starts gets a capital without the player asking, once: if
        // they turn shift off again it stays off.
        if self.length != 0 {
            self.armed_for_empty = false;
        } else if self.style.auto_capital && !self.armed_for_empty {
            if self.shift == KeyboardShift::Off {
                self.shift = KeyboardShift::Once;
            }
            self.armed_for_empty = true;
        }
        // The knobs may have changed since the last frame: follow them.
        self.retarget(false);
        self.highlight.update(dt, &self.style.base);
        self.ghost.update(dt, &self.style.base);
        self.wrap.update(dt, 13.0);
        self.press.update(dt, 14.0);
        self.shift_blend.target = if self.shifted() { 1.0 } else { 0.0 };
        self.shift_blend.update(dt, 22.0);
        self.lock_blend.target = if self.shift == KeyboardShift::Lock {
            1.0
        } else {
            0.0
        };
        self.lock_blend.update(dt, 22.0);
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        if self.empty() {
            return;
        }
        let rows = &self.current().rows;
        let still = self.style.base.reduced_motion;
        let swap = cubic_out(self.layout_age / LAYOUT_FADE);
        let entrance = |row: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || still {
                return cubic_out(self.age / 0.2) * swap;
            }
            stagger(self.age, row, self.style.entrance_step, 0.34) * swap
        };
        // A key arrives from a little below and dips around its centre when it
        // is pressed. Returns how far it is pressed.
        let push_key = |row: i32, key: i32, rect: Rect| -> f32 {
            let in_ = entrance(row);
            let press = if row == self.press_row && key == self.press_key {
                self.press.value
            } else {
                0.0
            };
            list.push_opacity(in_);
            list.push_transform(
                if still {
                    1.0
                } else {
                    1.0 - self.style.press_dip * press
                },
                rect.cx(),
                rect.cy(),
                0.0,
                if still { 0.0 } else { 14.0 * (1.0 - in_) },
            );
            press
        };
        let pop_key = || {
            list.pop_transform();
            list.pop_opacity();
        };
        // 1. The keys themselves.
        let armed = clamp01(self.shift_blend.value);
        for r in 0..rows.len() as i32 {
            let count = rows[r as usize].len() as i32;
            for k in 0..count {
                let key = self.key_at(r, k);
                let rect = self.key_rect(r, k);
                let radius = self.key_radius(&paint, rect);
                let press = push_key(r, k, rect);
                if self.style.surfaces {
                    let look = key_paint(theme, key.kind == KeyKind::Done);
                    paint.surface(rect, radius, look.fill, look.edge, 1.0 - press, look.border);
                    if key.kind == KeyKind::Shift && armed > 0.01 {
                        paint.stroke(
                            rect,
                            radius,
                            theme.border.max(2.5),
                            theme.accent.with_alpha(armed),
                        );
                    }
                } else if key.kind == KeyKind::Shift && armed > 0.01 {
                    paint.fill(rect, radius, theme.accent.with_alpha(0.2 * armed));
                }
                pop_key();
            }
        }
        // 2. The highlight. While it wraps it is clipped to the board, so the
        //    move reads as "out through this edge, in through that one".
        let mut look = self.style.highlight;
        let focus_rect = self.key_rect(self.row, self.key);
        if look.radius < 0.0 {
            look.radius = self.key_radius(&paint, focus_rect);
        }
        if self.press_row == self.row && self.press_key == self.key {
            look.grow -= 2.0 * self.press.value;
        }
        let amount = (0.35 + 0.65 * self.active_amount.value) * entrance(self.row);
        let wrapping = self.wrap.value > 0.01;
        if wrapping {
            list.push_clip(if self.style.panel {
                self.bounds
            } else {
                self.metrics().board.inset(-self.style.gap)
            });
            self.ghost.draw(
                canvas,
                &self.style.base,
                look,
                amount * clamp01(self.wrap.value),
            );
        }
        self.highlight.draw(canvas, &self.style.base, look, amount);
        let mut done_row: i32 = 0;
        let mut done_key: i32 = 0;
        if look.kind == HighlightKind::Fill
            && self.style.surfaces
            && look.color.a <= 0.0
            && self.find_kind(KeyKind::Done, &mut done_row, &mut done_key)
        {
            // The Done key already has the plate's colour: on it the focus would
            // vanish, so there the theme's ring joins the plate.
            let cover = self.highlight.coverage(self.key_rect(done_row, done_key));
            paint.focus_ring(
                self.highlight.rect(canvas.time),
                look.radius,
                cover * amount,
            );
        }
        if wrapping {
            list.pop_clip();
        }
        // 3. The caps, coloured by the highlight above them.
        let flat = if self.style.panel {
            theme.text
        } else {
            paint.page_text()
        };
        let mut flat_done = theme.primary;
        if theme.style == SurfaceStyle::Bevel || theme.style == SurfaceStyle::Pixel {
            flat_done = flat;
        } else if theme.style == SurfaceStyle::Sketch {
            flat_done = theme.on_primary;
        }
        for r in 0..rows.len() as i32 {
            let count = rows[r as usize].len() as i32;
            for k in 0..count {
                let key = self.key_at(r, k);
                let mut rect = self.key_rect(r, k);
                let is_done = key.kind == KeyKind::Done;
                let resting = if self.style.surfaces {
                    key_paint(theme, is_done).ink
                } else if is_done {
                    flat_done
                } else {
                    flat
                };
                let cover = self.highlight.coverage(rect) * self.active_amount.value;
                let ink = Highlight::text_color_resting(&self.style.base, look, cover, resting);
                let press = push_key(r, k, rect);
                if self.style.surfaces {
                    let mut dx: f32 = 0.0;
                    let mut dy: f32 = 0.0;
                    pressed_offset(theme, clamp01(press), &mut dx, &mut dy);
                    rect.x += dx;
                    rect.y += dy;
                }
                self.draw_cap(canvas, &paint, key, rect, ink);
                pop_key();
            }
        }
    }

    pub fn focus_row(&self) -> i32 {
        self.row
    }

    pub fn focus_key(&self) -> i32 {
        self.key
    }

    pub fn focused(&self) -> &KeyboardKey {
        static NONE: KeyboardKey = KeyboardKey {
            kind: KeyKind::Character,
            text: String::new(),
            shifted: String::new(),
            span: 1,
            label: String::new(),
        };
        if self.empty() {
            &NONE
        } else {
            self.key_at(self.row, self.key)
        }
    }

    pub fn set_focus(&mut self, row: i32, key: i32, snap: bool) {
        if self.empty() {
            return;
        }
        self.row = row.max(0).min(self.current().rows.len() as i32 - 1);
        let count = self.current().rows[self.row as usize].len() as i32;
        self.key = key.max(0).min(count - 1);
        self.column = self.key_centre(self.row, self.key);
        self.retarget(snap);
    }

    /// The edge the focus left through when handle() returned none on a
    /// direction (style.exits).
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn key_rect(&self, row: i32, key: i32) -> Rect {
        if self.empty() {
            return self.bounds;
        }
        let m = self.metrics();
        let pitch = m.unit_w + self.style.gap;
        let span = self.key_at(row, key).span.max(1) as f32;
        Rect::new(
            m.board.x + self.key_start(row, key) * pitch,
            m.board.y + row as f32 * (m.unit_h + self.style.gap),
            span * pitch - self.style.gap,
            m.unit_h,
        )
    }

    pub fn backspace(&mut self, feedback: &mut Feedback) -> Event {
        self.erase(false, feedback)
    }

    pub fn space(&mut self, feedback: &mut Feedback) -> Event {
        let mut row: i32 = -1;
        let mut key: i32 = -1;
        if self.find_kind(KeyKind::Space, &mut row, &mut key) {
            self.press(row, key);
        }
        self.emit(" ", row, key, false, feedback)
    }

    pub fn done(&mut self, feedback: &mut Feedback) -> Event {
        let mut row: i32 = 0;
        let mut key: i32 = 0;
        let has_key = self.find_kind(KeyKind::Done, &mut row, &mut key);
        if has_key {
            self.press(row, key);
        }
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.activate,
            if has_key {
                self.key_rect(row, key).cx()
            } else {
                -1.0
            },
            1.0,
            1.0,
        );
        if self.style.base.sounds.rumble > 0.0 {
            feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
        }
        if self.on_done.is_some() {
            (self.on_done.as_ref().unwrap())();
        }
        Event::Activated
    }

    pub fn toggle_shift(&mut self, feedback: &mut Feedback) {
        let mut row: i32 = 0;
        let mut key: i32 = 0;
        let has_key = self.find_kind(KeyKind::Shift, &mut row, &mut key);
        if has_key {
            self.press(row, key);
        }
        let x = if has_key {
            self.key_rect(row, key).cx()
        } else {
            -1.0
        };
        match self.shift {
            KeyboardShift::Off => {
                self.shift = KeyboardShift::Once;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    1.0,
                    1.0,
                );
            }
            KeyboardShift::Once => {
                self.shift = if self.style.shift_lock {
                    KeyboardShift::Lock
                } else {
                    KeyboardShift::Off
                };
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    if self.style.shift_lock { 1.12 } else { 0.9 },
                    1.0,
                );
            }
            KeyboardShift::Lock => {
                self.shift = KeyboardShift::Off;
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    0.9,
                    1.0,
                );
            }
        }
    }

    pub fn cycle_layout(&mut self, feedback: &mut Feedback) {
        if self.empty() {
            return;
        }
        if self.layouts.len() < 2 {
            let at = self.bounds.cx();
            refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                self.highlight.refusal(),
                at,
            );
            return;
        }
        let on_key = self.focused().kind == KeyKind::Layout;
        self.set_layout((self.layout + 1) % self.layouts.len() as i32);
        self.shift = KeyboardShift::Off;
        let mut row: i32 = 0;
        let mut key: i32 = 0;
        if self.find_kind(KeyKind::Layout, &mut row, &mut key) {
            // The player who pressed the switch key finds it under the focus
            // again, wherever the new layout keeps it.
            if on_key {
                self.set_focus(row, key, false);
            }
            self.press(row, key);
        }
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.page,
            self.bounds.cx(),
            1.0,
            1.0,
        );
    }

    /// Presses the key that types `utf8` as if the player had: the highlight
    /// glides there and the key dips. Shift and the layout follow as needed.
    /// "\b" is backspace and "\n" is done. For tutorials, demos and tests.
    pub fn tap(&mut self, utf8: &str, feedback: &mut Feedback) -> Event {
        self.typed.clear();
        self.erased = 0;
        self.exit = Direction::None;
        if self.empty() {
            return Event::None;
        }
        let mut row: i32 = 0;
        let mut key: i32 = 0;
        if utf8 == "\x08" || utf8 == "\n" || utf8 == " " {
            let kind = if utf8 == "\x08" {
                KeyKind::Backspace
            } else if utf8 == "\n" {
                KeyKind::Done
            } else {
                KeyKind::Space
            };
            if self.find_kind(kind, &mut row, &mut key) {
                self.set_focus(row, key, false);
                return self.activate(row, key, feedback);
            }
            if kind == KeyKind::Backspace {
                return self.erase(false, feedback);
            }
            return if kind == KeyKind::Done {
                self.done(feedback)
            } else {
                self.emit(" ", -1, -1, false, feedback)
            };
        }
        // The current layout first, as typed before as shifted; then the others.
        let count = self.layouts.len() as i32;
        for step in 0..count {
            let index = (self.layout + step) % count;

            for want_shift in 0_i32..2 {
                for r in 0..self.layouts[index as usize].rows.len() {
                    for k in 0..self.layouts[index as usize].rows[r].len() {
                        let candidate = &self.layouts[index as usize].rows[r][k];
                        if candidate.kind != KeyKind::Character {
                            continue;
                        }
                        let has_shift =
                            !candidate.shifted.is_empty() && (candidate.shifted != candidate.text);
                        if if want_shift == 0 {
                            utf8 != candidate.text
                        } else {
                            !has_shift || (utf8 != candidate.shifted)
                        } {
                            continue;
                        }
                        self.set_layout(index);
                        if want_shift != 0 && self.shift == KeyboardShift::Off {
                            self.shift = KeyboardShift::Once;
                        } else if want_shift == 0 && has_shift {
                            self.shift = KeyboardShift::Off;
                        }
                        self.set_focus(r as i32, k as i32, false);
                        return self.activate(self.row, self.key, feedback);
                    }
                }
            }
        }
        // No key types it: it goes out all the same.
        self.emit(utf8, -1, -1, false, feedback)
    }

    /// What the last handle() or tap() sent out, for owners that poll instead
    /// of setting the callbacks. Apply the deletions first.
    pub fn typed(&self) -> &str {
        &self.typed
    }

    pub fn erased(&self) -> i32 {
        self.erased
    }

    fn current(&self) -> &KeyboardLayout {
        &self.layouts[self.layout as usize]
    }

    fn empty(&self) -> bool {
        self.layouts.is_empty()
    }

    fn key_at(&self, row: i32, key: i32) -> &KeyboardKey {
        &self.current().rows[row as usize][key as usize]
    }

    fn metrics(&self) -> KeyboardMetrics {
        let mut m = KeyboardMetrics::default();
        let inner = if self.style.panel {
            self.bounds.inset(self.style.panel_padding)
        } else {
            self.bounds
        };
        let columns = if self.empty() {
            1.0
        } else {
            self.current().columns as f32
        };
        let rows = if self.empty() {
            1.0
        } else {
            self.current().rows.len() as f32
        };
        m.unit_w = if self.style.key_width > 0.0 {
            self.style.key_width
        } else {
            (inner.w - (columns - 1.0) * self.style.gap) / columns
        };
        m.unit_h = if self.style.key_height > 0.0 {
            self.style.key_height
        } else {
            (inner.h - (rows - 1.0) * self.style.gap) / rows
        };
        m.unit_w = m.unit_w.max(8.0);
        m.unit_h = m.unit_h.max(8.0);
        let w = columns * m.unit_w + (columns - 1.0) * self.style.gap;
        let h = rows * m.unit_h + (rows - 1.0) * self.style.gap;
        m.board = Rect::new(inner.cx() - w * 0.5, inner.cy() - h * 0.5, w, h);
        m
    }

    fn row_start(&self, row: i32) -> f32 {
        let mut used: i32 = 0;
        for key in &self.current().rows[row as usize] {
            used += key.span.max(1);
        }
        ((self.current().columns - used) as f32 * 0.5).max(0.0)
    }

    fn key_start(&self, row: i32, key: i32) -> f32 {
        let keys = &self.current().rows[row as usize];
        let mut before: i32 = 0;
        for i in 0..key {
            before += keys[i as usize].span.max(1);
        }
        self.row_start(row) + before as f32
    }

    fn key_centre(&self, row: i32, key: i32) -> f32 {
        self.key_start(row, key) + self.key_at(row, key).span.max(1) as f32 * 0.5
    }

    fn key_under(&self, row: i32, column: f32) -> i32 {
        let count = self.current().rows[row as usize].len() as i32;
        let mut nearest: i32 = 0;
        let mut distance: f32 = 1000000000.0;
        for i in 0..count {
            let start = self.key_start(row, i);
            let span = self.key_at(row, i).span.max(1) as f32;
            if column >= start && column < start + span {
                return i;
            }
            let away = (start + span * 0.5 - column).abs();
            if away < distance {
                distance = away;
                nearest = i;
            }
        }
        nearest
    }

    fn find_kind(&self, kind: KeyKind, row: &mut i32, key: &mut i32) -> bool {
        if self.empty() {
            return false;
        }
        let rows = &self.current().rows;
        for r in 0..rows.len() {
            for k in 0..rows[r].len() {
                if rows[r][k].kind == kind {
                    *row = r as i32;
                    *key = k as i32;
                    return true;
                }
            }
        }
        false
    }

    fn key_radius(&self, paint: &Painter<'_>, r: Rect) -> f32 {
        let half = r.w.min(r.h) * 0.5;
        match self.style.radius_source {
            RadiusSource::Pill => half,
            RadiusSource::Square => 0.0,
            RadiusSource::Custom => self.style.radius.min(half),
            _ => paint.control_radius(r),
        }
    }

    fn shifted(&self) -> bool {
        self.shift != KeyboardShift::Off
    }

    fn relocate(&mut self) {
        if self.empty() {
            self.key = 0;
            self.row = 0;
            return;
        }
        self.row = self.row.max(0).min(self.current().rows.len() as i32 - 1);
        self.key = self.key_under(self.row, self.column);
    }

    fn retarget(&mut self, snap: bool) {
        if self.empty() {
            return;
        }
        let target = self.key_rect(self.row, self.key);
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
    }

    fn press(&mut self, row: i32, key: i32) {
        self.press_row = row;
        self.press_key = key;
        self.press.trigger(1.0);
    }

    fn move_(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let rows = &self.current().rows;
        let from = self.key_rect(self.row, self.key);
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let right = input.nav == Direction::Right;
            let count = rows[self.row as usize].len() as i32;
            let mut next = self.key + (if right { 1 } else { -1 });
            let mut wrapped = false;
            if next < 0 || next >= count {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                // A held direction stops at the edge instead of circling forever.
                if !self.style.wrap || count < 2 || input.nav_repeat {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        from.cx(),
                    );
                }
                next = if right { 0 } else { count - 1 };
                wrapped = true;
            }
            self.key = next;
            self.column = self.key_centre(self.row, self.key);
            if wrapped && !self.style.base.reduced_motion {
                // The old highlight slides out through the edge it was pushed
                // against while the real one enters from behind the other.
                let way = if right { 1.0 } else { -1.0 };
                let margin = self.style.gap + self.style.panel_padding;
                self.ghost = self.highlight;
                self.ghost.target(Rect::new(
                    from.x + way * (from.w + margin),
                    from.y,
                    from.w,
                    from.h,
                ));
                let to = self.key_rect(self.row, self.key);
                self.highlight
                    .snap(Rect::new(to.x - way * (to.w + margin), to.y, to.w, to.h));
                self.highlight.target(to);
                self.wrap.trigger(1.0);
            } else {
                self.retarget(false);
            }
        } else {
            let next = self.row + (if input.nav == Direction::Down { 1 } else { -1 });
            if next < 0 || next >= rows.len() as i32 {
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    from.cx(),
                );
            }
            // column_ is where the player really is: a wide key covers several
            // columns, and going back up returns to the one they left.
            let column = if self.style.column_memory {
                self.column
            } else {
                self.key_centre(self.row, self.key)
            };
            self.row = next;
            self.key = self.key_under(self.row, column);
            if !self.style.column_memory {
                self.column = self.key_centre(self.row, self.key);
            }
            self.retarget(false);
        }
        // Rows sound like steps: lower rows, lower pitch.
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.move_,
            self.key_rect(self.row, self.key).cx(),
            1.1 - 0.035 * self.row as f32,
            1.0,
        );
        Event::Moved
    }

    fn activate(&mut self, row: i32, key: i32, feedback: &mut Feedback) -> Event {
        let pressed = self.key_at(row, key).clone();
        self.press(row, key);
        match pressed.kind {
            KeyKind::Character => {
                let has_shift = !pressed.shifted.is_empty() && (pressed.shifted != pressed.text);
                let capital = has_shift && self.shifted();
                let event = self.emit(
                    if capital {
                        &pressed.shifted
                    } else {
                        &pressed.text
                    },
                    row,
                    key,
                    capital,
                    feedback,
                );
                // A shift for one letter is spent by a letter, not by a digit.
                if event == Event::Changed && has_shift && self.shift == KeyboardShift::Once {
                    self.shift = KeyboardShift::Off;
                }
                event
            }
            KeyKind::Space => self.emit(" ", row, key, false, feedback),
            KeyKind::Shift => {
                self.toggle_shift(feedback);
                Event::None
            }
            KeyKind::Backspace => self.erase(false, feedback),
            KeyKind::Layout => {
                self.cycle_layout(feedback);
                Event::None
            }
            KeyKind::Done => self.done(feedback),
        }
    }

    fn emit(
        &mut self,
        utf8: &str,
        row: i32,
        key: i32,
        capital: bool,
        feedback: &mut Feedback,
    ) -> Event {
        let x = if row >= 0 {
            self.key_rect(row, key).cx()
        } else {
            self.bounds.cx()
        };
        if self.style.max_length > 0 && self.length >= self.style.max_length {
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                self.highlight.refusal(),
                x,
            );
        }
        if self.on_text.is_some() {
            (self.on_text.as_ref().unwrap())(utf8);
        }
        self.typed.push_str(utf8);
        if self.length >= 0 {
            self.length += characters(utf8);
        }
        let mut pitch: f32 = 1.0;
        if self.style.pitch_by_column && row >= 0 && self.current().columns > 1 {
            pitch = lerp(
                0.96,
                1.05,
                clamp01(self.key_centre(row, key) / self.current().columns as f32),
            );
        }
        // Capitals sound a touch higher.
        play_cue(
            feedback,
            &self.style.base,
            self.style.type_,
            x,
            if capital { pitch * 1.06 } else { pitch },
            1.0,
        );
        Event::Changed
    }

    fn erase(&mut self, repeat: bool, feedback: &mut Feedback) -> Event {
        let mut row: i32 = 0;
        let mut key: i32 = 0;
        let has_key = self.find_kind(KeyKind::Backspace, &mut row, &mut key);
        let x = if has_key {
            self.key_rect(row, key).cx()
        } else {
            self.bounds.cx()
        };
        if self.length == 0 {
            let quiet = InputFrame {
                nav_repeat: repeat,
                ..InputFrame::default()
            };
            return refuse(
                feedback,
                &self.style.base,
                &quiet,
                self.highlight.refusal(),
                x,
            );
        }
        if has_key {
            self.press(row, key);
        }
        if self.on_backspace.is_some() {
            (self.on_backspace.as_ref().unwrap())();
        }
        self.erased += 1;
        if self.length > 0 {
            self.length -= 1;
        }
        play_cue(feedback, &self.style.base, self.style.erase, x, 1.0, 1.0);
        Event::Changed
    }

    fn draw_cap(
        &self,
        canvas: &Canvas<'_>,
        paint: &Painter<'_>,
        key: &KeyboardKey,
        rect: Rect,
        ink: Color,
    ) {
        let list = canvas.list;
        if key.kind == KeyKind::Character {
            let cap = |value: &str, alpha: f32| {
                if alpha <= 0.01 || value.is_empty() {
                    return;
                }
                // A key that types a word (".com") sets it as large as fits.
                let wide = cap_width(canvas, paint, value, self.style.label_size);
                let room = (rect.w - 12.0).max(8.0);
                let size = if wide > room {
                    self.style.label_size * room / wide
                } else {
                    self.style.label_size
                };
                cap_text(
                    canvas,
                    paint,
                    value,
                    rect.cx(),
                    rect.cy() + size * 0.35,
                    size,
                    ink.with_alpha(alpha),
                    Align::Center,
                );
            };
            if !key.label.is_empty() {
                cap(&key.label, 1.0);
            } else if !key.shifted.is_empty() && (key.shifted != key.text) {
                // Both cases are drawn; shift cross-fades between them.
                let upper = clamp01(self.shift_blend.value);
                cap(&key.text, 1.0 - upper);
                cap(&key.shifted, upper);
            } else {
                cap(&key.text, 1.0);
            }
            return;
        }
        // A wide key: [controller glyph] [symbol] [word], centred as one group.
        // What does not fit goes in that order: the word, then the glyph.
        let bound;
        let mut word = String::new();
        let mut symbol = true;
        match key.kind {
            KeyKind::Space => {
                bound = self.style.bindings.space;
                word = self.style.space_label.clone();
            }
            KeyKind::Shift => {
                bound = self.style.bindings.shift;
            }
            KeyKind::Backspace => {
                bound = self.style.bindings.backspace;
            }
            KeyKind::Done => {
                bound = self.style.bindings.done;
                word = self.style.done_label.clone();
            }
            _ => {
                bound = self.style.bindings.layout;
                word = self.layouts[((self.layout + 1) % self.layouts.len() as i32) as usize]
                    .name
                    .clone();
                symbol = false;
            }
        }
        if !key.label.is_empty() {
            word = key.label.clone();
        }
        if symbol && !self.style.wide_labels && key.label.is_empty() {
            word.clear();
        }
        let room = (rect.w - 16.0).max(8.0);
        let mut glyph_w = if self.style.binding_glyphs && bound != Action::Count {
            action_glyph_width(bound, self.style.glyph_size, false)
        } else {
            0.0
        };
        let symbol_w = if symbol {
            self.style.icon_size * 1.2
        } else {
            0.0
        };
        let mut word_size = self.style.wide_label_size;
        let mut word_w = if word.is_empty() {
            0.0
        } else {
            paint.label_width(&word, word_size)
        };
        let total = |glyph_w: f32, word_w: f32| -> f32 {
            let mut sum: f32 = 0.0;
            let mut parts: i32 = 0;
            for part in [glyph_w, symbol_w, word_w] {
                if part > 0.0 {
                    sum += part;
                    parts += 1;
                }
            }
            sum + PART_GAP * (parts - 1).max(0) as f32
        };
        if symbol && total(glyph_w, word_w) > room {
            word_w = 0.0;
        }
        if total(glyph_w, word_w) > room {
            glyph_w = 0.0;
        }
        if !symbol && word_w > room {
            word_size *= room / word_w;
            word_w = paint.label_width(&word, word_size);
        }
        let mut x = rect.cx() - total(glyph_w, word_w) * 0.5;
        if glyph_w > 0.0 {
            draw_action_glyph(
                canvas,
                &self.style.base.theme,
                bound,
                x,
                rect.cy(),
                self.style.glyph_size,
                false,
            );
            x += glyph_w + PART_GAP;
        }
        if symbol {
            draw_icon(
                list,
                key.kind,
                x + symbol_w * 0.5,
                rect.cy(),
                self.style.icon_size,
                ink,
                clamp01(self.shift_blend.value),
                clamp01(self.lock_blend.value),
            );
            x += symbol_w + PART_GAP;
        }
        if word_w > 0.0 {
            paint.label(
                &word,
                x,
                rect.cy() + word_size * 0.35,
                word_size,
                ink,
                Align::Left,
            );
        }
    }
}

/// The key size preferred_width() and preferred_height() assume when the style
/// lets the bounds decide.
const DEFAULT_KEY_WIDTH: f32 = 72.0;
const DEFAULT_KEY_HEIGHT: f32 = 64.0;
/// seconds the keys of a new layout take to appear
const LAYOUT_FADE: f32 = 0.18;
/// between the glyph, the symbol and the word of a wide key
const PART_GAP: f32 = 10.0;
fn characters(text: &str) -> i32 {
    let mut count: i32 = 0;
    for c in text.bytes() {
        count += if c as i32 & 0xc0 == 0x80 { 0 } else { 1 };
    }
    count
}

fn wide(kind: KeyKind, span: i32) -> KeyboardKey {
    let mut key = KeyboardKey {
        kind,
        span,
        ..KeyboardKey::default()
    };
    if kind == KeyKind::Space {
        key.text = " ".to_string();
    }
    key
}

fn text_key(text: &str, span: i32) -> KeyboardKey {
    KeyboardKey {
        text: text.to_string(),
        span,
        ..KeyboardKey::default()
    }
}

/// Painter::label sets a theme's labels in capitals where the theme asks for
/// them. A key cap must show the case it types, so caps are set in the label
/// face with the same sizing rules and no case change.
fn cap_text(
    canvas: &Canvas<'_>,
    paint: &Painter<'_>,
    value: &str,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
    align: Align,
) -> f32 {
    let theme = paint.theme();
    if theme.label == FontRole::Pixel {
        if canvas.fonts.pixel.font.is_empty() {
            return paint.label(value, x, baseline, size, color, align);
        }
        return text(
            canvas.list,
            &canvas.fonts.pixel,
            value,
            x,
            baseline - size * 0.04,
            Painter::pixel_em(size * 0.62),
            color,
            align,
            0.0,
        );
    }
    let scale = if theme.label == FontRole::Hand {
        1.18
    } else {
        1.0
    };
    text(
        canvas.list,
        paint.font(theme.label),
        value,
        x,
        baseline,
        size * scale,
        color,
        align,
        0.0,
    )
}

fn cap_width(canvas: &Canvas<'_>, paint: &Painter<'_>, value: &str, size: f32) -> f32 {
    let theme = paint.theme();
    if theme.label == FontRole::Pixel {
        if canvas.fonts.pixel.font.is_empty() {
            return paint.label_width(value, size);
        }
        return canvas
            .fonts
            .pixel
            .measure(value, Painter::pixel_em(size * 0.62), 0.0);
    }
    let scale = if theme.label == FontRole::Hand {
        1.18
    } else {
        1.0
    };
    paint.font(theme.label).measure(value, size * scale, 0.0)
}

#[derive(Clone, Copy)]
struct KeyPaint {
    fill: Color,
    edge: Color,
    ink: Color,
    border: f32,
}

impl KeyPaint {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        fill: Color::DEFAULT,
        edge: Color::DEFAULT,
        ink: Color::DEFAULT,
        border: -1.0,
    };
}

impl Default for KeyPaint {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The recipe of Painter::button: its primary kind for the Done key and its
/// secondary kind for every other, so a key is a button of the theme.
fn key_paint(theme: &Theme, primary: bool) -> KeyPaint {
    let framed = theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Pixel
        || theme.style == SurfaceStyle::Bevel;
    let line = if theme.button_border < 0.0 {
        theme.border
    } else {
        theme.button_border
    };
    if primary {
        // On lit consoles the edge carries the colour, not the fill.
        if theme.style == SurfaceStyle::Glow {
            return KeyPaint {
                fill: theme.surface,
                edge: theme.primary,
                ink: theme.primary,
                border: -1.0,
            };
        }
        let sketch = theme.style == SurfaceStyle::Sketch;
        return KeyPaint {
            fill: theme.primary,
            edge: if framed {
                theme.outline
            } else if sketch {
                theme.on_primary
            } else {
                theme.primary
            },
            ink: theme.on_primary,
            border: if framed || sketch { theme.border } else { line },
        };
    }
    let hollow = theme.secondary.a <= 0.01;
    KeyPaint {
        fill: theme.secondary,
        edge: if hollow {
            theme.on_secondary
        } else {
            theme.outline
        },
        ink: theme.on_secondary,
        border: if hollow {
            theme.border.max(1.5)
        } else if framed {
            theme.border
        } else {
            line
        },
    }
}

/// How far Painter::surface moves a surface's content when it is pressed. The
/// caps are drawn in a later pass than the surfaces (the highlight lies
/// between them), so the offset is worked out again here.
fn pressed_offset(theme: &Theme, press: f32, dx: &mut f32, dy: &mut f32) {
    *dx = 0.0;
    *dy = 0.0;
    match theme.style {
        SurfaceStyle::Hard => {
            let value = theme.shadow_offset * press;
            *dy = value;
            *dx = value;
        }
        SurfaceStyle::Bevel => {
            let value = if press > 0.5 { 2.0 } else { 0.0 };
            *dy = value;
            *dx = value;
        }
        SurfaceStyle::Sketch => {
            *dy = 2.0 * press;
        }
        _ => {}
    }
}

/// The symbols of the wide keys, drawn from strokes so every face has them.
fn draw_icon(
    list: &DrawList,
    kind: KeyKind,
    cx: f32,
    cy: f32,
    s: f32,
    ink: Color,
    armed: f32,
    locked: f32,
) {
    let pen = (s * 0.11).max(2.5);
    match kind {
        KeyKind::Shift => {
            // Outline: off. Filled: the next letter. Filled with a bar: locked.
            let head = Rect::new(cx - s * 0.42, cy - s * 0.5, s * 0.84, s * 0.54);
            list.triangle(head, ink, pen, 0.0);
            list.triangle(head, ink.with_alpha(armed), 0.0, 0.0);
            list.line(
                cx,
                cy + s * 0.08,
                cx,
                cy + s * 0.26,
                s * 0.2,
                ink.with_alpha(0.4 + 0.6 * armed),
            );
            list.line(
                cx - s * 0.3,
                cy + s * 0.5,
                cx + s * 0.3,
                cy + s * 0.5,
                pen,
                ink.with_alpha(locked),
            );
        }
        KeyKind::Backspace => {
            list.line(cx - s * 0.5, cy, cx + s * 0.5, cy, pen, ink);
            list.line(cx - s * 0.5, cy, cx - s * 0.16, cy - s * 0.32, pen, ink);
            list.line(cx - s * 0.5, cy, cx - s * 0.16, cy + s * 0.32, pen, ink);
        }
        KeyKind::Space => {
            list.line(
                cx - s * 0.55,
                cy + s * 0.22,
                cx + s * 0.55,
                cy + s * 0.22,
                pen,
                ink,
            );
            list.line(
                cx - s * 0.55,
                cy + s * 0.22,
                cx - s * 0.55,
                cy - s * 0.04,
                pen,
                ink,
            );
            list.line(
                cx + s * 0.55,
                cy + s * 0.22,
                cx + s * 0.55,
                cy - s * 0.04,
                pen,
                ink,
            );
        }
        KeyKind::Done => {
            list.line(
                cx - s * 0.42,
                cy + s * 0.02,
                cx - s * 0.12,
                cy + s * 0.3,
                pen,
                ink,
            );
            list.line(
                cx - s * 0.12,
                cy + s * 0.3,
                cx + s * 0.44,
                cy - s * 0.3,
                pen,
                ink,
            );
        }
        _ => {}
    }
}
