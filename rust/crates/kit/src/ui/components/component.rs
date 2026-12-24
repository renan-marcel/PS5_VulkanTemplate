// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: what every reusable component shares.
//!
//! A component is a small class that owns one piece of interface completely:
//! its values, its focus, its springs, its sounds and its drawing. A screen
//! places it, forwards input to it and reads what happened. Every component
//! follows the same five rules, so knowing one is knowing all of them:
//!
//!   1. `style` is a public struct of plain values. It starts from a ui::Theme
//!      (palette, surface construction, corners, type, motion, sound set) and
//!      adds the component's own knobs. Change any of it at any time.
//!   2. `set_bounds(rect)` says where it is, in virtual pixels.
//!   3. `handle(input, feedback)` takes one frame of input while the component
//!      has the focus and returns an Event. It plays its own cues.
//!   4. `update(dt)` advances its animation; call it every frame.
//!   5. `draw(canvas)` is const and draws it. It may run more than once a frame.
//!
//! Slots (std::function members) replace parts of the drawing with your own,
//! so a component is customised by data first and by code where data ends.
//! docs/COMPONENTS.md lists every component with its knobs and pictures.

use crate::audio::cues::{Cue, CueEvent, SoundSet};
use crate::core::input::InputFrame;
use crate::core::tween::{Bounce, clamp01};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::motion::{Pulse, breathe, pan_for_x, shake};
use crate::ui::theme::{Corner, Theme, themes};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;

/// What a component draws with. Make one where you draw:
///   ui::Canvas canvas{frame.scene, context.fonts, frame.glass_texture, clock};
pub struct Canvas<'a> {
    pub list: &'a DrawList,
    pub fonts: &'a Fonts,
    /// the frame's blurred copy; 0 when there is none
    pub glass: u32,
    /// free-running seconds, for idle motion
    pub time: f32,
}

/// What handle() reports. One event per frame is enough for a pad-driven UI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Event {
    #[default]
    None,
    /// the focus went to another item
    Moved,
    /// a value changed (a switch, a slider step, a tab)
    Changed,
    /// confirm was pressed on the focused item
    Activated,
    /// back was pressed
    Cancelled,
    /// the input could not be honoured (an edge, a disabled item)
    Refused,
}

impl Event {
    /// Every value, in order.
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Moved,
        Self::Changed,
        Self::Activated,
        Self::Cancelled,
        Self::Refused,
    ];
}

/// The cues a component plays. Assign another cue to restyle its voice, or
/// audio::Cue::count to silence one.
#[derive(Clone, Copy)]
pub struct Sounds {
    pub move_: Cue,
    pub activate: Cue,
    pub cancel: Cue,
    pub refuse: Cue,
    pub change: Cue,
    pub step: Cue,
    pub page: Cue,
    pub open: Cue,
    pub close: Cue,
    pub notify: Cue,
    /// SoundSet::count plays in the screen's own set; name one to force it.
    pub set: SoundSet,
    /// scales every cue
    pub gain: f32,
    /// scales every rumble; 0 turns them off
    pub rumble: f32,
    /// place cues in the stereo field by screen position
    pub pan: bool,
}

impl Sounds {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        move_: Cue::Focus,
        activate: Cue::Select,
        cancel: Cue::Back,
        refuse: Cue::Error,
        change: Cue::Toggle,
        step: Cue::Slider,
        page: Cue::Tab,
        open: Cue::ModalOpen,
        close: Cue::ModalClose,
        notify: Cue::Notify,
        set: SoundSet::Count,
        gain: 1.0,
        rumble: 1.0,
        pan: true,
    };
}

impl Default for Sounds {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The first built-in theme: what a component looks like before it is styled.
pub fn default_theme() -> &'static Theme {
    &themes()[0]
}

/// The part of a style every component has. Component styles derive from it.
#[derive(Clone, Copy)]
pub struct ComponentStyle {
    pub theme: Theme,
    pub sounds: Sounds,
    /// mirror the player's setting here
    pub reduced_motion: bool,
}

impl Default for ComponentStyle {
    fn default() -> Self {
        Self {
            theme: *default_theme(),
            sounds: Sounds::default(),
            reduced_motion: false,
        }
    }
}

impl ComponentStyle {
    /// How fast and how bouncy things move, from the theme.
    pub fn omega(&self) -> f32 {
        if self.reduced_motion {
            60.0
        } else {
            self.theme.omega
        }
    }

    pub fn damping(&self) -> f32 {
        if self.reduced_motion {
            1.0
        } else {
            self.theme.damping
        }
    }
}

/// Plays a cue the way the style asks. x is where on screen it happened
/// (virtual pixels; negative for "nowhere in particular").
pub fn play_cue(
    feedback: &mut Feedback,
    style: &ComponentStyle,
    cue: Cue,
    x: f32,
    pitch: f32,
    gain: f32,
) {
    if cue == Cue::Count {
        return;
    }
    let event = CueEvent {
        cue,
        pitch,
        pan: if style.sounds.pan && x >= 0.0 {
            pan_for_x(x)
        } else {
            0.0
        },
        gain: gain * style.sounds.gain,
        set: style.sounds.set,
    };
    feedback.cues.push(event);
}

/// A soft refusal: a quiet error cue, a short rumble and a shake pulse. Silent
/// when the input is an auto-repeat, so holding a direction against an edge
/// does not machine-gun the sound. Returns Event::refused for convenience.
pub fn refuse(
    feedback: &mut Feedback,
    style: &ComponentStyle,
    input: &InputFrame,
    pulse: &mut Pulse,
    x: f32,
) -> Event {
    if input.nav_repeat {
        return Event::Refused;
    }
    play_cue(feedback, style, style.sounds.refuse, x, 1.0, 0.6);
    if style.sounds.rumble > 0.0 {
        feedback.rumble(0.25 * style.sounds.rumble, 0.05);
    }
    if !style.reduced_motion {
        pulse.trigger(1.0);
    }
    Event::Refused
}

/// Text cut to fit a width, ending in "..." when something was removed. The
/// label and body faces differ per theme, hence the two.
pub fn fit_label(paint: &Painter<'_>, text: &str, size: f32, width: f32) -> String {
    fit(text, width, &|s: &str| -> f32 {
        paint.label_width(s, size)
    })
}

pub fn fit_body(paint: &Painter<'_>, text: &str, size: f32, width: f32) -> String {
    fit(text, width, &|s: &str| -> f32 { paint.body_width(s, size) })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum HighlightKind {
    /// the theme's own focus indicator around the item
    #[default]
    Ring,
    /// a plate in the primary colour; text on it turns on_primary
    Fill,
    /// a translucent plate in the focus colour
    Tint,
    /// a faint plate with a solid bar on its leading edge
    Bar,
    /// a line under the item
    Underline,
    /// light around the item and a hairline
    Glow,
    None,
}

impl HighlightKind {
    /// Every value, in order.
    pub const ALL: [Self; 7] = [
        Self::Ring,
        Self::Fill,
        Self::Tint,
        Self::Bar,
        Self::Underline,
        Self::Glow,
        Self::None,
    ];
}

#[derive(Clone, Copy)]
pub struct HighlightStyle {
    pub kind: HighlightKind,
    /// alpha 0: the theme's own colour
    pub color: Color,
    /// negative: the theme's control radius
    pub radius: f32,
    /// bar and underline
    pub thickness: f32,
    /// extends past the item on every side
    pub grow: f32,
    /// a slow pulse while idle
    pub breathe: bool,
}

impl HighlightStyle {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        kind: HighlightKind::Tint,
        color: Color::new(0.0, 0.0, 0.0, 0.0),
        radius: -1.0,
        thickness: 5.0,
        grow: 0.0,
        breathe: true,
    };
}

impl Default for HighlightStyle {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// One highlight that glides between items instead of jumping. snap() it when
/// the component appears, set target() every frame, then update() and draw().
#[derive(Clone, Copy, Default)]
pub struct Highlight {
    x: Bounce,
    y: Bounce,
    w: Bounce,
    h: Bounce,
    refusal: Pulse,
}

impl Highlight {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        x: Bounce::DEFAULT,
        y: Bounce::DEFAULT,
        w: Bounce::DEFAULT,
        h: Bounce::DEFAULT,
        refusal: Pulse::DEFAULT,
    };

    pub fn snap(&mut self, r: Rect) {
        self.x.snap(r.x);
        self.y.snap(r.y);
        self.w.snap(r.w);
        self.h.snap(r.h);
    }

    pub fn target(&mut self, r: Rect) {
        self.x.target = r.x;
        self.y.target = r.y;
        self.w.target = r.w;
        self.h.target = r.h;
    }

    pub fn update(&mut self, dt: f32, style: &ComponentStyle) {
        // A highlight must feel immediate whatever the theme's pace, and a hard
        // bounce on a focus ring reads as a glitch: both are clamped.
        let omega = style.omega().max(18.0);
        let damping = style.damping().max(0.78);
        self.x.update(dt, omega, damping);
        self.y.update(dt, omega, damping);
        self.w.update(dt, omega, damping);
        self.h.update(dt, omega, damping);
        self.refusal.update(dt, 9.0);
    }

    /// Shake it: the item it sits on refused an input.
    pub fn refusal(&mut self) -> &mut Pulse {
        &mut self.refusal
    }

    /// Where it is now, shake included.
    pub fn rect(&self, time: f32) -> Rect {
        Rect::new(
            self.x.value + shake(self.refusal.value, time, 10.0, 9.0),
            self.y.value,
            self.w.value,
            self.h.value,
        )
    }

    /// amount fades it (a list that lost the focus keeps a faint highlight).
    pub fn draw(
        &self,
        canvas: &Canvas<'_>,
        style: &ComponentStyle,
        look: HighlightStyle,
        amount: f32,
    ) {
        if look.kind == HighlightKind::None || amount <= 0.001 {
            return;
        }
        let theme = &style.theme;
        let r = self.rect(canvas.time).inset(-look.grow);
        let paint = Painter::new(canvas.list, canvas.fonts, theme, canvas.glass);
        let radius = if look.radius >= 0.0 {
            look.radius.min(r.w.min(r.h) * 0.5)
        } else {
            paint.control_radius(r)
        };
        let idle = if look.breathe && !style.reduced_motion {
            0.82 + 0.18 * breathe(canvas.time, 2.4)
        } else {
            1.0
        };
        let focus = if look.color.a > 0.0 {
            look.color
        } else {
            theme.focus
        };
        match look.kind {
            HighlightKind::Ring => {
                paint.focus_ring(r, radius, amount);
            }
            HighlightKind::Fill => {
                let plate = if look.color.a > 0.0 {
                    look.color
                } else {
                    theme.primary
                };
                canvas.list.push_opacity(amount);
                paint.surface(r, radius, plate, theme.outline, 1.0, -1.0);
                canvas.list.pop_opacity();
            }
            HighlightKind::Tint => {
                paint.fill(r, radius, focus.with_alpha(0.2 * amount * idle));
                paint.stroke(
                    r,
                    radius,
                    theme.border.max(1.5),
                    focus.with_alpha(0.75 * amount),
                );
            }
            HighlightKind::Bar => {
                paint.fill(r, radius, focus.with_alpha(0.12 * amount));
                paint.fill(
                    Rect::new(r.x, r.y + 8.0, look.thickness, r.h - 16.0),
                    if theme.corner == Corner::Round {
                        look.thickness * 0.5
                    } else {
                        0.0
                    },
                    focus.with_alpha(amount),
                );
            }
            HighlightKind::Underline => {
                paint.fill(
                    Rect::new(r.x, r.y + r.h - look.thickness, r.w, look.thickness),
                    if theme.corner == Corner::Round {
                        look.thickness * 0.5
                    } else {
                        0.0
                    },
                    focus.with_alpha(amount),
                );
            }
            HighlightKind::Glow => {
                canvas
                    .list
                    .glow(r, radius, 26.0, focus.with_alpha(0.5 * amount * idle));
                paint.fill(
                    r,
                    radius,
                    mix(theme.surface, focus, 0.14).with_alpha(amount),
                );
                paint.stroke(r, radius, 2.0, focus.with_alpha(amount));
            }
            HighlightKind::None => {}
        }
    }

    /// How much of `item` the highlight covers, 0..1: an item's own focus
    /// amount, without a spring per item.
    pub fn coverage(&self, item: Rect) -> f32 {
        let dx = (self.x.value - item.x).abs() / item.w.max(1.0);
        let dy = (self.y.value - item.y).abs() / item.h.max(1.0);
        clamp01(1.0 - dx.max(dy))
    }

    /// The text colour for an item `focus` (0..1) under this highlight.
    pub fn text_color(style: &ComponentStyle, look: HighlightStyle, focus: f32) -> Color {
        Self::text_color_resting(style, look, focus, style.theme.text)
    }

    /// The same for text whose resting colour is not theme.text (text drawn
    /// straight on the page, for instance).
    pub fn text_color_resting(
        style: &ComponentStyle,
        look: HighlightStyle,
        focus: f32,
        resting: Color,
    ) -> Color {
        if look.kind != HighlightKind::Fill {
            return resting;
        }
        let plate = if look.color.a > 0.0 {
            look.color
        } else {
            style.theme.primary
        };
        let on = if look.color.a > 0.0 {
            Painter::on(plate)
        } else {
            style.theme.on_primary
        };
        mix(resting, on, clamp01(focus))
    }
}

/// Removes whole UTF-8 characters from the end until the text and "..." fit.
fn fit(text: &str, width: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= width {
        return text.to_string();
    }
    let mut cut = text.to_string();
    while !cut.is_empty() {
        cut.pop();
        while cut.ends_with(' ') {
            cut.pop();
        }
        if measure(&format!("{}...", cut)) <= width {
            break;
        }
    }
    format!("{}...", cut)
}
