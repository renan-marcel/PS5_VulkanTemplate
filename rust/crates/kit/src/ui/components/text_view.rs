// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: TextView, a scrolling article for licences, notes and help.

use crate::audio::cues::Cue;
use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, lerp, smoothstep};
use crate::gfx::draw_list::{Color, DrawList, Rect};
use crate::gfx::font::{Align, Font};
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_label, play_cue,
    refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{Fonts, text};
use crate::ui::motion::Pulse;
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cell::Cell;
use core::cell::RefCell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TextBlockKind {
    /// level 1..3
    #[default]
    Heading,
    /// running text
    Paragraph,
    /// one item of an unordered list
    Bullet,
    /// one item of an ordered list; the number counts by itself
    Numbered,
    /// set in from a bar, in the quiet colour
    Quote,
    /// monospaced lines on a sunken plate; '\n' breaks lines
    Code,
    /// a hairline
    Divider,
    /// "Version ........ 1.4.0"
    KeyValue,
    /// room for a picture, drawn by the `image` slot
    Image,
}

impl TextBlockKind {
    /// Every value, in order.
    pub const ALL: [Self; 9] = [
        Self::Heading,
        Self::Paragraph,
        Self::Bullet,
        Self::Numbered,
        Self::Quote,
        Self::Code,
        Self::Divider,
        Self::KeyValue,
        Self::Image,
    ];
}

/// One block of an article. Build them with the helpers below.
#[derive(Clone)]
pub struct TextBlock {
    pub kind: TextBlockKind,
    /// the words; key_value: the key; image: the caption
    pub text: String,
    /// key_value: the value; numbered: replaces the counted marker
    pub value: String,
    /// heading: 1 (largest) to 3
    pub level: i32,
    /// image: the picture's height; 0 uses style.image_height
    pub height: f32,
    /// yours
    pub tag: i32,
}

impl Default for TextBlock {
    fn default() -> Self {
        Self {
            kind: TextBlockKind::Paragraph,
            text: String::new(),
            value: String::new(),
            level: 1,
            height: 0.0,
            tag: 0,
        }
    }
}

impl TextBlock {
    pub fn heading(text: String, level: i32) -> TextBlock {
        TextBlock {
            kind: TextBlockKind::Heading,
            text,
            level: level.clamp(1, 3),
            ..TextBlock::default()
        }
    }

    pub fn paragraph(text: String) -> TextBlock {
        TextBlock {
            text,
            ..TextBlock::default()
        }
    }

    pub fn bullet(text: String) -> TextBlock {
        TextBlock {
            kind: TextBlockKind::Bullet,
            text,
            ..TextBlock::default()
        }
    }

    pub fn numbered(text: String, marker: String) -> TextBlock {
        TextBlock {
            kind: TextBlockKind::Numbered,
            text,
            value: marker,
            ..TextBlock::default()
        }
    }

    pub fn quote(text: String) -> TextBlock {
        TextBlock {
            kind: TextBlockKind::Quote,
            text,
            ..TextBlock::default()
        }
    }

    pub fn code(text: String) -> TextBlock {
        TextBlock {
            kind: TextBlockKind::Code,
            text,
            ..TextBlock::default()
        }
    }

    pub fn divider() -> TextBlock {
        TextBlock {
            kind: TextBlockKind::Divider,
            ..TextBlock::default()
        }
    }

    pub fn key_value(key: String, value: String) -> TextBlock {
        TextBlock {
            kind: TextBlockKind::KeyValue,
            text: key,
            value,
            ..TextBlock::default()
        }
    }

    pub fn image(caption: String, height: f32, tag: i32) -> TextBlock {
        TextBlock {
            kind: TextBlockKind::Image,
            text: caption,
            height,
            tag,
            ..TextBlock::default()
        }
    }
}

#[derive(Clone, Copy)]
pub struct TextViewStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// between the bounds and the text
    pub padding: f32,
    /// the widest a line may be; 0 fills the view
    pub max_width: f32,
    /// between blocks
    pub block_gap: f32,
    /// between neighbouring list items and key-value lines
    pub item_gap: f32,
    /// above a level 1 or 2 heading
    pub heading_gap: f32,
    /// list items and quotes
    pub indent: f32,
    /// an image block with no height of its own
    pub image_height: f32,
    /// the section name and the reading progress
    pub footer_height: f32,
    /// the contents column
    pub toc_width: f32,
    /// one of its rows
    pub toc_row: f32,
    /// between it and the text
    pub toc_gap: f32,
    pub body_size: f32,
    /// of running text, in body sizes
    pub line_height: f32,
    pub heading_size: f32,
    /// level 2
    pub subheading_size: f32,
    /// level 3: the theme's label face, in the quiet colour
    pub minor_size: f32,
    pub code_size: f32,
    /// image captions, the footer and the contents
    pub caption_size: f32,
    /// a themed panel behind the article
    pub panel: bool,
    /// the theme's ring around it while it has the focus
    pub focus_ring: bool,
    /// shown only when the text overflows
    pub scroll_thumb: bool,
    /// section name on the left, "42%" on the right
    pub footer: bool,
    /// a contents column built from the headings
    pub toc: bool,
    /// headings down to this level are listed (and jumped to)
    pub toc_levels: i32,
    /// a short rule under level 1 headings
    pub heading_rule: bool,
    /// the text thins out over this many pixels above the lower
    pub edge_fade: f32,
    /// edge while more follows; 0 turns the edge fades off
    /// pixels one press of up or down scrolls
    pub step: f32,
    /// of the view, per page up or down
    pub page_share: f32,
    /// pixels per second at full deflection of the right stick
    pub stick_speed: f32,
    /// ... times this once the stick has been held
    pub stick_boost: f32,
    /// seconds of holding to reach the boost
    pub stick_ramp: f32,
    pub pitch_by_position: bool,
    /// up / down: at the top or the end, hand the focus on instead of refusing
    pub exits: EdgeExits,
}

impl Default for TextViewStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            padding: 28.0,
            max_width: 0.0,
            block_gap: 20.0,
            item_gap: 10.0,
            heading_gap: 34.0,
            indent: 36.0,
            image_height: 170.0,
            footer_height: 44.0,
            toc_width: 220.0,
            toc_row: 44.0,
            toc_gap: 26.0,
            body_size: 24.0,
            line_height: 1.45,
            heading_size: 36.0,
            subheading_size: 28.0,
            minor_size: 20.0,
            code_size: 21.0,
            caption_size: 20.0,
            panel: true,
            focus_ring: true,
            scroll_thumb: true,
            footer: true,
            toc: false,
            toc_levels: 2,
            heading_rule: true,
            edge_fade: 72.0,
            step: 132.0,
            page_share: 0.86,
            stick_speed: 900.0,
            stick_boost: 2.6,
            stick_ramp: 1.4,
            pitch_by_position: true,
            exits: EdgeExits::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TextViewFace {
    #[default]
    Body,
    Heading,
    Label,
    Mono,
}

impl TextViewFace {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Body, Self::Heading, Self::Label, Self::Mono];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TextViewInk {
    #[default]
    Text,
    Muted,
    Code,
}

impl TextViewInk {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Text, Self::Muted, Self::Code];
}

#[derive(Clone)]
pub struct TextViewLine {
    pub text: String,
    /// from the left of the text column
    pub x: f32,
    /// from the top of the article
    pub baseline: f32,
    pub size: f32,
    pub face: TextViewFace,
    pub ink: TextViewInk,
    pub align: Align,
}

impl Default for TextViewLine {
    fn default() -> Self {
        Self {
            text: String::new(),
            x: 0.0,
            baseline: 0.0,
            size: 0.0,
            face: TextViewFace::Body,
            ink: TextViewInk::Text,
            align: Align::Left,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct TextViewPlaced {
    pub top: f32,
    pub height: f32,
    pub first_line: usize,
    pub line_count: usize,
    /// numbered: the counted marker
    pub number: i32,
}

impl TextViewPlaced {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        top: 0.0,
        height: 0.0,
        first_line: 0,
        line_count: 0,
        number: 0,
    };
}

#[derive(Clone, Copy, PartialEq)]
pub struct TextViewKey {
    /// which fonts, by address
    pub fonts: *const Font,
    pub theme: &'static str,
    pub values: [f32; 20],
}

impl TextViewKey {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        fonts: core::ptr::null(),
        theme: "",
        values: [0.0; 20],
    };
}

impl Default for TextViewKey {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A scrolling article. The words are wrapped once, when the content, the
/// width or the theme changes; a frame only draws the lines in view.
///
///   ui::TextView notes;
///   notes.style.theme = theme;
///   notes.set_content({ui::TextBlock::heading("Update 1.4"),
///                      ui::TextBlock::paragraph("What changed in this release."),
///                      ui::TextBlock::bullet("Faster loading")});
///   notes.set_bounds({96, 240, 720, 640});
///   ...
///   notes.handle(input, feedback);   // up / down and the right stick scroll
///   notes.update(dt);
///   notes.draw(canvas);
///
/// Left and right are never the article's: they return Event::none untouched.
pub struct TextView {
    pub style: TextViewStyle,
    /// draws an image block; without it a placeholder is drawn
    pub image: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &TextBlock, i32)>>,
    blocks: Vec<TextBlock>,
    bounds: Rect,
    active: bool,
    exit: Direction,
    /// The wrapped article. It is rebuilt inside draw() when its key went
    /// stale, hence mutable: drawing stays const for the caller.
    lines: RefCell<Vec<TextViewLine>>,
    placed: RefCell<Vec<TextViewPlaced>>,
    headings: RefCell<Vec<i32>>,
    height: Cell<f32>,
    key: Cell<TextViewKey>,
    fonts: RefCell<Option<Fonts>>,
    scroll: Spring,
    /// The reader's place, kept through a re-wrap: the block at the top of the
    /// view and how far into it the view starts.
    anchor_block: i32,
    anchor_share: f32,
    /// counts layouts
    serial: Cell<u32>,
    /// the layout the scroll position belongs to
    seen_serial: u32,
    active_amount: Spring,
    toc_mark: Highlight,
    toc_mark_set: bool,
    /// the nudge of a refusal at either end
    bump: Pulse,
    bump_sign: f32,
    /// the right stick this frame, consumed by update()
    analog: f32,
    /// how long it has been held
    hold: f32,
}

impl Default for TextView {
    fn default() -> Self {
        Self {
            style: TextViewStyle::default(),
            image: None,
            blocks: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 640.0, 480.0),
            active: true,
            exit: Direction::None,
            lines: RefCell::default(),
            placed: RefCell::default(),
            headings: RefCell::default(),
            height: Cell::new(0.0),
            key: Cell::default(),
            fonts: RefCell::default(),
            scroll: Spring::default(),
            anchor_block: 0,
            anchor_share: 0.0,
            serial: Cell::new(0),
            seen_serial: 0,
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            toc_mark: Highlight::default(),
            toc_mark_set: false,
            bump: Pulse::default(),
            bump_sign: 1.0,
            analog: 0.0,
            hold: 0.0,
        }
    }
}

impl TextView {
    pub fn set_content(&mut self, blocks: Vec<TextBlock>) {
        self.blocks = blocks;
        self.key.set(TextViewKey::default()); // stale: the next layout wraps again
        self.lines.borrow_mut().clear();
        self.placed.borrow_mut().clear();
        self.headings.borrow_mut().clear();
        self.height.set(0.0);
        self.seen_serial = 0; // new words: there is no place to keep
        self.scroll.snap(0.0);
        self.toc_mark_set = false;
        self.ensure_layout();
    }

    pub fn content(&self) -> &[TextBlock] {
        &self.blocks
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.ensure_layout();
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// "Has the screen's focus": the ring, a brighter thumb.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Wraps the text now. draw() does it by itself; call this when you need
    /// heights or progress before the first draw (the fonts must outlive the
    /// component, as a Context's do).
    pub fn layout(&mut self, fonts: &Fonts) {
        *self.fonts.borrow_mut() = Some(fonts.clone());
        self.ensure_layout();
        self.sync_scroll();
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        self.sync_scroll();
        self.analog = input.stick2_y;
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let delta = if input.nav == Direction::Down {
                self.style.step
            } else {
                -self.style.step
            };
            return self.scroll_by(
                delta,
                Some(input),
                feedback,
                self.style.base.sounds.move_,
                input.nav,
            );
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
        self.sync_scroll();
        if self.analog.abs() > 0.01 {
            // Squared response: fine control near the centre, speed at the rim,
            // and more of it the longer the stick stays pushed.
            self.hold += dt;
            let boost = 1.0
                + (self.style.stick_boost - 1.0)
                    * smoothstep(self.hold / self.style.stick_ramp.max(0.01));
            let delta = self.analog * self.analog.abs() * self.style.stick_speed * boost * dt;
            let limit = self.scroll_limit();
            let target = (self.scroll.target + delta).max(0.0).min(limit);
            // The page follows the stick directly; the spring only smooths steps.
            self.scroll.value = (self.scroll.value + (target - self.scroll.target))
                .max(0.0)
                .min(limit);
            self.scroll.target = target;
            self.remember_place();
        } else {
            self.hold = 0.0;
        }
        self.analog = 0.0;
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.bump.update(dt, 9.0);
        let current = self.current_heading();
        let mut row: i32 = -1;
        for i in 0..self.headings.borrow().len() {
            if self.headings.borrow()[i] == current {
                row = i as i32;
            }
        }
        if row >= 0 {
            let target = Rect::new(
                0.0,
                self.style.toc_row * row as f32,
                self.style.toc_width,
                self.style.toc_row,
            );
            self.toc_mark.target(target);
            if !self.toc_mark_set {
                self.toc_mark.snap(target);
            }
            self.toc_mark_set = true;
        }
        self.toc_mark.update(dt, &self.style.base);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        *self.fonts.borrow_mut() = Some(canvas.fonts.clone());
        self.ensure_layout();
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let corner = if self.style.panel {
            theme
                .radius_card
                .min(self.bounds.w.min(self.bounds.h) * 0.5)
        } else {
            paint.control_radius(self.bounds)
        };
        if self.style.panel {
            paint.panel(self.bounds);
        }
        if self.style.focus_ring {
            paint.focus_ring(self.bounds, corner, self.active_amount.value);
        }
        if self.blocks.is_empty() {
            return;
        }
        let v = self.view();
        let col = self.column();
        let limit = self.scroll_limit();
        let offset = self.scroll.value.max(0.0).min(limit);
        let origin = v.y - offset - self.bump_sign * BUMP_PIXELS * self.bump.value;
        let ink = if self.style.panel {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if self.style.panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        // Fields are white in the two languages that draw them so; code follows.
        let white = theme.style == SurfaceStyle::Bevel || theme.style == SurfaceStyle::Hard;
        let plate = if white {
            theme.light
        } else {
            theme.surface_high
        };
        let code_ink = if white {
            Painter::on(plate)
        } else {
            theme.text
        };
        let fade = Fade {
            top: v.y,
            bottom: v.y + v.h,
            band: self.style.edge_fade,
            above: offset > 0.5,
            below: offset < limit - 0.5,
        };
        list.push_clip(Rect::new(v.x - 6.0, v.y, v.w + 12.0, v.h));
        {
            let mut i: usize = 0;
            'all1: while i < self.blocks.len() && i < self.placed.borrow().len() {
                'next1: {
                    let block = &self.blocks[i];
                    let place = self.placed.borrow()[i];
                    let top = origin + place.top;
                    if top > v.y + v.h {
                        break 'all1;
                    }
                    if top + place.height + self.style.block_gap < v.y {
                        break 'next1;
                    }
                    let body_line = self.style.body_size * self.style.line_height;
                    match block.kind {
                        TextBlockKind::Heading => {
                            if block.level == 1 && self.style.heading_rule {
                                let y = top + place.height - 5.0;
                                paint.fill(
                                    Rect::new(col.x, y, 56.0, 4.0),
                                    if round_theme(theme) { 2.0 } else { 0.0 },
                                    mark_color(theme).with_alpha(fade.at(y)),
                                );
                            }
                        }
                        TextBlockKind::Bullet => {
                            let cy = top + body_line * 0.5;
                            let mark = quiet.with_alpha(fade.at(cy));
                            let cx = col.x + self.style.indent * 0.45;
                            if round_theme(theme) {
                                list.circle(cx, cy, 4.5, mark);
                            } else {
                                list.rounded_rect(
                                    Rect::new(cx - 4.0, cy - 4.0, 8.0, 8.0),
                                    0.0,
                                    mark,
                                );
                            }
                        }
                        TextBlockKind::Quote => {
                            paint.fill(
                                Rect::new(
                                    col.x + 8.0,
                                    top + 3.0,
                                    4.0,
                                    (place.height - 6.0).max(4.0),
                                ),
                                if round_theme(theme) { 2.0 } else { 0.0 },
                                mark_color(theme)
                                    .with_alpha(0.85 * fade.at(top + place.height * 0.5)),
                            );
                        }
                        TextBlockKind::Code => {
                            paint.well(
                                Rect::new(col.x, top, col.w, place.height),
                                theme.radius.min(12.0),
                                plate,
                            );
                        }
                        TextBlockKind::Divider => {
                            list.rounded_rect(
                                Rect::new(col.x, top, col.w, 2.0),
                                0.0,
                                quiet.with_alpha(0.3 * fade.at(top)),
                            );
                        }
                        TextBlockKind::KeyValue => {
                            if i + 1 < self.blocks.len()
                                && self.blocks[i + 1].kind == TextBlockKind::KeyValue
                            {
                                let y = top + place.height + self.style.item_gap * 0.5 - 0.75;
                                list.rounded_rect(
                                    Rect::new(col.x, y, col.w, 1.5),
                                    0.0,
                                    quiet.with_alpha(0.22 * fade.at(y)),
                                );
                            }
                        }
                        TextBlockKind::Image => {
                            let picture = if block.height > 0.0 {
                                block.height
                            } else {
                                self.style.image_height
                            };
                            let box_ = Rect::new(col.x, top, col.w, picture);
                            if self.image.is_some() {
                                (self.image.as_ref().unwrap())(canvas, box_, block, i as i32);
                            } else {
                                // A placeholder that still reads as "a picture goes here".
                                paint.well(box_, theme.radius.min(12.0), theme.surface_high);
                                let s = (box_.h * 0.36).min(64.0);
                                let mark = theme.text_muted.with_alpha(0.55);
                                list.triangle(
                                    Rect::new(
                                        box_.cx() - s * 1.1,
                                        box_.cy() - s * 0.2,
                                        s * 1.3,
                                        s * 0.8,
                                    ),
                                    mark,
                                    0.0,
                                    0.0,
                                );
                                list.triangle(
                                    Rect::new(
                                        box_.cx() - s * 0.1,
                                        box_.cy() - s * 0.5,
                                        s * 1.3,
                                        s * 1.1,
                                    ),
                                    mark,
                                    0.0,
                                    0.0,
                                );
                                list.circle(
                                    box_.cx() - s * 0.8,
                                    box_.cy() - s * 0.45,
                                    s * 0.17,
                                    mark,
                                );
                            }
                        }
                        _ => {}
                    }
                    for n in place.first_line..place.first_line + place.line_count {
                        let line = &self.lines.borrow()[n];
                        let baseline = origin + line.baseline;
                        let alpha =
                            fade.at_y0(baseline - line.size * 0.9, baseline + line.size * 0.3);
                        if alpha <= 0.0 {
                            continue;
                        }
                        let mut color = if line.ink == TextViewInk::Muted {
                            quiet
                        } else if line.ink == TextViewInk::Code {
                            code_ink
                        } else {
                            ink
                        };
                        color = color.with_alpha(alpha);
                        let x = col.x + line.x;
                        match line.face {
                            TextViewFace::Heading => {
                                paint.heading_color(
                                    &line.text, x, baseline, line.size, color, line.align,
                                );
                            }
                            TextViewFace::Label => {
                                paint.label(&line.text, x, baseline, line.size, color, line.align);
                            }
                            TextViewFace::Mono => {
                                text(
                                    list,
                                    &canvas.fonts.mono,
                                    &line.text,
                                    x,
                                    baseline,
                                    line.size,
                                    color,
                                    line.align,
                                    0.0,
                                );
                            }
                            TextViewFace::Body => {
                                paint.body(&line.text, x, baseline, line.size, color, line.align);
                            }
                        }
                    }
                }
                i += 1;
            }
        }
        list.pop_clip();
        if self.style.scroll_thumb && limit > 0.5 {
            let track = v.h - 16.0;
            let size = (track * v.h / self.height.get()).max(36.0);
            // Beside the text, wherever a narrow measure ends it.
            let x = col.x + col.w + THUMB_ROOM - 5.0;
            list.rounded_rect(
                Rect::new(x, v.y + 8.0, 4.0, track),
                2.0,
                quiet.with_alpha(0.18),
            );
            list.rounded_rect(
                Rect::new(x, v.y + 8.0 + (track - size) * (offset / limit), 4.0, size),
                2.0,
                quiet.with_alpha(0.45 + 0.4 * self.active_amount.value),
            );
        }
        if self.style.toc && !self.headings.borrow().is_empty() {
            self.draw_toc(canvas, &paint);
        }
        if self.style.footer {
            self.draw_footer(canvas, &paint);
        }
    }

    /// direction: 1 down, -1 up. Both return moved, or refused at an end.
    pub fn page(&mut self, direction: i32, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        self.sync_scroll();
        let delta =
            self.view().h * self.style.page_share * (if direction < 0 { -1.0 } else { 1.0 });
        self.scroll_by(
            delta,
            None,
            feedback,
            self.style.base.sounds.page,
            Direction::None,
        )
    }

    pub fn next_heading(&mut self, direction: i32, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        self.sync_scroll();
        let at = self.scroll.target;
        let mut destination;
        if direction >= 0 {
            destination = self.scroll_limit();
            for &index in self.headings.borrow().iter() {
                let top = self.placed.borrow()[index as usize].top;
                if top > at + 4.0 {
                    destination = top.min(destination);
                    break;
                }
            }
        } else {
            destination = 0.0;
            for &index in self.headings.borrow().iter() {
                let top = self.placed.borrow()[index as usize].top;
                if top < at - 4.0 {
                    destination = top;
                }
            }
        }
        // The same refusal as a step: at an end there is nowhere to jump to.
        let delta = destination - at;
        if delta.abs() < 0.5 {
            return self.scroll_by(
                if direction >= 0 { 1.0 } else { -1.0 },
                None,
                feedback,
                self.style.base.sounds.page,
                Direction::None,
            );
        }
        self.scroll_by(
            delta,
            None,
            feedback,
            self.style.base.sounds.page,
            Direction::None,
        )
    }

    /// Without sound. snap skips the glide.
    pub fn scroll_to(&mut self, offset: f32, snap: bool) {
        self.sync_scroll();
        self.scroll.target = offset.max(0.0).min(self.scroll_limit());
        if snap {
            self.scroll.snap(self.scroll.target);
        }
        self.remember_place();
    }

    pub fn scroll_to_block(&mut self, index: i32, snap: bool) {
        self.ensure_layout();
        if index < 0 || index >= self.placed.borrow().len() as i32 {
            return;
        }
        let top = self.placed.borrow()[index as usize].top;
        self.scroll_to(top, snap);
    }

    /// 0 at the top, 1 at the end (1 when everything fits).
    pub fn progress(&self) -> f32 {
        let limit = self.scroll_limit();
        if limit <= 0.0 {
            1.0
        } else {
            clamp01(self.scroll.value / limit)
        }
    }

    pub fn scroll(&self) -> f32 {
        self.scroll.target
    }

    pub fn content_height(&self) -> f32 {
        self.height.get()
    }

    /// How far the article can scroll.
    pub fn scroll_limit(&self) -> f32 {
        (self.height.get() - self.view().h).max(0.0)
    }

    /// Where a block starts in the article: scroll_to(block_offset(i)) puts it
    /// at the top of the view.
    pub fn block_offset(&self, index: i32) -> f32 {
        if index < 0 || index >= self.placed.borrow().len() as i32 {
            return 0.0;
        }
        self.placed.borrow()[index as usize].top
    }

    /// The blocks the contents column lists, in order.
    pub fn headings(&self) -> Vec<i32> {
        self.headings.borrow().clone()
    }

    /// The heading whose section is at the top of the view: a block index, -1
    /// before the first one.
    pub fn current_heading(&self) -> i32 {
        if self.headings.borrow().is_empty() || self.placed.borrow().is_empty() {
            return -1;
        }
        let limit = self.scroll_limit();
        let at = self.scroll.value.max(0.0).min(limit);
        // At the very end the last sections may never reach the top of the view.
        let probe = if limit > 0.0 && at >= limit - 1.0 {
            self.height.get()
        } else {
            at + self.view().h * 0.3
        };
        let mut found: i32 = -1;
        for &index in self.headings.borrow().iter() {
            if self.placed.borrow()[index as usize].top <= probe {
                found = index;
            }
        }
        found
    }

    /// The edge the focus asked to leave through in the last handle() (see
    /// TextViewStyle::exits), or Direction::none. handle() returned Event::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    fn key(&self) -> TextViewKey {
        let theme = &self.style.base.theme;
        let mut k = TextViewKey {
            fonts: self
                .fonts
                .borrow()
                .as_ref()
                .map_or(core::ptr::null(), |fonts| Rc::as_ptr(&fonts.regular.font)),
            theme: theme.id,
            ..TextViewKey::default()
        };
        let values = [
            self.bounds.w,
            self.bounds.h,
            self.style.padding,
            self.style.max_width,
            self.style.block_gap,
            self.style.item_gap,
            self.style.heading_gap,
            self.style.indent,
            self.style.image_height,
            if self.style.footer {
                self.style.footer_height
            } else {
                0.0
            },
            if self.style.toc {
                self.style.toc_width + self.style.toc_gap
            } else {
                0.0
            },
            self.style.body_size,
            self.style.line_height,
            self.style.heading_size,
            self.style.subheading_size,
            self.style.minor_size,
            self.style.code_size,
            self.style.caption_size,
            self.style.toc_levels as f32
                + (if self.style.heading_rule { 0.5 } else { 0.0 })
                + (if self.style.scroll_thumb { 0.25 } else { 0.0 }),
            (theme.heading as i32 * 16 + theme.label as i32) as f32
                + (if theme.caps { 0.5 } else { 0.0 })
                + theme.tracking * 100.0,
        ];

        k.values = values;
        k
    }

    fn ensure_layout(&self) {
        let fonts = self.fonts.borrow();
        let Some(fonts) = &*fonts else {
            return;
        };
        let now = self.key();
        if now != self.key.get() {
            self.key.set(now);
            self.build(fonts);
        }
    }

    fn build(&self, fonts: &Fonts) {
        let mut lines: Vec<TextViewLine> = Vec::new();
        let mut all: Vec<TextViewPlaced> = Vec::new();
        let mut headings: Vec<i32> = Vec::new();
        let scratch = DrawList::default();
        let paint = Painter::new(&scratch, fonts, &self.style.base.theme, 0);
        let width = self.column().w;
        let body = self.style.body_size;
        let body_line = body * self.style.line_height;
        let body_measure = |s: &str| -> f32 { paint.body_width(s, body) };
        // The widest marker a list is likely to carry sets the indent of them all.
        let number_indent = self.style.indent.max(paint.body_width("00.", body) + 12.0);
        let mut wrapped: Vec<String> = Vec::new();
        let mut y: f32 = 0.0;
        let mut number: i32 = 0;
        for i in 0..self.blocks.len() {
            let block = &self.blocks[i];
            if i > 0 {
                let before = &self.blocks[i - 1];
                if block.kind == TextBlockKind::Heading && block.level <= 2 {
                    y += self.style.heading_gap;
                } else if is_item(block.kind) && block.kind == before.kind {
                    y += self.style.item_gap;
                } else if before.kind == TextBlockKind::Heading {
                    y += self.style.block_gap * 0.7;
                } else {
                    y += self.style.block_gap;
                }
            }
            number = if block.kind == TextBlockKind::Numbered {
                number + 1
            } else {
                0
            };
            let mut place = TextViewPlaced {
                top: y,
                first_line: lines.len(),
                number,
                ..TextViewPlaced::default()
            };
            wrapped.clear();
            'done1: {
                match block.kind {
                    TextBlockKind::Heading => {
                        if block.level <= self.style.toc_levels {
                            headings.push(i as i32);
                        }
                        if block.level >= 3 {
                            let size = self.style.minor_size;
                            wrap_into(&mut wrapped, &block.text, width, false, &|s: &str| -> f32 {
                                paint.label_width(s, size)
                            });
                            place.height = stack(
                                &mut lines,
                                &wrapped,
                                y,
                                0.0,
                                size,
                                size * 1.4,
                                TextViewFace::Label,
                                TextViewInk::Muted,
                                0.0,
                            );
                            break 'done1;
                        }
                        let size = if block.level == 1 {
                            self.style.heading_size
                        } else {
                            self.style.subheading_size
                        };
                        wrap_into(&mut wrapped, &block.text, width, false, &|s: &str| -> f32 {
                            paint.heading_width(s, size)
                        });
                        place.height = stack(
                            &mut lines,
                            &wrapped,
                            y,
                            0.0,
                            size,
                            size * 1.28,
                            TextViewFace::Heading,
                            TextViewInk::Text,
                            0.0,
                        );
                        if block.level == 1 && self.style.heading_rule {
                            place.height += 14.0;
                        }
                    }
                    TextBlockKind::Paragraph => {
                        wrap_into(&mut wrapped, &block.text, width, false, &body_measure);
                        place.height = stack(
                            &mut lines,
                            &wrapped,
                            y,
                            0.0,
                            body,
                            body_line,
                            TextViewFace::Body,
                            TextViewInk::Text,
                            0.0,
                        );
                    }
                    TextBlockKind::Bullet => {
                        wrap_into(
                            &mut wrapped,
                            &block.text,
                            width - self.style.indent,
                            false,
                            &body_measure,
                        );
                        place.height = stack(
                            &mut lines,
                            &wrapped,
                            y,
                            self.style.indent,
                            body,
                            body_line,
                            TextViewFace::Body,
                            TextViewInk::Text,
                            0.0,
                        );
                    }
                    TextBlockKind::Numbered => {
                        wrap_into(
                            &mut wrapped,
                            &block.text,
                            width - number_indent,
                            false,
                            &body_measure,
                        );
                        place.height = stack(
                            &mut lines,
                            &wrapped,
                            y,
                            number_indent,
                            body,
                            body_line,
                            TextViewFace::Body,
                            TextViewInk::Text,
                            0.0,
                        );
                        let mut marker = TextViewLine::default();
                        let counted = format!("{}.", number);
                        marker.text = if block.value.is_empty() {
                            counted
                        } else {
                            block.value.clone()
                        };
                        marker.x = number_indent - 12.0;
                        marker.baseline = y + body_line * 0.5 + body * 0.34;
                        marker.size = body;
                        marker.ink = TextViewInk::Muted;
                        marker.align = Align::Right;
                        lines.push(marker);
                    }
                    TextBlockKind::Quote => {
                        wrap_into(
                            &mut wrapped,
                            &block.text,
                            width - self.style.indent,
                            false,
                            &body_measure,
                        );
                        place.height = stack(
                            &mut lines,
                            &wrapped,
                            y,
                            self.style.indent,
                            body,
                            body_line,
                            TextViewFace::Body,
                            TextViewInk::Muted,
                            0.0,
                        );
                    }
                    TextBlockKind::Code => {
                        let size = self.style.code_size;
                        wrap_into(
                            &mut wrapped,
                            &block.text,
                            width - 2.0 * CODE_PADDING,
                            true,
                            &|s: &str| -> f32 { fonts.mono.measure(s, size, 0.0) },
                        );
                        place.height = stack(
                            &mut lines,
                            &wrapped,
                            y,
                            CODE_PADDING,
                            size,
                            size * 1.4,
                            TextViewFace::Mono,
                            TextViewInk::Code,
                            CODE_PADDING,
                        ) + 2.0 * CODE_PADDING;
                    }
                    TextBlockKind::Divider => {
                        place.height = 2.0;
                    }
                    TextBlockKind::KeyValue => {
                        // The value keeps its words; the key gives way.
                        let value = cut_to(block.value.clone(), width * 0.62, &|s: &str| -> f32 {
                            paint.label_width(s, body)
                        });
                        let taken = paint.label_width(&value, body);
                        wrapped.push(cut_to(
                            block.text.clone(),
                            (width - taken - 24.0).max(40.0),
                            &body_measure,
                        ));
                        place.height = stack(
                            &mut lines,
                            &wrapped,
                            y,
                            0.0,
                            body,
                            body_line,
                            TextViewFace::Body,
                            TextViewInk::Muted,
                            0.0,
                        );
                        let right = TextViewLine {
                            text: value.clone(),
                            x: width,
                            baseline: y + body_line * 0.5 + body * 0.34,
                            size: body,
                            face: TextViewFace::Label,
                            align: Align::Right,
                            ..TextViewLine::default()
                        };
                        lines.push(right);
                    }
                    TextBlockKind::Image => {
                        let picture = if block.height > 0.0 {
                            block.height
                        } else {
                            self.style.image_height
                        };
                        place.height = picture;
                        if !block.text.is_empty() {
                            let size = self.style.caption_size;
                            wrapped.push(cut_to(block.text.clone(), width, &|s: &str| -> f32 {
                                paint.body_width(s, size)
                            }));
                            place.height += stack(
                                &mut lines,
                                &wrapped,
                                y,
                                0.0,
                                size,
                                size * 1.5,
                                TextViewFace::Body,
                                TextViewInk::Muted,
                                picture + 6.0,
                            ) + 6.0;
                        }
                    }
                }
            }
            place.line_count = lines.len() - place.first_line;
            y += place.height;
            all.push(place);
        }
        self.serial.set(self.serial.get() + 1);
        // A little air under the last line, so it does not sit on the edge.
        self.height
            .set(if self.blocks.is_empty() { 0.0 } else { y + 8.0 });
        self.lines.replace(lines);
        self.placed.replace(all);
        self.headings.replace(headings);
    }

    fn inner(&self) -> Rect {
        self.bounds.inset(self.style.padding)
    }

    fn view(&self) -> Rect {
        let mut r = self.inner();
        if self.style.footer {
            r.h -= self.style.footer_height;
        }
        if self.style.toc {
            let taken = self.style.toc_width + self.style.toc_gap;
            r.x += taken;
            r.w -= taken;
        }
        r.w = r.w.max(40.0);
        r.h = r.h.max(1.0);
        r
    }

    fn column(&self) -> Rect {
        let mut r = self.view();
        if self.style.scroll_thumb {
            r.w -= THUMB_ROOM;
        }
        if self.style.max_width > 0.0 {
            r.w = r.w.min(self.style.max_width);
        }
        r.w = r.w.max(40.0);
        r
    }

    fn toc_rect(&self) -> Rect {
        let mut r = self.inner();
        if self.style.footer {
            r.h -= self.style.footer_height;
        }
        r.w = self.style.toc_width;
        r
    }

    fn toc_scroll(&self) -> f32 {
        let total = self.style.toc_row * self.headings.borrow().len() as f32;
        let room = self.toc_rect().h;
        if total <= room {
            return 0.0;
        }
        // The marker's own glide scrolls the column, so the two never disagree.
        let mark = self.toc_mark.rect(0.0);
        (mark.y + mark.h * 0.5 - room * 0.5)
            .max(0.0)
            .min(total - room)
    }

    fn scroll_by(
        &mut self,
        delta: f32,
        input: Option<&InputFrame>,
        feedback: &mut Feedback,
        cue: Cue,
        direction: Direction,
    ) -> Event {
        let limit = self.scroll_limit();
        let at_end = if delta > 0.0 {
            self.scroll.target >= limit - 0.5
        } else {
            self.scroll.target <= 0.5
        };
        if at_end {
            if direction != Direction::None && self.style.exits.allows(direction) {
                self.exit = direction;
                return Event::None;
            }
            self.bump_sign = if delta > 0.0 { 1.0 } else { -1.0 };
            let fresh = InputFrame::default();
            let at = self.bounds.cx();
            return refuse(
                feedback,
                &self.style.base,
                &(if let Some(input) = input {
                    *input
                } else {
                    fresh
                }),
                &mut self.bump,
                at,
            );
        }
        self.scroll.target = (self.scroll.target + delta).max(0.0).min(limit);
        self.remember_place();
        let along = if limit > 0.0 {
            self.scroll.target / limit
        } else {
            0.0
        };
        play_cue(
            feedback,
            &self.style.base,
            cue,
            self.bounds.cx(),
            if self.style.pitch_by_position {
                lerp(1.05, 0.95, along)
            } else {
                1.0
            },
            0.7,
        );
        Event::Moved
    }

    fn sync_scroll(&mut self) {
        self.ensure_layout();
        let limit = self.scroll_limit();
        if self.seen_serial != self.serial.get() {
            if self.seen_serial != 0 && self.anchor_block < self.placed.borrow().len() as i32 {
                let place = self.placed.borrow()[self.anchor_block as usize];
                // A share past the block's end was in the gap under it.
                self.scroll
                    .snap(place.top + self.anchor_share.min(1.0) * place.height);
            }
            self.seen_serial = self.serial.get();
        }
        self.scroll.target = self.scroll.target.max(0.0).min(limit);
        self.scroll.value = self.scroll.value.max(0.0).min(limit);
        self.remember_place();
    }

    fn remember_place(&mut self) {
        self.anchor_block = 0;
        self.anchor_share = 0.0;
        for i in 0..self.placed.borrow().len() {
            if self.placed.borrow()[i].top > self.scroll.target {
                break;
            }
            self.anchor_block = i as i32;
            self.anchor_share = (self.scroll.target - self.placed.borrow()[i].top)
                / self.placed.borrow()[i].height.max(1.0);
        }
    }

    fn draw_toc(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let box_ = self.toc_rect();
        let scroll = self.toc_scroll();
        let ink = if self.style.panel {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if self.style.panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let current = self.current_heading();
        list.push_clip(Rect::new(box_.x - 4.0, box_.y, box_.w + 8.0, box_.h));
        if self.toc_mark_set && current >= 0 {
            let look = HighlightStyle {
                kind: HighlightKind::Bar,
                breathe: false,
                ..HighlightStyle::default()
            };
            list.push_transform(1.0, 0.0, 0.0, box_.x, box_.y - scroll);
            self.toc_mark.draw(
                canvas,
                &self.style.base,
                look,
                0.5 + 0.5 * self.active_amount.value,
            );
            list.pop_transform();
        }
        let size = self.style.caption_size;
        for i in 0..self.headings.borrow().len() {
            let index = self.headings.borrow()[i];
            let block = &self.blocks[index as usize];
            let top = box_.y + self.style.toc_row * i as f32 - scroll;
            if top + self.style.toc_row < box_.y || top > box_.y + box_.h {
                continue;
            }
            let left = box_.x + 16.0 + (if block.level > 1 { 16.0 } else { 0.0 });
            let room = (box_.x + box_.w - 8.0 - left).max(20.0);
            paint.label(
                &fit_label(paint, &block.text, size, room),
                left,
                top + self.style.toc_row * 0.5 + size * 0.34,
                size,
                if index == current { ink } else { quiet },
                Align::Left,
            );
        }
        list.pop_clip();
        list.rounded_rect(
            Rect::new(
                box_.x + box_.w + self.style.toc_gap * 0.5 - 0.75,
                box_.y,
                1.5,
                box_.h,
            ),
            0.0,
            quiet.with_alpha(0.25),
        );
    }

    fn draw_footer(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let in_ = self.inner();
        let foot = Rect::new(
            in_.x,
            in_.y + in_.h - self.style.footer_height,
            in_.w,
            self.style.footer_height,
        );
        let ink = if self.style.panel {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if self.style.panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        // A hairline that fills as the reader goes: progress without a number.
        let line_y = foot.y + 10.0;
        list.rounded_rect(
            Rect::new(foot.x, line_y, foot.w, 2.0),
            0.0,
            quiet.with_alpha(0.25),
        );
        let read = self.progress();
        if read > 0.001 {
            list.rounded_rect(
                Rect::new(foot.x, line_y - 0.5, foot.w * read, 3.0),
                0.0,
                mark_color(theme),
            );
        }
        let size = self.style.caption_size;
        let baseline = foot.y + foot.h - 6.0;
        let percent = format!("{}%", (read * 100.0).round() as i64 as i32);
        let taken = paint.label(&percent, foot.x + foot.w, baseline, size, ink, Align::Right);
        let current = self.current_heading();
        if current >= 0 {
            paint.label(
                &fit_label(
                    paint,
                    &self.blocks[current as usize].text,
                    size,
                    (foot.w - taken - 24.0).max(40.0),
                ),
                foot.x,
                baseline,
                size,
                quiet,
                Align::Left,
            );
        }
    }
}

/// Lines of one size stacked from the block's top; returns their height.
fn stack(
    lines: &mut Vec<TextViewLine>,
    wrapped: &[String],
    y: f32,
    x: f32,
    size: f32,
    line: f32,
    face: TextViewFace,
    ink: TextViewInk,
    from: f32,
) -> f32 {
    for (n, text) in wrapped.iter().enumerate() {
        lines.push(TextViewLine {
            text: text.clone(),
            x,
            baseline: y + from + line * (n as f32 + 0.5) + size * 0.34,
            size,
            face,
            ink,
            ..TextViewLine::default()
        });
    }
    line * wrapped.len() as f32
}

/// kept free on the right of the text for the thumb
const THUMB_ROOM: f32 = 18.0;
const CODE_PADDING: f32 = 16.0;
const BUMP_PIXELS: f32 = 10.0;
fn round_theme(theme: &Theme) -> bool {
    theme.corner == Corner::Round && theme.radius >= 2.0
}

/// The one colour of a theme that is always opaque enough for a small mark.
fn mark_color(theme: &Theme) -> Color {
    if theme.focus.a > 0.6 {
        theme.focus
    } else {
        theme.primary
    }
}

/// Removes whole UTF-8 characters from the end until the line and "..." fit.
fn cut_to(mut line: String, width: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(&line) <= width {
        return line;
    }
    while !line.is_empty() && measure(&format!("{}...", line)) > width {
        line.pop();
        while line.ends_with(' ') {
            line.pop();
        }
    }
    format!("{}...", line)
}

/// Greedy word wrap. '\n' forces a break; keep_indent keeps the spaces a line
/// starts with (code). A word wider than the column is cut, not split.
fn wrap_into(
    out: &mut Vec<String>,
    text: &str,
    width: f32,
    keep_indent: bool,
    measure: &dyn Fn(&str) -> f32,
) {
    let mut at: usize = 0;
    while at <= text.len() {
        let mut end = text[at..].find('\n').map_or(usize::MAX, |found| found + at);
        if end == usize::MAX {
            end = text.len();
        }
        let paragraph = &text[at..at + (end - at)];
        let mut line = String::new();
        let mut p: usize = 0;
        if keep_indent {
            while p < paragraph.len() && paragraph.as_bytes()[p] == b' ' {
                p += 1;
            }
            line = " ".repeat(p);
        }
        let mut has_word = false;
        while p < paragraph.len() {
            if paragraph.as_bytes()[p] == b' ' {
                p += 1;
                continue;
            }
            let mut stop = paragraph[p..].find(' ').map_or(usize::MAX, |at| at + p);
            if stop == usize::MAX {
                stop = paragraph.len();
            }
            let word = paragraph[p..p + (stop - p)].to_string();
            let candidate = if has_word {
                format!("{} {}", line, word)
            } else {
                format!("{}{}", line, word)
            };
            if !has_word || measure(&candidate) <= width {
                line = candidate.clone();
            } else {
                out.push(cut_to(line.clone(), width, measure));
                line = word.clone();
            }
            has_word = true;
            p = stop;
        }
        out.push(cut_to(line.clone(), width, measure));
        at = end + 1;
    }
}

fn is_item(kind: TextBlockKind) -> bool {
    kind == TextBlockKind::Bullet
        || kind == TextBlockKind::Numbered
        || kind == TextBlockKind::KeyValue
}

/// How visible something between two screen heights is. At the top a line
/// fades only as the edge cuts it, so a heading the view has just jumped to
/// stands at the top in full; at the bottom the text also thins out over a
/// band, since that is where the reader is going. An edge where the article
/// really ends fades nothing.
#[derive(Clone, Copy, Default)]
struct Fade {
    top: f32,
    bottom: f32,
    /// the bottom band, in pixels; 0 for no fading at all
    band: f32,
    /// there is more text above the view
    above: bool,
    below: bool,
}

impl Fade {
    fn at_y0(&self, y0: f32, y1: f32) -> f32 {
        if self.band <= 0.0 {
            return 1.0;
        }
        let height = (y1 - y0).max(1.0);
        let mut alpha: f32 = 1.0;
        if self.above {
            alpha = alpha.min((y1 - self.top) / height);
        }
        if self.below {
            alpha = alpha
                .min((self.bottom - y0) / height)
                .min((self.bottom - y0) / self.band);
        }
        clamp01(alpha)
    }

    fn at(&self, y: f32) -> f32 {
        self.at_y0(y - 12.0, y + 12.0)
    }
}
