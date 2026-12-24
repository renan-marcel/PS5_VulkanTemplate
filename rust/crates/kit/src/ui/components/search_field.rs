// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: SearchField, a search box with a suggestions list.

use crate::audio::cues::Cue;
use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_body, play_cue,
    refuse,
};
use crate::ui::components::focus_frame::{focus_frame, focus_frame_goes_under};
use crate::ui::components::overlay::draw_overlay_panel;
use crate::ui::components::progress::Spinner;
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::SurfaceStyle;
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

#[derive(Clone, Default)]
pub struct Suggestion {
    pub text: String,
    /// right-aligned, quiet ("Racing", "12 results")
    pub detail: String,
    /// yours
    pub tag: i32,
}

#[derive(Clone)]
pub struct SearchFieldStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub field_height: f32,
    /// one suggestion
    pub row_height: f32,
    /// between the field and the list
    pub gap: f32,
    /// inside the list's panel
    pub list_padding: f32,
    /// the "Recent" line
    pub header_height: f32,
    /// suggestions shown at most
    pub max_rows: i32,
    pub text_size: f32,
    pub row_size: f32,
    pub detail_size: f32,
    pub header_size: f32,
    /// of the focused suggestion
    pub highlight: HighlightStyle,
    /// the list floats on a panel; false: rows on the page
    pub list_panel: bool,
    /// a line under the part of a suggestion that matches
    pub match_underline: bool,
    /// an "x" at the end of the field while it has text
    pub clear_button: bool,
    /// a magnifier or a clock before each row
    pub row_icons: bool,
    /// the list stays while the field is not active
    pub keep_open: bool,
    /// the field is a pill whatever the theme's radius
    pub pill: bool,
    /// false: only the caret says the field is active
    pub focus_ring: bool,
    /// text without a panel under it sits on the page
    pub on_page: bool,
    pub recent_title: String,
    pub empty_text: String,
    /// characters; 0 for no limit
    pub max_length: i32,
    /// seconds after the last edit before the provider is asked
    pub debounce: f32,
    /// a picked suggestion joins the recent searches
    pub remember: bool,
    pub max_recent: i32,
    /// a picked suggestion becomes the text
    pub fill_on_pick: bool,
    /// edges that hand the focus back
    pub exits: EdgeExits,
    /// seconds per blink; 0 keeps the caret lit
    pub caret_period: f32,
    /// insert(c, feedback)
    pub type_: Cue,
    /// backspace(feedback) and the clear button
    pub erase: Cue,
}

impl Default for SearchFieldStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            field_height: 60.0,
            row_height: 52.0,
            gap: 10.0,
            list_padding: 8.0,
            header_height: 34.0,
            max_rows: 5,
            text_size: 24.0,
            row_size: 23.0,
            detail_size: 19.0,
            header_size: 16.0,
            highlight: HighlightStyle::default(),
            list_panel: true,
            match_underline: true,
            clear_button: true,
            row_icons: true,
            keep_open: false,
            pill: false,
            focus_ring: true,
            on_page: false,
            recent_title: "Recent".to_string(),
            empty_text: "No matches".to_string(),
            max_length: 0,
            debounce: 0.25,
            remember: true,
            max_recent: 5,
            fill_on_pick: true,
            exits: EdgeExits::default(),
            caret_period: 1.0,
            type_: Cue::Type,
            erase: Cue::Erase,
        }
    }
}

/// A search box: a magnifier, the query, a spinner while it "searches", a
/// clear button, and under it a list of suggestions with the matching part of
/// each one emphasised. With an empty query the list shows recent searches.
/// Like TextField it has no keyboard of its own: confirm on the field returns
/// activated so the screen can open one and feed insert() and backspace().
///
///   ui::SearchField search;
///   search.style.theme = theme;
///   search.set_placeholder("Search the library");
///   search.set_recent({"racing", "tide"});
///   search.provider = [&](std::string_view query, std::vector<ui::Suggestion> &out) {
///       for (const Game &game : games)
///           if (matches(game.title, query)) out.push_back({game.title, game.genre});
///   };
///   search.set_bounds({1100, 290, 440, search.preferred_height()});
///   ...
///   search.set_active(focused);
///   if (search.handle(input, feedback) == ui::Event::activated)
///   {
///       if (search.has_pick()) open(search.picked());   // a suggestion was chosen
///       else open_keyboard();                            // confirm on the field
///   }
///   search.update(dt);
///   search.draw(canvas);
#[derive(Clone)]
pub struct SearchField {
    pub style: SearchFieldStyle,
    /// fills the suggestions for a query
    pub provider: Option<Rc<dyn Fn(&str, &mut Vec<Suggestion>)>>,
    text: String,
    placeholder: String,
    recent: Vec<String>,
    rows: Vec<Suggestion>,
    picked: Suggestion,
    has_pick: bool,
    showing_recent: bool,
    /// the provider answered the current query
    asked: bool,
    bounds: Rect,
    focus: i32,
    /// where the highlight rests while the focus is on the field
    last_row: i32,
    active: bool,
    busy: bool,
    pending: f32,
    exit: Direction,
    spinner: Spinner,
    /// Animation.
    blink: f32,
    results_age: f32,
    field_focus: Spring,
    clear_focus: Spring,
    clear_shown: Spring,
    list_focus: Spring,
    open: Spring,
    height: Spring,
    highlight: Highlight,
    shake: Pulse,
    press: Pulse,
}

impl Default for SearchField {
    fn default() -> Self {
        let mut this = Self {
            style: SearchFieldStyle::default(),
            provider: None,
            text: String::new(),
            placeholder: String::new(),
            recent: Vec::new(),
            rows: Vec::new(),
            picked: Suggestion::default(),
            has_pick: false,
            showing_recent: true,
            asked: false,
            bounds: Rect::new(0.0, 0.0, 440.0, 360.0),
            focus: SearchField::FOCUS_FIELD,
            last_row: 0,
            active: false,
            busy: false,
            pending: 0.0,
            exit: Direction::None,
            spinner: Spinner::default(),
            blink: 0.0,
            results_age: 10.0,
            field_focus: Spring::default(),
            clear_focus: Spring::default(),
            clear_shown: Spring::default(),
            list_focus: Spring::default(),
            open: Spring::default(),
            height: Spring::default(),
            highlight: Highlight::default(),
            shake: Pulse::default(),
            press: Pulse::default(),
        };
        // Nothing is being searched for yet.
        this.spinner.set_spinning(false, true);
        this
    }
}

impl SearchField {
    /// focus() values that are not a suggestion row.
    pub const FOCUS_FIELD: i32 = -1;

    pub const FOCUS_CLEAR: i32 = -2;

    pub fn set_placeholder(&mut self, placeholder: String) {
        self.placeholder = placeholder;
    }

    /// Shown while the query is empty, newest first.
    pub fn set_recent(&mut self, recent: Vec<String>) {
        self.recent = recent;
        if self.text.is_empty() {
            self.ask();
        }
    }

    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    pub fn add_recent(&mut self, query: &str) {
        if query.is_empty() {
            return;
        }
        self.recent.retain(|x| *x != query);
        self.recent.insert(0, query.to_string());
        if self.style.max_recent > 0 && self.recent.len() > self.style.max_recent as usize {
            self.recent.truncate(self.style.max_recent as usize);
        }
        if self.text.is_empty() {
            self.ask();
        }
    }

    pub fn set_text(&mut self, text: &str) {
        self.text.clear();
        if !self.insert_utf8(text) {
            self.edited();
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn length(&self) -> i32 {
        characters(&self.text)
    }

    pub fn full(&self) -> bool {
        self.style.max_length > 0 && self.length() >= self.style.max_length
    }

    /// Silent editing, for code and for a Keyboard (which plays its own cues).
    /// False when nothing changed.
    pub fn insert(&mut self, c: u8) -> bool {
        if c < 0x20 || c == 0x7f || self.full() {
            return false;
        }
        self.text.push(c as char);
        self.edited();
        true
    }

    pub fn insert_utf8(&mut self, utf8: &str) -> bool {
        let mut changed = false;
        let mut at: usize = 0;
        while at < utf8.len() && !self.full() {
            let mut next = at + 1;
            while next < utf8.len() && continuation(utf8.as_bytes()[next]) {
                next += 1;
            }
            if utf8.as_bytes()[at] >= 0x20 && utf8.as_bytes()[at] != 0x7f {
                self.text.push_str(&utf8[at..at + (next - at)]);
                changed = true;
            }
            at = next;
        }
        if changed {
            self.edited();
        }
        changed
    }

    pub fn backspace(&mut self) -> bool {
        if self.text.is_empty() {
            return false;
        }
        drop_last(&mut self.text);
        self.edited();
        true
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.edited();
    }

    /// Editing with the field's own voice, like TextField.
    pub fn insert_feedback(&mut self, c: u8, feedback: &mut Feedback) -> Event {
        if !self.insert(c) {
            let at = self.bounds.cx();
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                &mut self.shake,
                at,
            );
        }
        play_cue(
            feedback,
            &self.style.base,
            self.style.type_,
            self.bounds.cx(),
            1.0,
            1.0,
        );
        Event::Changed
    }

    pub fn backspace_feedback(&mut self, feedback: &mut Feedback) -> Event {
        if !self.backspace() {
            let at = self.bounds.cx();
            return refuse(
                feedback,
                &self.style.base,
                &InputFrame::default(),
                &mut self.shake,
                at,
            );
        }
        play_cue(
            feedback,
            &self.style.base,
            self.style.erase,
            self.bounds.cx(),
            1.0,
            1.0,
        );
        Event::Changed
    }

    /// True from an edit until the provider answered, and while set_busy(true).
    pub fn searching(&self) -> bool {
        self.pending > 0.0 || self.busy
    }

    /// For a search that runs elsewhere: keeps the spinner turning.
    pub fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
    }

    /// Asks the provider now, without the debounce.
    pub fn refresh(&mut self) {
        self.ask();
    }

    pub fn suggestions(&self) -> &[Suggestion] {
        &self.rows
    }

    /// True while the rows are recent searches rather than answers.
    pub fn showing_recent(&self) -> bool {
        self.showing_recent
    }

    /// kFocusField, kFocusClear, or the index of a suggestion.
    pub fn focus(&self) -> i32 {
        self.focus
    }

    pub fn in_list(&self) -> bool {
        self.focus >= 0
    }

    /// After Event::activated: whether a suggestion was chosen, and which.
    pub fn has_pick(&self) -> bool {
        self.has_pick
    }

    pub fn picked(&self) -> &Suggestion {
        &self.picked
    }

    /// The edge the focus left through when handle() returned none on a
    /// direction (style.exits).
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// The bounds give the position and the width; the field is at the top
    /// and the list drops below it, as tall as its rows.
    pub fn set_bounds(&mut self, bounds: Rect) {
        let changed =
            bounds.x != self.bounds.x || bounds.y != self.bounds.y || bounds.w != self.bounds.w;
        self.bounds = bounds;
        if changed {
            self.retarget(true);
        }
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The field and a list of max_rows suggestions with its header.
    pub fn preferred_height(&self) -> f32 {
        self.style.field_height
            + self.style.gap
            + 2.0 * self.style.list_padding
            + self.style.header_height
            + self.style.max_rows.max(0) as f32 * self.style.row_height
    }

    pub fn field_rect(&self) -> Rect {
        Rect::new(
            self.bounds.x,
            self.bounds.y,
            self.bounds.w,
            self.style.field_height,
        )
    }

    pub fn list_rect(&self) -> Rect {
        Rect::new(
            self.bounds.x,
            self.bounds.y + self.style.field_height + self.style.gap,
            self.bounds.w,
            self.list_height(),
        )
    }

    pub fn set_active(&mut self, active: bool) {
        if active && !self.active {
            self.blink = 0.0;
        }
        self.active = active;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        self.has_pick = false;
        let x = self.bounds.cx();
        let rows = self.shown_rows();
        if self.focus >= rows {
            self.focus = if rows > 0 {
                rows - 1
            } else {
                SearchField::FOCUS_FIELD
            };
        }
        if input.is_pressed(Action::Back) {
            self.focus = SearchField::FOCUS_FIELD;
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
        if input.nav != Direction::None {
            let before = self.focus;
            match input.nav {
                Direction::Down => {
                    if self.focus < 0 && rows > 0 {
                        self.focus = 0;
                    } else if self.focus >= 0 && self.focus + 1 < rows {
                        self.focus += 1;
                    } else {
                        return self.leave(input, feedback);
                    }
                }
                Direction::Up => {
                    if self.focus > 0 {
                        self.focus -= 1;
                    } else if self.focus == 0 {
                        self.focus = SearchField::FOCUS_FIELD;
                    } else {
                        return self.leave(input, feedback);
                    }
                }
                Direction::Left => {
                    if self.focus != SearchField::FOCUS_CLEAR {
                        return self.leave(input, feedback);
                    }
                    self.focus = SearchField::FOCUS_FIELD;
                }
                _ => {
                    if self.focus != SearchField::FOCUS_FIELD || !self.has_clear() {
                        return self.leave(input, feedback);
                    }
                    self.focus = SearchField::FOCUS_CLEAR;
                }
            }
            if self.focus >= 0 {
                self.last_row = self.focus;
                // Entering the list, the highlight appears on the row; inside it
                // glides.
                self.retarget(before < 0);
            }
            let along = if rows > 1 && self.focus >= 0 {
                self.focus as f32 / (rows - 1) as f32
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
        if input.is_pressed(Action::Confirm) {
            if self.focus == SearchField::FOCUS_CLEAR {
                self.clear();
                self.focus = SearchField::FOCUS_FIELD;
                play_cue(feedback, &self.style.base, self.style.erase, x, 1.0, 1.0);
                return Event::Changed;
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
            if self.focus >= 0 {
                self.picked = self.rows[self.focus as usize].clone();
                self.has_pick = true;
                if self.style.base.sounds.rumble > 0.0 {
                    feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.04);
                }
                if self.style.remember {
                    let query = self.picked.text.clone();
                    self.add_recent(&query);
                }
                if self.style.fill_on_pick {
                    // The query is answered: the list closes until the next edit.
                    self.text = self.picked.text.clone();
                    self.blink = 0.0;
                    self.pending = 0.0;
                    self.rows.clear();
                    self.showing_recent = false;
                    self.asked = false;
                }
                self.focus = SearchField::FOCUS_FIELD;
            }
            return Event::Activated;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.blink += dt;
        self.results_age += dt;
        if self.pending > 0.0 {
            self.pending -= dt;
            if self.pending <= 0.0 {
                self.ask();
            }
        }
        let field = self.field_rect();
        let line = self.style.base.theme.underline_fields;
        let mut right = field.x + field.w - (if line { 4.0 } else { 16.0 });
        if self.has_clear() {
            right -= CLEAR_SIZE + 10.0;
        }
        self.spinner.style.base.theme = self.style.base.theme;
        self.spinner.style.base.reduced_motion = self.style.base.reduced_motion;
        self.spinner.set_bounds(Rect::new(
            right - SPINNER_SIZE,
            field.cy() - SPINNER_SIZE * 0.5,
            SPINNER_SIZE,
            SPINNER_SIZE,
        ));
        self.spinner.set_spinning(self.searching(), false);
        self.spinner.update(dt);
        let omega = self.style.base.omega().max(14.0);
        self.field_focus.target = if self.active && self.focus == SearchField::FOCUS_FIELD {
            1.0
        } else {
            0.0
        };
        self.field_focus.update(dt, 18.0);
        self.clear_focus.target = if self.active && self.focus == SearchField::FOCUS_CLEAR {
            1.0
        } else {
            0.0
        };
        self.clear_focus.update(dt, 18.0);
        self.clear_shown.target = if self.has_clear() { 1.0 } else { 0.0 };
        self.clear_shown.update(dt, 18.0);
        self.list_focus.target = if self.active && self.focus >= 0 {
            1.0
        } else {
            0.0
        };
        self.list_focus.update(dt, 18.0);
        let height = self.list_height();
        self.open.target = if (self.active || self.style.keep_open) && height > 0.0 {
            1.0
        } else {
            0.0
        };
        self.open.update(dt, omega);
        // A closing list keeps its height while it fades.
        if height > 0.0 {
            self.height.target = height;
        }
        self.height.update(dt, omega);
        self.retarget(false);
        self.highlight.update(dt, &self.style.base);
        self.shake.update(dt, 7.0);
        self.press.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.style.base.theme, canvas.glass);
        let nudge = if self.style.base.reduced_motion {
            0.0
        } else {
            shake(self.shake.value, canvas.time, 9.0, 9.0)
        };
        list.push_transform(1.0, 0.0, 0.0, nudge, 0.0);
        self.draw_field(canvas, &paint);
        list.pop_transform();
        self.draw_list(canvas, &paint);
    }

    fn shown_rows(&self) -> i32 {
        (self.rows.len() as i32).min(self.style.max_rows.max(0))
    }

    fn has_header(&self) -> bool {
        self.showing_recent && !self.style.recent_title.is_empty() && self.shown_rows() > 0
    }

    fn has_clear(&self) -> bool {
        self.style.clear_button && !self.text.is_empty()
    }

    fn list_height(&self) -> f32 {
        let rows = self.shown_rows();
        if rows > 0 {
            return 2.0 * self.style.list_padding
                + (if self.has_header() {
                    self.style.header_height
                } else {
                    0.0
                })
                + rows as f32 * self.style.row_height;
        }
        // A query the provider had no answer for says so instead of closing.
        if self.asked
            && !self.text.is_empty()
            && self.provider.is_some()
            && !self.style.empty_text.is_empty()
        {
            return 2.0 * self.style.list_padding + self.style.row_height;
        }
        0.0
    }

    fn row_rect(&self, index: i32) -> Rect {
        let list = self.list_rect();
        Rect::new(
            list.x + self.style.list_padding,
            list.y
                + self.style.list_padding
                + (if self.has_header() {
                    self.style.header_height
                } else {
                    0.0
                })
                + index as f32 * self.style.row_height,
            list.w - 2.0 * self.style.list_padding,
            self.style.row_height,
        )
    }

    fn edited(&mut self) {
        self.blink = 0.0;
        if self.text.is_empty() || self.style.debounce <= 0.0 {
            self.ask();
        } else {
            self.pending = self.style.debounce;
            self.asked = false;
            // Answers to the previous query may stay until the new ones arrive;
            // recent searches may not: they answer nothing that was typed.
            if self.showing_recent {
                self.rows.clear();
                self.showing_recent = false;
                if self.focus >= 0 {
                    self.focus = SearchField::FOCUS_FIELD;
                }
            }
        }
        if self.focus == SearchField::FOCUS_CLEAR && !self.has_clear() {
            self.focus = SearchField::FOCUS_FIELD;
        }
    }

    fn ask(&mut self) {
        self.pending = 0.0;
        self.rows.clear();
        self.showing_recent = self.text.is_empty();
        if self.showing_recent {
            for query in &self.recent {
                self.rows.push(Suggestion {
                    text: query.to_string(),
                    detail: String::new(),
                    tag: 0,
                });
            }
        } else if self.provider.is_some() {
            (self.provider.as_ref().unwrap())(&self.text, &mut self.rows);
        }
        self.asked = true;
        self.results_age = 0.0;
        let rows = self.shown_rows();
        if self.focus >= rows {
            self.focus = if rows > 0 {
                rows - 1
            } else {
                SearchField::FOCUS_FIELD
            };
        }
        self.last_row = self.last_row.max(0).min((rows - 1).max(0));
        self.retarget(true);
    }

    fn retarget(&mut self, snap: bool) {
        let target = self.row_rect(if self.focus >= 0 {
            self.focus
        } else {
            self.last_row
        });
        self.highlight.target(target);
        if snap {
            self.highlight.snap(target);
        }
    }

    fn leave(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if self.style.exits.allows(input.nav) {
            self.exit = input.nav;
            return Event::None;
        }
        let at = self.bounds.cx();
        refuse(
            feedback,
            &self.style.base,
            input,
            if self.focus >= 0 {
                self.highlight.refusal()
            } else {
                &mut self.shake
            },
            at,
        )
    }

    fn shown(&self, paint: &Painter<'_>, room: f32) -> String {
        let mut display = self.text.clone();
        while !display.is_empty() && paint.body_width(&display, self.style.text_size) > room {
            drop_first(&mut display);
        }
        display
    }

    fn draw_field(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let field = self.field_rect();
        let focus = self.field_focus.value;
        let line = theme.underline_fields;
        let white =
            !line && (theme.style == SurfaceStyle::Bevel || theme.style == SurfaceStyle::Hard);
        let face = if white {
            theme.light
        } else {
            theme.surface_high
        };
        let page_ink = if self.style.on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let page_quiet = if self.style.on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        let ink = if line {
            page_ink
        } else if white {
            Painter::on(face)
        } else {
            theme.text
        };
        let quiet = if line {
            page_quiet
        } else if white {
            ink.with_alpha(0.55)
        } else {
            theme.text_muted
        };
        let radius = if self.style.pill {
            field.h * 0.5
        } else {
            theme.radius.min(12.0)
        };
        let cy = field.cy();
        let under = !line && focus_frame_goes_under(theme);
        let ring = if self.style.focus_ring { focus } else { 0.0 };
        if under {
            focus_frame(canvas, theme, field, radius, ring, true);
        }
        if line {
            let thick = 2.0 + 2.0 * focus;
            list.rounded_rect(
                Rect::new(field.x, field.y + field.h - thick, field.w, thick),
                0.0,
                mix(page_quiet, theme.primary, focus),
            );
        } else {
            paint.well(field, radius, face);
        }
        draw_magnifier(
            list,
            field.x + (if line { 12.0 } else { 30.0 }),
            cy,
            9.0,
            mix(quiet, ink, focus),
        );
        let text_x = field.x + (if line { 38.0 } else { 56.0 });
        let mut right = field.x + field.w - (if line { 4.0 } else { 16.0 });
        // The clear button: a small plate that fills with the primary colour and
        // grows when the focus is on it.
        let shown_clear = clamp01(self.clear_shown.value);
        if shown_clear > 0.01 {
            let on = clamp01(self.clear_focus.value);
            let cx = right - CLEAR_SIZE * 0.5;
            let half = CLEAR_SIZE * 0.5 * (1.0 + 0.14 * on);
            let plate = Rect::new(cx - half, cy - half, 2.0 * half, 2.0 * half);
            list.push_opacity(shown_clear);
            paint.fill(
                plate,
                if paint.control_radius(plate) < 3.0 {
                    0.0
                } else {
                    half
                },
                mix(quiet.with_alpha(0.22), theme.primary, on),
            );
            let cross = mix(ink, theme.on_primary, on);
            list.line(cx - 5.0, cy - 5.0, cx + 5.0, cy + 5.0, 2.6, cross);
            list.line(cx + 5.0, cy - 5.0, cx - 5.0, cy + 5.0, 2.6, cross);
            list.pop_opacity();
        }
        if self.has_clear() {
            right -= CLEAR_SIZE + 10.0;
        }
        self.spinner.draw(canvas);
        right -= SPINNER_SIZE + 10.0;
        let room = (right - text_x).max(20.0);
        let baseline = cy + self.style.text_size * 0.35;
        let mut end: f32 = 0.0;
        if !self.text.is_empty() {
            end = paint.body(
                &self.shown(paint, room),
                text_x,
                baseline,
                self.style.text_size,
                ink,
                Align::Left,
            );
        } else if !self.placeholder.is_empty() {
            // It steps aside for the caret instead of sitting under it.
            paint.body(
                &fit_body(paint, &self.placeholder, self.style.text_size, room - 12.0),
                text_x + 12.0 * focus,
                baseline,
                self.style.text_size,
                quiet,
                Align::Left,
            );
        }
        let lit = self.style.caret_period <= 0.0
            || self.style.base.reduced_motion
            || self.blink % self.style.caret_period < self.style.caret_period * 0.5;
        if self.active && self.focus == SearchField::FOCUS_FIELD && lit {
            let caret = if line {
                theme.primary
            } else if white || theme.style == SurfaceStyle::Pixel {
                ink
            } else {
                theme.accent
            };
            list.rounded_rect(
                Rect::new(
                    text_x + end + 3.0,
                    cy - self.style.text_size * 0.62,
                    2.5,
                    self.style.text_size * 1.24,
                ),
                0.0,
                caret,
            );
        }
        if !line && !under {
            focus_frame(canvas, theme, field, radius, ring, true);
        }
    }

    fn draw_list(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let open = clamp01(self.open.value);
        let mut panel = self.list_rect();
        panel.h = self.height.value;
        if open <= 0.01 || panel.h < 4.0 {
            return;
        }
        let still = self.style.base.reduced_motion;
        let on_page = !self.style.list_panel && self.style.on_page;
        let base_ink = if on_page {
            paint.page_text()
        } else {
            theme.text
        };
        let base_quiet = if on_page {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        list.push_opacity(open);
        list.push_transform(
            1.0,
            0.0,
            0.0,
            0.0,
            if still { 0.0 } else { -8.0 * (1.0 - open) },
        );
        if self.style.list_panel {
            draw_overlay_panel(
                canvas,
                theme,
                panel,
                true,
                0.62,
                theme.radius_card.min(18.0),
            );
        }
        // The rows are cut by the panel while its height follows their number.
        list.push_clip(panel.inset(-8.0));
        if self.has_header() {
            paint.label(
                &self.style.recent_title,
                panel.x + self.style.list_padding + ROW_INSET,
                panel.y
                    + self.style.list_padding
                    + self.style.header_height * 0.5
                    + self.style.header_size * 0.35,
                self.style.header_size,
                base_quiet,
                Align::Left,
            );
        }
        let in_list = clamp01(self.list_focus.value);
        self.highlight
            .draw(canvas, &self.style.base, self.style.highlight, in_list);
        let rows = self.shown_rows();
        for i in 0..rows {
            let row = &self.rows[i as usize];
            let rect = self.row_rect(i);
            if rect.y > panel.y + panel.h {
                break;
            }
            let in_ = if still {
                cubic_out(self.results_age / 0.16)
            } else {
                stagger(self.results_age, i, 0.03, 0.24)
            };
            let focus = self.highlight.coverage(rect) * in_list;
            let strong = Highlight::text_color_resting(
                &self.style.base,
                self.style.highlight,
                focus,
                base_ink,
            );
            let mut soft = Highlight::text_color_resting(
                &self.style.base,
                self.style.highlight,
                focus,
                base_quiet,
            );
            if self.style.highlight.kind == HighlightKind::Fill {
                soft = mix(soft, strong.with_alpha(0.72), focus);
            }
            list.push_opacity(in_);
            list.push_transform(
                1.0,
                0.0,
                0.0,
                0.0,
                if still { 0.0 } else { 8.0 * (1.0 - in_) },
            );
            let mut x = rect.x + ROW_INSET;
            let mut right = rect.x + rect.w - ROW_INSET;
            if self.style.row_icons {
                if self.showing_recent {
                    draw_clock(list, x + 9.0, rect.cy(), 8.5, soft);
                } else {
                    draw_magnifier(list, x + 9.0, rect.cy(), 6.5, soft);
                }
                x += ICON_ROOM;
            }
            if !row.detail.is_empty() {
                right -= paint.body(
                    &fit_body(paint, &row.detail, self.style.detail_size, rect.w * 0.4),
                    right,
                    rect.cy() + self.style.detail_size * 0.35,
                    self.style.detail_size,
                    soft,
                    Align::Right,
                );
                right -= 16.0;
            }
            let baseline = rect.cy() + self.style.row_size * 0.35;
            let cut = fit_body(paint, &row.text, self.style.row_size, (right - x).max(24.0));
            let at = if self.showing_recent {
                usize::MAX
            } else {
                find_match(&cut, &self.text)
            };
            if at == usize::MAX {
                paint.body(&cut, x, baseline, self.style.row_size, strong, Align::Left);
            } else {
                // Before, match, after: the match is what the player typed, so
                // it is the part set at full strength.
                let whole = &cut;
                x += paint.body(
                    &whole[..at],
                    x,
                    baseline,
                    self.style.row_size,
                    soft,
                    Align::Left,
                );
                let width = paint.body(
                    &whole[at..at + self.text.len()],
                    x,
                    baseline,
                    self.style.row_size,
                    strong,
                    Align::Left,
                );
                if self.style.match_underline {
                    list.rounded_rect(
                        Rect::new(x, baseline + 5.0, width, 2.5),
                        0.0,
                        mix(
                            theme.accent,
                            strong,
                            if self.style.highlight.kind == HighlightKind::Fill {
                                focus
                            } else {
                                0.0
                            },
                        ),
                    );
                }
                x += width;
                paint.body(
                    &whole[at + self.text.len()..],
                    x,
                    baseline,
                    self.style.row_size,
                    soft,
                    Align::Left,
                );
            }
            list.pop_transform();
            list.pop_opacity();
        }
        if rows == 0 && self.asked && !self.text.is_empty() {
            let rect = self.row_rect(0);
            list.push_opacity(cubic_out(self.results_age / 0.2));
            paint.body(
                &fit_body(
                    paint,
                    &self.style.empty_text,
                    self.style.row_size,
                    rect.w - 2.0 * ROW_INSET,
                ),
                rect.x + ROW_INSET,
                rect.cy() + self.style.row_size * 0.35,
                self.style.row_size,
                base_quiet,
                Align::Left,
            );
            list.pop_opacity();
        }
        list.pop_clip();
        list.pop_transform();
        list.pop_opacity();
    }
}

/// the clear button's plate
const CLEAR_SIZE: f32 = 30.0;
/// the "searching" spinner
const SPINNER_SIZE: f32 = 26.0;
/// between a row's edge and its content
const ROW_INSET: f32 = 14.0;
/// a row's leading symbol and the space after it
const ICON_ROOM: f32 = 32.0;
fn continuation(c: u8) -> bool {
    c as i32 & 0xc0 == 0x80
}

fn characters(text: &str) -> i32 {
    let mut count: i32 = 0;
    for c in text.bytes() {
        count += if continuation(c) { 0 } else { 1 };
    }
    count
}

fn drop_last(text: &mut String) {
    while !text.is_empty() && continuation(text.as_bytes()[text.len() - 1]) {
        text.pop();
    }
    if !text.is_empty() {
        text.pop();
    }
}

fn drop_first(text: &mut String) {
    let mut next: usize = 1;
    while next < text.len() && continuation(text.as_bytes()[next]) {
        next += 1;
    }
    text.drain(..next);
}

fn lower(c: u8) -> u8 {
    if c.is_ascii_uppercase() {
        (c as i32 - b'A' as i32 + b'a' as i32) as u8
    } else {
        c
    }
}

/// Where `query` first occurs in `text`, ignoring ASCII case.
fn find_match(text: &str, query: &str) -> usize {
    if query.is_empty() || query.len() > text.len() {
        return usize::MAX;
    }
    {
        let mut at: usize = 0;
        while at + query.len() <= text.len() {
            let mut same: usize = 0;
            while same < query.len()
                && lower(text.as_bytes()[at + same]) == lower(query.as_bytes()[same])
            {
                same += 1;
            }
            if same == query.len() {
                return at;
            }
            at += 1;
        }
    }
    usize::MAX
}

/// A magnifier from a ring and a stroke; r is the radius of the lens.
fn draw_magnifier(list: &DrawList, cx: f32, cy: f32, r: f32, ink: Color) {
    let pen = (r * 0.3).max(2.0);
    list.ring(cx - r * 0.25, cy - r * 0.25, r, pen, ink);
    list.line(
        cx + r * 0.55,
        cy + r * 0.55,
        cx + r * 1.25,
        cy + r * 1.25,
        pen * 1.15,
        ink,
    );
}

/// A clock: "you searched for this before".
fn draw_clock(list: &DrawList, cx: f32, cy: f32, r: f32, ink: Color) {
    let pen = (r * 0.24).max(2.0);
    list.ring(cx, cy, r, pen, ink);
    list.line(cx, cy, cx, cy - r * 0.5, pen, ink);
    list.line(cx, cy, cx + r * 0.36, cy + r * 0.2, pen, ink);
}
