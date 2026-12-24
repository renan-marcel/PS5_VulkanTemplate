// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Components: the controller glyph that stands for a logical action.
//!
//! ui/glyphs.rs draws physical buttons; screens and components think in
//! logical actions (core/input.rs). The Keyboard shows the button a shortcut
//! is bound to and the KeyBinder shows the button of every row, so both need
//! the same translation. The D-pad glyph has no directions of its own: the arm
//! that is meant stays bright and the other three are dimmed.

use crate::core::input::Action;
use crate::gfx::draw_list::{Color, Rect};
use crate::ui::components::component::Canvas;
use crate::ui::glyphs::{Button, GlyphStyle, button_width, draw_button};
use crate::ui::theme::Theme;

/// The button an action is on. Confirm and back are Cross and Circle unless
/// the player swapped them (pass the setting).
pub fn button_for(action: Action, swap_confirm: bool) -> Button {
    match action {
        Action::Up | Action::Down | Action::Left | Action::Right => Button::Dpad,
        Action::Confirm => {
            if swap_confirm {
                Button::Circle
            } else {
                Button::Cross
            }
        }
        Action::Back => {
            if swap_confirm {
                Button::Cross
            } else {
                Button::Circle
            }
        }
        Action::North => Button::Triangle,
        Action::West => Button::Square,
        Action::PagePrev => Button::L1,
        Action::PageNext => Button::R1,
        Action::JumpPrev => Button::L2,
        Action::JumpNext => Button::R2,
        Action::Menu => Button::Options,
        Action::Touch => Button::Touchpad,
        Action::L3 => Button::LeftStick,
        Action::R3 => Button::RightStick,
        _ => Button::None,
    }
}

/// The glyph colours that suit a theme's page.
pub fn glyph_style_for(theme: &Theme) -> GlyphStyle {
    if theme.dark {
        GlyphStyle::dark()
    } else {
        GlyphStyle::light()
    }
}

pub fn action_glyph_width(action: Action, size: f32, swap_confirm: bool) -> f32 {
    button_width(button_for(action, swap_confirm), size)
}

/// Draws the glyph of an action with its left edge at x, centred on cy.
pub fn draw_action_glyph(
    canvas: &Canvas<'_>,
    theme: &Theme,
    action: Action,
    x: f32,
    cy: f32,
    size: f32,
    swap_confirm: bool,
) {
    let button = button_for(action, swap_confirm);
    if button == Button::None {
        return;
    }
    let glyphs = glyph_style_for(theme);
    draw_button(canvas.list, canvas.fonts, &glyphs, button, x, cy, size);
    if button != Button::Dpad {
        return;
    }
    // The same arms draw_button drew (ui/glyphs.rs), veiled except for one.
    let cx = x + size * 0.5;
    let arm = size * 0.3;
    let thick = size * 0.2;
    let half = thick * 0.5;
    let veil = Color::new(glyphs.body.r, glyphs.body.g, glyphs.body.b, 0.72);
    if action != Action::Up {
        canvas
            .list
            .rounded_rect(Rect::new(cx - half, cy - arm, thick, arm - half), 0.0, veil);
    }
    if action != Action::Down {
        canvas.list.rounded_rect(
            Rect::new(cx - half, cy + half, thick, arm - half),
            0.0,
            veil,
        );
    }
    if action != Action::Left {
        canvas
            .list
            .rounded_rect(Rect::new(cx - arm, cy - half, arm - half, thick), 0.0, veil);
    }
    if action != Action::Right {
        canvas.list.rounded_rect(
            Rect::new(cx + half, cy - half, arm - half, thick),
            0.0,
            veil,
        );
    }
}
