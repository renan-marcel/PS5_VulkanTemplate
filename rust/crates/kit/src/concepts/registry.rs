// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! The list of UI designs, in switcher order.

use crate::app::concept::{Concept, Context};
use crate::concepts::{
    aurora::make_aurora, boot::make_boot, carousel::make_carousel, components::make_components,
    constellation::make_constellation, dashboard::make_dashboard, editorial::make_editorial,
    files::make_files, hud::make_hud, inventory::make_inventory, keyboard::make_keyboard,
    neon::make_neon, paper::make_paper, player::make_player, radial::make_radial,
    settings::make_settings, store::make_store, terminal::make_terminal, themes::make_themes,
    toolbox::make_toolbox, trophies::make_trophies,
};
use alloc::boxed::Box;

/// Creates a design.
pub type Factory = fn(&Context) -> Box<dyn Concept>;

/// How many designs there are.
pub const DESIGN_COUNT: usize = DESIGNS.len();

/// Every design.
pub const DESIGNS: &[Factory] = &[
    make_aurora,
    make_paper,
    make_neon,
    make_editorial,
    make_carousel,
    make_radial,
    make_hud,
    make_dashboard,
    make_player,
    make_keyboard,
    make_constellation,
    make_terminal,
    make_store,
    make_trophies,
    make_files,
    make_inventory,
    make_boot,
    make_settings,
    make_themes,
    make_components,
    make_toolbox,
];
