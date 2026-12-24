// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: SideNav, a vertical rail that collapses to its icons.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Spring, clamp01, cubic_out, inverse_lerp, lerp, smoothstep, stagger};
use crate::gfx::draw_list::{Color, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, Highlight, HighlightKind, HighlightStyle, fit_label, play_cue,
    refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::upper;
use crate::ui::motion::{Pulse, Scroller};
use crate::ui::theme::{Corner, SurfaceStyle};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Default)]
pub struct NavEntry {
    pub label: String,
    /// a pill at the end of the row ("3", "NEW"); a dot when collapsed
    pub badge: String,
    /// a section starts here, under this title
    pub section: String,
    /// a section starts here, without a title
    pub separator: bool,
    /// does something instead of going somewhere: never "current"
    pub action: bool,
    /// focusable, but refuses confirm
    pub disabled: bool,
    /// yours
    pub tag: i32,
}

#[derive(Clone, Copy)]
pub struct SideNavStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// icons only
    pub collapsed_width: f32,
    /// icons and labels
    pub expanded_width: f32,
    pub row_height: f32,
    /// between rows
    pub gap: f32,
    /// between the rail's edge and its rows
    pub padding: f32,
    /// the square the `icon` slot draws in
    pub icon_size: f32,
    /// between the icon and the label
    pub label_gap: f32,
    /// room a section start takes above its first row
    pub section_height: f32,
    pub text_size: f32,
    pub section_size: f32,
    pub badge_size: f32,
    /// the focus that glides between entries
    pub highlight: HighlightStyle,
    /// a themed panel behind the rail
    pub panel: bool,
    /// a quiet plate under the current entry
    pub current_plate: bool,
    /// a bar on the rail's edge beside the current entry
    pub current_marker: bool,
    /// ... and how thick it is
    pub marker_thickness: f32,
    /// seconds between entries arriving; 0 for none
    pub entrance_step: f32,
    /// the width the rail goes to; set_expanded() changes it
    pub expanded: bool,
    /// the last entry is pinned to the bottom of the rail
    pub footer: bool,
    /// past the last entry comes the first
    pub wrap: bool,
    pub pitch_by_position: bool,
}

impl Default for SideNavStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            collapsed_width: 92.0,
            expanded_width: 300.0,
            row_height: 60.0,
            gap: 6.0,
            padding: 14.0,
            icon_size: 30.0,
            label_gap: 14.0,
            section_height: 46.0,
            text_size: 24.0,
            section_size: 16.0,
            badge_size: 16.0,
            highlight: HighlightStyle::default(),
            panel: true,
            current_plate: true,
            current_marker: true,
            marker_thickness: 4.0,
            entrance_step: 0.035,
            expanded: true,
            footer: false,
            wrap: false,
            pitch_by_position: true,
        }
    }
}

/// A navigation rail: an icon and a label per entry, one focus that glides,
/// a marker for the entry the player is in, and two widths it animates
/// between. Its height and position come from set_bounds(); its width is its
/// own (rect() says where it is now, so the content beside it can follow).
///
///   ui::SideNav nav;
///   nav.style.theme = theme;
///   nav.style.footer = true;
///   nav.icon = [](ui::Canvas &canvas, const gfx::Rect &box, const ui::NavEntry &entry, int,
///                 float, gfx::Color ink) { draw_my_icon(canvas.list, entry.tag, box, ink); };
///   nav.set_entries({{"Home"}, {"Library"}, {"Store"}, {"Settings"}});
///   nav.set_bounds({96, 240, 0, 700});
///   ...
///   if (nav.handle(input, feedback) == ui::Event::activated) open(nav.focus());
///   nav.update(dt);
///   nav.draw(canvas);
///   content_left = nav.rect().x + nav.rect().w + 32;
#[derive(Clone)]
pub struct SideNav {
    pub style: SideNavStyle,
    /// draws an entry's icon; without it an entry shows its initial
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &NavEntry, i32, f32, Color)>>,
    entries: Vec<NavEntry>,
    bounds: Rect,
    focus: i32,
    current: i32,
    focused: bool,
    /// the width spring has been given its first value
    sized: bool,
    age: f32,
    highlight: Highlight,
    scroll: Scroller,
    width: Spring,
    /// the current entry's top, in content space
    marker: Spring,
    focus_amount: Spring,
    press: Pulse,
}

impl Default for SideNav {
    fn default() -> Self {
        Self {
            style: SideNavStyle::default(),
            icon: None,
            entries: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 300.0, 600.0),
            focus: 0,
            current: 0,
            focused: true,
            sized: false,
            age: 10.0,
            highlight: Highlight::default(),
            scroll: Scroller::default(),
            width: Spring::default(),
            marker: Spring::default(),
            focus_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            press: Pulse::default(),
        }
    }
}

impl SideNav {
    pub fn set_entries(&mut self, entries: Vec<NavEntry>) {
        self.entries = entries;
        let last = (self.entries.len() as i32 - 1).max(0);
        self.focus = self.focus.max(0).min(last);
        self.current = self.current.max(0).min(last);
        self.retarget(true);
    }

    pub fn entries(&self) -> &[NavEntry] {
        &self.entries
    }

    pub fn entry(&mut self, index: i32) -> &mut NavEntry {
        &mut self.entries[index as usize]
    }

    /// Position and height. The width is ignored: the style has two.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.retarget(true);
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Where the rail is right now, its animated width included.
    pub fn rect(&self) -> Rect {
        Rect::new(self.bounds.x, self.bounds.y, self.width(), self.bounds.h)
    }

    /// 0 collapsed .. 1 expanded, animated.
    pub fn expansion(&self) -> f32 {
        inverse_lerp(
            self.style.collapsed_width,
            self.style.expanded_width,
            self.width(),
        )
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    /// The entry the player is in: the last one activated.
    pub fn current(&self) -> i32 {
        self.current
    }

    /// Both move without sound; snap skips the glide (use it on open).
    pub fn set_focus(&mut self, index: i32, snap: bool) {
        if self.entries.is_empty() {
            return;
        }
        self.focus = index.max(0).min(self.entries.len() as i32 - 1);
        self.retarget(snap);
    }

    pub fn set_current(&mut self, index: i32, snap: bool) {
        if self.entries.is_empty() {
            return;
        }
        self.current = index.max(0).min(self.entries.len() as i32 - 1);
        if !self.focused {
            self.focus = self.current;
        }
        self.retarget(snap);
    }

    /// Whether the rail has the screen's focus. Without it the highlight
    /// fades away and waits on the current entry.
    pub fn set_focused(&mut self, focused: bool) {
        if self.focused == focused {
            return;
        }
        self.focused = focused;
        // A rail nobody is steering shows where the player is, not where the
        // cursor was left.
        if !self.focused && !self.entries.is_empty() {
            self.focus = self.current;
            self.retarget(false);
        }
    }

    pub fn set_expanded(&mut self, expanded: bool) {
        self.style.expanded = expanded;
    }

    pub fn expanded(&self) -> bool {
        self.style.expanded
    }

    /// Flips between the two widths with the change cue. Returns Event::changed.
    pub fn toggle(&mut self, feedback: &mut Feedback) -> Event {
        self.style.expanded = !self.style.expanded;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.change,
            self.bounds.x + self.target_width() * 0.5,
            if self.style.expanded { 1.04 } else { 0.96 },
            1.0,
        );
        Event::Changed
    }

    /// Replays the entrance animation.
    pub fn enter(&mut self) {
        self.age = 0.0;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if self.entries.is_empty() {
            return Event::None;
        }
        let count = self.entries.len() as i32;
        let x = self.bounds.x + self.width() * 0.5;
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let mut next = self.focus + (if input.nav == Direction::Down { 1 } else { -1 });
            if (next < 0 || next >= count) && self.style.wrap && !input.nav_repeat {
                next = (next + count) % count;
            }
            if next < 0 || next >= count || next == self.focus {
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
        if input.is_pressed(Action::Confirm) {
            let entry = &self.entries[self.focus as usize];
            if entry.disabled {
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    self.highlight.refusal(),
                    x,
                );
            }
            if !entry.action {
                self.current = self.focus;
            }
            self.retarget(false);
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
        self.width.target = self.target_width();
        if !self.sized {
            self.width.snap(self.width.target);
            self.sized = true;
        }
        self.width.update(dt, self.style.base.omega().max(12.0));
        if !self.entries.is_empty() {
            // While the rail changes width the highlight must be exactly as wide
            // as a row: a spring chasing a spring would poke out of the panel. It
            // keeps its own motion only while it is travelling between entries.
            let target = self.highlight_target();
            let now = self.highlight.rect(0.0);
            if !self.width.settled() && (now.y - target.y).abs() < 0.5 {
                self.highlight.snap(target);
            }
            self.highlight.target(target);
            self.marker.target = if self.pinned(self.current) {
                self.view_height() + self.style.gap + FOOTER_GAP + self.scroll.offset()
            } else {
                self.row_top(self.current)
            };
        }
        self.highlight.update(dt, &self.style.base);
        self.marker.update(dt, self.style.base.omega().max(18.0));
        self.scroll.update(dt, self.style.base.omega().max(14.0));
        self.focus_amount.target = if self.focused { 1.0 } else { 0.0 };
        self.focus_amount.update(dt, 18.0);
        self.press.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let rail = self.rect();
        if self.style.panel {
            paint.panel(rail);
        }
        if self.entries.is_empty() {
            return;
        }
        let count = self.entries.len() as i32;
        let expand = smoothstep(self.expansion());
        let inner_x = rail.x + self.style.padding;
        let inner_w = rail.w - 2.0 * self.style.padding;
        let top = rail.y + self.style.padding;
        let scroll = self.scroll.offset();
        let view = self.view_height();
        let overflow = self.content_height() > view + 0.5;
        let window = Rect::new(rail.x, top, rail.w, view);
        let accent = if theme.style == SurfaceStyle::Sketch {
            theme.on_primary
        } else {
            theme.primary
        };
        let hair = theme.text_muted.with_alpha(0.24);
        // Icons keep their place when the rail opens: they are centred in the
        // collapsed width, and the labels start beside them.
        let icon_cx = inner_x + (self.style.collapsed_width - 2.0 * self.style.padding) * 0.5;
        let label_x = icon_cx + self.style.icon_size * 0.5 + self.style.label_gap;
        let entrance = |index: i32| -> f32 {
            if self.style.entrance_step <= 0.0 || self.style.base.reduced_motion {
                return cubic_out(self.age / 0.2);
            }
            stagger(self.age, index, self.style.entrance_step, 0.32)
        };
        // How visible a scrolling row is: 1 inside the window, fading as it is cut.
        let visibility = |index: i32, row: Rect| -> f32 {
            if !overflow || self.pinned(index) {
                return 1.0;
            }
            let shown = (row.y + row.h - window.y).min(window.y + window.h - row.y);
            clamp01(shown / (row.h * 0.8))
        };
        // ---- section starts and the line above the pinned entry ----
        for i in 0..count {
            let entry = &self.entries[i as usize];
            let room = self.lead(i);
            if room <= 0.0 {
                continue;
            }
            let row = self.row_rect(i);
            let alpha = visibility(i, Rect::new(row.x, row.y - room, row.w, row.h)) * entrance(i);
            if alpha <= 0.0 {
                continue;
            }
            list.push_opacity(alpha);
            let title = if entry.section.is_empty() {
                0.0
            } else {
                expand
            };
            // Collapsed, a titled section is only its line; expanded, a title
            // at the start of the rail needs no line above it.
            let line_y = row.y - room
                + (if entry.section.is_empty() {
                    room * 0.5
                } else {
                    8.0
                });
            if i > 0 {
                list.rounded_rect(
                    Rect::new(inner_x + 6.0, line_y - 0.75, inner_w - 12.0, 1.5),
                    0.0,
                    hair,
                );
            }
            if title > 0.01 {
                paint.label(
                    &fit_label(
                        &paint,
                        &upper(&entry.section),
                        self.style.section_size,
                        self.style.expanded_width - 2.0 * self.style.padding - 24.0,
                    ),
                    inner_x + 12.0,
                    row.y - 12.0,
                    self.style.section_size,
                    theme.text_muted.with_alpha(title),
                    Align::Left,
                );
            }
            list.pop_opacity();
        }
        if self.pinned(count - 1) {
            let row = self.row_rect(count - 1);
            list.rounded_rect(
                Rect::new(
                    inner_x + 6.0,
                    row.y - (self.style.gap + FOOTER_GAP) * 0.5 - 0.75,
                    inner_w - 12.0,
                    1.5,
                ),
                0.0,
                hair.with_alpha(entrance(count - 1)),
            );
        }
        // ---- where the player is: a quiet plate, and a bar on the rail's edge ----
        // Both follow the current entry on a spring of their own. They are not
        // the focus: that is the highlight, and it shows only while the rail is
        // being steered.
        if !self.entries[self.current as usize].action {
            let plate = Rect::new(
                inner_x,
                top + self.marker.value - scroll,
                inner_w,
                self.style.row_height,
            );
            let inside = self.pinned(self.current)
                || !overflow
                || plate.y >= window.y && plate.y + plate.h <= window.y + window.h;
            let alpha = if inside { entrance(self.current) } else { 0.0 };
            if self.style.current_plate {
                paint.fill(
                    plate,
                    if self.style.highlight.radius >= 0.0 {
                        self.style.highlight.radius.min(plate.h * 0.5)
                    } else {
                        paint.control_radius(plate)
                    },
                    theme.text.with_alpha(0.09 * alpha),
                );
            }
            if self.style.current_marker {
                let height = self.style.row_height * 0.5;
                paint.fill(
                    Rect::new(
                        rail.x + theme.border.max(1.0) + 2.0,
                        plate.y + (plate.h - height) * 0.5,
                        self.style.marker_thickness,
                        height,
                    ),
                    if theme.corner == Corner::Round {
                        self.style.marker_thickness * 0.5
                    } else {
                        0.0
                    },
                    accent.with_alpha(alpha),
                );
            }
        }
        // ---- the gliding highlight ----
        {
            let clip = overflow && !self.pinned(self.focus);
            if clip {
                list.push_clip(window);
            }
            list.push_transform(1.0, 0.0, 0.0, inner_x, top - scroll);
            let mut look = self.style.highlight;
            look.grow -= 2.0 * self.press.value; // a press pushes it in for a moment
            self.highlight.draw(
                canvas,
                &self.style.base,
                look,
                self.focus_amount.value * entrance(self.focus),
            );
            list.pop_transform();
            if clip {
                list.pop_clip();
            }
        }
        // ---- icons, then labels: the labels are clipped to the rail as it opens ----
        #[derive(Clone, Copy, Default)]
        struct Shown {
            row: Rect,
            alpha: f32,
            focus: f32,
            ink: Color,
        }

        let shown_of = |index: i32| -> Shown {
            let entry = &self.entries[index as usize];
            let mut out = Shown {
                row: Rect::new(0.0, 0.0, 0.0, 0.0),
                ink: Color::new(0.0, 0.0, 0.0, 1.0),
                ..Shown::default()
            };
            out.row = self.row_rect(index);
            let in_amount = entrance(index);
            out.alpha =
                visibility(index, out.row) * in_amount * (if entry.disabled { 0.42 } else { 1.0 });
            if !self.style.base.reduced_motion {
                out.row.x -= 14.0 * (1.0 - in_amount);
            }
            let content_top = if self.pinned(index) {
                view + self.style.gap + FOOTER_GAP + scroll
            } else {
                self.row_top(index)
            };
            out.focus = self.highlight.coverage(Rect::new(
                0.0,
                content_top,
                inner_w,
                self.style.row_height,
            ));
            // A faded plate (the rail lost the focus) is too faint to carry the
            // colour of text on a full one.
            let strong = Highlight::text_color(
                &self.style.base,
                self.style.highlight,
                out.focus * self.focus_amount.value,
            );
            let weight = (out.focus * self.focus_amount.value).max(
                if index == self.current && !entry.action {
                    1.0
                } else {
                    0.0
                },
            );
            out.ink = mix(theme.text_muted, strong, weight);
            out
        };
        if overflow {
            list.push_clip(window);
        }
        for i in 0..count {
            if i == count - 1 && self.pinned(i) && overflow {
                list.pop_clip();
            }
            let entry = &self.entries[i as usize];
            let at = shown_of(i);
            if at.alpha <= 0.0 {
                continue;
            }
            list.push_opacity(at.alpha);
            let shift = at.row.x - inner_x;
            let box_ = Rect::new(
                icon_cx + shift - self.style.icon_size * 0.5,
                at.row.cy() - self.style.icon_size * 0.5,
                self.style.icon_size,
                self.style.icon_size,
            );
            if self.icon.is_some() {
                (self.icon.as_ref().unwrap())(canvas, box_, entry, i, at.focus, at.ink);
            } else if !entry.label.is_empty() {
                // No icon given: the entry's initial in a ring stands in for one.
                list.ring(
                    box_.cx(),
                    box_.cy(),
                    box_.w * 0.5,
                    2.0,
                    at.ink.with_alpha(0.7),
                );
                let size = box_.w * 0.52;
                paint.label(
                    &upper(&entry.label[..1]),
                    box_.cx(),
                    box_.cy() + size * 0.35,
                    size,
                    at.ink,
                    Align::Center,
                );
            }
            if !entry.badge.is_empty() && expand < 0.99 {
                list.circle(
                    box_.x + box_.w - 1.0,
                    box_.y + 2.0,
                    5.5,
                    theme.accent.with_alpha(1.0 - expand),
                );
            }
            list.pop_opacity();
        }
        if overflow && !self.pinned(count - 1) {
            list.pop_clip();
        }
        if expand <= 0.01 {
            return;
        }
        let text_right = rail.x + rail.w - self.style.padding;
        list.push_clip(Rect::new(
            rail.x,
            if overflow { window.y } else { rail.y },
            (text_right - rail.x).max(0.0),
            if overflow { window.h } else { rail.h },
        ));
        for i in 0..count {
            if i == count - 1 && self.pinned(i) && overflow {
                // The pinned entry sits below the scrolling window.
                list.pop_clip();
                list.push_clip(Rect::new(
                    rail.x,
                    rail.y,
                    (text_right - rail.x).max(0.0),
                    rail.h,
                ));
            }
            let entry = &self.entries[i as usize];
            let at = shown_of(i);
            if at.alpha <= 0.0 {
                continue;
            }
            list.push_opacity(at.alpha * expand);
            let shift = at.row.x - inner_x;
            // Measured against the expanded width, so a label is cut the same
            // way while the rail is still opening.
            let full_right = rail.x + self.style.expanded_width - self.style.padding - 14.0;
            let mut room = full_right - label_x;
            if !entry.badge.is_empty() {
                let height = self.style.badge_size + 10.0;
                let width =
                    (paint.label_width(&entry.badge, self.style.badge_size) + 16.0).max(height);
                let pill = Rect::new(
                    full_right - width + shift,
                    at.row.cy() - height * 0.5,
                    width,
                    height,
                );
                // On a filled highlight the badge takes the text's colour, so it
                // does not vanish into a plate of its own colour.
                let body = if self.style.highlight.kind == HighlightKind::Fill {
                    mix(theme.accent, at.ink, at.focus)
                } else {
                    theme.accent
                };
                paint.fill(
                    pill,
                    if theme.pill_chips {
                        height * 0.5
                    } else {
                        theme.radius.min(height * 0.5)
                    },
                    body,
                );
                paint.label(
                    &entry.badge,
                    pill.cx(),
                    pill.cy() + self.style.badge_size * 0.35,
                    self.style.badge_size,
                    Painter::on(body),
                    Align::Center,
                );
                room -= width + 12.0;
            }
            paint.label(
                &fit_label(&paint, &entry.label, self.style.text_size, room.max(40.0)),
                label_x + shift,
                at.row.cy() + self.style.text_size * 0.35,
                self.style.text_size,
                at.ink,
                Align::Left,
            );
            list.pop_opacity();
        }
        list.pop_clip();
    }

    /// Where an entry is on screen right now (scroll and width applied).
    pub fn row_rect(&self, index: i32) -> Rect {
        let inner = self.width() - 2.0 * self.style.padding;
        let top = self.bounds.y + self.style.padding;
        if self.pinned(index) {
            return Rect::new(
                self.bounds.x + self.style.padding,
                top + self.view_height() + self.style.gap + FOOTER_GAP,
                inner,
                self.style.row_height,
            );
        }
        Rect::new(
            self.bounds.x + self.style.padding,
            top + self.row_top(index) - self.scroll.offset(),
            inner,
            self.style.row_height,
        )
    }

    fn pinned(&self, index: i32) -> bool {
        self.style.footer && self.entries.len() > 1 && index == self.entries.len() as i32 - 1
    }

    fn lead(&self, index: i32) -> f32 {
        let entry = &self.entries[index as usize];
        if self.pinned(index) {
            return 0.0;
        }
        if !entry.section.is_empty() {
            return self.style.section_height;
        }
        if entry.separator && index > 0 {
            self.style.section_height * 0.5
        } else {
            0.0
        }
    }

    fn row_top(&self, index: i32) -> f32 {
        let mut y: f32 = 0.0;
        for i in 0..=index {
            y += self.lead(i);
            if i < index {
                y += self.style.row_height + self.style.gap;
            }
        }
        y
    }

    fn content_height(&self) -> f32 {
        let count = self.entries.len() as i32;
        let last = if self.pinned(count - 1) {
            count - 2
        } else {
            count - 1
        };
        if last < 0 {
            0.0
        } else {
            self.row_top(last) + self.style.row_height
        }
    }

    fn view_height(&self) -> f32 {
        let mut height = self.bounds.h - 2.0 * self.style.padding;
        if self.style.footer && self.entries.len() > 1 {
            height -= self.style.row_height + self.style.gap + FOOTER_GAP;
        }
        height.max(0.0)
    }

    fn target_width(&self) -> f32 {
        if self.style.expanded {
            self.style.expanded_width
        } else {
            self.style.collapsed_width
        }
    }

    fn width(&self) -> f32 {
        if self.sized {
            self.width.value.max(0.0)
        } else {
            self.target_width()
        }
    }

    fn highlight_target(&self) -> Rect {
        let inner = self.width() - 2.0 * self.style.padding;
        let top = if self.pinned(self.focus) {
            self.view_height() + self.style.gap + FOOTER_GAP + self.scroll.offset()
        } else {
            self.row_top(self.focus)
        };
        Rect::new(0.0, top, inner, self.style.row_height)
    }

    fn retarget(&mut self, snap: bool) {
        if self.entries.is_empty() {
            return;
        }
        if !self.pinned(self.focus) {
            let top = self.row_top(self.focus);
            self.scroll.reveal(
                top - self.lead(self.focus),
                top + self.style.row_height,
                self.view_height(),
                self.style.row_height * 0.4,
                self.content_height(),
            );
            if snap {
                self.scroll.position.snap(self.scroll.position.target);
            }
        }
        let target = self.highlight_target();
        self.highlight.target(target);
        self.marker.target = if self.pinned(self.current) {
            self.view_height() + self.style.gap + FOOTER_GAP + self.scroll.offset()
        } else {
            self.row_top(self.current)
        };
        if snap {
            self.highlight.snap(target);
            self.marker.snap(self.marker.target);
        }
    }
}

/// Room between the scrolling entries and the pinned one, beyond the row gap.
const FOOTER_GAP: f32 = 14.0;
