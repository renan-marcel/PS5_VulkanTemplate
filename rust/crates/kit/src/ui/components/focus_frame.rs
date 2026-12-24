// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: the focus ring of a control that has an inside of its own.
//!
//! Painter::focus_ring adds a glow in the soft, gloss, glass and glow looks,
//! and a glow lights the inside of its rectangle as well as the outside. Drawn
//! over a control, as the painter's own widgets do, it washes out the text in
//! it. The form controls (Stepper, ChoicePicker, TextField) keep their inside
//! clean with the two helpers below: where the ring has a glow it goes under
//! the control, and where nothing opaque would then cover the glow's inside
//! only the ring's stroke is drawn.

use crate::core::tween::clamp01;
use crate::gfx::draw_list::Rect;
use crate::ui::components::component::Canvas;
use crate::ui::theme::{SurfaceStyle, Theme};
use crate::ui::widgets::Painter;

/// True when the ring must be drawn before the control instead of after it.
pub fn focus_frame_goes_under(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Soft
        || theme.style == SurfaceStyle::Gloss
        || theme.style == SurfaceStyle::Glass
        || theme.style == SurfaceStyle::Glow
}

/// The theme's focus ring around r at an opacity. solid says the control fills
/// r with something opaque after this call (a well); glass is never opaque.
pub fn focus_frame(
    canvas: &Canvas<'_>,
    theme: &Theme,
    r: Rect,
    radius: f32,
    amount: f32,
    solid: bool,
) {
    if amount <= 0.01 {
        return;
    }
    let paint = Painter::new(canvas.list, canvas.fonts, theme, canvas.glass);
    if !focus_frame_goes_under(theme) || solid && theme.style != SurfaceStyle::Glass {
        paint.focus_ring(r, radius, amount);
        return;
    }
    // The strokes of Painter::focus_ring, without the light.
    canvas.list.push_opacity(clamp01(amount));
    if theme.style == SurfaceStyle::Glow {
        paint.stroke(r.inset(-5.0), radius + 4.0, 2.0, theme.focus);
    } else {
        let reach = theme.focus_gap + theme.focus_width;
        paint.stroke(
            r.inset(-reach),
            if radius > 0.0 { radius + reach } else { 0.0 },
            theme.focus_width,
            theme.focus,
        );
    }
    canvas.list.pop_opacity();
}
