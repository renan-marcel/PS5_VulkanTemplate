// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: RadialMenu, a ring of wedges chosen by pointing the stick.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{
    Bounce, Spring, Timer, back_out, clamp01, cubic_in, cubic_out, lerp, quint_out, smoothstep,
    stagger,
};
use crate::gfx::draw_list::{Color, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::components::overlay::{draw_overlay_panel, opaque_over, wrap_body};
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, breathe, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::{PI, TAU};

#[derive(Clone)]
pub struct RadialItem {
    pub label: String,
    /// one or two lines in the hub
    pub description: String,
    /// a short note under it ("3 left", "Hold")
    pub value: String,
    /// the pointed wedge's colour; alpha 0: the theme's primary
    pub accent: Color,
    /// can be pointed at, but refuses confirm
    pub disabled: bool,
    /// yours
    pub tag: i32,
}

impl Default for RadialItem {
    fn default() -> Self {
        Self {
            label: String::new(),
            description: String::new(),
            value: String::new(),
            accent: Color::new(0.0, 0.0, 0.0, 0.0),
            disabled: false,
            tag: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum RadialMode {
    /// opens and stays until confirm or back
    #[default]
    Menu,
    /// a "weapon wheel": up while a button is held, releasing it activates
    Quick,
}

impl RadialMode {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Menu, Self::Quick];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum RadialLabels {
    /// beyond the wedge, growing away from the wheel
    #[default]
    Outside,
    /// in the wedge, under its icon
    Inside,
    /// icons only; the hub names the pointed wedge
    None,
}

impl RadialLabels {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Outside, Self::Inside, Self::None];
}

#[derive(Clone, Copy)]
pub struct RadialStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// outer edge of a resting wedge
    pub radius: f32,
    /// of the ring
    pub thickness: f32,
    /// pixels between two wedges, at the middle of the ring
    pub gap: f32,
    /// centre of the first wedge: radians, clockwise from 12 o'clock
    pub start_angle: f32,
    /// how far the pointed wedge springs out
    pub push: f32,
    /// the centre plate; 0 for none
    pub hub_radius: f32,
    /// side of the square the `icon` slot draws in
    pub icon_size: f32,
    pub labels: RadialLabels,
    pub label_size: f32,
    /// outside labels: distance beyond the ring
    pub label_gap: f32,
    /// the hub's title
    pub title_size: f32,
    /// ... and its lines
    pub description_size: f32,
    /// The veil over everything inside the bounds, 0..1. Its colour is the
    /// theme's page colour unless scrim_color has an alpha: a light page gets a
    /// light veil, so labels and the screen's own hints keep the contrast the
    /// theme was designed with. Over a game world, set a dark scrim_color.
    pub scrim: f32,
    pub scrim_color: Color,
    /// glass themes: blur the screen behind the veil and the hub
    pub frosted: bool,
    /// a bracket in the focus colour that glides round the ring
    pub rim: bool,
    /// an arrow in the channel that follows the stick exactly
    pub needle: bool,
    /// 0..1: coloured light around the pointed wedge; negative: by theme
    pub light: f32,
    pub mode: RadialMode,
    /// menu mode: confirm closes the wheel
    pub close_on_activate: bool,
    /// deflection at which the stick starts to aim ...
    pub stick_engage: f32,
    /// ... and below which it lets go
    pub stick_release: f32,
    /// radians past a boundary before the focus leaves a wedge
    pub hysteresis: f32,
    /// seconds between wedges fanning out; 0 for none
    pub entrance_step: f32,
    pub pitch_by_position: bool,
}

impl Default for RadialStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            radius: 300.0,
            thickness: 110.0,
            gap: 8.0,
            start_angle: 0.0,
            push: 16.0,
            hub_radius: 150.0,
            icon_size: 46.0,
            labels: RadialLabels::Outside,
            label_size: 23.0,
            label_gap: 50.0,
            title_size: 30.0,
            description_size: 20.0,
            scrim: 0.9,
            scrim_color: Color::new(0.0, 0.0, 0.0, 0.0),
            frosted: true,
            rim: true,
            needle: true,
            light: -1.0,
            mode: RadialMode::Menu,
            close_on_activate: true,
            stick_engage: 0.35,
            stick_release: 0.22,
            hysteresis: 0.1,
            entrance_step: 0.028,
            pitch_by_position: true,
        }
    }
}

/// A ring of 2 to 12 wedges around a hub. The left stick's angle picks the
/// wedge (with hysteresis, so a thumb resting on a boundary never flickers);
/// the D-pad steps round the same ring. The pointed wedge grows and lights and
/// the hub describes it. It is an overlay: draw it last, in the overlay list.
///
///   ui::RadialMenu wheel;
///   wheel.style.theme = theme;
///   wheel.set_items({{"Map", "The charted valley"}, {"Camera"}, {"Rope"}, {"Flare"}});
///   wheel.set_bounds({0, 0, 1920, 1080});          // what the scrim covers
///   ...
///   if (input.is_pressed(Action::north)) wheel.open(feedback);
///   if (wheel.is_open() && wheel.handle(input, feedback) == ui::Event::activated)
///       use(wheel.items()[wheel.choice()].tag);
///   wheel.update(dt);
///   wheel.draw(canvas);                             // draws nothing when closed
///
/// Quick mode: open it when the button goes down, then every frame
///   wheel.set_held(input.is_held(Action::north));
/// before handle(); releasing the button activates the pointed wedge.
#[derive(Clone)]
pub struct RadialMenu {
    pub style: RadialStyle,
    /// draws a wedge's symbol
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &RadialItem, i32, f32, Color)>>,
    /// replaces the title, description and value in the hub
    pub hub: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &RadialItem, i32, f32)>>,
    items: Vec<RadialItem>,
    /// how far each wedge is pushed out, 0..1
    lifts: Vec<Bounce>,
    bounds: Rect,
    focus: i32,
    choice: i32,
    open: bool,
    held: bool,
    /// the stick is past the threshold and aims
    engaged: bool,
    stick_angle: f32,
    /// seconds since open(): drives the fan
    age: f32,
    /// 0 closed .. 1 open: the wheel's scale
    pop: Bounce,
    /// its opacity
    fade: Spring,
    /// angle: the stick's direction, or the pointed wedge
    needle: Spring,
    /// angle of the gliding bracket
    rim: Spring,
    /// the item the hub describes ...
    hub_shown: i32,
    /// ... and the one it is fading out
    hub_previous: i32,
    own_hub: Timer,
    flash: Pulse,
    refusal: Pulse,
}

impl Default for RadialMenu {
    fn default() -> Self {
        Self {
            style: RadialStyle::default(),
            icon: None,
            hub: None,
            items: Vec::new(),
            lifts: Vec::new(),
            bounds: Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
            focus: 0,
            choice: -1,
            open: false,
            held: false,
            engaged: false,
            stick_angle: 0.0,
            age: 10.0,
            pop: Bounce::default(),
            fade: Spring::default(),
            needle: Spring::default(),
            rim: Spring::default(),
            hub_shown: 0,
            hub_previous: 0,
            own_hub: Timer::default(),
            flash: Pulse::default(),
            refusal: Pulse::default(),
        }
    }
}

impl RadialMenu {
    pub fn set_items(&mut self, items: Vec<RadialItem>) {
        self.items = items;
        self.lifts = vec![Bounce::default(); self.items.len()];
        self.focus = self.focus.max(0).min((self.items.len() as i32 - 1).max(0));
        self.choice = -1;
        if !self.items.is_empty() {
            self.lifts[self.focus as usize].snap(if self.open { 1.0 } else { 0.0 });
        }
        self.hub_previous = self.focus;
        self.hub_shown = self.focus;
        self.own_hub.running = false;
        self.needle.snap(self.wedge_angle(self.focus));
        self.rim.snap(self.wedge_angle(self.focus));
    }

    pub fn items(&self) -> &[RadialItem] {
        &self.items
    }

    pub fn item(&mut self, index: i32) -> &mut RadialItem {
        &mut self.items[index as usize]
    }

    /// The area the scrim covers; the wheel sits in its centre.
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Opens with the open cue and replays the fan. The focus stays where it
    /// was, so a wheel reopens on the last choice.
    pub fn open(&mut self, feedback: &mut Feedback) {
        self.open = true;
        self.held = true;
        self.engaged = false;
        self.age = 0.0;
        self.choice = -1;
        self.hub_previous = self.focus;
        self.hub_shown = self.focus;
        self.own_hub.running = false;
        self.needle.snap(self.wedge_angle(self.focus));
        self.rim.snap(self.wedge_angle(self.focus));
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.open,
            self.bounds.cx(),
            1.0,
            1.0,
        );
    }

    /// Closes with the close cue. handle() calls it on back.
    pub fn close(&mut self, feedback: &mut Feedback) {
        if !self.open {
            return;
        }
        self.dismiss();
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.close,
            self.bounds.cx(),
            1.0,
            1.0,
        );
    }

    /// Closes without a sound.
    pub fn dismiss(&mut self) {
        self.open = false;
        self.engaged = false;
    }

    /// Open: it takes input. Visible: it is still drawn (it fades out closed).
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn visible(&self) -> bool {
        self.open || self.fade.value > 0.01
    }

    /// Quick mode: whether the button that shows the wheel is still down.
    pub fn set_held(&mut self, held: bool) {
        self.held = held;
    }

    pub fn focus(&self) -> i32 {
        self.focus
    }

    /// Points at a wedge without sound.
    pub fn set_focus(&mut self, index: i32) {
        if self.items.is_empty() {
            return;
        }
        self.focus = index.max(0).min(self.items.len() as i32 - 1);
    }

    /// The wedge of the last Event::activated, or -1.
    pub fn choice(&self) -> i32 {
        self.choice
    }

    /// Where a wedge's middle is on screen (for an effect that leaves from it).
    pub fn wedge_center(&self, index: i32, x: &mut f32, y: &mut f32) {
        let angle = self.wedge_angle(index);
        let middle = self.style.radius - self.style.thickness.min(self.style.radius) * 0.5;
        *x = self.bounds.cx() + angle.sin() * middle;
        *y = self.bounds.cy() - angle.cos() * middle;
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        if !self.open || self.items.is_empty() {
            return Event::None;
        }
        let count = self.items.len() as i32;
        let mut event = Event::None;
        // The stick aims. Its deflection has two thresholds, so a thumb hovering
        // at the edge of the dead zone does not make the wheel twitch.
        let length = (input.stick_x * input.stick_x + input.stick_y * input.stick_y)
            .sqrt()
            .min(1.0);
        self.engaged = !input.focus_lost
            && length
                > (if self.engaged {
                    self.style.stick_release
                } else {
                    self.style.stick_engage
                });
        if self.engaged {
            self.stick_angle = input.stick_x.atan2(-input.stick_y);
            let sector = self.pick(self.stick_angle);
            if sector != self.focus {
                self.point(sector, feedback);
                event = Event::Moved;
            }
        } else if input.nav != Direction::None && !input.nav_from_stick {
            // The D-pad turns the dial: right and left go one detent and wrap,
            // because a ring has no end; up and down head for the top and the
            // bottom wedge by the shorter side and refuse softly once there.
            let mut direction: i32 = 0;
            if input.nav == Direction::Right {
                direction = 1;
            } else if input.nav == Direction::Left {
                direction = -1;
            } else {
                let goal = self.nearest(if input.nav == Direction::Up { 0.0 } else { PI });
                let clockwise = ((goal - self.focus) % count + count) % count;
                if clockwise != 0 {
                    direction = if clockwise <= count / 2 { 1 } else { -1 };
                }
            }
            if direction == 0 || count < 2 {
                let mut x: f32 = 0.0;
                let mut y: f32 = 0.0;
                self.wedge_center(self.focus, &mut x, &mut y);
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.point((self.focus + direction + count) % count, feedback);
            event = Event::Moved;
        }
        if self.style.mode == RadialMode::Quick && !self.held {
            // The button came up: whatever is pointed at is the answer. A wedge
            // that cannot be used still lets the wheel go.
            let released = self.activate(input, feedback, true);
            self.dismiss();
            return released;
        }
        if input.is_pressed(Action::Confirm) {
            return self.activate(
                input,
                feedback,
                self.style.close_on_activate || self.style.mode == RadialMode::Quick,
            );
        }
        if input.is_pressed(Action::Back) {
            self.dismiss();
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
        event
    }

    pub fn update(&mut self, dt: f32) {
        let still = self.style.base.reduced_motion;
        self.age += dt;
        self.pop.target = if self.open { 1.0 } else { 0.0 };
        // The wheel should land, not wobble: the theme's bounce is kept mild.
        self.pop.update(
            dt,
            self.style.base.omega().max(12.0),
            self.style.base.damping().max(0.7),
        );
        self.fade.target = if self.open { 1.0 } else { 0.0 };
        self.fade.update(dt, if still { 40.0 } else { 18.0 });
        {
            let mut i: usize = 0;
            while i < self.lifts.len() {
                self.lifts[i].target = if self.open && i as i32 == self.focus {
                    1.0
                } else {
                    0.0
                };
                self.lifts[i].update(
                    dt,
                    22.0,
                    if still {
                        1.0
                    } else {
                        self.style.base.damping().clamp(0.55, 1.0)
                    },
                );
                i += 1;
            }
        }
        if !self.items.is_empty() {
            // The needle is the stick: while it is deflected the needle shows its
            // exact direction, otherwise it rests on the pointed wedge.
            let focus_angle = self.wedge_angle(self.focus);
            chase(
                &mut self.needle,
                if self.engaged {
                    self.stick_angle
                } else {
                    focus_angle
                },
                dt,
                if self.engaged { 30.0 } else { 18.0 },
            );
            chase(
                &mut self.rim,
                focus_angle,
                dt,
                self.style.base.omega().max(18.0),
            );
        }
        if self.focus != self.hub_shown {
            self.hub_previous = self.hub_shown;
            self.hub_shown = self.focus;
            self.own_hub.start(if still { 0.12 } else { 0.26 });
        }
        self.own_hub.update(dt);
        self.flash.update(dt, 7.0);
        self.refusal.update(dt, 9.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        if !self.visible() || self.items.is_empty() {
            return;
        }
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let still = self.style.base.reduced_motion;
        let fade = clamp01(self.fade.value);
        let cx = self.bounds.cx();
        let cy = self.bounds.cy();
        let count = self.items.len() as i32;
        // The veil. In a glass theme the screen behind is blurred as well, and a
        // blurred screen needs less veil to stop competing with the wheel.
        let blurred = self.style.frosted && canvas.glass != 0;
        let own_colour = self.style.scrim_color.a > 0.0;
        let veil = solid(if own_colour {
            self.style.scrim_color
        } else {
            theme.page
        });
        let veiled = clamp01(self.style.scrim * (if blurred { 0.72 } else { 1.0 }));
        if blurred {
            list.glass(
                canvas.glass,
                self.bounds,
                0.0,
                Color::new(1.0, 1.0, 1.0, fade),
            );
        }
        if veiled > 0.0 {
            list.rounded_rect(self.bounds, 0.0, veil.with_alpha(veiled * fade));
        }
        // Labels outside the ring have no panel under them. On a veil in the page
        // colour they are page text; on any other they take whichever of black
        // and white reads there.
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let on_scrim = if own_colour && veiled > 0.01 {
            Painter::on(mix(solid(theme.page), veil, veiled))
        } else {
            paint.page_text()
        };
        let scale = if still {
            1.0
        } else {
            lerp(0.86, 1.0, self.pop.value)
        };
        list.push_opacity(clamp01(fade * 1.5));
        list.push_transform(scale, cx, cy, 0.0, 0.0);
        let thick = self.style.thickness.min(self.style.radius);
        if !own_depth(theme.style) {
            // One soft shadow under the whole ring lifts it off the veil.
            let r = self.style.radius;
            let shade = if theme.shadow.a > 0.05 {
                solid(theme.shadow)
            } else {
                Color::new(0.0, 0.0, 0.0, 1.0)
            };
            list.shadow(
                Rect::new(cx - r, cy - r + 14.0, r * 2.0, r * 2.0),
                r,
                70.0,
                shade.with_alpha(if theme.dark { 0.42 } else { 0.2 }),
            );
        }
        if theme.style == SurfaceStyle::Neumorphic {
            // The ring is raised from the page the way the theme raises a card:
            // lit from the top-left, shaded bottom-right. What shows between the
            // wedges and round the hub is the shade: a groove.
            let r = self.style.radius;
            let o = theme.shadow_offset;
            list.shadow(
                Rect::new(cx - r - o, cy - r - o, r * 2.0, r * 2.0),
                r,
                theme.shadow_blur,
                theme.light,
            );
            list.shadow(
                Rect::new(cx - r + o, cy - r + o, r * 2.0, r * 2.0),
                r,
                theme.shadow_blur,
                theme.shadow,
            );
        }
        if theme.style == SurfaceStyle::Hard {
            // Every wedge sits up-left of a solid shadow, like the theme's buttons.
            let step = self.step_angle();
            let middle = (self.style.radius - thick * 0.5).max(1.0);
            let gap = (self.style.gap / middle).min(step * 0.5);
            for i in 0..count {
                let lift = if still {
                    0.0
                } else {
                    self.lifts[i as usize].value
                };
                list.arc(
                    cx + theme.shadow_offset,
                    cy + theme.shadow_offset,
                    self.style.radius + self.style.push * lift,
                    thick,
                    self.wedge_angle(i) - step * 0.5 + gap * 0.5,
                    step - gap,
                    theme.shadow,
                    false,
                );
            }
        }
        for i in 0..count {
            if i != self.focus {
                self.draw_wedge(canvas, i, on_scrim);
            }
        }
        self.draw_wedge(canvas, self.focus, on_scrim); // last: its light lies over its neighbours
        let arrive = cubic_out(self.age / 0.3);
        if self.style.rim {
            // The focus highlight is its own object: a bracket that glides round
            // the rim from wedge to wedge, ahead of the wedges' own springs.
            let sweep = self.step_angle() * 0.62;
            list.arc(
                cx,
                cy,
                self.style.radius + self.style.push + RIM_REACH,
                4.0,
                self.rim.value - sweep * 0.5,
                sweep,
                solid(theme.focus).with_alpha(theme.focus.a.max(0.9) * arrive),
                true,
            );
        }
        if self.style.needle {
            // An arrowhead in the channel between the hub and the ring.
            let at = self.style.radius - thick - 20.0;
            let hub = if square_language(theme) {
                self.style.hub_radius * 0.74 * 1.42
            } else {
                self.style.hub_radius
            };
            if at - 9.0 > hub || self.style.hub_radius <= 0.0 {
                let x = cx + self.needle.value.sin() * at;
                let y = cy - self.needle.value.cos() * at;
                list.triangle(
                    Rect::new(x - 10.0, y - 9.0, 20.0, 18.0),
                    on_scrim.with_alpha(0.9 * arrive),
                    0.0,
                    self.needle.value,
                );
            }
        }
        self.draw_hub(canvas);
        list.pop_transform();
        list.pop_opacity();
    }

    fn step_angle(&self) -> f32 {
        TAU / self.items.len().max(1) as f32
    }

    fn wedge_angle(&self, index: i32) -> f32 {
        self.style.start_angle + index as f32 * self.step_angle()
    }

    fn pick(&self, angle: f32) -> i32 {
        if wrap_angle(angle - self.wedge_angle(self.focus)).abs()
            <= self.step_angle() * 0.5 + self.style.hysteresis
        {
            return self.focus;
        }
        self.nearest(angle)
    }

    fn nearest(&self, angle: f32) -> i32 {
        let count = self.items.len() as i32;
        if count == 0 {
            return 0;
        }
        let index =
            (wrap_angle(angle - self.style.start_angle) / self.step_angle()).round() as i64 as i32;
        (index % count + count) % count
    }

    fn point(&mut self, index: i32, feedback: &mut Feedback) {
        self.focus = index;
        let mut x: f32 = 0.0;
        let mut y: f32 = 0.0;
        self.wedge_center(index, &mut x, &mut y);
        // One detent of the dial: each wedge has its own note and its own place
        // between the speakers.
        let along = if self.items.len() > 1 {
            index as f32 / (self.items.len() - 1) as f32
        } else {
            0.0
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.move_,
            x,
            if self.style.pitch_by_position {
                lerp(0.92, 1.12, along)
            } else {
                1.0
            },
            1.0,
        );
    }

    fn activate(&mut self, input: &InputFrame, feedback: &mut Feedback, closes: bool) -> Event {
        let mut x: f32 = 0.0;
        let mut y: f32 = 0.0;
        self.wedge_center(self.focus, &mut x, &mut y);
        if self.items[self.focus as usize].disabled {
            return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
        }
        self.choice = self.focus;
        self.flash.trigger(1.0);
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.activate,
            x,
            1.0,
            1.0,
        );
        if self.style.base.sounds.rumble > 0.0 {
            feedback.rumble(0.3 * self.style.base.sounds.rumble, 0.05);
        }
        if closes {
            self.dismiss();
        }
        Event::Activated
    }

    fn draw_wedge(&self, canvas: &Canvas<'_>, index: i32, on_scrim: Color) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let item = &self.items[index as usize];
        let still = self.style.base.reduced_motion;
        let cx = self.bounds.cx();
        let cy = self.bounds.cy();
        // ---- where it is ----
        let raw = if still {
            clamp01(self.age / 0.2)
        } else if self.style.entrance_step > 0.0 {
            clamp01((self.age - index as f32 * self.style.entrance_step) / FAN_TIME)
        } else {
            1.0
        };
        let arrive = cubic_out(raw);
        if arrive <= 0.01 {
            return;
        }
        let pop = if still { 1.0 } else { back_out(raw) };
        let lift = self.lifts[index as usize].value;
        let lit = clamp01(lift);
        let mut angle = self.wedge_angle(index);
        if index == self.focus {
            angle += shake(self.refusal.value, canvas.time, 0.05, 9.0);
        } // a refusal rattles it
        let thick = self.style.thickness.min(self.style.radius);
        let outer = self.style.radius + (if still { 0.0 } else { self.style.push * lift })
            - FAN * (1.0 - pop);
        let inner = outer - thick;
        let middle = outer - thick * 0.5;
        let step = self.step_angle();
        let gap = (self.style.gap / middle.max(1.0)).min(step * 0.5);
        let start = angle - step * 0.5 + gap * 0.5;
        let sweep = step - gap;
        // ---- what it is made of ----
        let glows = theme.style == SurfaceStyle::Glow;
        let glass = theme.style == SurfaceStyle::Glass;
        let tone = solid(if item.accent.a > 0.0 {
            item.accent
        } else {
            theme.primary
        });
        // A glass wedge stays translucent over the veil; every other language
        // gets its panel colour made opaque, so the page never shows through.
        let rest = if glass {
            theme.surface
        } else {
            opaque_over(theme.page, theme.surface)
        };
        // Lit consoles carry the colour on the edge, not in the fill.
        let lit_fill = if glows {
            mix(solid(rest), tone, 0.24)
        } else {
            tone
        };
        let mut fill = mix(rest, lit_fill, lit);
        if index == self.focus {
            fill = mix(fill, Color::new(1.0, 1.0, 1.0, 1.0), 0.6 * self.flash.value);
        }
        let lit_ink = if glows {
            tone
        } else if item.accent.a > 0.0 {
            Painter::on(tone)
        } else {
            solid(theme.on_primary)
        };
        let mut ink = mix(theme.text, lit_ink, lit);
        // Dimmed, but still readable on the plate of a pointed wedge.
        if item.disabled {
            ink = ink.with_alpha(lerp(0.42, 0.66, lit));
        }
        list.push_opacity(arrive);
        let light = if self.style.light >= 0.0 {
            self.style.light
        } else if glows {
            1.0
        } else if theme.dark {
            0.55
        } else {
            0.0
        };
        if lit > 0.02 && light > 0.0 {
            // Light spilling from the pointed wedge: wider, fainter copies of
            // its own shape.
            let breath = if still {
                0.85
            } else {
                0.75 + 0.25 * breathe(canvas.time, 2.4)
            };
            const SPREAD: [f32; 3] = [6.0, 14.0, 24.0];
            const STRENGTH: [f32; 3] = [0.2, 0.11, 0.05];
            for g in 0_i32..3 {
                let wider = SPREAD[g as usize] / middle.max(1.0);
                list.arc(
                    cx,
                    cy,
                    outer + SPREAD[g as usize],
                    thick + 2.0 * SPREAD[g as usize],
                    start - wider,
                    sweep + 2.0 * wider,
                    tone.with_alpha(STRENGTH[g as usize] * lit * breath * light),
                    false,
                );
            }
        }
        list.arc(cx, cy, outer, thick, start, sweep, fill, false);
        // The theme's stroke, drawn as the wedge's four edges.
        let mut line = theme.border;
        if theme.style == SurfaceStyle::Outline || glows || glass {
            line = line.max(1.5);
        }
        let mut edge_out = theme.outline;
        let mut edge_in = theme.outline;
        if glows {
            let value = mix(theme.outline, tone, lit);
            edge_in = value;
            edge_out = value;
        } else if glass {
            edge_in = theme.light;
            edge_out = theme.light;
        } else if theme.style == SurfaceStyle::Bevel {
            edge_out = theme.light;
            edge_in = theme.shadow;
        }
        if line > 0.0 && (edge_out.a > 0.0 || edge_in.a > 0.0) {
            list.arc(cx, cy, outer, line, start, sweep, edge_out, false);
            list.arc(cx, cy, inner + line, line, start, sweep, edge_in, false);
            // The straight sides: each is moved half its width into the wedge,
            // so two neighbours keep the whole gap between them.
            let half = line * 0.5;
            for side in 0_i32..2 {
                let a = if side == 0 { start } else { start + sweep };
                let way = if side == 0 { half } else { -half };
                let sx = a.sin();
                let sy = -a.cos();
                let ox = a.cos() * way;
                let oy = a.sin() * way;
                list.line(
                    cx + sx * (inner + half) + ox,
                    cy + sy * (inner + half) + oy,
                    cx + sx * (outer - half) + ox,
                    cy + sy * (outer - half) + oy,
                    line,
                    if side == 0 { edge_out } else { edge_in },
                );
            }
        }
        // ---- what it holds ----
        let mx = cx + angle.sin() * middle;
        let my = cy - angle.cos() * middle;
        let size = self.style.icon_size * (if still { 1.0 } else { 1.0 + 0.1 * lift });
        let inside = self.style.labels == RadialLabels::Inside;
        if inside {
            // Icon over label, the pair centred on the wedge's middle. The label
            // is cut to the chord it has at that radius.
            let chord = 2.0 * middle * (sweep * 0.5).sin() - 20.0;
            let text = fit_label(&paint, &item.label, self.style.label_size, chord.max(40.0));
            if self.icon.is_some() {
                let block = size + 6.0 + self.style.label_size;
                let top = my - block * 0.5;
                (self.icon.as_ref().unwrap())(
                    canvas,
                    Rect::new(mx - size * 0.5, top, size, size),
                    item,
                    index,
                    lit,
                    ink,
                );
                paint.label(
                    &text,
                    mx,
                    top + size + 6.0 + self.style.label_size * 0.82,
                    self.style.label_size,
                    ink,
                    Align::Center,
                );
            } else {
                paint.label(
                    &text,
                    mx,
                    my + self.style.label_size * 0.35,
                    self.style.label_size,
                    ink,
                    Align::Center,
                );
            }
        } else if self.icon.is_some() {
            (self.icon.as_ref().unwrap())(
                canvas,
                Rect::new(mx - size * 0.5, my - size * 0.5, size, size),
                item,
                index,
                lit,
                ink,
            );
        } else {
            list.circle(mx, my, 6.0 + 2.0 * lit, ink);
        }
        if self.style.labels == RadialLabels::Outside {
            // The label continues the wedge's direction and is anchored on the
            // side facing the wheel, so no label ever grows into it. It keeps
            // its place while the wedge springs: text that moves is hard to read.
            let reach = self.style.radius + self.style.label_gap;
            let base = self.wedge_angle(index);
            let side = base.sin();
            let up = base.cos();
            let x = cx + side * reach;
            let y = cy - up * reach;
            let align = if side > 0.3 {
                Align::Left
            } else if side < -0.3 {
                Align::Right
            } else {
                Align::Center
            };
            let right = self.bounds.x + self.bounds.w - 24.0;
            let left = self.bounds.x + 24.0;
            let room = if align == Align::Left {
                right - x
            } else if align == Align::Right {
                x - left
            } else {
                (2.0 * (x - left).min(right - x)).min(320.0)
            };
            paint.label(
                &fit_label(&paint, &item.label, self.style.label_size, room.max(40.0)),
                x,
                y + self.style.label_size * 0.35 * (1.0 - up),
                self.style.label_size,
                on_scrim.with_alpha((0.74 + 0.26 * lit) * (if item.disabled { 0.55 } else { 1.0 })),
                align,
            );
        }
        list.pop_opacity();
    }

    fn draw_hub(&self, canvas: &Canvas<'_>) {
        if self.style.hub_radius <= 0.0 {
            return;
        }
        let theme = &self.style.base.theme;
        let still = self.style.base.reduced_motion;
        let square = square_language(theme);
        // A square plate has to fit inside the ring with its corners.
        let half = if square {
            self.style.hub_radius * 0.74
        } else {
            self.style.hub_radius
        };
        let plate = Rect::new(
            self.bounds.cx() - half,
            self.bounds.cy() - half,
            half * 2.0,
            half * 2.0,
        );
        canvas.list.push_opacity(stagger(self.age, 1, 0.05, 0.3));
        draw_overlay_panel(
            canvas,
            theme,
            plate,
            self.style.frosted,
            0.55,
            if square {
                theme.radius_card.min(half)
            } else {
                half
            },
        );
        // The words sit in the square a round plate has room for.
        let room = if square { half - 18.0 } else { half * 0.74 };
        let area = Rect::new(
            self.bounds.cx() - room,
            self.bounds.cy() - room,
            room * 2.0,
            room * 2.0,
        );
        if self.own_hub.running {
            // The old item leaves quickly; the new one arrives a beat later.
            let t = self.own_hub.progress();
            let coming = clamp01((t - 0.2) / 0.8);
            self.draw_hub_item(
                canvas,
                area,
                self.hub_previous,
                1.0 - smoothstep(t * 2.4),
                if still {
                    0.0
                } else {
                    -8.0 * cubic_in(clamp01(t * 2.4))
                },
            );
            self.draw_hub_item(
                canvas,
                area,
                self.hub_shown,
                smoothstep(coming),
                if still {
                    0.0
                } else {
                    12.0 * (1.0 - quint_out(coming))
                },
            );
        } else {
            self.draw_hub_item(canvas, area, self.hub_shown, 1.0, 0.0);
        }
        canvas.list.pop_opacity();
    }

    fn draw_hub_item(&self, canvas: &Canvas<'_>, area: Rect, index: i32, alpha: f32, let_go: f32) {
        if alpha <= 0.01 || index < 0 || index >= self.items.len() as i32 {
            return;
        }
        let theme = &self.style.base.theme;
        let item = &self.items[index as usize];
        canvas.list.push_opacity(alpha);
        if self.hub.is_some() {
            (self.hub.as_ref().unwrap())(canvas, area, item, index, alpha);
            canvas.list.pop_opacity();
            return;
        }
        let paint = Painter::new(canvas.list, canvas.fonts, theme, canvas.glass);
        let small = self.style.description_size;
        let lines = wrap_body(&paint, &item.description, small, area.w, 2);
        let block = self.style.title_size
            + (if lines.is_empty() { 0.0 } else { 8.0 })
            + lines.len() as f32 * small * 1.35
            + (if item.value.is_empty() {
                0.0
            } else {
                small * 1.6
            });
        let x = area.cx()
            + (if index == self.focus {
                shake(self.refusal.value, canvas.time, 8.0, 9.0)
            } else {
                0.0
            });
        let mut y = area.cy() - block * 0.5 + let_go;
        paint.label(
            &fit_label(&paint, &item.label, self.style.title_size, area.w),
            x,
            y + self.style.title_size * 0.84,
            self.style.title_size,
            theme
                .text
                .with_alpha(if item.disabled { 0.55 } else { 1.0 }),
            Align::Center,
        );
        y += self.style.title_size + 8.0;
        for line in &lines {
            paint.body(
                line,
                x,
                y + small * 0.95,
                small,
                theme.text_muted,
                Align::Center,
            );
            y += small * 1.35;
        }
        if !item.value.is_empty() {
            // What a disabled wedge says here is why it cannot be used.
            let note = if item.disabled {
                mix(theme.danger, theme.text, 0.25)
            } else {
                theme.text
            };
            paint.label(
                &fit_label(&paint, &item.value, small, area.w),
                x,
                y + small * 1.25,
                small,
                note,
                Align::Center,
            );
        }
        canvas.list.pop_opacity();
    }
}

/// how far inside its place a wedge starts its entrance
const FAN: f32 = 40.0;
/// seconds one wedge takes to arrive
const FAN_TIME: f32 = 0.34;
/// the bracket's distance beyond a pushed wedge
const RIM_REACH: f32 = 14.0;
/// Folds an angle into -pi..pi: the shortest signed way from one angle to another.
fn wrap_angle(mut angle: f32) -> f32 {
    angle = (angle + PI) % TAU;
    if angle < 0.0 {
        angle += TAU;
    }
    angle - PI
}

/// Moves an angle spring toward `angle` by the shortest way round, and keeps
/// its value near zero so it cannot lose precision over a long session.
fn chase(spring: &mut Spring, angle: f32, dt: f32, omega: f32) {
    spring.target = spring.value + wrap_angle(angle - spring.value);
    spring.update(dt, omega);
    if spring.value.abs() > PI {
        let turn = if spring.value > 0.0 { -TAU } else { TAU };
        spring.value += turn;
        spring.target += turn;
    }
}

fn solid(c: Color) -> Color {
    Color::new(c.r, c.g, c.b, 1.0)
}

/// Design languages whose surfaces carry their own depth cue: a soft drop
/// shadow under the ring would belong to another language.
fn own_depth(style: SurfaceStyle) -> bool {
    style == SurfaceStyle::Hard
        || style == SurfaceStyle::Bevel
        || style == SurfaceStyle::Pixel
        || style == SurfaceStyle::Neumorphic
        || style == SurfaceStyle::Sketch
        || style == SurfaceStyle::Outline
}

/// A round hub would lose the corners that define these languages.
fn square_language(theme: &Theme) -> bool {
    theme.corner != Corner::Round
        || theme.radius < 2.0
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Sketch
}
