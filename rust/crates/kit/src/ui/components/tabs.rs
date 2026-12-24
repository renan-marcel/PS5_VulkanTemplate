// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: TabBar, a row of tabs with one gliding indicator.

use crate::core::input::{Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, lerp};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Default)]
pub struct TabItem {
    pub label: String,
    /// a count after the label; 0 shows none, over 99 shows "99+"
    pub badge: i32,
    /// dimmed and skipped by the focus
    pub disabled: bool,
    /// yours
    pub tag: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TabKind {
    /// a plate in the primary colour glides behind the active label
    #[default]
    Pill,
    /// text on a rule, with a bar that glides under the active label
    Underline,
    /// one bordered control divided into segments, a raised piece inside
    Segmented,
    /// every tab is a button surface of its own; the active one is filled
    Boxed,
}

impl TabKind {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Pill, Self::Underline, Self::Segmented, Self::Boxed];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TabWidth {
    /// every tab is as wide as its content
    #[default]
    Fit,
    /// every tab is as wide as the widest one
    Equal,
    /// the tabs share the width of the bounds
    Fill,
}

impl TabWidth {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Fit, Self::Equal, Self::Fill];
}

#[derive(Clone, Copy)]
pub struct TabBarStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub kind: TabKind,
    pub width: TabWidth,
    /// of a tab; the bar is centred in its bounds
    pub height: f32,
    /// between tabs (segments touch: they ignore it)
    pub gap: f32,
    /// inside a tab, left and right
    pub padding: f32,
    /// a tab is never narrower than this
    pub min_width: f32,
    /// room reserved for the `glyph` slot before the label
    pub glyph_width: f32,
    /// between the glyph and the label
    pub glyph_gap: f32,
    /// of the underline bar
    pub thickness: f32,
    /// between the track and the plate (pill and segmented)
    pub track_inset: f32,
    pub text_size: f32,
    pub badge_size: f32,
    /// pill: a well behind the row; underline: the rule
    pub track: bool,
    /// segmented: hairlines between the segments
    pub dividers: bool,
    /// the theme's ring around the active tab while focused
    pub focus_ring: bool,
    /// labels with no surface under them use the page's text colours
    pub on_page: bool,
    /// tabs fade over this share of their width where the bar is cut
    pub edge_fade: f32,
    /// past the last tab comes the first
    pub wrap: bool,
    pub pitch_by_position: bool,
}

impl Default for TabBarStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            kind: TabKind::Pill,
            width: TabWidth::Fit,
            height: 56.0,
            gap: 8.0,
            padding: 24.0,
            min_width: 0.0,
            glyph_width: 0.0,
            glyph_gap: 10.0,
            thickness: 4.0,
            track_inset: 5.0,
            text_size: 24.0,
            badge_size: 17.0,
            track: true,
            dividers: true,
            focus_ring: true,
            on_page: false,
            edge_fade: 0.6,
            wrap: false,
            pitch_by_position: true,
        }
    }
}

#[derive(Clone, Default)]
pub struct TabBarLayout {
    /// on screen, scroll applied
    pub tabs: Vec<Rect>,
    /// every tab, before clipping
    pub row: Rect,
    /// the gliding plate, bar or piece
    pub indicator: Rect,
    pub overflow: bool,
}

impl TabBarLayout {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        tabs: Vec::new(),
        row: Rect::DEFAULT,
        indicator: Rect::DEFAULT,
        overflow: false,
    };
}

/// A row of tabs. One indicator glides between them; the row scrolls when the
/// tabs do not fit. It changes tab on left and right by itself, and a screen
/// that drives it from the shoulder buttons calls step() or set_active().
///
///   ui::TabBar tabs;
///   tabs.style.theme = theme;
///   tabs.style.kind = ui::TabKind::underline;
///   tabs.set_tabs({{"Overview"}, {"Saves", 3}, {"Trophies"}});
///   tabs.set_bounds({400, 280, 900, 56});
///   ...
///   if (tabs.handle(input, feedback) == ui::Event::changed) show(tabs.active());
///   if (input.is_pressed(Action::jump_next)) tabs.step(1, input, feedback);
///   tabs.update(dt);
///   tabs.draw(canvas);
///   content_x = -tabs.active_value() * page_width;   // slide pages with it
#[derive(Clone)]
pub struct TabBar {
    pub style: TabBarStyle,
    /// draws before the label, in style.glyph_width pixels
    pub glyph: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &TabItem, i32, f32, Color)>>,
    tabs: Vec<TabItem>,
    bounds: Rect,
    active: i32,
    focused: bool,
    value: Bounce,
    focus_amount: Spring,
    refusal: Pulse,
    change: Pulse,
}

impl Default for TabBar {
    fn default() -> Self {
        Self {
            style: TabBarStyle::default(),
            glyph: None,
            tabs: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 600.0, 56.0),
            active: 0,
            focused: true,
            value: Bounce::default(),
            focus_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            refusal: Pulse::default(),
            change: Pulse::default(),
        }
    }
}

impl TabBar {
    pub fn set_tabs(&mut self, tabs: Vec<TabItem>) {
        self.tabs = tabs;
        let count = self.tabs.len() as i32;
        self.active = self.active.max(0).min((count - 1).max(0));
        if count > 0 && self.tabs[self.active as usize].disabled {
            let forward = self.next(self.active, 1);
            self.active = if forward >= 0 {
                forward
            } else {
                self.next(self.active, -1).max(0)
            };
        }
        self.value.snap(self.active as f32);
    }

    pub fn tabs(&self) -> &[TabItem] {
        &self.tabs
    }

    pub fn tab(&mut self, index: i32) -> &mut TabItem {
        &mut self.tabs[index as usize]
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn active(&self) -> i32 {
        self.active
    }

    /// The active tab as an animated number: 1.4 is between tabs 1 and 2.
    /// Slide content with it.
    pub fn active_value(&self) -> f32 {
        self.value.value
    }

    /// Selects a tab without sound. snap skips the glide (use it on open).
    pub fn set_active(&mut self, index: i32, snap: bool) {
        if self.tabs.is_empty() {
            return;
        }
        self.active = index.max(0).min(self.tabs.len() as i32 - 1);
        self.value.target = self.active as f32;
        if snap {
            self.value.snap(self.value.target);
        }
    }

    /// One tab to the left (-1) or right (1), with the cue or the refusal:
    /// what handle() does, for screens that turn tabs with L2 and R2.
    pub fn step(
        &mut self,
        mut direction: i32,
        input: &InputFrame,
        feedback: &mut Feedback,
    ) -> Event {
        if self.tabs.is_empty() || direction == 0 {
            return Event::None;
        }
        direction = if direction > 0 { 1 } else { -1 };
        let mut target = self.next(self.active, direction);
        if target < 0 && self.style.wrap && !input.nav_repeat {
            target = self.next(
                if direction > 0 {
                    -1
                } else {
                    self.tabs.len() as i32
                },
                direction,
            );
        }
        if target < 0 || target == self.active {
            let at = self.x_of(self.active);
            return refuse(feedback, &self.style.base, input, &mut self.refusal, at);
        }
        self.active = target;
        self.value.target = self.active as f32;
        if !self.style.base.reduced_motion {
            self.change.trigger(1.0);
        }
        let along = if self.tabs.len() > 1 {
            self.active as f32 / (self.tabs.len() - 1) as f32
        } else {
            0.0
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.page,
            self.x_of(self.active),
            if self.style.pitch_by_position {
                lerp(0.96, 1.06, along)
            } else {
                1.0
            },
            1.0,
        );
        Event::Changed
    }

    /// Whether the bar has the screen's focus (it shows its ring then).
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// Left and right change the tab. Everything else is the screen's.
    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if input.nav == Direction::Left {
            return self.step(-1, input, feedback);
        }
        if input.nav == Direction::Right {
            return self.step(1, input, feedback);
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        // The indicator must feel immediate whatever the theme's pace, and a hard
        // bounce between two tabs reads as a glitch: both are clamped.
        self.value.update(
            dt,
            self.style.base.omega().max(16.0),
            self.style.base.damping().max(0.72),
        );
        self.focus_amount.target = if self.focused { 1.0 } else { 0.0 };
        self.focus_amount.update(dt, 18.0);
        self.refusal.update(dt, 9.0);
        self.change.update(dt, 10.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let count = self.tabs.len() as i32;
        if count == 0 {
            return;
        }
        let at = self.layout(&paint);
        let welled = self.style.kind == TabKind::Segmented
            || self.style.kind == TabKind::Pill && self.style.track;
        // Only labels that sit on nothing take the page's colours: a track and a
        // boxed tab are surfaces, and text on them is the theme's.
        let bare = self.style.on_page && !welled && self.style.kind != TabKind::Boxed;
        let text = if bare { paint.page_text() } else { theme.text };
        let muted = if bare {
            paint.page_text_muted()
        } else {
            theme.text_muted
        };
        let nudge = shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let mut indicator = at.indicator;
        indicator.x += nudge;
        if at.overflow {
            list.push_clip(Rect::new(
                self.bounds.x,
                at.row.y - 16.0,
                self.bounds.w,
                at.row.h + 32.0,
            ));
        }
        // What of the row can be seen: the track and the ring are drawn around it.
        let seen_left = at.row.x.max(self.bounds.x);
        let seen_right = (at.row.x + at.row.w).min(self.bounds.x + self.bounds.w);
        let seen = Rect::new(seen_left, at.row.y, seen_right - seen_left, at.row.h);
        let row_radius = paint.control_radius(at.row);
        let mut active_ink = text;
        let mut ring = indicator;
        let mut ring_radius = paint.control_radius(indicator);
        match self.style.kind {
            TabKind::Pill | TabKind::Segmented => {
                if welled {
                    paint.well(at.row, row_radius, theme.surface_high);
                    ring = seen;
                    ring_radius = row_radius;
                }
                if self.style.kind == TabKind::Segmented && self.style.dividers {
                    let hair = if theme.border > 0.0 {
                        theme.outline
                    } else {
                        theme.text_muted.with_alpha(0.3)
                    };
                    {
                        let mut i: i32 = 0;
                        while i + 1 < count {
                            // A divider next to the raised piece would double its edge.
                            let near = clamp01(1.0 - (self.value.value - i as f32).abs())
                                .max(clamp01(1.0 - (self.value.value - (i + 1) as f32).abs()));
                            let tab = at.tabs[i as usize];
                            list.rounded_rect(
                                Rect::new(
                                    tab.x + tab.w - 0.75,
                                    tab.y + tab.h * 0.28,
                                    1.5,
                                    tab.h * 0.44,
                                ),
                                0.0,
                                hair.with_alpha(1.0 - near),
                            );
                            i += 1;
                        }
                    }
                }
                // A change squeezes the plate for a moment, like a press.
                let inset =
                    (if welled { self.style.track_inset } else { 0.0 }) + 2.0 * self.change.value;
                let plate = indicator.inset(inset);
                let radius = if welled {
                    (row_radius.min(plate.h * 0.5) - self.style.track_inset).max(0.0)
                } else {
                    paint.control_radius(plate)
                };
                active_ink = draw_plate(&paint, theme, plate, radius, welled);
                if !welled {
                    ring = plate;
                    ring_radius = radius;
                }
            }
            TabKind::Underline => {
                let bar_ink = if theme.style == SurfaceStyle::Sketch {
                    theme.on_primary
                } else {
                    theme.primary
                };
                if self.style.track {
                    list.rounded_rect(
                        Rect::new(self.bounds.x, at.row.y + at.row.h - 2.0, self.bounds.w, 2.0),
                        0.0,
                        muted.with_alpha(0.3),
                    );
                }
                let reach = (self.style.padding * 0.5).min(indicator.w * 0.25);
                let bar = Rect::new(
                    indicator.x + reach,
                    at.row.y + at.row.h - self.style.thickness,
                    indicator.w - 2.0 * reach,
                    self.style.thickness,
                );
                if theme.style == SurfaceStyle::Glow {
                    list.glow(bar, 0.0, 10.0, bar_ink.with_alpha(0.6));
                }
                paint.fill(
                    bar,
                    if theme.radius > 4.0 {
                        self.style.thickness * 0.5
                    } else {
                        0.0
                    },
                    bar_ink,
                );
                ring = Rect::new(
                    indicator.x,
                    indicator.y,
                    indicator.w,
                    indicator.h - self.style.thickness - 4.0,
                );
                ring_radius = paint.control_radius(ring);
            }
            TabKind::Boxed => {}
        }
        // Boxed tabs are surfaces of their own. They are drawn before the ring and
        // the labels, like the track and the plate of the other kinds: a ring may
        // light what is under it (a glow fills its interior), and text must stay
        // on top of that light.
        let mut cells = at.tabs.clone();
        let mut inks = vec![Color::default(); count as usize];
        let mut alphas = vec![0.0; count as usize];
        for i in 0..count {
            let item = &self.tabs[i as usize];
            let tab = &mut cells[i as usize];
            let weight = clamp01(1.0 - (self.value.value - i as f32).abs());
            let mut alpha = if item.disabled { 0.4 } else { 1.0 };
            if at.overflow && self.style.edge_fade > 0.0 {
                let shown =
                    (tab.x + tab.w - self.bounds.x).min(self.bounds.x + self.bounds.w - tab.x);
                alpha *= clamp01(shown / (tab.w * self.style.edge_fade));
            }
            alphas[i as usize] = alpha;
            inks[i as usize] = mix(muted, active_ink, weight);
            if self.style.kind != TabKind::Boxed || alpha <= 0.0 {
                continue;
            }
            list.push_opacity(alpha);
            tab.x += nudge * weight;
            let hollow = theme.secondary.a <= 0.01;
            let mut fill = mix(theme.secondary, theme.primary, weight);
            let mut edge = if hollow {
                theme.on_secondary
            } else {
                theme.outline
            };
            let mut on = theme.on_primary;
            if theme.style == SurfaceStyle::Glow {
                fill = theme.surface;
                edge = mix(theme.outline, theme.primary, weight);
                on = theme.primary;
            } else if theme.style == SurfaceStyle::Bevel {
                // Bevelled tabs say "selected" by staying pushed in.
                fill = theme.secondary;
                on = theme.on_secondary;
            }
            let raise = if framed(theme.style) {
                1.0 - weight
            } else {
                1.0 - 0.5 * self.change.value * weight
            };
            *tab = paint.surface(
                *tab,
                paint.control_radius(*tab),
                fill,
                edge,
                raise,
                if hollow { theme.border.max(1.5) } else { -1.0 },
            );
            inks[i as usize] = mix(theme.on_secondary, on, weight);
            list.pop_opacity();
        }
        if self.style.kind == TabKind::Boxed {
            ring = indicator;
            ring_radius = paint.control_radius(indicator);
        } else if welled && at.overflow {
            // A ring around a cut row would be cut with it: keep it inside.
            let reach = theme.focus_gap + theme.focus_width + 1.0;
            ring = Rect::new(
                seen.x + reach,
                seen.y,
                (seen.w - 2.0 * reach).max(0.0),
                seen.h,
            );
        }
        if self.style.focus_ring {
            paint.focus_ring(ring, ring_radius, self.focus_amount.value);
        }
        for i in 0..count {
            let item = &self.tabs[i as usize];
            let tab = cells[i as usize];
            let weight = clamp01(1.0 - (self.value.value - i as f32).abs());
            let alpha = alphas[i as usize];
            if alpha <= 0.0 {
                continue;
            }
            list.push_opacity(alpha);
            let ink = inks[i as usize];
            let room = tab.w - 2.0 * self.style.padding;
            let mut extras: f32 = 0.0;
            if self.style.glyph_width > 0.0 {
                extras += self.style.glyph_width
                    + (if item.label.is_empty() {
                        0.0
                    } else {
                        self.style.glyph_gap
                    });
            }
            let badge = if item.badge > 0 {
                badge_width(&paint, &self.style, item.badge)
            } else {
                0.0
            };
            if item.badge > 0 {
                extras += BADGE_GAP + badge;
            }
            // A pixel to spare: a tab sized from its label must not cut that label
            // because two sums of the same numbers rounded differently.
            let label = fit_label(
                &paint,
                &item.label,
                self.style.text_size,
                (room - extras).max(24.0) + 1.0,
            );
            let label_w = paint.label_width(&label, self.style.text_size);
            let mut x = tab.cx() - (label_w + extras) * 0.5;
            // Text on a rule sits a little higher: the bar takes the bottom.
            let cy = tab.cy()
                - (if self.style.kind == TabKind::Underline {
                    self.style.thickness
                } else {
                    0.0
                });
            if self.style.glyph_width > 0.0 {
                if self.glyph.is_some() {
                    (self.glyph.as_ref().unwrap())(
                        canvas,
                        Rect::new(x, cy - tab.h * 0.5, self.style.glyph_width, tab.h),
                        item,
                        i,
                        weight,
                        ink,
                    );
                }
                x += self.style.glyph_width
                    + (if item.label.is_empty() {
                        0.0
                    } else {
                        self.style.glyph_gap
                    });
            }
            paint.label(
                &label,
                x,
                cy + self.style.text_size * 0.35,
                self.style.text_size,
                ink,
                Align::Left,
            );
            x += label_w;
            if item.badge > 0 {
                // On the plate the badge takes the label's ink, so it never
                // disappears into a plate of its own colour.
                let height = self.style.badge_size + 10.0;
                let pill = Rect::new(x + BADGE_GAP, cy - height * 0.5, badge, height);
                let body = mix(theme.accent, ink, weight);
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
                    &badge_text(item.badge),
                    pill.cx(),
                    pill.cy() + self.style.badge_size * 0.35,
                    self.style.badge_size,
                    Painter::on(body),
                    Align::Center,
                );
            }
            list.pop_opacity();
        }
        if at.overflow {
            list.pop_clip();
        }
    }

    /// Where a tab is on screen right now (scroll applied). Tabs are sized by
    /// their labels, so this needs the fonts the bar is drawn with.
    pub fn tab_rect(&self, fonts: &Fonts, index: i32) -> Rect {
        if index < 0 || index >= self.tabs.len() as i32 {
            return self.bounds;
        }
        // A painter only measures here; the list it is given stays empty.
        let scratch = DrawList::default();
        let paint = Painter::new(&scratch, fonts, &self.style.base.theme, 0);
        self.layout(&paint).tabs[index as usize]
    }

    fn layout(&self, paint: &Painter<'_>) -> TabBarLayout {
        let mut out = TabBarLayout::default();
        let count = self.tabs.len() as i32;
        if count == 0 {
            return out;
        }
        let gap = if self.style.kind == TabKind::Segmented {
            0.0
        } else {
            self.style.gap
        };
        let y = self.bounds.cy() - self.style.height * 0.5;
        let mut widths = vec![0.0; count as usize];
        let mut widest: f32 = 0.0;
        for i in 0..count {
            let width = (self.content_width(paint, &self.tabs[i as usize])
                + 2.0 * self.style.padding)
                .max(self.style.min_width);
            widths[i as usize] = width;
            widest = widest.max(width);
        }
        if self.style.width == TabWidth::Equal {
            widths.fill(widest);
        } else if self.style.width == TabWidth::Fill {
            widths.fill(
                ((self.bounds.w - gap * (count - 1) as f32) / count as f32)
                    .max(self.style.min_width),
            );
        }
        let mut x: f32 = 0.0;
        for i in 0..count {
            out.tabs
                .push(Rect::new(x, y, widths[i as usize], self.style.height));
            x += widths[i as usize] + gap;
        }
        let total = x - gap;
        out.overflow = total > self.bounds.w + 0.5;
        // The indicator sits between the two tabs the animated value is between.
        // Past either end (a bounce) it leans out a little instead of leaving.
        let value = self.value.value;
        let low = (value.floor() as i32).max(0).min(count - 1);
        let high = (low + 1).min(count - 1);
        let t = value - low as f32;
        let from = out.tabs[low as usize];
        if high == low || t < 0.0 {
            out.indicator = Rect::new(from.x + t * (from.w + gap) * 0.35, from.y, from.w, from.h);
        } else {
            out.indicator = lerp_rect(from, out.tabs[high as usize], t);
        }
        // The row scrolls to keep the indicator in the middle. Because the scroll
        // is derived from the indicator, it glides with it and needs no state.
        let mut shift = self.bounds.x;
        if out.overflow {
            shift -= (out.indicator.cx() - self.bounds.w * 0.5)
                .max(0.0)
                .min(total - self.bounds.w);
        }
        for tab in &mut out.tabs {
            tab.x += shift;
        }
        out.indicator.x += shift;
        out.row = Rect::new(shift, y, total, self.style.height);
        out
    }

    fn content_width(&self, paint: &Painter<'_>, item: &TabItem) -> f32 {
        let mut width = paint.label_width(&item.label, self.style.text_size);
        if self.style.glyph_width > 0.0 {
            width += self.style.glyph_width
                + (if item.label.is_empty() {
                    0.0
                } else {
                    self.style.glyph_gap
                });
        }
        if item.badge > 0 {
            width += BADGE_GAP + badge_width(paint, &self.style, item.badge);
        }
        width
    }

    fn next(&self, from: i32, direction: i32) -> i32 {
        let count = self.tabs.len() as i32;
        {
            let mut i = from + direction;
            while i >= 0 && i < count {
                if !self.tabs[i as usize].disabled {
                    return i;
                }
                i += direction;
            }
        }
        -1
    }

    fn x_of(&self, index: i32) -> f32 {
        let count = self.tabs.len().max(1) as f32;
        self.bounds.x + self.bounds.w * (index as f32 + 0.5) / count
    }
}

const BADGE_GAP: f32 = 10.0;
fn framed(style: SurfaceStyle) -> bool {
    style == SurfaceStyle::Hard || style == SurfaceStyle::Pixel || style == SurfaceStyle::Bevel
}

fn badge_text(count: i32) -> String {
    if count > 99 {
        String::from("99+")
    } else {
        format!("{}", count)
    }
}

fn badge_width(paint: &Painter<'_>, style: &TabBarStyle, count: i32) -> f32 {
    let height = style.badge_size + 10.0;
    (paint.label_width(&badge_text(count), style.badge_size) + 14.0).max(height)
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::new(
        lerp(a.x, b.x, t),
        lerp(a.y, b.y, t),
        lerp(a.w, b.w, t),
        lerp(a.h, b.h, t),
    )
}

/// The plate that marks the active tab, drawn the way the theme draws its
/// main action. Returns the colour text on it takes. A plate inside a well
/// (in_well) casts no shadow of its own: it would fall on the well's floor.
fn draw_plate(paint: &Painter<'_>, theme: &Theme, r: Rect, radius: f32, in_well: bool) -> Color {
    match theme.style {
        SurfaceStyle::Glow => {
            paint.surface(r, radius, theme.surface, theme.primary, 1.0, -1.0);
            theme.primary
        }
        SurfaceStyle::Neumorphic => {
            paint.surface(r, radius, theme.surface, theme.outline, 1.0, -1.0);
            theme.primary
        }
        SurfaceStyle::Bevel => {
            paint.surface(r, 0.0, theme.secondary, theme.outline, 1.0, -1.0);
            theme.on_secondary
        }
        SurfaceStyle::Hard | SurfaceStyle::Pixel | SurfaceStyle::Sketch => {
            if in_well {
                paint.fill(r, radius, theme.primary);
                paint.stroke(
                    r,
                    radius,
                    theme.border,
                    if theme.style == SurfaceStyle::Sketch {
                        theme.on_primary
                    } else {
                        theme.outline
                    },
                );
            } else {
                paint.surface(
                    r,
                    radius,
                    theme.primary,
                    if theme.style == SurfaceStyle::Sketch {
                        theme.on_primary
                    } else {
                        theme.outline
                    },
                    1.0,
                    theme.border,
                );
            }
            theme.on_primary
        }
        _ => {
            paint.surface(
                r,
                radius,
                theme.primary,
                theme.primary,
                1.0,
                if in_well { 0.0 } else { -1.0 },
            );
            theme.on_primary
        }
    }
}
