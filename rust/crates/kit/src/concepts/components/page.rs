// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library: the contract of one gallery page.
//!
//! The gallery (src/concepts/components.rs) owns the header, the theme, the
//! page switch and the hint row. A page owns a group of components: it lays
//! them out inside the area it is given, forwards input to the one that has
//! the focus, and shows what their style knobs do.

use crate::app::concept::TourStep;
use crate::core::input::InputFrame;
use crate::gfx::draw_list::Rect;
use crate::ui::components::component::Canvas;
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::Hint;
use crate::ui::theme::Theme;

/// Where a page draws, in virtual pixels. The header is above, the hints below.
pub const PAGE_AREA: Rect = Rect::new(96.0, 236.0, 1728.0, 716.0);
pub trait Page {
    fn title(&self) -> &'static str;

    fn summary(&self) -> &'static str;

    /// What Square currently shows ("Highlight: bar"); empty when the page has
    /// no variants.
    fn variant(&self) -> &'static str {
        ""
    }

    /// Give every component of the page this theme. Called once at start and
    /// again whenever the gallery's theme or the reduced-motion setting changes.
    fn restyle(&mut self, theme: &Theme, reduced_motion: bool);

    /// The page became visible: replay entrances, close anything modal.
    fn enter(&mut self) {}

    /// Every input except the gallery's own: L1/R1 and the touchpad (shell),
    /// L2/R2 (page) and Options (theme).
    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback);

    fn draw(&self, canvas: &Canvas<'_>);

    /// Drawn after the page and the gallery's header, under the hint row:
    /// scrims, dialogs, sheets and toasts go here.
    fn draw_modal(&self, canvas: &Canvas<'_>) {
        let _ = canvas;
    }

    fn hints(&self) -> &[Hint];

    /// Inputs that show the page off; the gallery appends "next page" itself.
    /// Leave the page as it was found (nothing open, first variant).
    fn tour(&self) -> &[TourStep] {
        &[]
    }
}
