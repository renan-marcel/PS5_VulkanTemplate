// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: ImageViewer, one picture with zoom and pan, or a gallery of them.

use crate::core::input::{Action, Direction, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01, inverse_lerp, lerp};
use crate::gfx::draw_list::{Color, FULL_UV, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_body, fit_label, play_cue, refuse,
};
use crate::ui::components::progress::solid_surface;
use crate::ui::feedback::Feedback;
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, Theme};
use crate::ui::widgets::Painter;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// One picture. Everything but the texture (or the `picture` slot) is optional.
#[derive(Clone)]
pub struct ViewerImage {
    /// shown under the stage
    pub title: String,
    /// a quieter second part of that line
    pub caption: String,
    /// 0 draws the placeholder gradient (or the slot)
    pub texture: u32,
    /// gfx::kCanvasUv for textures you rendered into
    pub uv: Rect,
    /// width / height of the picture inside `uv`
    pub aspect: f32,
    /// its width in pixels, for 1:1; 0 leaves 1:1 out
    pub pixel_width: f32,
    /// placeholder gradient; alpha 0 uses the theme's well colour
    pub top: Color,
    /// ... its lower end; alpha 0 repeats `top`
    pub bottom: Color,
    /// yours
    pub tag: i32,
}

impl Default for ViewerImage {
    fn default() -> Self {
        Self {
            title: String::new(),
            caption: String::new(),
            texture: 0,
            uv: FULL_UV,
            aspect: 1.0,
            pixel_width: 0.0,
            top: Color::new(0.0, 0.0, 0.0, 0.0),
            bottom: Color::new(0.0, 0.0, 0.0, 0.0),
            tag: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ZoomMode {
    /// the whole picture inside the stage
    #[default]
    Fit,
    /// the stage covered, the picture cropped
    Fill,
    /// one picture pixel per screen pixel ("1:1")
    Actual,
    /// whatever the player zoomed to
    Free,
}

impl ZoomMode {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Fit, Self::Fill, Self::Actual, Self::Free];
}

#[derive(Clone, Copy)]
pub struct ImageViewerStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// the stage's corners; negative: from the theme
    pub radius: f32,
    /// filmstrip thumbnails (square)
    pub thumb_size: f32,
    /// between them
    pub thumb_gap: f32,
    /// between the stage (or the caption) and the filmstrip
    pub strip_gap: f32,
    /// the title line and the counter
    pub caption_size: f32,
    /// between the stage and that line
    pub caption_gap: f32,
    /// between two pictures while one replaces the other
    pub slide_gap: f32,
    /// the longer side of the minimap
    pub minimap_size: f32,
    /// minimap, readout and arrows from the stage's edge
    pub overlay_inset: f32,
    /// the zoom readout's text
    pub readout_size: f32,
    /// a sunken stage behind the picture (the letterbox)
    pub frame: bool,
    /// the theme's ring around the stage while it has the focus
    pub focus_ring: bool,
    /// thumbnails under the stage (galleries only)
    pub filmstrip: bool,
    /// the title line under the stage
    pub caption: bool,
    /// "03 / 12" at the end of that line (galleries only)
    pub counter: bool,
    /// where the view is in the picture, while it is cropped
    pub minimap: bool,
    /// "Fit 88%", "1:1 100%", "250%"
    pub readout: bool,
    /// chevrons at the stage's sides when there is a neighbour
    pub arrows: bool,
    /// the viewer sits on a themed panel, not on the page
    pub on_panel: bool,
    /// 0..1: how far thumbnails other than the current one fade
    pub thumb_dim: f32,
    /// times the fitted size (fill and 1:1 may exceed it)
    pub max_zoom: f32,
    /// one zoom_in() or zoom_out()
    pub zoom_step: f32,
    /// analog triggers: e-folds per second at full pull
    pub zoom_rate: f32,
    /// read input.trigger_l / trigger_r in handle()
    pub trigger_zoom: bool,
    /// pixels per second at full deflection of the left stick
    pub pan_speed: f32,
    /// of the stage, per D-pad press
    pub pan_step: f32,
    /// pixels the picture can be pulled past its edge
    pub rubber: f32,
    /// virtual pixels per picture pixel at 1:1
    pub pixel_scale: f32,
    /// past the last picture comes the first
    pub wrap: bool,
    /// left / right: at the first or last picture; up / down: whenever the
    /// picture has nothing to pan that way. Hand the focus on instead of
    /// refusing (left / right) or ignoring (up / down).
    pub exits: EdgeExits,
}

impl Default for ImageViewerStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            radius: -1.0,
            thumb_size: 60.0,
            thumb_gap: 10.0,
            strip_gap: 14.0,
            caption_size: 22.0,
            caption_gap: 12.0,
            slide_gap: 40.0,
            minimap_size: 150.0,
            overlay_inset: 14.0,
            readout_size: 20.0,
            frame: true,
            focus_ring: true,
            filmstrip: true,
            caption: true,
            counter: true,
            minimap: true,
            readout: true,
            arrows: true,
            on_panel: false,
            thumb_dim: 0.45,
            max_zoom: 4.0,
            zoom_step: 1.5,
            zoom_rate: 1.6,
            trigger_zoom: true,
            pan_speed: 1100.0,
            pan_step: 0.3,
            rubber: 46.0,
            pixel_scale: 1.0,
            wrap: false,
            exits: EdgeExits::default(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct ImageViewerRange {
    pub lo: f32,
    pub hi: f32,
}

impl ImageViewerRange {
    /// The values it starts with.
    pub const DEFAULT: Self = Self { lo: 0.5, hi: 0.5 };
}

impl Default for ImageViewerRange {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A picture fitted to a stage, with zoom and pan, and a gallery when it is
/// given more than one. Only the visible part of the picture is drawn (its uv
/// rectangle is cropped), so nothing depends on a clip.
///
///   ui::ImageViewer viewer;
///   viewer.style.theme = theme;
///   viewer.set_images(images);              // std::vector<ui::ViewerImage>
///   viewer.set_bounds({776, 290, 1048, 350});
///   ...
///   viewer.handle(input, feedback);  // every frame while it has the focus
///   viewer.update(dt);
///   viewer.draw(canvas);
///
/// Input: confirm cycles fit / fill / 1:1, the triggers zoom, the left stick
/// pans, the D-pad pans where the picture overflows and browses otherwise,
/// back returns to fit before it cancels.
#[derive(Clone)]
pub struct ImageViewer {
    pub style: ImageViewerStyle,
    /// draws a picture instead of its texture
    pub picture: Option<Rc<dyn Fn(&Canvas<'_>, Rect, &ViewerImage, i32, f32)>>,
    images: Vec<ViewerImage>,
    bounds: Rect,
    index: i32,
    /// The current picture as a place in the row. It is index_ except when the
    /// gallery wraps, where it keeps counting so the slide goes one step.
    slot: i32,
    active: bool,
    mode: ZoomMode,
    exit: Direction,
    zoom: Bounce,
    pan_x: Spring,
    pan_y: Spring,
    position: Bounce,
    /// the filmstrip's marker, in thumbnails
    mark: Spring,
    /// 0..1: the minimap's presence
    cropped: Spring,
    active_amount: Spring,
    refusal: Pulse,
    /// the caption of a picture that just arrived fades in
    swap: Pulse,
    /// Analog input of this frame, read by handle() and spent by update().
    stick_x: f32,
    stick_y: f32,
    trigger: f32,
}

impl Default for ImageViewer {
    fn default() -> Self {
        Self {
            style: ImageViewerStyle::default(),
            picture: None,
            images: Vec::new(),
            bounds: Rect::new(0.0, 0.0, 960.0, 540.0),
            index: 0,
            slot: 0,
            active: true,
            mode: ZoomMode::Fit,
            exit: Direction::None,
            zoom: Bounce {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            pan_x: Spring {
                value: 0.5,
                velocity: 0.0,
                target: 0.5,
            },
            pan_y: Spring {
                value: 0.5,
                velocity: 0.0,
                target: 0.5,
            },
            position: Bounce::default(),
            mark: Spring::default(),
            cropped: Spring::default(),
            active_amount: Spring {
                value: 1.0,
                velocity: 0.0,
                target: 1.0,
            },
            refusal: Pulse::default(),
            swap: Pulse::default(),
            stick_x: 0.0,
            stick_y: 0.0,
            trigger: 0.0,
        }
    }
}

impl ImageViewer {
    pub fn set_images(&mut self, images: Vec<ViewerImage>) {
        self.images = images;
        let count = self.images.len() as i32;
        self.set_index(self.index.max(0).min((count - 1).max(0)), true);
    }

    pub fn images(&self) -> &[ViewerImage] {
        &self.images
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        if !self.images.is_empty() {
            self.apply_zoom(
                if self.mode == ZoomMode::Free {
                    self.zoom.target
                } else {
                    self.mode_scale(self.mode)
                },
                true,
            );
        }
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn index(&self) -> i32 {
        self.index
    }

    /// Without sound; snap skips the slide. A picture arrives fitted, or in
    /// the mode the last one was in when that was fill or 1:1.
    pub fn set_index(&mut self, index: i32, snap: bool) {
        if self.images.is_empty() {
            self.slot = 0;
            self.index = 0;
            return;
        }
        self.index = index.max(0).min(self.images.len() as i32 - 1);
        self.slot = self.index;
        self.position.target = self.slot as f32;
        self.mark.target = self.index as f32;
        if snap {
            self.position.snap(self.position.target);
            self.mark.snap(self.mark.target);
        }
        // Fill and 1:1 are ways of looking that carry over to the next picture;
        // a free zoom belonged to the last one.
        if self.mode == ZoomMode::Free {
            self.mode = ZoomMode::Fit;
        }
        self.zoom.snap(
            self.mode_scale(self.mode)
                .max(self.min_scale())
                .min(self.max_scale()),
        );
        self.pan_x.snap(0.5);
        self.pan_y.snap(0.5);
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        self.exit = Direction::None;
        if self.images.is_empty() {
            return Event::None;
        }
        self.stick_x = input.stick_x;
        self.stick_y = input.stick_y;
        self.trigger = if self.style.trigger_zoom {
            input.trigger_r - input.trigger_l
        } else {
            0.0
        };
        if input.nav != Direction::None {
            let horizontal = input.nav == Direction::Left || input.nav == Direction::Right;
            let cropped = self.overflows(true) || self.overflows(false);
            // While the picture is cropped the left stick is an analog pan: the
            // steps the tracker derives from it must not also browse.
            if cropped && input.nav_from_stick {
                return Event::None;
            }
            if self.overflows(horizontal) {
                return self.pan_step(input.nav, input, feedback);
            }
            if horizontal {
                return self.browse(
                    if input.nav == Direction::Right { 1 } else { -1 },
                    input,
                    feedback,
                );
            }
            if self.style.exits.allows(input.nav) {
                self.exit = input.nav;
            }
            return Event::None;
        }
        if input.is_pressed(Action::Confirm) {
            return self.toggle_mode(feedback);
        }
        if input.is_pressed(Action::Back) {
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.cancel,
                self.stage().cx(),
                1.0,
                1.0,
            );
            // Back goes one step up: out of the zoom first, then out of the viewer.
            if self.mode != ZoomMode::Fit || (self.zoom.target - 1.0).abs() > 0.02 {
                self.set_mode(ZoomMode::Fit, false);
                return Event::Changed;
            }
            return Event::Cancelled;
        }
        Event::None
    }

    pub fn update(&mut self, dt: f32) {
        self.active_amount.target = if self.active { 1.0 } else { 0.0 };
        self.active_amount.update(dt, 18.0);
        self.refusal.update(dt, 9.0);
        self.swap.update(dt, 7.0);
        if self.images.is_empty() {
            return;
        }
        if self.trigger.abs() > 0.02 {
            let scale = (self.zoom.target * (self.trigger * self.style.zoom_rate * dt).exp())
                .max(self.min_scale())
                .min(self.max_scale());
            // An analog zoom is followed, not chased: the spring would lag it.
            self.zoom.value += scale - self.zoom.target;
            self.zoom.target = scale;
            self.mode = if (scale - 1.0).abs() < 0.01 {
                ZoomMode::Fit
            } else {
                ZoomMode::Free
            };
        }
        self.zoom.update(
            dt,
            self.style.base.omega().max(12.0),
            self.style.base.damping(),
        );
        self.zoom.value = self.zoom.value.max(0.05);
        let mut w: f32 = 1.0;
        let mut h: f32 = 1.0;
        self.fitted(self.index, &mut w, &mut h);
        let (mut pan_x, mut pan_y) = (self.pan_x, self.pan_y);
        self.pan_axis(
            &mut pan_x,
            self.range(true, self.zoom.target),
            self.stick_x,
            w * self.zoom.target,
            dt,
        );
        self.pan_x = pan_x;
        self.pan_axis(
            &mut pan_y,
            self.range(false, self.zoom.target),
            self.stick_y,
            h * self.zoom.target,
            dt,
        );
        self.pan_y = pan_y;
        self.trigger = 0.0;
        self.stick_y = 0.0;
        self.stick_x = 0.0;
        self.position.update(
            dt,
            self.style.base.omega().max(12.0),
            self.style.base.damping().max(0.85),
        );
        self.mark.target = self.index as f32;
        self.mark.update(dt, 18.0);
        self.cropped.target = if self.overflows(true) || self.overflows(false) {
            1.0
        } else {
            0.0
        };
        self.cropped.update(dt, 14.0);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let st = self.stage();
        let in_ = self.inner_stage();
        // The picture cannot be chamfered or notched: a stage in such a language
        // is square, so the picture never pokes out of a cut corner.
        let mut corner = if self.style.radius >= 0.0 {
            self.style.radius
        } else {
            theme.radius_card.min(18.0)
        };
        if theme.corner != Corner::Round {
            corner = 0.0;
        }
        corner = corner.min(st.w.min(st.h) * 0.5);
        if self.style.frame {
            paint.well(st, corner, theme.surface_high);
        }
        if self.images.is_empty() {
            if self.style.focus_ring {
                paint.focus_ring(st, corner, self.active_amount.value);
            }
            return;
        }
        let inner_corner = (corner - (if self.style.frame { theme.border } else { 0.0 })).max(0.0);
        let nudge = shake(self.refusal.value, canvas.time, 10.0, 9.0);
        let count = self.images.len() as i32;
        for i in 0..count {
            let away = self.wrapped(i as f32 - self.position.value);
            if away.abs() >= 1.0 {
                continue;
            }
            let image = &self.images[i as usize];
            let mut w: f32 = 1.0;
            let mut h: f32 = 1.0;
            self.fitted(i, &mut w, &mut h);
            let mut cx: f32 = 0.5;
            let mut cy: f32 = 0.5;
            if i == self.index {
                // The centre is held inside what the size on screen allows, so a
                // zoom on its way out never shows past the picture's edge.
                let rx = self.range(true, self.zoom.value);
                let ry = self.range(false, self.zoom.value);
                let give_x = self.style.rubber / (w * self.zoom.value);
                let give_y = self.style.rubber / (h * self.zoom.value);
                cx = self.pan_x.value.max(rx.lo - give_x).min(rx.hi + give_x);
                cy = self.pan_y.value.max(ry.lo - give_y).min(ry.hi + give_y);
                w *= self.zoom.value;
                h *= self.zoom.value;
            } else {
                let scale = self.scale_for(i, self.mode);
                w *= scale;
                h *= scale;
            }
            let where_ = Rect::new(
                in_.cx() - cx * w + away * (in_.w + self.style.slide_gap) + nudge,
                in_.cy() - cy * h,
                w,
                h,
            );
            self.draw_picture(canvas, image, i, where_, in_, inner_corner, 1.0);
        }
        if self.style.focus_ring {
            paint.focus_ring(st, corner, self.active_amount.value);
        }
        self.draw_overlays(canvas, &paint);
        if self.style.caption {
            self.draw_caption(canvas, &paint);
        }
        if self.strip_shown() {
            self.draw_strip(canvas, &paint);
        }
    }

    pub fn toggle_mode(&mut self, feedback: &mut Feedback) -> Event {
        if self.images.is_empty() {
            return Event::None;
        }
        let x = self.stage().cx();
        // The next mode whose size differs from what is on screen: a picture
        // that already fills the stage has no "fill" step.
        const ORDER: [ZoomMode; 3] = [ZoomMode::Fit, ZoomMode::Fill, ZoomMode::Actual];
        let mut at = if self.mode == ZoomMode::Fill {
            1
        } else if self.mode == ZoomMode::Actual {
            2
        } else {
            0
        };
        if self.mode == ZoomMode::Free {
            at = 2;
        } // a free zoom goes home first
        for _ in 0_i32..3 {
            at = (at + 1) % 3;
            let next = ORDER[at as usize];
            if next == ZoomMode::Actual && self.actual_scale(self.index) <= 0.0 {
                continue;
            }
            let scale = self
                .mode_scale(next)
                .max(self.min_scale())
                .min(self.max_scale());
            if (scale - self.zoom.target).abs() <= 0.03 * self.zoom.target {
                continue;
            }
            self.set_mode(next, false);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.change,
                x,
                if scale > 1.0 { 1.08 } else { 0.96 },
                1.0,
            );
            return Event::Changed;
        }
        let fresh = InputFrame::default();
        refuse(feedback, &self.style.base, &fresh, &mut self.refusal, x)
    }

    pub fn zoom_in(&mut self, feedback: &mut Feedback) -> Event {
        if self.images.is_empty() {
            return Event::None;
        }
        let limit = self.max_scale();
        let x = self.stage().cx();
        if self.zoom.target >= limit - 0.005 {
            let fresh = InputFrame::default();
            return refuse(feedback, &self.style.base, &fresh, &mut self.refusal, x);
        }
        self.set_zoom(
            (self.zoom.target * self.style.zoom_step.max(1.05)).min(limit),
            false,
        );
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.step,
            x,
            lerp(0.96, 1.16, inverse_lerp(1.0, limit, self.zoom.target)),
            1.0,
        );
        Event::Changed
    }

    pub fn zoom_out(&mut self, feedback: &mut Feedback) -> Event {
        if self.images.is_empty() {
            return Event::None;
        }
        let limit = self.min_scale();
        let x = self.stage().cx();
        if self.zoom.target <= limit + 0.005 {
            let fresh = InputFrame::default();
            return refuse(feedback, &self.style.base, &fresh, &mut self.refusal, x);
        }
        self.set_zoom(
            (self.zoom.target / self.style.zoom_step.max(1.05)).max(limit),
            false,
        );
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.step,
            x,
            lerp(
                0.96,
                1.16,
                inverse_lerp(1.0, self.max_scale(), self.zoom.target),
            ),
            1.0,
        );
        Event::Changed
    }

    pub fn cycle_zoom(&mut self, feedback: &mut Feedback) -> Event {
        if self.images.is_empty() {
            return Event::None;
        }
        if self.zoom.target >= self.max_scale() - 0.005 {
            self.set_mode(ZoomMode::Fit, false);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.change,
                self.stage().cx(),
                0.94,
                1.0,
            );
            return Event::Changed;
        }
        self.zoom_in(feedback)
    }

    pub fn set_mode(&mut self, mode: ZoomMode, snap: bool) {
        if self.images.is_empty() {
            return;
        }
        self.mode = mode;
        if mode != ZoomMode::Free {
            self.apply_zoom(self.mode_scale(mode), snap);
        }
    }

    pub fn set_zoom(&mut self, scale: f32, snap: bool) {
        if self.images.is_empty() {
            return;
        }
        self.apply_zoom(scale, snap);
        self.mode = if (self.zoom.target - 1.0).abs() < 0.01 {
            ZoomMode::Fit
        } else {
            ZoomMode::Free
        };
    }

    pub fn mode(&self) -> ZoomMode {
        self.mode
    }

    pub fn zoom(&self) -> f32 {
        self.zoom.target
    }

    /// The readout's number: of the picture's own size when pixel_width is
    /// known, of the fitted size otherwise.
    pub fn percent(&self) -> i32 {
        if self.images.is_empty() {
            return 100;
        }
        let actual = self.actual_scale(self.index);
        let basis = if actual > 0.0 { actual } else { 1.0 };
        (self.zoom.target / basis * 100.0).round() as i64 as i32
    }

    /// True when the picture is larger than fit.
    pub fn zoomed(&self) -> bool {
        self.zoom.target > 1.02
    }

    /// The centre of the view in the picture, 0..1 on both axes.
    pub fn pan_x(&self) -> f32 {
        self.pan_x.target
    }

    pub fn pan_y(&self) -> f32 {
        self.pan_y.target
    }

    /// The edge the focus asked to leave through in the last handle() (see
    /// ImageViewerStyle::exits), or Direction::none. handle() returned none.
    pub fn exit(&self) -> Direction {
        self.exit
    }

    /// Where the stage is, and where the current picture is on screen right
    /// now (unclipped: larger than the stage when zoomed).
    pub fn stage(&self) -> Rect {
        let mut below: f32 = 0.0;
        if self.style.caption {
            below += self.style.caption_gap + self.style.caption_size * 1.5;
        }
        if self.strip_shown() {
            below += self.style.strip_gap + self.style.thumb_size + MARK_ROOM;
        }
        Rect::new(
            self.bounds.x,
            self.bounds.y,
            self.bounds.w,
            (self.bounds.h - below).max(40.0),
        )
    }

    pub fn picture_rect(&self) -> Rect {
        if self.images.is_empty() {
            return self.stage();
        }
        let in_ = self.inner_stage();
        let mut w: f32 = 1.0;
        let mut h: f32 = 1.0;
        self.fitted(self.index, &mut w, &mut h);
        w *= self.zoom.value;
        h *= self.zoom.value;
        Rect::new(
            in_.cx() - self.pan_x.value * w,
            in_.cy() - self.pan_y.value * h,
            w,
            h,
        )
    }

    fn inner_stage(&self) -> Rect {
        // The well's edge is drawn inside its rectangle: the picture stays off it.
        self.stage().inset(if self.style.frame {
            self.style.base.theme.border
        } else {
            0.0
        })
    }

    fn strip(&self) -> Rect {
        let height = self.style.thumb_size + MARK_ROOM;
        Rect::new(
            self.bounds.x,
            self.bounds.y + self.bounds.h - height,
            self.bounds.w,
            height,
        )
    }

    fn strip_shown(&self) -> bool {
        self.style.filmstrip && self.images.len() > 1
    }

    fn fitted(&self, index: i32, w: &mut f32, h: &mut f32) {
        let in_ = self.inner_stage();
        let aspect = self.images[index as usize].aspect.max(0.01);
        *w = in_.w.min(in_.h * aspect).max(1.0);
        *h = *w / aspect;
    }

    fn fill_scale(&self, index: i32) -> f32 {
        let in_ = self.inner_stage();
        let mut w: f32 = 1.0;
        let mut h: f32 = 1.0;
        self.fitted(index, &mut w, &mut h);
        (in_.w / w).max(in_.h / h)
    }

    fn actual_scale(&self, index: i32) -> f32 {
        let image = &self.images[index as usize];
        if image.pixel_width <= 0.0 {
            return 0.0;
        }
        let mut w: f32 = 1.0;
        let mut h: f32 = 1.0;
        self.fitted(index, &mut w, &mut h);
        image.pixel_width * self.style.pixel_scale / w
    }

    fn scale_for(&self, index: i32, mode: ZoomMode) -> f32 {
        if mode == ZoomMode::Fill {
            return self.fill_scale(index);
        }
        if mode == ZoomMode::Actual {
            let actual = self.actual_scale(index);
            return if actual > 0.0 { actual } else { 1.0 };
        }
        1.0
    }

    fn min_scale(&self) -> f32 {
        let actual = self.actual_scale(self.index);
        if actual > 0.0 && actual < 1.0 {
            actual
        } else {
            1.0
        }
    }

    fn max_scale(&self) -> f32 {
        self.style
            .max_zoom
            .max(self.fill_scale(self.index))
            .max(self.actual_scale(self.index))
            .max(1.0)
    }

    fn mode_scale(&self, mode: ZoomMode) -> f32 {
        if self.images.is_empty() {
            1.0
        } else {
            self.scale_for(self.index, mode)
        }
    }

    fn range(&self, horizontal: bool, scale: f32) -> ImageViewerRange {
        let in_ = self.inner_stage();
        let mut w: f32 = 1.0;
        let mut h: f32 = 1.0;
        self.fitted(self.index, &mut w, &mut h);
        let size = (if horizontal { w } else { h }) * scale;
        let room = if horizontal { in_.w } else { in_.h };
        if size <= room + 0.5 {
            return ImageViewerRange::default();
        }
        let half = room / (2.0 * size);
        ImageViewerRange {
            lo: half,
            hi: 1.0 - half,
        }
    }

    fn overflows(&self, horizontal: bool) -> bool {
        if self.images.is_empty() {
            return false;
        }
        self.range(horizontal, self.zoom.target).lo < 0.5 - 0.0001
    }

    fn apply_zoom(&mut self, scale: f32, snap: bool) {
        self.zoom.target = scale.max(self.min_scale()).min(self.max_scale());
        let x = self.range(true, self.zoom.target);
        let y = self.range(false, self.zoom.target);
        self.pan_x.target = self.pan_x.target.max(x.lo).min(x.hi);
        self.pan_y.target = self.pan_y.target.max(y.lo).min(y.hi);
        if snap {
            self.zoom.snap(self.zoom.target);
            self.pan_x.snap(self.pan_x.target);
            self.pan_y.snap(self.pan_y.target);
        }
    }

    fn pan_axis(
        &self,
        axis: &mut Spring,
        limits: ImageViewerRange,
        stick: f32,
        span: f32,
        dt: f32,
    ) {
        let rubber = if self.style.base.reduced_motion {
            0.0
        } else {
            self.style.rubber / span.max(1.0)
        };
        if stick.abs() > 0.01 && limits.lo < limits.hi {
            let delta = stick * self.style.pan_speed * dt / span.max(1.0);
            let mut next = axis.target + delta;
            let over = if next < limits.lo {
                limits.lo - next
            } else if next > limits.hi {
                next - limits.hi
            } else {
                0.0
            };
            if over > 0.0 {
                // Past the edge the pull meets a resistance that grows to a stop.
                let give = if rubber > 0.0 {
                    1.0 - clamp01(over / rubber)
                } else {
                    0.0
                };
                next = (axis.target + delta * give)
                    .max(limits.lo - rubber)
                    .min(limits.hi + rubber);
            }
            // The picture follows the stick itself; the spring is for the return.
            axis.value += next - axis.target;
            axis.target = next;
        } else {
            axis.target = axis.target.max(limits.lo).min(limits.hi);
        }
        axis.update(dt, self.style.base.omega().max(14.0));
    }

    fn browse(&mut self, direction: i32, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let count = self.images.len() as i32;
        let st = self.stage();
        let mut next = self.index + direction;
        if next < 0 || next >= count {
            if self.style.wrap && count > 1 && !input.nav_repeat {
                next = (next + count) % count;
            } else {
                let edge = if direction < 0 {
                    Direction::Left
                } else {
                    Direction::Right
                };
                if self.style.exits.allows(edge) {
                    self.exit = edge;
                    return Event::None;
                }
                return refuse(
                    feedback,
                    &self.style.base,
                    input,
                    &mut self.refusal,
                    st.cx(),
                );
            }
        }
        let slot = self.slot + direction;
        self.set_index(next, false);
        self.slot = slot;
        self.position.target = self.slot as f32;
        self.swap.trigger(1.0);
        let along = if count > 1 {
            self.index as f32 / (count - 1) as f32
        } else {
            0.5
        };
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.move_,
            st.x + st.w * along,
            lerp(0.97, 1.04, along),
            1.0,
        );
        Event::Moved
    }

    fn pan_step(
        &mut self,
        direction: Direction,
        input: &InputFrame,
        feedback: &mut Feedback,
    ) -> Event {
        let horizontal = direction == Direction::Left || direction == Direction::Right;
        let sign = if direction == Direction::Right || direction == Direction::Down {
            1.0
        } else {
            -1.0
        };
        let limits = self.range(horizontal, self.zoom.target);
        // lo is half the view, in pictures: a step is a share of what is in view.
        let step = self.style.pan_step * 2.0 * limits.lo;
        let axis = if horizontal { self.pan_x } else { self.pan_y };
        let next = (axis.target + sign * step).max(limits.lo).min(limits.hi);
        let x = self.stage().cx();
        if (next - axis.target).abs() < 0.0001 {
            // Nothing left to pan this way: the edge of the picture is an edge of
            // the viewer, and the focus may leave through it.
            if self.style.exits.allows(direction) {
                self.exit = direction;
                return Event::None;
            }
            // Against the edge the picture gives a little and comes back.
            if !self.style.base.reduced_motion && !input.nav_repeat {
                let mut w: f32 = 1.0;
                let mut h: f32 = 1.0;
                self.fitted(self.index, &mut w, &mut h);
                let size = (if horizontal { w } else { h }) * self.zoom.target;
                let given = axis.target + sign * 0.6 * self.style.rubber / size.max(1.0);
                (if horizontal {
                    &mut self.pan_x
                } else {
                    &mut self.pan_y
                })
                .value = given;
            }
            let mut none = Pulse::default();
            return refuse(feedback, &self.style.base, input, &mut none, x);
        }
        (if horizontal {
            &mut self.pan_x
        } else {
            &mut self.pan_y
        })
        .target = next;
        play_cue(
            feedback,
            &self.style.base,
            self.style.base.sounds.step,
            x,
            1.0,
            0.7,
        );
        Event::Changed
    }

    fn wrapped(&self, distance: f32) -> f32 {
        let count = self.images.len() as f32;
        if !self.style.wrap || count < 3.0 {
            return distance;
        }
        distance - count * (distance / count).round()
    }

    fn draw_picture(
        &self,
        canvas: &Canvas<'_>,
        image: &ViewerImage,
        index: i32,
        where_: Rect,
        window: Rect,
        radius: f32,
        alpha: f32,
    ) {
        let x0 = where_.x.max(window.x);
        let y0 = where_.y.max(window.y);
        let x1 = (where_.x + where_.w).min(window.x + window.w);
        let y1 = (where_.y + where_.h).min(window.y + window.h);
        if x1 <= x0 || y1 <= y0 || where_.w <= 0.0 || where_.h <= 0.0 || alpha <= 0.0 {
            return;
        }
        let list = canvas.list;
        if self.picture.is_some() {
            list.push_clip(window);
            (self.picture.as_ref().unwrap())(canvas, where_, image, index, alpha);
            list.pop_clip();
            return;
        }
        let visible = Rect::new(x0, y0, x1 - x0, y1 - y0);
        let corner = radius.min(visible.w.min(visible.h) * 0.5);
        let u = (x0 - where_.x) / where_.w;
        let v = (y0 - where_.y) / where_.h;
        if image.texture != 0 {
            let part = Rect::new(
                image.uv.x + image.uv.w * u,
                image.uv.y + image.uv.h * v,
                image.uv.w * visible.w / where_.w,
                image.uv.h * visible.h / where_.h,
            );
            list.image(
                image.texture,
                visible,
                part,
                Color::new(1.0, 1.0, 1.0, alpha),
                corner,
            );
            return;
        }
        let theme = &self.style.base.theme;
        let well = solid_surface(theme);
        let top = if image.top.a > 0.0 {
            image.top
        } else {
            mix(well, theme.text_muted, 0.2)
        };
        let bottom = if image.bottom.a > 0.0 {
            image.bottom
        } else if image.top.a > 0.0 {
            top
        } else {
            mix(well, theme.text_muted, 0.5)
        };
        list.gradient_rect(
            visible,
            corner,
            mix(top, bottom, v).with_alpha(alpha),
            mix(top, bottom, (y1 - where_.y) / where_.h).with_alpha(alpha),
        );
    }

    fn draw_overlays(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let in_ = self.inner_stage();
        let inset = self.style.overlay_inset;
        let solid = solid_surface(theme);
        let line = theme.border.clamp(1.5, 3.0);
        let image = &self.images[self.index as usize];
        let count = self.images.len() as i32;
        // ---- the zoom readout ----
        let shown = self.cropped.value.max(self.active_amount.value);
        if self.style.readout && shown > 0.01 {
            let name = if self.mode == ZoomMode::Fit {
                "Fit  "
            } else if self.mode == ZoomMode::Fill {
                "Fill  "
            } else if self.mode == ZoomMode::Actual {
                "1:1  "
            } else {
                ""
            };
            let text = format!("{}{}%", name, self.percent());
            let size = self.style.readout_size;
            // Sized for the longest readout, so the plate does not twitch as the
            // digits change.
            let width = paint
                .label_width(&text, size)
                .max(paint.label_width("Fill  000%", size))
                + 28.0;
            let height = size + 18.0;
            let pill = Rect::new(in_.x + inset, in_.y + in_.h - inset - height, width, height);
            let corner = if theme.pill_chips {
                height * 0.5
            } else {
                paint.control_radius(pill)
            };
            list.push_opacity(clamp01(shown));
            paint.fill(pill, corner, solid.with_alpha(0.92));
            paint.stroke(pill, corner, line, theme.outline);
            paint.label(
                &text,
                pill.cx(),
                pill.cy() + size * 0.34,
                size,
                theme.text,
                Align::Center,
            );
            list.pop_opacity();
        }
        // ---- the minimap ----
        let map = clamp01(self.cropped.value);
        if self.style.minimap && map > 0.01 {
            let aspect = image.aspect.max(0.01);
            let mut w = if aspect >= 1.0 {
                self.style.minimap_size
            } else {
                self.style.minimap_size * aspect
            };
            let mut h = w / aspect;
            if h > in_.h * 0.5 {
                h = in_.h * 0.5;
                w = h * aspect;
            }
            let rise = if self.style.base.reduced_motion {
                0.0
            } else {
                10.0 * (1.0 - map)
            };
            let box_ = Rect::new(
                in_.x + in_.w - inset - w - 4.0,
                in_.y + in_.h - inset - h - 4.0 + rise,
                w,
                h,
            );
            let plate = box_.inset(-4.0);
            let corner = if round_theme(theme) {
                theme.radius.min(8.0)
            } else {
                0.0
            };
            list.push_opacity(map);
            paint.fill(plate, corner, solid);
            self.draw_picture(canvas, image, self.index, box_, box_, 0.0, 1.0);
            let mut pw: f32 = 1.0;
            let mut ph: f32 = 1.0;
            self.fitted(self.index, &mut pw, &mut ph);
            let half_x = (in_.w / (2.0 * pw * self.zoom.value)).min(0.5);
            let half_y = (in_.h / (2.0 * ph * self.zoom.value)).min(0.5);
            let cx = self.pan_x.value.max(half_x).min(1.0 - half_x);
            let cy = self.pan_y.value.max(half_y).min(1.0 - half_y);
            let seen = Rect::new(
                box_.x + (cx - half_x) * w,
                box_.y + (cy - half_y) * h,
                2.0 * half_x * w,
                2.0 * half_y * h,
            );
            // What is out of view is veiled; what is in view keeps its colours.
            let veil = solid.with_alpha(0.62);
            list.rounded_rect(
                Rect::new(box_.x, box_.y, box_.w, seen.y - box_.y),
                0.0,
                veil,
            );
            list.rounded_rect(
                Rect::new(
                    box_.x,
                    seen.y + seen.h,
                    box_.w,
                    box_.y + box_.h - seen.y - seen.h,
                ),
                0.0,
                veil,
            );
            list.rounded_rect(
                Rect::new(box_.x, seen.y, seen.x - box_.x, seen.h),
                0.0,
                veil,
            );
            list.rounded_rect(
                Rect::new(
                    seen.x + seen.w,
                    seen.y,
                    box_.x + box_.w - seen.x - seen.w,
                    seen.h,
                ),
                0.0,
                veil,
            );
            list.bordered_rect(
                seen,
                0.0,
                Color::new(0.0, 0.0, 0.0, 0.0),
                2.5,
                mark_color(theme),
            );
            paint.stroke(plate, corner, line, theme.outline);
            list.pop_opacity();
        }
        // ---- the neighbours ----
        let arrows = self.active_amount.value * (1.0 - map);
        if self.style.arrows && count > 1 && arrows > 0.01 {
            let before = self.style.wrap || self.index > 0;
            let after = self.style.wrap || self.index + 1 < count;
            for side in 0_i32..2 {
                if side == 0 && !before || side == 1 && !after {
                    continue;
                }
                let dir = if side == 0 { -1.0 } else { 1.0 };
                let cx = if side == 0 {
                    in_.x + inset + 20.0
                } else {
                    in_.x + in_.w - inset - 20.0
                };
                let cy = in_.cy();
                let plate = Rect::new(cx - 20.0, cy - 20.0, 40.0, 40.0);
                let corner = if round_theme(theme) { 20.0 } else { 0.0 };
                list.push_opacity(arrows);
                paint.fill(plate, corner, solid.with_alpha(0.88));
                paint.stroke(plate, corner, line, theme.outline);
                list.line(
                    cx - 4.0 * dir,
                    cy - 9.0,
                    cx + 5.0 * dir,
                    cy,
                    3.0,
                    theme.text,
                );
                list.line(
                    cx + 5.0 * dir,
                    cy,
                    cx - 4.0 * dir,
                    cy + 9.0,
                    3.0,
                    theme.text,
                );
                list.pop_opacity();
            }
        }
    }

    fn draw_caption(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let theme = &self.style.base.theme;
        let st = self.stage();
        let image = &self.images[self.index as usize];
        let ink = if self.style.on_panel {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if self.style.on_panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let size = self.style.caption_size;
        let baseline = st.y + st.h + self.style.caption_gap + size * 1.02;
        let mut right = st.x + st.w;
        if self.style.counter && self.images.len() > 1 {
            let text = format!("{:02} / {:02}", self.index + 1, self.images.len() as i32);
            right -= paint.label(&text, right, baseline, size, quiet, Align::Right) + 24.0;
        }
        // The words of the picture that just arrived fade in after it.
        canvas.list.push_opacity(1.0 - 0.85 * self.swap.value);
        let room = (right - st.x).max(40.0);
        let taken = paint.label(
            &fit_label(paint, &image.title, size, room),
            st.x,
            baseline,
            size,
            ink,
            Align::Left,
        );
        if !image.caption.is_empty() && room - taken > 120.0 {
            paint.body(
                &fit_body(paint, &image.caption, size, room - taken - 18.0),
                st.x + taken + 18.0,
                baseline,
                size,
                quiet,
                Align::Left,
            );
        }
        canvas.list.pop_opacity();
    }

    fn draw_strip(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let theme = &self.style.base.theme;
        let box_ = self.strip();
        let count = self.images.len() as i32;
        let thumb = self.style.thumb_size;
        let pitch = thumb + self.style.thumb_gap;
        let total = pitch * count as f32 - self.style.thumb_gap;
        let scrolls = total > box_.w;
        // A row that fits is centred; a longer one keeps the current picture in
        // the middle and stops at its ends.
        let start = if scrolls {
            box_.x
                - (self.mark.value * pitch + thumb * 0.5 - box_.w * 0.5)
                    .max(0.0)
                    .min(total - box_.w)
        } else {
            box_.cx() - total * 0.5
        };
        let corner = if round_theme(theme) {
            theme.radius.min(10.0)
        } else {
            0.0
        };
        for i in 0..count {
            let cell = Rect::new(start + pitch * i as f32, box_.y, thumb, thumb);
            if cell.x + cell.w < box_.x || cell.x > box_.x + box_.w {
                continue;
            }
            let near = clamp01(1.0 - self.wrapped(i as f32 - self.position.value).abs());
            let mut alpha = lerp(1.0 - self.style.thumb_dim, 1.0, near);
            if scrolls {
                alpha *= clamp01((cell.x + cell.w - box_.x).min(box_.x + box_.w - cell.x) / thumb);
            }
            let scale = if self.style.base.reduced_motion {
                1.0
            } else {
                0.88 + 0.12 * near
            };
            let shown = cell.inset(thumb * (1.0 - scale) * 0.5);
            // The thumbnail is a square cut from the middle of the picture.
            let image = &self.images[i as usize];
            let aspect = image.aspect.max(0.01);
            let where_ = if aspect >= 1.0 {
                Rect::new(
                    shown.cx() - shown.h * aspect * 0.5,
                    shown.y,
                    shown.h * aspect,
                    shown.h,
                )
            } else {
                Rect::new(
                    shown.x,
                    shown.cy() - shown.w / aspect * 0.5,
                    shown.w,
                    shown.w / aspect,
                )
            };
            self.draw_picture(canvas, image, i, where_, shown, corner, alpha);
        }
        let x = start + pitch * self.mark.value;
        if x + thumb > box_.x && x < box_.x + box_.w {
            paint.fill(
                Rect::new(x + thumb * 0.2, box_.y + thumb + 5.0, thumb * 0.6, 4.0),
                if round_theme(theme) { 2.0 } else { 0.0 },
                mark_color(theme).with_alpha(0.55 + 0.45 * self.active_amount.value),
            );
        }
    }
}

/// under the thumbnails, for the marker
const MARK_ROOM: f32 = 10.0;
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
