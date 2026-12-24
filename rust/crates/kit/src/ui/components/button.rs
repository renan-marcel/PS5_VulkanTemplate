// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: PushButton and IconButton, the things a player presses.
//!
//! Painter::button draws a button; these own one: its focus, its press, its
//! loading and disabled states, its sound. `ui::Button` already names the
//! controller glyphs (ui/glyphs.rs), so the component is PushButton.
//!
//! The face helpers at the top are what every component of the actions group
//! builds its buttons from: the theme's own button body (a hard shadow it
//! presses into, a bevel that swaps, a pen outline) with the content placed by
//! the caller, so one button can hold an icon, a spinner, a label and a glyph.

use crate::core::input::{Action, InputFrame};
use crate::core::tween::{Bounce, Spring, clamp01};
use crate::gfx::draw_list::{Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::badge::Badge;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, fit_label, play_cue, refuse,
};
use crate::ui::components::overlay::opaque_over;
use crate::ui::components::progress::{Spinner, SpinnerKind, Status};
use crate::ui::components::tooltip::{Tooltip, TooltipPlacement};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::Fonts;
use crate::ui::glyphs::{Button, GlyphStyle, button_width, draw_button};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::rc::Rc;
use alloc::string::String;

/// What a button is for. The first three are the painter's kinds; danger is
/// the primary construction in the theme's danger colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ButtonRole {
    #[default]
    Primary,
    Secondary,
    Ghost,
    Danger,
}

impl ButtonRole {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [Self::Primary, Self::Secondary, Self::Ghost, Self::Danger];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ButtonSize {
    #[default]
    Small,
    Medium,
    Large,
}

impl ButtonSize {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];
}

/// The numbers behind a size. A style's own height, text_size and padding
/// override them when they are above zero.
#[derive(Clone, Copy)]
pub struct ButtonMetrics {
    pub height: f32,
    pub text_size: f32,
    /// left and right of the content
    pub padding: f32,
}

impl ButtonMetrics {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        height: 64.0,
        text_size: 24.0,
        padding: 26.0,
    };
}

impl Default for ButtonMetrics {
    fn default() -> Self {
        Self::DEFAULT
    }
}

pub fn button_metrics(size: ButtonSize) -> ButtonMetrics {
    match size {
        ButtonSize::Small => ButtonMetrics {
            height: 48.0,
            text_size: 20.0,
            padding: 18.0,
        },
        ButtonSize::Large => ButtonMetrics {
            height: 80.0,
            text_size: 28.0,
            padding: 34.0,
        },
        _ => ButtonMetrics {
            height: 64.0,
            text_size: 24.0,
            padding: 26.0,
        },
    }
}

pub fn button_metrics_height(
    size: ButtonSize,
    height: f32,
    text_size: f32,
    padding: f32,
) -> ButtonMetrics {
    let mut m = button_metrics(size);
    if height > 0.0 {
        m.height = height;
    }
    if text_size > 0.0 {
        m.text_size = text_size;
    }
    if padding > 0.0 {
        m.padding = padding;
    }
    m
}

/// What draw_button_face leaves for the caller to fill in.
#[derive(Clone, Copy, Default)]
pub struct ButtonFace {
    /// where the content sits (some themes move it when pressed)
    pub content: Rect,
    /// the colour of text and icons on it
    pub ink: Color,
    /// what is under them, made opaque (for picking a glyph style)
    pub fill: Color,
    pub radius: f32,
}

impl ButtonFace {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        content: Rect::DEFAULT,
        ink: Color::DEFAULT,
        fill: Color::DEFAULT,
        radius: 0.0,
    };
}

/// The body of a button as the theme builds it, without a label, and the focus
/// ring at look.focus. radius < 0 uses the theme's control radius. on_page
/// says a ghost button sits on the page and not on a panel.
pub fn draw_button_face(
    canvas: &Canvas<'_>,
    theme: &Theme,
    r: Rect,
    role: ButtonRole,
    look: Look,
    radius: f32,
    on_page: bool,
) -> ButtonFace {
    let local = themed(theme, role, radius);
    // A ghost has no body, so there is nothing for glass to show through.
    let paint = Painter::new(
        canvas.list,
        canvas.fonts,
        &local,
        if role == ButtonRole::Ghost {
            0
        } else {
            canvas.glass
        },
    );
    let mut body = look;
    body.focus = 0.0;
    paint.button(r, "", kind_of(role), body);
    draw_button_ring(canvas, theme, r, role, look.focus, radius, on_page);
    face_of(&local, r, role, look, on_page)
}

/// Only the focus ring of a button of that role, for components that draw one
/// ring for several buttons. It differs from Painter::focus_ring in two
/// places: a ghost button in a hard-shadow theme has no shadow to wrap, and
/// the dotted ring of a bevel theme takes the label's colour on a filled button.
pub fn draw_button_ring(
    canvas: &Canvas<'_>,
    theme: &Theme,
    r: Rect,
    role: ButtonRole,
    amount: f32,
    radius: f32,
    on_page: bool,
) {
    if amount <= 0.01 {
        return;
    }
    let mut local = themed(theme, role, radius);
    let face = face_of(&local, r, role, Look::default(), on_page);
    // A bevel's focus is a dotted line inside the control, in the theme's
    // focus colour. On a filled button it takes the label's colour instead,
    // or dark dots would sit on a dark fill.
    if local.style == SurfaceStyle::Bevel
        && (role == ButtonRole::Primary || role == ButtonRole::Danger)
    {
        local.focus = Color::new(face.ink.r, face.ink.g, face.ink.b, 1.0);
    }
    let paint = Painter::new(canvas.list, canvas.fonts, &local, 0);
    if role == ButtonRole::Ghost && local.style == SurfaceStyle::Hard {
        // The hard ring also wraps a shadow, and a ghost has none.
        canvas.list.push_opacity(clamp01(amount));
        paint.stroke(
            r.inset(-(local.border + 3.0)),
            face.radius,
            local.border,
            local.focus,
        );
        canvas.list.pop_opacity();
        return;
    }
    paint.focus_ring(r, face.radius, amount);
}

/// Only the colours and the content rectangle, nothing drawn.
pub fn button_face(
    theme: &Theme,
    r: Rect,
    role: ButtonRole,
    look: Look,
    radius: f32,
    on_page: bool,
) -> ButtonFace {
    let local = themed(theme, role, radius);
    face_of(&local, r, role, look, on_page)
}

/// The colours Painter::button gives a role, for components that build a body
/// of their own shape (a joined toolbar): the raw fill and edge, the text
/// colour and the stroke width.
#[derive(Clone, Copy, Default)]
pub struct ButtonPaint {
    pub fill: Color,
    pub edge: Color,
    pub ink: Color,
    pub border: f32,
}

impl ButtonPaint {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        fill: Color::DEFAULT,
        edge: Color::DEFAULT,
        ink: Color::DEFAULT,
        border: 0.0,
    };
}

pub fn button_paint(theme: &Theme, role: ButtonRole, on_page: bool) -> ButtonPaint {
    let local = themed(theme, role, -1.0);
    let face = face_of(
        &local,
        Rect::new(0.0, 0.0, 0.0, 0.0),
        role,
        Look::default(),
        on_page,
    );
    let line = if local.button_border < 0.0 {
        local.border
    } else {
        local.button_border
    };
    let framed = physical(local.style);
    let mut out = ButtonPaint {
        ink: face.ink,
        ..ButtonPaint::default()
    };
    if role == ButtonRole::Ghost {
        out.fill = Color::new(0.0, 0.0, 0.0, 0.0);
        out.edge = out.fill;
        return out;
    }
    if role == ButtonRole::Secondary {
        // A transparent secondary is an outline button in its text colour.
        let hollow = local.secondary.a <= 0.01;
        out.fill = local.secondary;
        out.edge = if hollow {
            local.on_secondary
        } else {
            local.outline
        };
        out.border = if hollow {
            local.border.max(1.5)
        } else if framed {
            local.border
        } else {
            line
        };
        return out;
    }
    if local.style == SurfaceStyle::Glow {
        out.fill = local.surface;
        out.edge = local.primary;
        out.border = local.border;
        return out;
    }
    let pen = local.style == SurfaceStyle::Sketch;
    out.fill = local.primary;
    out.edge = if framed {
        local.outline
    } else if pen {
        local.on_primary
    } else {
        local.primary
    };
    out.border = if framed || pen { local.border } else { line };
    out
}

/// A controller glyph style that reads on a button face: the DualSense colours
/// on a dark cap, or one colour (the ink) when tinted is false.
pub fn glyph_style_on(face: &ButtonFace, tinted: bool) -> GlyphStyle {
    if !tinted {
        return GlyphStyle::mono(face.ink, face.ink.with_alpha(0.16));
    }
    // Painter::on is black for a light fill: that is a "light page".
    let mut style = if Painter::on(face.fill).r < 0.5 {
        GlyphStyle::light()
    } else {
        GlyphStyle::dark()
    };
    style.label = face.ink;
    style
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ButtonJustify {
    /// icon, label and glyph together in the middle
    #[default]
    Center,
    /// ... at the leading edge
    Start,
    /// icon and label at the leading edge, the glyph at the far one
    Between,
}

impl ButtonJustify {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Center, Self::Start, Self::Between];
}

#[derive(Clone, Copy)]
pub struct PushButtonStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub role: ButtonRole,
    pub size: ButtonSize,
    pub height: f32,
    pub text_size: f32,
    pub padding: f32,
    /// between icon, label and glyph
    pub gap: f32,
    /// the icon slot and the spinner; 0: from the text size
    pub icon_size: f32,
    /// the trailing controller glyph; 0: from the text size
    pub glyph_size: f32,
    /// a hugging button is never narrower than this
    pub min_width: f32,
    /// fills its bounds; false: as wide as its content
    pub full_width: bool,
    /// where a hugging button sits in its bounds
    pub align: Align,
    pub justify: ButtonJustify,
    /// a ghost button's text is drawn on the page, not a panel
    pub on_page: bool,
    /// the glyph keeps its DualSense colours; false: the ink
    pub glyph_tinted: bool,
    /// what turns while it is loading
    pub spinner: SpinnerKind,
    /// loading shows the spinner alone
    pub loading_hides_label: bool,
    /// how far a press shrinks it (0 for none)
    pub press_scale: f32,
    /// how far the focus grows it (0 for none)
    pub focus_scale: f32,
    /// strength of the pulse on activation
    pub rumble: f32,
}

impl Default for PushButtonStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            role: ButtonRole::Primary,
            size: ButtonSize::Medium,
            height: 0.0,
            text_size: 0.0,
            padding: 0.0,
            gap: 12.0,
            icon_size: 0.0,
            glyph_size: 0.0,
            min_width: 0.0,
            full_width: true,
            align: Align::Left,
            justify: ButtonJustify::Center,
            on_page: true,
            glyph_tinted: true,
            spinner: SpinnerKind::Arc,
            loading_hides_label: false,
            press_scale: 0.03,
            focus_scale: 0.0,
            rumble: 0.3,
        }
    }
}

/// A button that owns its state.
///
///   ui::PushButton save;
///   save.style.theme = theme;
///   save.label = "Save";
///   save.glyph = ui::Button::cross;          // optional trailing controller glyph
///   save.set_bounds({96, 400, 320, 64});
///   save.set_active(true);                   // it has the screen's focus
///   ...
///   if (save.handle(input, feedback) == ui::Event::activated) { save.set_loading(true); write(); }
///   save.update(dt);
///   save.draw(canvas);
#[derive(Clone)]
pub struct PushButton {
    pub style: PushButtonStyle,
    pub label: String,
    /// drawn after the label
    pub glyph: Button,
    /// drawn before the label
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect, Color, f32)>>,
    bounds: Rect,
    active: bool,
    loading: bool,
    disabled: bool,
    /// confirm went down on this button and is still held
    armed: bool,
    held: bool,
    focus: Spring,
    /// follows a held confirm
    down: Spring,
    /// 1 while loading
    busy: Spring,
    press: Pulse,
    refusal: Pulse,
    spinner: Spinner,
}

impl Default for PushButton {
    fn default() -> Self {
        let mut this = Self {
            style: PushButtonStyle::default(),
            label: String::new(),
            glyph: Button::None,
            icon: None,
            bounds: Rect::new(0.0, 0.0, 320.0, 64.0),
            active: false,
            loading: false,
            disabled: false,
            armed: false,
            held: false,
            focus: Spring::default(),
            down: Spring::default(),
            busy: Spring::default(),
            press: Pulse::default(),
            refusal: Pulse::default(),
            spinner: Spinner::default(),
        };
        // A spinner starts spinning; a button starts idle.
        this.spinner.set_spinning(false, true);
        this
    }
}

impl PushButton {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Whether it has the screen's focus (the ring eases in and out).
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.armed = false;
            self.held = false;
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    /// Loading: a spinner takes the icon's place and confirm is refused.
    pub fn set_loading(&mut self, loading: bool) {
        self.loading = loading;
        self.spinner.set_spinning(loading, false);
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    /// Disabled: dimmed, focusable, refuses confirm.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// Shows the press animation without input (a shortcut fired it).
    pub fn press(&mut self) {
        self.press.trigger(1.0);
    }

    /// The width its content needs, and the rectangle it is drawn in.
    pub fn preferred_width(&self, fonts: &Fonts) -> f32 {
        let scratch = DrawList::default();
        let paint = Painter::new(&scratch, fonts, &self.style.base.theme, 0);
        let m = button_metrics_height(
            self.style.size,
            self.style.height,
            self.style.text_size,
            self.style.padding,
        );
        let icon_size = if self.style.icon_size > 0.0 {
            self.style.icon_size
        } else {
            m.text_size * 1.15
        };
        let glyph_size = if self.style.glyph_size > 0.0 {
            self.style.glyph_size
        } else {
            m.text_size * 1.3
        };
        let mut width = 2.0 * m.padding + paint.label_width(&self.label, m.text_size);
        if self.icon.is_some() {
            width += icon_size
                + (if self.label.is_empty() {
                    0.0
                } else {
                    self.style.gap
                });
        }
        if self.glyph != Button::None {
            width += button_width(self.glyph, glyph_size) + self.style.gap;
        }
        width.max(self.style.min_width)
    }

    pub fn rect(&self, fonts: &Fonts) -> Rect {
        let m = button_metrics_height(
            self.style.size,
            self.style.height,
            self.style.text_size,
            self.style.padding,
        );
        let y = self.bounds.cy() - m.height * 0.5;
        if self.style.full_width {
            return Rect::new(self.bounds.x, y, self.bounds.w, m.height);
        }
        let w = self.preferred_width(fonts).min(self.bounds.w.max(1.0));
        let mut x = self.bounds.x;
        if self.style.align == Align::Center {
            x = self.bounds.cx() - w * 0.5;
        } else if self.style.align == Align::Right {
            x = self.bounds.x + self.bounds.w - w;
        }
        Rect::new(x, y, w, m.height)
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        let usable = !self.disabled && !self.loading;
        if !input.is_held(Action::Confirm) || input.focus_lost {
            self.armed = false;
        }
        let mut event = Event::None;
        if input.is_pressed(Action::Confirm) {
            if !usable {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.armed = true;
            self.press.trigger(1.0);
            play_cue(
                feedback,
                &self.style.base,
                self.style.base.sounds.activate,
                x,
                1.0,
                1.0,
            );
            if self.style.base.sounds.rumble > 0.0 && self.style.rumble > 0.0 {
                feedback.rumble(self.style.rumble * self.style.base.sounds.rumble, 0.04);
            }
            event = Event::Activated;
        }
        self.held = self.armed && usable;
        event
    }

    pub fn update(&mut self, dt: f32) {
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, self.style.base.omega().max(18.0));
        // handle() renews the hold every frame; without it the button comes up.
        self.down.target = if self.held { 1.0 } else { 0.0 };
        self.held = false;
        self.down.update(dt, self.style.base.omega().max(26.0));
        self.busy.target = if self.loading { 1.0 } else { 0.0 };
        self.busy.update(dt, self.style.base.omega().max(14.0));
        self.press.update(dt, 9.0);
        self.refusal.update(dt, 9.0);
        self.spinner.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
        let m = button_metrics_height(
            self.style.size,
            self.style.height,
            self.style.text_size,
            self.style.padding,
        );
        let mut r = self.rect(canvas.fonts);
        r.x += shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let focus = clamp01(self.focus.value);
        let press = clamp01(self.press.value.max(self.down.value));
        let busy = clamp01(self.busy.value);
        let scale = if self.style.base.reduced_motion {
            1.0
        } else {
            1.0 + self.style.focus_scale * focus - self.style.press_scale * press
        };
        list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
        let look = Look {
            focus,
            press,
            disabled: self.disabled,
        };
        let face = draw_button_face(
            canvas,
            theme,
            r,
            self.style.role,
            look,
            -1.0,
            self.style.on_page,
        );
        let content = face.content;
        let ink = face.ink;
        let icon_size = if self.style.icon_size > 0.0 {
            self.style.icon_size
        } else {
            m.text_size * 1.15
        };
        let glyph_size = if self.style.glyph_size > 0.0 {
            self.style.glyph_size
        } else {
            m.text_size * 1.3
        };
        let alone = self.style.loading_hides_label;
        // The spinner takes the icon's place; with no icon the label makes room
        // for it as it appears, so nothing jumps.
        let lead = if self.icon.is_some() {
            icon_size
        } else if alone {
            0.0
        } else {
            icon_size * busy
        };
        let lead_gap = if self.label.is_empty() {
            0.0
        } else {
            self.style.gap
                * (if self.icon.is_some() {
                    1.0
                } else if alone {
                    0.0
                } else {
                    busy
                })
        };
        let glyph_w = if self.glyph != Button::None {
            button_width(self.glyph, glyph_size)
        } else {
            0.0
        };
        let glyph_gap = if glyph_w > 0.0 { self.style.gap } else { 0.0 };
        let room = (content.w - 2.0 * m.padding - lead - lead_gap - glyph_w - glyph_gap).max(0.0);
        let text = fit_label(&paint, &self.label, m.text_size, room);
        let text_w = if self.label.is_empty() {
            0.0
        } else {
            paint.label_width(&text, m.text_size)
        };
        let total = lead + lead_gap + text_w + glyph_gap + glyph_w;
        let mut x = content.cx() - total * 0.5;
        let mut glyph_x = x + total - glyph_w;
        if self.style.justify != ButtonJustify::Center {
            x = content.x + m.padding;
            glyph_x = if self.style.justify == ButtonJustify::Between {
                content.x + content.w - m.padding - glyph_w
            } else {
                x + total - glyph_w
            };
        }
        let cy = content.cy();
        let lead_box = Rect::new(
            x + (lead - icon_size) * 0.5,
            cy - icon_size * 0.5,
            icon_size,
            icon_size,
        );
        list.push_opacity(if self.disabled { 0.4 } else { 1.0 });
        let words = if alone { 1.0 - busy } else { 1.0 };
        if words > 0.01 {
            list.push_opacity(words);
            if self.icon.is_some() && (alone || busy < 0.99) {
                list.push_opacity(if alone { 1.0 } else { 1.0 - busy });
                (self.icon.as_ref().unwrap())(canvas, lead_box, ink, focus);
                list.pop_opacity();
            }
            if !self.label.is_empty() {
                let text_x = x + lead + lead_gap;
                let baseline = baseline_for(cy, m.text_size);
                paint.label(&text, text_x, baseline, m.text_size, ink, Align::Left);
                if self.style.role == ButtonRole::Ghost {
                    list.rounded_rect(
                        Rect::new(text_x, baseline + m.text_size * 0.42, text_w, 2.0),
                        0.0,
                        ink.with_alpha(0.45),
                    );
                }
            }
            if glyph_w > 0.0 {
                draw_button(
                    list,
                    canvas.fonts,
                    &glyph_style_on(&face, self.style.glyph_tinted),
                    self.glyph,
                    glyph_x,
                    cy,
                    glyph_size,
                );
            }
            list.pop_opacity();
        }
        if busy > 0.01 {
            // The member keeps the phase; the copy takes today's look and place.
            let mut wheel = self.spinner;
            wheel.style.base.theme = *theme;
            wheel.style.base.reduced_motion = self.style.base.reduced_motion;
            wheel.style.kind = self.style.spinner;
            wheel.style.color = ink;
            wheel.style.size = icon_size;
            wheel.set_bounds(if alone {
                Rect::new(
                    content.cx() - icon_size * 0.5,
                    lead_box.y,
                    icon_size,
                    icon_size,
                )
            } else {
                lead_box
            });
            wheel.draw(canvas);
        }
        list.pop_opacity();
        list.pop_transform();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum IconButtonShape {
    /// the theme's own corners
    #[default]
    Square,
    /// a circle where the theme can draw one, its own corners elsewhere
    Round,
}

impl IconButtonShape {
    /// Every value, in order.
    pub const ALL: [Self; 2] = [Self::Square, Self::Round];
}

#[derive(Clone, Copy)]
pub struct IconButtonStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    pub role: ButtonRole,
    pub shape: IconButtonShape,
    /// 0: the smaller side of the bounds
    pub size: f32,
    /// the icon box, as a share of the size
    pub icon_scale: f32,
    /// see PushButtonStyle
    pub on_page: bool,
    /// confirm flips it and returns Event::changed
    pub toggle: bool,
    /// its role while it is on
    pub on_role: ButtonRole,
    /// languages with real depth hold an "on" button pushed in
    pub on_pressed: bool,
    pub badge_kind: Status,
    pub badge_height: f32,
    pub badge_text: f32,
    pub badge_max: i32,
    /// a rim around the badge in the surface colour
    pub badge_cutout: f32,
    pub tip_placement: TooltipPlacement,
    /// seconds of focus before the label shows
    pub tip_delay: f32,
    pub tip_size: f32,
    pub tip_inverted: bool,
    pub press_scale: f32,
    pub rumble: f32,
}

impl Default for IconButtonStyle {
    fn default() -> Self {
        Self {
            base: ComponentStyle::default(),
            role: ButtonRole::Secondary,
            shape: IconButtonShape::Square,
            size: 0.0,
            icon_scale: 0.46,
            on_page: true,
            toggle: false,
            on_role: ButtonRole::Primary,
            on_pressed: true,
            badge_kind: Status::Danger,
            badge_height: 26.0,
            badge_text: 16.0,
            badge_max: 99,
            badge_cutout: 0.0,
            tip_placement: TooltipPlacement::Above,
            tip_delay: 0.35,
            tip_size: 20.0,
            tip_inverted: true,
            press_scale: 0.05,
            rumble: 0.3,
        }
    }
}

/// A button that is only an icon: a toolbar action, a favourite star, a mute
/// switch. Its name lives in a tooltip that appears while it has the focus.
///
///   ui::IconButton mute;
///   mute.style.toggle = true;
///   mute.tip = "Mute";
///   mute.icon = [](ui::Canvas &c, const gfx::Rect &box, gfx::Color ink, float, float on) { ... };
///   mute.set_bounds({96, 400, 64, 64});
///   ...
///   if (mute.handle(input, feedback) == ui::Event::changed) set_muted(mute.on());
///   mute.update(dt);
///   mute.draw(canvas);
///   mute.draw_tooltip(canvas);   // after the things the label may cover
#[derive(Clone)]
pub struct IconButton {
    pub style: IconButtonStyle,
    pub icon: Option<Rc<dyn Fn(&Canvas<'_>, Rect, Color, f32, f32)>>,
    /// the tooltip; empty for none
    pub tip: String,
    bounds: Rect,
    active: bool,
    disabled: bool,
    on: bool,
    armed: bool,
    held: bool,
    focus: Spring,
    down: Spring,
    on_amount: Bounce,
    press: Pulse,
    /// the icon pops when a toggle flips
    flip: Pulse,
    refusal: Pulse,
    badge: Badge,
    tooltip: Tooltip,
}

impl Default for IconButton {
    fn default() -> Self {
        Self {
            style: IconButtonStyle::default(),
            icon: None,
            tip: String::new(),
            bounds: Rect::new(0.0, 0.0, 64.0, 64.0),
            active: false,
            disabled: false,
            on: false,
            armed: false,
            held: false,
            focus: Spring::default(),
            down: Spring::default(),
            on_amount: Bounce::default(),
            press: Pulse::default(),
            flip: Pulse::default(),
            refusal: Pulse::default(),
            badge: Badge::default(),
            tooltip: Tooltip::default(),
        }
    }
}

impl IconButton {
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.sync();
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The square the button is drawn in.
    pub fn rect(&self) -> Rect {
        let size = if self.style.size > 0.0 {
            self.style.size
        } else {
            self.bounds.w.min(self.bounds.h)
        };
        Rect::new(
            self.bounds.cx() - size * 0.5,
            self.bounds.cy() - size * 0.5,
            size,
            size,
        )
    }

    /// The area the tooltip must stay inside (the whole canvas by default).
    pub fn set_tip_bounds(&mut self, bounds: Rect) {
        self.tooltip.set_bounds(bounds);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.armed = false;
            self.held = false;
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// A count on its corner; 0 hides it.
    pub fn set_badge(&mut self, count: i32) {
        self.sync();
        self.badge.set_count(count);
    }

    pub fn badge(&self) -> i32 {
        self.badge.count()
    }

    /// Toggle state. snap skips the animation.
    pub fn set_on(&mut self, on: bool, snap: bool) {
        self.on = on;
        self.on_amount.target = if on { 1.0 } else { 0.0 };
        if snap {
            self.on_amount.snap(self.on_amount.target);
        }
    }

    pub fn on(&self) -> bool {
        self.on
    }

    pub fn handle(&mut self, input: &InputFrame, feedback: &mut Feedback) -> Event {
        let x = self.bounds.cx();
        if !input.is_held(Action::Confirm) || input.focus_lost {
            self.armed = false;
        }
        let mut event = Event::None;
        if input.is_pressed(Action::Confirm) {
            if self.disabled {
                return refuse(feedback, &self.style.base, input, &mut self.refusal, x);
            }
            self.armed = true;
            self.press.trigger(1.0);
            if self.style.base.sounds.rumble > 0.0 && self.style.rumble > 0.0 {
                feedback.rumble(self.style.rumble * self.style.base.sounds.rumble, 0.04);
            }
            if self.style.toggle {
                self.set_on(!self.on, false);
                if !self.style.base.reduced_motion {
                    self.flip.trigger(1.0);
                }
                // On sounds a little higher than off.
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.change,
                    x,
                    if self.on { 1.06 } else { 0.94 },
                    1.0,
                );
                event = Event::Changed;
            } else {
                play_cue(
                    feedback,
                    &self.style.base,
                    self.style.base.sounds.activate,
                    x,
                    1.0,
                    1.0,
                );
                event = Event::Activated;
            }
        }
        self.held = self.armed && !self.disabled;
        event
    }

    pub fn update(&mut self, dt: f32) {
        self.sync();
        self.focus.target = if self.active { 1.0 } else { 0.0 };
        self.focus.update(dt, self.style.base.omega().max(18.0));
        self.down.target = if self.held { 1.0 } else { 0.0 };
        self.held = false;
        self.down.update(dt, self.style.base.omega().max(26.0));
        self.on_amount.update(
            dt,
            self.style.base.omega().clamp(14.0, 60.0),
            self.style.base.damping(),
        );
        self.press.update(dt, 9.0);
        self.flip.update(dt, 7.0);
        self.refusal.update(dt, 9.0);
        self.badge.update(dt);
        if self.active && !self.tip.is_empty() {
            self.tooltip.show(self.rect(), self.tip.clone());
        } else {
            self.tooltip.hide();
        }
        self.tooltip.update(dt);
    }

    pub fn draw(&self, canvas: &Canvas<'_>) {
        let theme = &self.style.base.theme;
        let list = canvas.list;
        let mut r = self.rect();
        r.x += shake(self.refusal.value, canvas.time, 8.0, 9.0);
        let focus = clamp01(self.focus.value);
        let on = if self.style.toggle {
            clamp01(self.on_amount.value)
        } else {
            0.0
        };
        let mut press = clamp01(self.press.value.max(self.down.value));
        if self.style.on_pressed && physical(theme.style) {
            press = press.max(on);
        }
        let scale = if self.style.base.reduced_motion {
            1.0
        } else {
            1.0 - self.style.press_scale * self.press.value.max(self.down.value)
        };
        list.push_transform(scale, r.cx(), r.cy(), 0.0, 0.0);
        let look = Look {
            focus,
            press,
            disabled: self.disabled,
        };
        let role = if on > 0.5 {
            self.style.on_role
        } else {
            self.style.role
        };
        let face = draw_button_face(
            canvas,
            theme,
            r,
            role,
            look,
            icon_radius(theme, self.style.shape, r.w),
            self.style.on_page,
        );
        let size = r.w * self.style.icon_scale * (1.0 + 0.22 * self.flip.value);
        let box_ = Rect::new(
            face.content.cx() - size * 0.5,
            face.content.cy() - size * 0.5,
            size,
            size,
        );
        list.push_opacity(if self.disabled { 0.4 } else { 1.0 });
        if self.icon.is_some() {
            (self.icon.as_ref().unwrap())(canvas, box_, face.ink, focus, on);
        } else {
            list.circle(box_.cx(), box_.cy(), size * 0.22, face.ink);
        }
        list.pop_opacity();
        list.pop_transform();
        self.badge.draw(canvas);
    }

    pub fn draw_tooltip(&self, canvas: &Canvas<'_>) {
        self.tooltip.draw(canvas);
    }

    fn sync(&mut self) {
        let r = self.rect();

        self.badge.style.base.theme = self.style.base.theme;
        self.badge.style.base.reduced_motion = self.style.base.reduced_motion;
        self.badge.style.kind = self.style.badge_kind;
        self.badge.style.height = self.style.badge_height;
        self.badge.style.text_size = self.style.badge_text;
        self.badge.style.max_count = self.style.badge_max;
        self.badge.style.cutout = self.style.badge_cutout;
        self.badge.style.padding = 7.0;
        // On a circle the badge sits on the rim at half past one; on a box, on
        // its corner.
        let circle = icon_radius(&self.style.base.theme, self.style.shape, r.w) >= r.w * 0.5 - 0.5;
        let cx = if circle {
            r.cx() + r.w * 0.354
        } else {
            r.x + r.w - 2.0
        };
        let cy = if circle {
            r.cy() - r.w * 0.354
        } else {
            r.y + 2.0
        };
        self.badge.set_bounds(Rect::new(
            cx - 40.0,
            cy - self.style.badge_height * 0.5,
            80.0,
            self.style.badge_height,
        ));

        self.tooltip.style.base.theme = self.style.base.theme;
        self.tooltip.style.base.reduced_motion = self.style.base.reduced_motion;
        self.tooltip.style.placement = self.style.tip_placement;
        self.tooltip.style.delay = self.style.tip_delay;
        self.tooltip.style.text_size = self.style.tip_size;
        self.tooltip.style.inverted = self.style.tip_inverted;
    }
}

/// Languages whose buttons have a body that really goes down.
fn physical(style: SurfaceStyle) -> bool {
    style == SurfaceStyle::Hard || style == SurfaceStyle::Bevel || style == SurfaceStyle::Pixel
}

fn kind_of(role: ButtonRole) -> ButtonKind {
    if role == ButtonRole::Secondary {
        return ButtonKind::Secondary;
    }
    if role == ButtonRole::Ghost {
        ButtonKind::Ghost
    } else {
        ButtonKind::Primary
    }
}

/// The theme a role is drawn with: danger is the primary construction in the
/// danger colour, so every surface style keeps working; a radius override
/// becomes the theme's control radius.
fn themed(theme: &Theme, role: ButtonRole, radius: f32) -> Theme {
    let mut out = *theme;
    if role == ButtonRole::Danger && theme.style == SurfaceStyle::Sketch {
        // On paper the main button is a pale wash under a coloured pen; a
        // destructive one is the same in red, or its pen would be white.
        let paper = Color::new(theme.surface.r, theme.surface.g, theme.surface.b, 1.0);
        out.primary = mix(paper, theme.danger, 0.2);
        out.on_primary = mix(theme.danger, theme.text, 0.25);
    } else if role == ButtonRole::Danger {
        out.primary = theme.danger;
        out.on_primary = Painter::on(theme.danger);
    }
    if radius >= 0.0 {
        out.radius = radius;
    }
    out
}

/// Mirrors Painter::button: where the content sits and what colour it has.
fn face_of(theme: &Theme, r: Rect, role: ButtonRole, look: Look, on_page: bool) -> ButtonFace {
    let mut face = ButtonFace {
        content: r,
        radius: theme.radius.min(r.w.min(r.h) * 0.5),
        ..ButtonFace::default()
    };
    let press = clamp01(look.press);
    let page = Color::new(theme.page.r, theme.page.g, theme.page.b, 1.0);
    if role == ButtonRole::Ghost {
        let plain = theme.style == SurfaceStyle::Bevel || theme.style == SurfaceStyle::Pixel;
        let mut ink = if theme.style == SurfaceStyle::Sketch {
            theme.on_primary
        } else {
            theme.primary
        };
        if plain {
            ink = if on_page && theme.page_text.a > 0.0 {
                theme.page_text
            } else {
                theme.text
            };
        }
        face.ink = ink.with_alpha(1.0 - 0.35 * press);
        face.fill = if on_page {
            page
        } else {
            opaque_over(page, theme.surface)
        };
        return face;
    }
    match theme.style {
        SurfaceStyle::Hard => {
            face.content.x += theme.shadow_offset * press;
            face.content.y += theme.shadow_offset * press;
        }
        SurfaceStyle::Bevel => {
            if press > 0.5 {
                face.content.x += 2.0;
                face.content.y += 2.0;
            }
        }
        SurfaceStyle::Sketch => {
            face.content.y += 2.0 * press;
        }
        _ => {}
    }
    if role == ButtonRole::Secondary {
        face.ink = theme.on_secondary;
        face.fill = opaque_over(page, theme.secondary);
    } else if theme.style == SurfaceStyle::Glow {
        face.ink = theme.primary;
        face.fill = opaque_over(page, theme.surface);
    } else {
        face.ink = theme.on_primary;
        face.fill = opaque_over(page, theme.primary);
    }
    face
}

/// The corner an icon button of this shape gets.
fn icon_radius(theme: &Theme, shape: IconButtonShape, size: f32) -> f32 {
    if shape == IconButtonShape::Square {
        return -1.0;
    }
    if theme.corner == Corner::Chamfer {
        return size * 0.29;
    } // an octagon: a full cut would leave a diamond
    // Bevels, notches and pen strokes have no circle: they keep their corners.
    if theme.corner == Corner::Pixel
        || theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Sketch
    {
        return -1.0;
    }
    size * 0.5
}

fn baseline_for(cy: f32, size: f32) -> f32 {
    cy + size * 0.35
}
