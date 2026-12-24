// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Accordion, sections that open and close under their headers.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, cubic_out, lerp, stagger};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_label, play_cue,
    refuse,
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
use core::f32::consts::{FRAC_PI_2, PI};

#[derive(Clone, Default)]
pub struct AccordionSection {
    pub title: String,
    /// quiet text at the end of the header ("3 items", "On")
    pub value: String,
    /// the built-in content: wrapped text
    pub body: String,
    /// content height in pixels; 0 fits the body text. A section
    pub height: f32,
    /// with no body gets its content from the `content` slot
    /// focusable, but refuses to open
    pub disabled: bool,
    /// yours
    pub tag: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccordionChevron {
    /// at the end of the header: points down, up when open
    #[default]
    Trailing,
    /// before the title: points right, down when open
    Leading,
    None,
}

impl AccordionChevron {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Trailing, Self::Leading, Self::None];
}

#[derive(Clone, Copy)]
pub struct AccordionStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub header_height: f32,
    /// between sections
    pub gap: f32,
    /// inside a header, left and right
    pub padding: f32,
    /// above and below the content
    pub body_padding: f32,
    /// between the panel and the sections (panel = true)
    pub panel_padding: f32,
    pub title_size: f32,
    pub value_size: f32,
    pub body_size: f32,
    /// line height of the body, in text sizes
    pub body_line: f32,
    /// the body is cut after this many lines
    pub body_lines: i32,
    pub highlight: HighlightStyle,
    pub chevron: AccordionChevron,
    /// every section is a themed surface of its own
    pub cards: bool,
    /// hairlines between sections (without cards)
    pub dividers: bool,
    /// a themed panel behind the whole accordion
    pub panel: bool,
    /// shown only when the sections overflow
    pub scroll_thumb: bool,
    /// opening a section closes the others
    pub single: bool,
    /// past the last header comes the first
    pub wrap: bool,
    /// edges that hand the focus back instead of refusing
    pub exits: EdgeExits,
    /// sections fade over this share of a header at the clip edges
    pub edge_fade: f32,
    /// seconds between sections arriving; 0 for none
    pub entrance_step: f32,
    pub pitch_by_position: bool,
}

impl Default for AccordionStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            header_height: 68.0,
            gap: 10.0,
            padding: 24.0,
            body_padding: 18.0,
            panel_padding: 14.0,
            title_size: 26.0,
            value_size: 21.0,
            body_size: 22.0,
            body_line: 1.42,
            body_lines: 8,
            highlight: HighlightStyle::default(),
            chevron: AccordionChevron::Trailing,
            cards: true,
            dividers: false,
            panel: false,
            scroll_thumb: true,
            single: true,
            wrap: false,
            exits: EdgeExits::default(),
            edge_fade: 0.8,
            entrance_step: 0.04,
            pitch_by_position: true,
        }
    }
}

/// A vertical list of sections. Each has a header row; confirm (or right and
/// left) opens and closes its content with a height spring while the chevron
/// turns. One highlight glides between the headers and rides along when the
/// sections above it change height. Taller than its bounds, it scrolls.
///
///   ui::Accordion faq;
///   faq.style.theme = theme;
///   faq.style.single = false;                     // several may be open
///   faq.set_sections({{"Saving", "", "The game saves at every lantern."},
///                     {"Controls", "", "Remap any button in Options."}});
///   faq.set_bounds({96, 240, 720, 600});
///   faq.measure(context.fonts);                   // fits the text bodies
///   ...
///   if (faq.handle(input, feedback) == ui::Event::changed) on_toggle(faq.focus());
///   faq.update(dt);
///   faq.draw(canvas);
#[derive(Clone)]
pub struct Accordion {
    pub style: AccordionStyle,
    /// draws the content of the sections that have no body text
    pub content: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &AccordionSection, i32, f32)>>,
    sections: Vec<AccordionSection>,
    open: Vec<bool>,
    /// how open each section is, 0..1
    amounts: Vec<Bounce>,
    /// content heights from measure(); < 0: estimate
    measured: Vec<f32>,
    bounds: Rect,
    focus: i32,
    active: bool,
    exit: Direction,
    age: f32,
    /// The highlight is placed on the focused header every frame, plus this
    /// offset that springs to zero: it glides between headers yet never lags
    /// behind a header that moves because a section above it changes height.
    glide: Bounce,
    highlight: Highlight,
    scroll: Scroller,
    active_amount: Spring,
    press: Pulse,
}

impl Default for Accordion {
    fn default() -> Self {
        Self {
            style: AccordionStyle::default(),
            content: None,
            sections: Vec::new(),
            open: Vec::new(),
            amounts: Vec::new(),
            measured: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 600.0, 400.0),
            focus: 0,
            active: true,
            exit: Direction::None,
            age: 10.0,
            glide: Bounce::default(),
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

impl Accordion {
    pub fn set_sections(&mut self, sections: Vec<AccordionSection>) {
        self.sections = sections;
        self.open = vec![false; self.sections.len()];
        self.amounts = vec![Bounce::default(); self.sections.len()];
        self.measured = vec![-1.0; self.sections.len()];
        self.focus = self
            .focus
            .max(0)
            .min((self.sections.len() as i32 - 1).max(0));
        self.retarget(true);
        self.place_highlight();
    }

    pub fn sections(&self) -> &[AccordionSection] {
        &self.sections
    }

    pub fn section(&mut self, index: i32) -> &mut AccordionSection {
        &mut self.sections[index as usize]
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.retarget(true);
        self.place_highlight();
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Measures the text bodies in the theme's face for the current bounds.
    /// Call it after set_sections(), set_bounds() or a change of theme; until
    /// then the height of a body is estimated from its length.
    pub fn measure(&mut self, fonts: &Fonts) {
        // Measuring needs a painter and a painter needs a list; nothing is drawn.
        let scratch = DrawList::default();
        let paint = Painter::new(&scratch, fonts, &self.style.base.theme, 0);
        let width = (self.inner().w - 2.0 * self.style.padding).max(40.0);
        self.measured = vec![-1.0; self.sections.len()];
        for i in 0..self.sections.len() {
            if self.sections[i].body.is_empty() {
                continue;
            }
            let lines = wrap_body(
                &paint,
                &self.sections[i].body,
                self.style.body_size,
                width,
                self.style.body_lines,
            )
            .len();
            self.measured[i] = lines as f32 * self.style.body_size * self.style.body_line
                + 2.0 * self.style.body_padding;
        }
        self.retarget(true);
        self.place_highlight();
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    /// Moves the focus without sound; snap skips the glide.
    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.sections.is_empty() {
            return;
        }
        let next = index.max(0).min(self.sections.len() as i32 - 1);
        if !snap {
            self.glide.value += self.top(self.focus, false) - self.top(next, false);
        }
        self.focus = next;
        self.retarget(snap);
        self.place_highlight();
    }

    pub fn is_open(&self, index: i32) -> bool {
        index >= 0 && index < self.open.len() as i32 && self.open[index as usize]
    }

    /// Opens or closes a section without sound; snap skips the animation.
    pub fn set_open(&mut self, index: i32, open: bool, snap: bool) {
        if index < 0 || index >= self.sections.len() as i32 {
            return;
        }
        {
            let mut i: usize = 0;
            while i < self.open.len() {
                if i as i32 == index {
                    self.open[i] = open;
                } else if open && self.style.single {
                    self.open[i] = false;
                }
                if snap {
                    self.amounts[i].snap(if self.open[i] { 1.0 } else { 0.0 });
                }
                i += 1;
            }
        }
        self.retarget(snap);
        self.place_highlight();
    }

    /// An inactive accordion keeps a faint highlight.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    /// The edge the last handle() left through, or Direction::none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.sections.is_empty() {
            return Event::None;
        }
        let x = self.bounds.cx();
        let count = self.sections.len() as i32;
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let mut next = self.focus + (if input.nav == Direction::Down { 1 } else { -1 });
            if next < 0 || next >= count {
                // An edge that is an exit hands the focus over instead of wrapping.
                if self.style.exits.allows(input.nav) {
                    self.exit = input.nav;
                    return Event::None;
                }
                if !self.style.wrap || input.nav_repeat || count < 2 {
                    return refuse(
                        feedback,
                        &self.style.base,
                        input,
                        self.highlight.refusal(),
                        x,
                    );
                }
                next = if next < 0 { count - 1 } else { 0 };
            }
            self.glide.value += self.top(self.focus, false) - self.top(next, false);
            self.focus = next;
            self.retarget(false);
            let along = if count > 1 {
                self.focus as f32 / (count - 1) as f32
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
        if input.nav == Direction::Left || input.nav == Direction::Right {
            // Right opens, left closes; with nothing to do, the edge may be an exit.
            let at = self.focus as usize;
            let can = !self.sections[at].disabled && self.content_height(self.focus) > 0.0;
            if can && self.open[at] != (input.nav == Direction::Right) {
                return self.toggle(input, feedback);
            }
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
        if input.is_pressed(Action::Confirm) {
            return self.toggle(input, feedback);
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
        let omega = self.style.base.omega().max(12.0);
        let damping = self.style.base.damping().max(0.75);
        {
            let mut i: usize = 0;
            while i < self.amounts.len() {
                self.amounts[i].target = if self.open[i] { 1.0 } else { 0.0 };
                self.amounts[i].update(dt, omega, damping);
                i += 1;
            }
        }
        self.glide.target = 0.0;
        self.glide.update(
            dt,
            self.style.base.omega().max(18.0),
            self.style.base.damping().max(0.78),
        );
        self.highlight.update(dt, &self.style.base);
        self.place_highlight();
        // A section that closed may have left the scroll past the new end.
        let limit = (self.total(true) - self.inner().h).max(0.0);
        self.scroll.position.target = self.scroll.position.target.min(limit);
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        self.draw_with(canvas, self.content.as_deref());
    }

    /// draw() with callbacks for this call only, so they may borrow the caller.
    pub fn draw_with(
        &self,
        canvas: &Canvas<'_>,
        content: Option<&dyn Fn(&Canvas<'_>, Rect, &AccordionSection, i32, f32)>,
    ) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        if self.style.panel {
            paint.panel(self.bounds);
        }
        if self.sections.is_empty() {
            return;
        }
        let in_ = self.inner();
        let scroll = self.scroll.offset();
        let height = self.total(false);
        let overflow = height.max(self.total(true)) > in_.h + 0.5;
        let bleed = if self.style.highlight.kind == HighlightKind::Glow {
            30.0_f32
        } else {
            12.0
        };
        let above = if overflow { bleed.min(9.0) } else { bleed };
        list.push_clip(Rect::new(
            in_.x - bleed,
            in_.y - above,
            in_.w + 2.0 * bleed,
            in_.h + 2.0 * above,
        ));
        let count = self.sections.len() as i32;
        let on_surface = self.style.cards || self.style.panel;
        let strong = if on_surface {
            theme.text
        } else {
            paint.page_text()
        };
        let muted = if on_surface {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let entrance = |index: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || self.style.base.reduced_motion {
                return cubic_out(self.age / 0.2);
            }
            stagger(self.age, index, self.style.entrance_step, 0.32)
        };
        // How visible a section is: 1 inside the view, fading once less than a
        // header's worth of it is left at a clip edge.
        let visibility = |section: Rect| -> f32 {
            if !overflow || self.style.edge_fade <= 0.0 {
                return 1.0;
            }
            let shown = (section.y + section.h - in_.y).min(in_.y + in_.h - section.y);
            clamp01(shown / (self.style.header_height * self.style.edge_fade))
        };
        let section_rect = |index: i32| -> Rect {
            Rect::new(
                in_.x,
                in_.y + self.top(index, false) - scroll,
                in_.w,
                self.style.header_height + self.amount(index) * self.content_height(index),
            )
        };
        let radius = theme.radius.min(self.style.header_height * 0.5);
        if self.style.cards || self.style.dividers {
            for i in 0..count {
                let box_ = section_rect(i);
                let alpha = visibility(box_) * entrance(i);
                if alpha <= 0.0 || box_.y > in_.y + in_.h || box_.y + box_.h < in_.y {
                    continue;
                }
                list.push_opacity(alpha);
                if self.style.cards {
                    paint.surface(box_, radius, theme.surface_high, theme.outline, 1.0, -1.0);
                } else if i + 1 < count {
                    list.rounded_rect(
                        Rect::new(
                            box_.x + self.style.padding,
                            box_.y + box_.h + self.style.gap * 0.5 - 0.75,
                            box_.w - 2.0 * self.style.padding,
                            1.5,
                        ),
                        0.0,
                        muted.with_alpha(0.22),
                    );
                }
                list.pop_opacity();
            }
        }
        // The highlight is kept in content space; bring it to the screen here.
        list.push_transform(1.0, 0.0, 0.0, in_.x, in_.y - scroll);
        {
            let mut look = self.style.highlight;
            look.grow -= 2.0 * self.press.value; // a press pushes it in for a moment
            self.highlight.draw(
                canvas,
                &self.style.base,
                look,
                (0.35 + 0.65 * self.active_amount.value) * entrance(self.focus),
            );
        }
        list.pop_transform();
        for i in 0..count {
            let section = &self.sections[i as usize];
            let box_ = section_rect(i);
            let arrive = entrance(i);
            let alpha = visibility(box_) * arrive;
            if alpha <= 0.0 || box_.y > in_.y + in_.h || box_.y + box_.h < in_.y {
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
                    18.0 * (1.0 - arrive)
                },
            );
            // ---- the header ----
            let header = Rect::new(box_.x, box_.y, box_.w, self.style.header_height);
            let under =
                self.highlight
                    .coverage(Rect::new(0.0, self.top(i, false), in_.w, header.h));
            let focus = under * self.active_amount.value;
            let mut ink = Highlight::text_color_resting(
                &self.style.base,
                self.style.highlight,
                focus,
                strong,
            );
            // On a plate in the primary colour the quiet text follows the ink
            // all the way, also while the accordion is inactive and the plate
            // is faint: the muted colour would not read on either.
            let mut quiet = if self.style.highlight.kind == HighlightKind::Fill {
                mix(muted, ink.with_alpha(0.8), under)
            } else {
                mix(muted, ink, focus * 0.6)
            };
            if section.disabled {
                ink = ink.with_alpha(0.42);
                quiet = quiet.with_alpha(0.42);
            }
            let open = clamp01(self.amount(i));
            let mut left = header.x + self.style.padding;
            let mut right = header.x + header.w - self.style.padding;
            if self.style.chevron == AccordionChevron::Leading {
                draw_chevron(
                    list,
                    left + 8.0,
                    header.cy(),
                    8.0,
                    open * FRAC_PI_2,
                    2.5,
                    quiet,
                );
                left += CHEVRON_ROOM;
            } else if self.style.chevron == AccordionChevron::Trailing {
                // Down while closed; it turns half a circle to point up.
                draw_chevron(
                    list,
                    right - 8.0,
                    header.cy(),
                    8.0,
                    (0.5 + open) * PI,
                    2.5,
                    quiet,
                );
                right -= CHEVRON_ROOM;
            }
            if !section.value.is_empty() {
                right -= paint.label(
                    &section.value,
                    right,
                    header.cy() + self.style.value_size * 0.34,
                    self.style.value_size,
                    quiet,
                    Align::Right,
                );
                right -= 18.0;
            }
            paint.label(
                &fit_label(
                    &paint,
                    &section.title,
                    self.style.title_size,
                    (right - left).max(40.0),
                ),
                left,
                header.cy() + self.style.title_size * 0.34,
                self.style.title_size,
                ink,
                Align::Left,
            );
            // ---- the content: laid out at full height, revealed by a clip ----
            let full = self.content_height(i);
            if open > 0.01 && full > 0.0 {
                let reveal = clamp01((open - 0.2) / 0.6);
                if self.style.cards {
                    list.rounded_rect(
                        Rect::new(
                            header.x + self.style.padding,
                            header.y + header.h - 0.75,
                            header.w - 2.0 * self.style.padding,
                            1.5,
                        ),
                        0.0,
                        theme.text_muted.with_alpha(0.2 * open),
                    );
                }
                list.push_clip(Rect::new(
                    box_.x,
                    header.y + header.h,
                    box_.w,
                    self.amount(i) * full,
                ));
                list.push_opacity(reveal);
                let area = Rect::new(
                    box_.x + self.style.padding,
                    header.y + header.h + self.style.body_padding,
                    box_.w - 2.0 * self.style.padding,
                    (full - 2.0 * self.style.body_padding).max(0.0),
                );
                if let Some(content) = content
                    && section.body.is_empty()
                {
                    content(canvas, area, section, i, reveal * alpha);
                } else {
                    let lines = wrap_body(
                        &paint,
                        &section.body,
                        self.style.body_size,
                        area.w,
                        self.style.body_lines,
                    );
                    let mut baseline = area.y + self.style.body_size * 0.95;
                    for line in &lines {
                        paint.body(
                            line,
                            area.x,
                            baseline,
                            self.style.body_size,
                            strong.with_alpha(0.86),
                            Align::Left,
                        );
                        baseline += self.style.body_size * self.style.body_line;
                    }
                }
                list.pop_opacity();
                list.pop_clip();
            }
            list.pop_transform();
            list.pop_opacity();
        }
        list.pop_clip();
        if self.style.scroll_thumb && overflow {
            let span = height.max(in_.h + 1.0);
            let track = in_.h - 16.0;
            let size = (track * in_.h / span).max(36.0);
            let at = scroll / (span - in_.h).max(1.0);
            let x = in_.x + in_.w + 8.0;
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0, 4.0, track),
                2.0,
                muted.with_alpha(0.16),
            );
            list.rounded_rect(
                Rect::new(x, in_.y + 8.0 + (track - size) * clamp01(at), 4.0, size),
                2.0,
                muted.with_alpha(0.7),
            );
        }
    }

    /// Where a header is on screen right now (scroll and animation applied).
    pub fn header_rect(&self, index: i32) -> Rect {
        let in_ = self.inner();
        Rect::new(
            in_.x,
            in_.y + self.top(index, false) - self.scroll.offset(),
            in_.w,
            self.style.header_height,
        )
    }

    /// Where its content is: the full-height rectangle the slot draws into.
    pub fn content_rect(&self, index: i32) -> Rect {
        let header = self.header_rect(index);
        Rect::new(
            header.x + self.style.padding,
            header.y + header.h + self.style.body_padding,
            header.w - 2.0 * self.style.padding,
            (self.content_height(index) - 2.0 * self.style.body_padding).max(0.0),
        )
    }

    fn inner(&self) -> Rect {
        if self.style.panel {
            self.bounds.inset(self.style.panel_padding)
        } else {
            self.bounds
        }
    }

    fn content_height(&self, index: i32) -> f32 {
        let section = &self.sections[index as usize];
        if section.height > 0.0 {
            return section.height;
        }
        if section.body.is_empty() {
            return 0.0;
        }
        let known = self.measured[index as usize];
        if known >= 0.0 {
            return known;
        }
        // Not measured yet: assume letters about half as wide as they are tall.
        let width = (self.inner().w - 2.0 * self.style.padding).max(40.0);
        let per_line = (width / (self.style.body_size * 0.5)).max(1.0);
        let lines = (section.body.len() as f32 / per_line)
            .ceil()
            .max(1.0)
            .min(self.style.body_lines.max(1) as f32);
        lines * self.style.body_size * self.style.body_line + 2.0 * self.style.body_padding
    }

    fn amount(&self, index: i32) -> f32 {
        self.amounts[index as usize].value.max(0.0)
    }

    fn top(&self, index: i32, settled: bool) -> f32 {
        let mut y: f32 = 0.0;
        for i in 0..index {
            let open = if settled {
                if self.open[i as usize] { 1.0 } else { 0.0 }
            } else {
                self.amount(i)
            };
            y += self.style.header_height + open * self.content_height(i) + self.style.gap;
        }
        y
    }

    fn total(&self, settled: bool) -> f32 {
        if self.sections.is_empty() {
            return 0.0;
        }
        self.top(self.sections.len() as i32, settled) - self.style.gap
    }

    fn toggle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        let at = self.focus as usize;
        if self.sections[at].disabled || self.content_height(self.focus) <= 0.0 {
            return refuse(
                feedback,
                &self.style.base,
                input,
                self.highlight.refusal(),
                x,
            );
        }
        let opens = !self.open[at];
        if opens && self.style.single {
            self.open = vec![false; self.open.len()];
        }
        self.open[at] = opens;
        self.press.trigger(1.0);
        self.retarget(false);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            x,
            if opens { 1.04 } else { 0.96 },
            1.0,
        );
        Event::Changed
    }

    fn retarget(&mut self, snap: bool) {
        if self.sections.is_empty() {
            return;
        }
        let in_ = self.inner();
        let start = self.top(self.focus, true);
        let full = self.style.header_height
            + (if self.open[self.focus as usize] {
                self.content_height(self.focus)
            } else {
                0.0
            });
        // Show the focused section whole when it fits; its header always.
        let shown = full.min((in_.h - self.style.header_height * 0.5).max(1.0));
        self.scroll.reveal(
            start,
            start + shown,
            in_.h,
            self.style.header_height * 0.25,
            self.total(true),
        );
        if snap {
            self.scroll.position.snap(self.scroll.position.target);
            self.glide.snap(0.0);
        }
    }

    fn place_highlight(&mut self) {
        if self.sections.is_empty() {
            return;
        }
        self.highlight.snap(Rect::new(
            0.0,
            self.top(self.focus, false) + self.glide.value,
            self.inner().w,
            self.style.header_height,
        ));
    }
}

/// the room a chevron takes in a header
const CHEVRON_ROOM: f32 = 30.0;
/// A chevron pointing right at angle 0, turned clockwise about its centre.
fn draw_chevron(
    list: &DrawList,
    cx: f32,
    cy: f32,
    half: f32,
    angle: f32,
    width: f32,
    color: Color,
) {
    let c = angle.cos();
    let s = angle.sin();
    let px = |x: f32, y: f32| -> f32 { cx + x * c - y * s };
    let py = |x: f32, y: f32| -> f32 { cy + x * s + y * c };
    let reach = half * 0.55;
    list.line(
        px(-reach, -half),
        py(-reach, -half),
        px(reach, 0.0),
        py(reach, 0.0),
        width,
        color,
    );
    list.line(
        px(reach, 0.0),
        py(reach, 0.0),
        px(-reach, half),
        py(-reach, half),
        width,
        color,
    );
}
