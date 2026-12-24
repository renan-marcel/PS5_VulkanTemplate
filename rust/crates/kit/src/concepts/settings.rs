// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Control Room": a settings screen whose controls are real.
//!
//! A rail of categories on the left, the rows of the active one in a panel on
//! the right. Every control edits the live settings of the app, so volumes,
//! the button swap, the hint size and "Reduce motion" answer on the frame of
//! the press. It is the kit's widget reference: slider, stepper, toggle, action
//! row, confirm dialog and toast. What makes it feel finished:
//!
//!   - one focus rectangle for the whole screen: a spring that travels between
//!     the rail and the rows and changes size on the way, so the eye never has
//!     to search for where the focus went;
//!   - controls never jump: a slider's fill and a switch's thumb chase the
//!     value with springs, a stepper's text leaves and arrives in the direction
//!     of travel, and all of that also plays when "Reset" changes ten values
//!     at once;
//!   - sound carries the value: a slider rises in pitch as it fills, a switch
//!     sounds higher on than off, and the ends of a range refuse softly;
//!   - the rows of a category arrive staggered and the old ones fade first,
//!     the description under them cross-fades, and so do the button hints,
//!     which show Circle for "confirm" the moment the buttons are swapped;
//!   - each category ends in a small live preview of what its rows change;
//!   - the destructive action asks first, in a frosted dialog that focuses
//!     "Cancel", and a "Saved" toast appears once per burst of changes, after
//!     the app has written the file.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{Cue, SoundSet};
use crate::concepts::registry::DESIGN_COUNT;
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::settings::Settings;
use crate::core::tween::{
    Bounce, Spring, Timer, clamp01, cubic_in, lerp, quint_out, smoothstep, stagger,
};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::{FontRef, paragraph, text};
use crate::ui::glyphs::{Button, GlyphStyle, Hint, HintLayout, draw_button, draw_hints};
use crate::ui::motion::{Pulse, SpringRect, breathe, pan_for_x, shake};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::f32::consts::PI;

const INK: Color = Color::rgb(0xe9f3f1, 1.0);
const ACCENT: Color = Color::rgb(0x5ee6c8, 1.0);
const DANGER: Color = Color::rgb(0xff8f8f, 1.0);
/// text on bright surfaces, scrims
const DEEP: Color = Color::rgb(0x0a171d, 1.0);
/// the panel
const SURFACE: Color = Color::rgb(0x13242c, 1.0);
const CLEAR: Color = Color::rgb(0x000000, 0.0);
const MARGIN: f32 = 96.0;
/// rows, rail items, cards, the focus
const RADIUS: f32 = 18.0;
/// the panel and the dialog
const PANEL_RADIUS: f32 = 28.0;
const RAIL_W: f32 = 372.0;
const RAIL_Y: f32 = 236.0;
const RAIL_H: f32 = 72.0;
const RAIL_PITCH: f32 = 84.0;
const PANEL: Rect = Rect::new(504.0, 236.0, 1320.0, 692.0);
/// panel edge to a row
const PANEL_PAD: f32 = 24.0;
/// row edge to its label and control
const ROW_PAD: f32 = 28.0;
const ROWS_Y: f32 = PANEL.y + 104.0;
const ROW_H: f32 = 72.0;
const ROW_PITCH: f32 = 80.0;
/// hairline above the description
const FOOTER_Y: f32 = PANEL.y + PANEL.h - 84.0;
const TILE_H: f32 = 172.0;
const TILE_GAP: f32 = 16.0;
const SLIDER_W: f32 = 440.0;
const TOGGLE_W: f32 = 84.0;
const TOGGLE_H: f32 = 44.0;
/// chevron to chevron
const STEPPER_W: f32 = 300.0;
const DIALOG: Rect = Rect::new(560.0, 348.0, 800.0, 384.0);
/// The shell writes the settings file 0.75 s after the last change. The toast
/// waits a little longer, so "Saved" is said after the write, not before.
const SAVE_DELAY: f32 = 0.8;
const TOAST_SECONDS: f32 = 2.0;
static TECHNIQUES: [&str; 6] = [
    "Live settings: every control edits app::Context::settings and applies at once",
    "One spring focus rectangle that travels between the rail and the rows",
    "Slider, stepper, toggle and action row built from DrawList shapes and springs",
    "Value-pitched slider cues, soft refusals at the ends of every range",
    "Staggered cross-fade of rows, description and button hints on every change",
    "Frosted confirm dialog that focuses Cancel, and one Saved toast per burst",
];
/// The tour changes values to show the controls working, then puts each one
/// back: on the console it runs against the player's real settings.
static TOUR: [TourStep; 18] = [
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: 0,
        nav: Direction::Left,
        capture: "audio",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Left,
        capture: "display",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "controller",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::JumpNext),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 2.6,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "about",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "reset",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Back),
        ..TourStep::DEFAULT
    },
];
/// One editable value. Two rows may show the same field (hint size appears
/// under Display and under Accessibility), so the animation state of a control
/// belongs to the field, not to the row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    #[default]
    Music,
    Effects,
    Menu,
    Resolution,
    Overlay,
    HintSize,
    Swap,
    Vibration,
    LightBar,
    ReduceMotion,
    Reset,
    Count,
}

impl Field {
    /// Every value, in order.
    const ALL: [Self; 12] = [
        Self::Music,
        Self::Effects,
        Self::Menu,
        Self::Resolution,
        Self::Overlay,
        Self::HintSize,
        Self::Swap,
        Self::Vibration,
        Self::LightBar,
        Self::ReduceMotion,
        Self::Reset,
        Self::Count,
    ];
}

const FIELD_COUNT: usize = Field::Count as usize;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// 0..10, left and right
    #[default]
    Slider,
    /// a few named choices, left and right
    Stepper,
    /// on or off, confirm
    Toggle,
    /// confirm opens the dialog
    Action,
}

#[derive(Clone, Copy, Default)]
struct Row {
    label: &'static str,
    /// shown under the rows while this one is focused
    description: &'static str,
    kind: Kind,
    field: Field,
}

#[derive(Clone, Copy, Default)]
struct Category<'a> {
    name: &'static str,
    /// shown under the rows while the rail is focused
    summary: &'static str,
    rows: &'a [Row],
    count: i32,
}

const HINT_SIZE_HELP: &str = "How large the button hints at the bottom of the screen are.";
static AUDIO_ROWS: [Row; 3] = [
    Row {
        label: "Music volume",
        description: "How loud the background music plays.",
        kind: Kind::Slider,
        field: Field::Music,
    },
    Row {
        label: "Effects volume",
        description: "Sounds with weight: launches, fanfares and everything inside a game.",
        kind: Kind::Slider,
        field: Field::Effects,
    },
    Row {
        label: "Menu sounds volume",
        description: "Focus ticks, confirmations and the other sounds of the interface.",
        kind: Kind::Slider,
        field: Field::Menu,
    },
];
static DISPLAY_ROWS: [Row; 3] = [
    Row {
        label: "Resolution",
        description: "The picture sent to the TV. Applies the next time the app starts.",
        kind: Kind::Stepper,
        field: Field::Resolution,
    },
    Row {
        label: "Show performance overlay",
        description: "Frame rate, frame time and draw counts in the bottom-left corner.",
        kind: Kind::Toggle,
        field: Field::Overlay,
    },
    Row {
        label: "Hint size",
        description: HINT_SIZE_HELP,
        kind: Kind::Stepper,
        field: Field::HintSize,
    },
];
static CONTROLLER_ROWS: [Row; 3] = [
    Row {
        label: "Swap Cross and Circle",
        description: "Circle confirms and Cross goes back, everywhere in the app.",
        kind: Kind::Toggle,
        field: Field::Swap,
    },
    Row {
        label: "Vibration",
        description: "A short rumble when something is refused and on big moments.",
        kind: Kind::Toggle,
        field: Field::Vibration,
    },
    Row {
        label: "Light bar follows the design",
        description: "The controller's light takes the accent colour of the design.",
        kind: Kind::Toggle,
        field: Field::LightBar,
    },
];
static ACCESS_ROWS: [Row; 2] = [
    Row {
        label: "Reduce motion",
        description: "Replaces slides, zooms and overshoot with short fades.",
        kind: Kind::Toggle,
        field: Field::ReduceMotion,
    },
    Row {
        label: "Hint size",
        description: HINT_SIZE_HELP,
        kind: Kind::Stepper,
        field: Field::HintSize,
    },
];
static ABOUT_ROWS: [Row; 1] = [Row {
    label: "Reset all settings",
    description: "Returns every option on these pages to its default value.",
    kind: Kind::Action,
    field: Field::Reset,
}];
const ABOUT: i32 = 4;
static CATEGORIES: [Category<'static>; 5] = [
    Category {
        name: "Audio",
        summary: "Balance music, effects and menu sounds.",
        rows: &AUDIO_ROWS,
        count: 3,
    },
    Category {
        name: "Display",
        summary: "Resolution, the performance overlay and the size of the hints.",
        rows: &DISPLAY_ROWS,
        count: 3,
    },
    Category {
        name: "Controller",
        summary: "Button layout, vibration and the light bar.",
        rows: &CONTROLLER_ROWS,
        count: 3,
    },
    Category {
        name: "Accessibility",
        summary: "Make the interface calmer and easier to read.",
        rows: &ACCESS_ROWS,
        count: 2,
    },
    Category {
        name: "About",
        summary: "What this app is, and the way back to its defaults.",
        rows: &ABOUT_ROWS,
        count: 1,
    },
];
const CATEGORY_COUNT: i32 = 5;
static HINT_SIZES: [&str; 3] = ["Small", "Medium", "Large"];
static MOTION_NOTES: [&str; 4] = [
    "Screens, panels and rows fade instead of sliding",
    "The backdrop and the idle glows hold still",
    "Switches and dialogs settle without overshoot",
    "Sounds and the focus highlight work exactly as before",
];
/// What the hint row offers; one mode per focus context so it can cross-fade.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum HintMode {
    #[default]
    Rail,
    Slider,
    Stepper,
    ToggleOff,
    ToggleOn,
    Action,
    Dialog,
}

/// The animation state of one field's control.
#[derive(Clone, Copy)]
struct Control {
    /// the value the animations last reacted to
    seen: i32,
    /// ... and the one before, for the stepper's cross-fade
    previous: i32,
    /// +1 when the value last rose, -1 when it fell
    direction: f32,
    /// slider fill, toggle track colour
    level: Spring,
    /// toggle thumb: overshoots a little
    thumb: Bounce,
    /// stepper text leaving and arriving
    change: Timer,
    /// the nudge of a chevron or thumb on the press
    press: Pulse,
}

impl Control {
    /// The values it starts with.
    const DEFAULT: Self = Self {
        seen: 0,
        previous: 0,
        direction: 1.0,
        level: Spring::DEFAULT,
        thumb: Bounce::DEFAULT,
        change: Timer::DEFAULT,
        press: Pulse::DEFAULT,
    };
}

impl Default for Control {
    fn default() -> Self {
        Self::DEFAULT
    }
}

fn as_float(value: i32) -> f32 {
    value as f32
}

fn rail_rect(category: i32) -> Rect {
    Rect::new(
        MARGIN,
        RAIL_Y + as_float(category) * RAIL_PITCH,
        RAIL_W,
        RAIL_H,
    )
}

fn row_rect(category: i32, row: i32) -> Rect {
    let mut y = ROWS_Y + as_float(row) * ROW_PITCH;
    if category == ABOUT {
        y += 2.0 * (TILE_H + TILE_GAP) + 8.0;
    } // the action sits under the fact tiles
    Rect::new(PANEL.x + PANEL_PAD, y, PANEL.w - 2.0 * PANEL_PAD, ROW_H)
}

/// Baseline that centres a line of the given size on cy.
fn centred(cy: f32, size: f32) -> f32 {
    cy + 0.35 * size
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum SettingsDesignColumn {
    #[default]
    Rail,
    Rows,
}

struct SettingsDesign {
    context: Context,
    /// the resolution the app is running at
    start_resolution: i32,
    /// seconds since enter(): drives the entrance
    age: f32,
    /// free-running: refusal shakes
    clock: f32,
    /// backdrop and idle glow; stops under "Reduce motion"
    drift: f32,
    column: SettingsDesignColumn,
    category: i32,
    /// the last focused row of each category
    row: [i32; CATEGORY_COUNT as usize],
    /// the one highlight of the screen
    focus: SpringRect,
    /// y of the active category's plate
    marker: Spring,
    refuse: Pulse,
    /// the category whose rows are fading out
    previous: i32,
    /// +1 when the new category is further down
    change_direction: f32,
    leave: Timer,
    /// entrance clock of the rows shown now
    content_age: f32,
    controls: [Control; FIELD_COUNT],
    /// 0 small .. 2 large, eased
    hint_scale: Spring,
    /// the pad preview's waves when vibration is turned on
    rumble_show: Pulse,
    footer_shown: &'static str,
    footer_previous: &'static str,
    footer: Timer,
    hints_shown: HintMode,
    hints_previous: HintMode,
    hints: Timer,
    dialog_open: bool,
    dialog: Spring,
    /// 0 Cancel, 1 Reset
    choice: i32,
    choice_position: Spring,
    /// counts down from the last change to the toast
    save_wait: f32,
    /// seconds the toast stays up
    toast_left: f32,
    /// seconds since it appeared: draws the check mark
    toast_age: f32,
    pending_message: &'static str,
    toast_message: &'static str,
    toast: Spring,
}

impl SettingsDesign {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            start_resolution: context.settings.get().resolution,
            age: 0.0,
            clock: 0.0,
            drift: 0.0,
            column: SettingsDesignColumn::Rail,
            category: 0,
            row: [0; 5],
            focus: SpringRect::default(),
            marker: Spring::default(),
            refuse: Pulse::default(),
            previous: 0,
            change_direction: 1.0,
            leave: Timer::default(),
            content_age: 0.0,
            controls: [Control::DEFAULT; FIELD_COUNT],
            hint_scale: Spring::default(),
            rumble_show: Pulse::default(),
            footer_shown: "",
            footer_previous: "",
            footer: Timer::default(),
            hints_shown: HintMode::Rail,
            hints_previous: HintMode::Rail,
            hints: Timer::default(),
            dialog_open: false,
            dialog: Spring::default(),
            choice: 0,
            choice_position: Spring::default(),
            save_wait: 0.0,
            toast_left: 0.0,
            toast_age: 10.0,
            pending_message: "Saved",
            toast_message: "Saved",
            toast: Spring::default(),
        };
        for i in 0..FIELD_COUNT {
            let value = this.value(Field::ALL[i]);
            let control = &mut this.controls[i];
            control.previous = value;
            control.seen = value;
            control.level.snap(as_float(control.seen));
            control.thumb.snap(as_float(control.seen));
        }
        this.focus.snap(rail_rect(0));
        this.marker.snap(rail_rect(0).y);
        this.hint_scale
            .snap(as_float(context.settings.get().hint_size));
        let value = this.footer_text();
        this.footer_previous = value;
        this.footer_shown = value;
        this
    }

    fn value(&self, field: Field) -> i32 {
        let s = self.context.settings.get();
        match field {
            Field::Music => s.music_volume,
            Field::Effects => s.sfx_volume,
            Field::Menu => s.ui_volume,
            Field::Resolution => s.resolution,
            Field::Overlay => {
                if s.show_fps {
                    1
                } else {
                    0
                }
            }
            Field::HintSize => s.hint_size,
            Field::Swap => {
                if s.swap_confirm {
                    1
                } else {
                    0
                }
            }
            Field::Vibration => {
                if s.haptics {
                    1
                } else {
                    0
                }
            }
            Field::LightBar => {
                if s.light_bar {
                    1
                } else {
                    0
                }
            }
            Field::ReduceMotion => {
                if s.reduced_motion {
                    1
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    fn limit(field: Field) -> i32 {
        match field {
            Field::Music | Field::Effects | Field::Menu => 10,
            Field::Resolution => Settings::RESOLUTION_COUNT - 1,
            Field::HintSize => 2,
            _ => 1,
        }
    }

    /// Writes a field and tells the app, which applies and saves it.
    fn store(&mut self, field: Field, next: i32) {
        match field {
            Field::Music => {
                self.context.change(|settings| settings.music_volume = next);
            }
            Field::Effects => {
                self.context.change(|settings| settings.sfx_volume = next);
            }
            Field::Menu => {
                self.context.change(|settings| settings.ui_volume = next);
            }
            Field::Resolution => {
                self.context.change(|settings| settings.resolution = next);
            }
            Field::Overlay => {
                self.context
                    .change(|settings| settings.show_fps = next != 0);
            }
            Field::HintSize => {
                self.context.change(|settings| settings.hint_size = next);
            }
            Field::Swap => {
                self.context
                    .change(|settings| settings.swap_confirm = next != 0);
            }
            Field::Vibration => {
                self.context.change(|settings| settings.haptics = next != 0);
            }
            Field::LightBar => {
                self.context
                    .change(|settings| settings.light_bar = next != 0);
            }
            Field::ReduceMotion => {
                self.context
                    .change(|settings| settings.reduced_motion = next != 0);
            }
            _ => {
                return;
            }
        }
        self.mark_changed("Saved");
    }

    fn mark_changed(&mut self, message: &'static str) {
        self.context.settings_changed.set(true);
        // Restarting the wait on every change is what makes a held slider
        // produce one toast when it comes to rest, not one per step.
        self.save_wait = SAVE_DELAY;
        self.pending_message = message;
    }

    fn choice_text(field: Field, index: i32) -> &'static str {
        if field == Field::Resolution {
            return Settings::RESOLUTIONS
                [index.max(0).min(Settings::RESOLUTION_COUNT - 1) as usize]
                .label;
        }
        HINT_SIZES[index.clamp(0, 2) as usize]
    }

    fn control(&self, field: Field) -> &Control {
        &self.controls[field as usize]
    }

    fn control_mut(&mut self, field: Field) -> &mut Control {
        &mut self.controls[field as usize]
    }

    fn focused_row(&self) -> &Row {
        &CATEGORIES[self.category as usize].rows[self.row[self.category as usize] as usize]
    }

    /// 1 when things may slide and overshoot, 0 under "Reduce motion".
    fn travel(&self) -> f32 {
        if self.context.settings.get().reduced_motion {
            0.0
        } else {
            1.0
        }
    }

    /// Cross, unless the player swapped the buttons a moment ago on this screen.
    fn confirm_button(&self) -> Button {
        if self.context.settings.get().swap_confirm {
            Button::Circle
        } else {
            Button::Cross
        }
    }

    fn back_button(&self) -> Button {
        if self.context.settings.get().swap_confirm {
            Button::Cross
        } else {
            Button::Circle
        }
    }

    fn footer_text(&self) -> &'static str {
        if self.column == SettingsDesignColumn::Rail {
            CATEGORIES[self.category as usize].summary
        } else {
            self.focused_row().description
        }
    }

    fn hint_mode(&self) -> HintMode {
        if self.dialog_open {
            return HintMode::Dialog;
        }
        if self.column == SettingsDesignColumn::Rail {
            return HintMode::Rail;
        }
        let row = self.focused_row();
        match row.kind {
            Kind::Slider => HintMode::Slider,
            Kind::Stepper => HintMode::Stepper,
            Kind::Toggle => {
                if self.value(row.field) != 0 {
                    HintMode::ToggleOn
                } else {
                    HintMode::ToggleOff
                }
            }
            _ => HintMode::Action,
        }
    }

    fn refuse(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav_repeat {
            return;
        } // holding a direction against an edge is not a mistake
        feedback.play(Cue::Error, 1.0, 0.0, 0.6);
        feedback.rumble(0.25, 0.05);
        self.refuse.trigger(1.0);
    }

    fn show_category(&mut self, next: i32, feedback: &mut Feedback) {
        self.previous = self.category;
        self.change_direction = if next > self.category { 1.0 } else { -1.0 };
        self.category = next;
        // The new page starts as the old one is fading, so the panel is
        // never empty and two titles are never readable in the same place.
        self.leave
            .start(if self.context.settings.get().reduced_motion {
                0.1
            } else {
                0.14
            });
        self.content_age = -0.06;
        // Categories sound like steps of a scale, lower down the rail.
        feedback.play(
            Cue::Tab,
            1.1 - 0.045 * as_float(next),
            pan_for_x(rail_rect(next).cx()),
            1.0,
        );
    }

    fn step_category(&mut self, delta: i32, input: &InputFrame, feedback: &mut Feedback) {
        let next = self.category + delta;
        if !(0..CATEGORY_COUNT).contains(&next) {
            self.refuse(input, feedback);
        } else {
            self.show_category(next, feedback);
        }
    }

    fn update_screen(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::JumpPrev) {
            self.step_category(-1, input, feedback);
        } else if input.is_pressed(Action::JumpNext) {
            self.step_category(1, input, feedback);
        } else if self.column == SettingsDesignColumn::Rail {
            self.update_rail(input, feedback);
        } else {
            self.update_rows(input, feedback);
        }
    }

    fn update_rail(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        match input.nav {
            Direction::Up => {
                self.step_category(-1, input, feedback);
            }
            Direction::Down => {
                self.step_category(1, input, feedback);
            }
            Direction::Right => {
                self.enter_rows(feedback, Cue::Focus);
            }
            Direction::Left => {
                self.refuse(input, feedback);
            }
            Direction::None => {}
        }
        if input.is_pressed(Action::Confirm) {
            self.enter_rows(feedback, Cue::Select);
        }
    }

    fn enter_rows(&mut self, feedback: &mut Feedback, cue: Cue) {
        if self.column == SettingsDesignColumn::Rows {
            return;
        }
        self.column = SettingsDesignColumn::Rows;
        feedback.play(cue, 1.0, pan_for_x(PANEL.cx()), 1.0);
    }

    fn leave_rows(&mut self, feedback: &mut Feedback, cue: Cue) {
        self.column = SettingsDesignColumn::Rail;
        feedback.play(cue, 1.0, pan_for_x(rail_rect(self.category).cx()), 1.0);
    }

    fn update_rows(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let category = &CATEGORIES[self.category as usize];

        let current = &category.rows[self.row[self.category as usize] as usize];
        let adjustable = current.kind == Kind::Slider || current.kind == Kind::Stepper;
        'done1: {
            match input.nav {
                Direction::Up | Direction::Down => {
                    let next = self.row[self.category as usize]
                        + (if input.nav == Direction::Down { 1 } else { -1 });
                    if next < 0 || next >= category.count {
                        self.refuse(input, feedback);
                        break 'done1;
                    }
                    self.row[self.category as usize] = next;
                    feedback.play(
                        Cue::Focus,
                        1.04 - 0.03 * as_float(next),
                        pan_for_x(PANEL.cx()),
                        1.0,
                    );
                }
                Direction::Left => {
                    if adjustable {
                        self.adjust(current, -1, input, feedback);
                    } else {
                        self.leave_rows(feedback, Cue::Focus);
                    }
                }
                Direction::Right => {
                    if adjustable {
                        self.adjust(current, 1, input, feedback);
                    } else {
                        self.refuse(input, feedback);
                    }
                }
                Direction::None => {}
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.activate(
                &category.rows[self.row[self.category as usize] as usize],
                feedback,
            );
        }
        if input.is_pressed(Action::Back) {
            self.leave_rows(feedback, Cue::Back);
        }
    }

    /// Left or right on a slider or a stepper: one step, or a soft refusal.
    fn adjust(&mut self, row: &Row, delta: i32, input: &InputFrame, feedback: &mut Feedback) {
        let next = self.value(row.field) + delta;
        self.control_mut(row.field).direction = as_float(delta); // also aims the nudge of a refusal
        if next < 0 || next > Self::limit(row.field) {
            self.refuse(input, feedback);
            return;
        }
        self.store(row.field, next);
        self.control_mut(row.field).press.trigger(1.0);
        let pan = pan_for_x(self.control_x(row, next));
        if row.kind == Kind::Slider {
            feedback.play(Cue::Slider, 0.85 + 0.04 * as_float(next), pan, 1.0);
        } else {
            feedback.play(Cue::Slider, 0.94 + 0.06 * as_float(next), pan, 1.0);
        }
    }

    fn activate(&mut self, row: &Row, feedback: &mut Feedback) {
        match row.kind {
            Kind::Toggle => {
                let on = self.value(row.field) == 0;
                self.store(row.field, if on { 1 } else { 0 });
                self.control_mut(row.field).press.trigger(1.0);
                feedback.play(
                    Cue::Toggle,
                    if on { 1.06 } else { 0.94 },
                    pan_for_x(self.control_x(row, if on { 1 } else { 0 })),
                    1.0,
                );
                if row.field == Field::Vibration && on {
                    // The setting demonstrates itself: this is what was turned on.
                    feedback.rumble(0.55, 0.14);
                    self.rumble_show.trigger(1.0);
                }
            }
            Kind::Stepper => {
                // Confirm walks the choices forward and wraps: a one-button way
                // through a short list.
                let next = (self.value(row.field) + 1) % (Self::limit(row.field) + 1);
                self.store(row.field, next);
                self.control_mut(row.field).press.trigger(1.0);
                self.control_mut(row.field).direction = 1.0;
                feedback.play(
                    Cue::Slider,
                    0.94 + 0.06 * as_float(next),
                    pan_for_x(self.control_x(row, next)),
                    1.0,
                );
            }
            Kind::Action => {
                self.dialog_open = true;
                self.choice = 0;
                self.choice_position.snap(0.0);
                feedback.play(Cue::ModalOpen, 1.0, 0.0, 1.0);
            }
            Kind::Slider => {}
        }
    }

    fn update_dialog(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Left || input.nav == Direction::Right {
            let next = if input.nav == Direction::Right { 1 } else { 0 };
            if next != self.choice {
                self.choice = next;
                feedback.play(Cue::Focus, 1.0, if next == 1 { 0.2 } else { -0.2 }, 1.0);
            } else {
                self.refuse(input, feedback);
            }
        }
        if input.is_pressed(Action::Confirm) {
            self.dialog_open = false;
            if self.choice == 1 {
                self.reset_settings();
                feedback.play(Cue::Select, 1.0, 0.0, 1.0);
                feedback.rumble(0.4, 0.1);
            } else {
                feedback.play(Cue::ModalClose, 1.0, 0.0, 1.0);
            }
        } else if input.is_pressed(Action::Back) {
            self.dialog_open = false;
            feedback.play(Cue::Back, 1.0, 0.0, 1.0);
        }
    }

    fn reset_settings(&mut self) {
        // Which design the app opens with is the shell's business, not a
        // preference shown on this screen: it survives the reset.
        let design = self.context.settings.get().concept_index;
        self.context.settings.set(Settings::default());
        self.context
            .change(|settings| settings.concept_index = design);
        self.mark_changed("Defaults restored");
    }

    fn update_toast(&mut self, dt: f32, feedback: &mut Feedback) {
        self.toast_left = (self.toast_left - dt).max(0.0);
        self.toast_age += dt;
        if self.save_wait <= 0.0 {
            return;
        }
        self.save_wait -= dt;
        if self.save_wait > 0.0 {
            return;
        }
        // A toast that is still up is only kept up: one chime per burst.
        if self.toast_left <= 0.0 || self.toast_message != self.pending_message {
            feedback.play(Cue::Saved, 1.0, 0.4, 1.0);
            self.toast_age = 0.0;
        }
        self.toast_message = self.pending_message;
        self.toast_left = TOAST_SECONDS;
    }

    fn animate_controls(&mut self, dt: f32, calm: bool) {
        for i in 0..FIELD_COUNT {
            // Reacting to the value, not to the button, means a reset (or any
            // change from outside) animates exactly like a press.
            let now = self.value(Field::ALL[i]);
            let state = &mut self.controls[i];
            if now != state.seen {
                if state.press.value <= 0.0 {
                    state.direction = if now > state.seen { 1.0 } else { -1.0 };
                }
                state.previous = state.seen;
                state.seen = now;
                state.change.start(if calm { 0.12 } else { 0.26 });
            }
            state.level.target = as_float(now);
            state.level.update(dt, if calm { 40.0 } else { 18.0 });
            state.thumb.target = as_float(now);
            state.thumb.update(dt, 22.0, if calm { 1.0 } else { 0.6 });
            state.change.update(dt);
            state.press.update(dt, 10.0);
        }
    }

    fn control_right(row: Rect) -> f32 {
        row.x + row.w - ROW_PAD
    }

    /// Where the moving part of a row's control is, for stereo placement.
    fn control_x(&self, row: &Row, at: i32) -> f32 {
        let right = Self::control_right(row_rect(self.category, self.row[self.category as usize]));
        if row.kind == Kind::Slider {
            return right - 76.0 - SLIDER_W + SLIDER_W * as_float(at) / 10.0;
        }
        if row.kind == Kind::Stepper {
            return right - STEPPER_W * 0.5;
        }
        right - TOGGLE_W * 0.5
    }

    fn draw_header(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 0, 0.06, 0.5);
        let lift = 14.0 * (1.0 - in_) * self.travel();
        list.push_opacity(in_);
        text(
            list,
            &fonts.semibold,
            "CONTROL ROOM",
            MARGIN + 2.0,
            118.0 - lift,
            18.0,
            ACCENT,
            Align::Left,
            4.0,
        );
        text(
            list,
            &fonts.display,
            "Settings",
            MARGIN - 3.0,
            186.0 - lift,
            64.0,
            INK,
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    /// The marker of the active category: a quiet plate that glides along the
    /// rail. It stays when the focus rectangle moves into the rows, so the
    /// rail always says which page the panel shows.
    fn draw_rail(&self, list: &DrawList) {
        let in_ = stagger(self.age, 1, 0.05, 0.45);
        let plate = Rect::new(MARGIN, self.marker.value, RAIL_W, RAIL_H);
        list.rounded_rect(plate, RADIUS, INK.with_alpha(0.06 * in_));
        let note_in = stagger(self.age, 8, 0.07, 0.5);
        list.push_opacity(note_in);
        list.circle(MARGIN + 6.0, 866.0, 4.0, ACCENT);
        paragraph(
            list,
            &self.context.fonts.regular,
            "Changes apply at once and are saved for you.",
            MARGIN + 24.0,
            874.0,
            22.0,
            RAIL_W - 40.0,
            32.0,
            INK.with_alpha(0.55),
            2,
            Align::Left,
        );
        list.pop_opacity();
    }

    /// Icons and names are drawn after the focus rectangle so they sit on it.
    fn draw_rail_labels(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        for i in 0..CATEGORY_COUNT {
            let in_ = stagger(self.age, 1 + i, 0.05, 0.45);
            let r = rail_rect(i);
            let active = i == self.category;
            let x = r.x - 28.0 * (1.0 - in_) * self.travel();
            list.push_opacity(in_);
            Self::draw_icon(
                list,
                i,
                x + 46.0,
                r.cy(),
                if active { ACCENT } else { INK.with_alpha(0.6) },
            );
            text(
                list,
                if active {
                    &fonts.semibold
                } else {
                    &fonts.regular
                },
                CATEGORIES[i as usize].name,
                x + 88.0,
                centred(r.cy(), 28.0),
                28.0,
                INK.with_alpha(if active { 1.0 } else { 0.68 }),
                Align::Left,
                0.0,
            );
            list.pop_opacity();
        }
        // The marker's accent bar rides on the plate's left edge.
        list.rounded_rect(
            Rect::new(MARGIN + 8.0, self.marker.value + 20.0, 4.0, RAIL_H - 40.0),
            2.0,
            ACCENT.with_alpha(stagger(self.age, 1, 0.05, 0.45)),
        );
    }

    fn draw_icon(list: &DrawList, category: i32, cx: f32, cy: f32, ink: Color) {
        match category {
            0 => {
                list.rounded_rect(Rect::new(cx - 15.0, cy - 5.0, 8.0, 10.0), 2.0, ink);
                let cone = [
                    cx - 9.0,
                    cy - 5.0,
                    cx - 1.0,
                    cy - 12.0,
                    cx - 1.0,
                    cy + 12.0,
                    cx - 9.0,
                    cy + 5.0,
                ];
                list.polygon(&cone, 4, ink);
                list.arc(cx - 1.0, cy, 9.0, 2.5, PI * 0.22, PI * 0.56, ink, true);
                list.arc(cx - 1.0, cy, 16.0, 2.5, PI * 0.22, PI * 0.56, ink, true);
            }
            1 => {
                list.bordered_rect(
                    Rect::new(cx - 16.0, cy - 13.0, 32.0, 21.0),
                    4.0,
                    CLEAR,
                    2.5,
                    ink,
                );
                list.line(cx - 7.0, cy + 13.0, cx + 7.0, cy + 13.0, 2.5, ink);
            }
            2 => {
                list.bordered_rect(
                    Rect::new(cx - 17.0, cy - 10.0, 34.0, 20.0),
                    10.0,
                    CLEAR,
                    2.5,
                    ink,
                );
                list.line(cx - 10.0, cy, cx - 4.0, cy, 2.0, ink);
                list.line(cx - 7.0, cy - 3.0, cx - 7.0, cy + 3.0, 2.0, ink);
                list.circle(cx + 7.0, cy, 2.5, ink);
            }
            3 => {
                list.ring(cx, cy, 16.0, 2.5, ink);
                list.circle(cx, cy - 8.0, 2.5, ink);
                list.line(cx - 7.0, cy - 3.0, cx + 7.0, cy - 3.0, 2.2, ink);
                list.line(cx, cy - 3.0, cx, cy + 3.0, 2.2, ink);
                list.line(cx, cy + 3.0, cx - 4.0, cy + 9.0, 2.2, ink);
                list.line(cx, cy + 3.0, cx + 4.0, cy + 9.0, 2.2, ink);
            }
            _ => {
                list.ring(cx, cy, 16.0, 2.5, ink);
                list.circle(cx, cy - 7.0, 2.2, ink);
                list.line(cx, cy - 1.0, cx, cy + 8.0, 3.0, ink);
            }
        }
    }

    fn draw_panel(&self, list: &DrawList) {
        let in_ = stagger(self.age, 3, 0.06, 0.55);
        list.push_opacity(in_);
        list.shadow(
            Rect::new(PANEL.x, PANEL.y + 18.0, PANEL.w, PANEL.h),
            PANEL_RADIUS,
            44.0,
            Color::rgb(0x000000, 0.4),
        );
        list.gradient_rect(
            PANEL,
            PANEL_RADIUS,
            SURFACE.with_alpha(0.94),
            mix(SURFACE, DEEP, 0.35).with_alpha(0.94),
        );
        list.bordered_rect(PANEL, PANEL_RADIUS, CLEAR, 1.5, INK.with_alpha(0.09));
        list.rounded_rect(
            Rect::new(
                PANEL.x + PANEL_PAD,
                FOOTER_Y,
                PANEL.w - 2.0 * PANEL_PAD,
                1.5,
            ),
            0.0,
            INK.with_alpha(0.1),
        );
        list.pop_opacity();
    }

    /// The one focus of the screen. It is lit (glow), lifted (shadow), filled
    /// and ringed, so it reads without relying on colour.
    fn draw_focus(&self, list: &DrawList) {
        let mut r = self.focus.value();
        r.x += shake(self.refuse.value, self.clock, 9.0, 9.0);
        let breath = if self.context.settings.get().reduced_motion {
            0.5
        } else {
            breathe(self.drift, 2.4)
        };
        list.push_opacity(stagger(self.age, 4, 0.06, 0.4));
        list.shadow(
            Rect::new(r.x, r.y + 10.0, r.w, r.h),
            RADIUS,
            24.0,
            Color::rgb(0x000000, 0.4),
        );
        list.glow(r, RADIUS, 18.0, ACCENT.with_alpha(0.14 + 0.1 * breath));
        list.rounded_rect(r, RADIUS, mix(SURFACE, ACCENT, 0.17));
        list.bordered_rect(r, RADIUS, CLEAR, 2.0, ACCENT);
        list.pop_opacity();
    }

    /// One category's page: title, rows, preview. Drawn at an opacity and an
    /// offset so the leaving and the arriving page can overlap. `clock` is the
    /// page's own entrance time; a large value means "fully arrived".
    fn draw_category(&self, list: &DrawList, index: i32, alpha: f32, slide: f32, clock: f32) {
        if alpha <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let category = &CATEGORIES[index as usize];
        let current = index == self.category && alpha >= 1.0;
        let rise = 18.0 * self.travel();
        list.push_opacity(alpha);
        let title_in = stagger(clock, 0, 0.05, 0.3);
        list.push_opacity(title_in);
        text(
            list,
            &fonts.semibold,
            category.name,
            PANEL.x + PANEL_PAD + ROW_PAD,
            PANEL.y + 66.0 + slide + rise * (1.0 - title_in),
            36.0,
            INK,
            Align::Left,
            0.0,
        );
        list.pop_opacity();
        // On the About page the facts come first, then the action.
        let first = if index == ABOUT { 3 } else { 1 };
        for i in 0..category.count {
            let in_ = stagger(clock, first + i, 0.05, 0.32);
            let mut r = row_rect(index, i);
            r.y += slide + rise * (1.0 - in_);
            list.push_opacity(in_);
            self.draw_row(
                list,
                &category.rows[i as usize],
                r,
                current
                    && self.column == SettingsDesignColumn::Rows
                    && i == self.row[index as usize],
            );
            list.pop_opacity();
        }
        let extra_in = stagger(
            clock,
            if index == ABOUT {
                1
            } else {
                category.count + 1
            },
            0.05,
            0.36,
        );
        let y = slide + rise * (1.0 - extra_in);
        list.push_opacity(extra_in);
        match index {
            0 => {
                self.draw_levels(list, y);
            }
            1 => {
                self.draw_display_preview(list, y);
            }
            2 => {
                self.draw_pad_preview(list, y);
            }
            3 => {
                self.draw_motion_card(list, y);
            }
            _ => {
                self.draw_facts(list, y);
            }
        }
        list.pop_opacity();
        list.pop_opacity();
    }

    fn draw_row(&self, list: &DrawList, row: &Row, r: Rect, focused: bool) {
        let fonts = &self.context.fonts;
        if !focused {
            list.rounded_rect(r, RADIUS, INK.with_alpha(0.035));
        }
        text(
            list,
            if focused {
                &fonts.semibold
            } else {
                &fonts.regular
            },
            row.label,
            r.x + ROW_PAD,
            centred(r.cy(), 28.0),
            28.0,
            INK.with_alpha(if focused { 1.0 } else { 0.84 }),
            Align::Left,
            0.0,
        );
        match row.kind {
            Kind::Slider => {
                self.draw_slider(list, row.field, r, focused);
            }
            Kind::Stepper => {
                self.draw_stepper(list, row.field, r, focused);
            }
            Kind::Toggle => {
                self.draw_toggle(list, row.field, r, focused);
            }
            Kind::Action => {
                self.draw_action(list, r, focused);
            }
        }
    }

    /// Slider: track, fill, thumb, and the number in the monospaced face so
    /// its digits do not shift the layout when they change.
    fn draw_slider(&self, list: &DrawList, field: Field, r: Rect, focused: bool) {
        let state = self.control(field);
        let right = Self::control_right(r);
        let cy = r.cy();
        let track = Rect::new(right - 76.0 - SLIDER_W, cy - 4.0, SLIDER_W, 8.0);
        let level = clamp01(state.level.value / 10.0);
        let x = track.x + track.w * level;
        list.rounded_rect(track, 4.0, INK.with_alpha(0.16));
        if level > 0.004 {
            list.gradient_rect_h(
                Rect::new(track.x, track.y, (track.w * level).max(8.0), track.h),
                4.0,
                mix(ACCENT, SURFACE, 0.45),
                ACCENT,
            );
        }
        // Eleven detents under the track: the slider moves in whole steps.
        for i in 0_i32..=10 {
            let tx = track.x + track.w * as_float(i) / 10.0;
            let lit = as_float(i) <= state.level.value + 0.05;
            list.circle(
                tx,
                cy + 17.0,
                1.6,
                if lit {
                    ACCENT.with_alpha(0.7)
                } else {
                    INK.with_alpha(0.22)
                },
            );
        }
        if focused {
            let size = 14.0 + 3.0 * state.press.value;
            list.glow(
                Rect::new(x - size, cy - size, size * 2.0, size * 2.0),
                size,
                16.0,
                ACCENT.with_alpha(0.55),
            );
            list.circle(x, cy, size, INK);
            list.circle(x, cy, 5.0, ACCENT);
        } else {
            list.circle(x, cy, 10.0, INK.with_alpha(0.9));
        }
        let words = format!("{}", state.seen);
        text(
            list,
            &self.context.fonts.mono,
            &words,
            right,
            centred(cy, 30.0),
            30.0,
            if focused { INK } else { INK.with_alpha(0.8) },
            Align::Right,
            0.0,
        );
    }

    /// Toggle: a pill whose thumb crosses on an underdamped spring and whose
    /// track eases from grey to the accent. The state is also written out, so
    /// it never depends on colour alone.
    fn draw_toggle(&self, list: &DrawList, field: Field, r: Rect, focused: bool) {
        let state = self.control(field);
        let right = Self::control_right(r);
        let pill = Rect::new(
            right - TOGGLE_W,
            r.cy() - TOGGLE_H * 0.5,
            TOGGLE_W,
            TOGGLE_H,
        );
        let on = clamp01(state.level.value);
        let stretch = 7.0 * state.press.value; // the thumb squashes on the press
        let x = pill.x + 22.0 + (TOGGLE_W - 44.0) * state.thumb.value;
        if focused {
            list.glow(
                pill,
                TOGGLE_H * 0.5,
                12.0,
                ACCENT.with_alpha(0.18 + 0.3 * on),
            );
        }
        // The rim keeps the unlit track visible on the focus rectangle's fill.
        list.bordered_rect(
            pill,
            TOGGLE_H * 0.5,
            mix(Color::rgb(0x34484f, 1.0), ACCENT, on),
            1.5,
            mix(INK.with_alpha(0.3), ACCENT, on),
        );
        // The thumb turns from light to dark as the track turns bright; its
        // shadow keeps an edge on it in the moment the two tones meet.
        let thumb = Rect::new(
            x - 17.0 - stretch * 0.5,
            pill.cy() - 17.0,
            34.0 + stretch,
            34.0,
        );
        list.shadow(
            Rect::new(thumb.x, thumb.y + 2.0, thumb.w, thumb.h),
            17.0,
            8.0,
            Color::rgb(0x000000, 0.45),
        );
        list.rounded_rect(thumb, 17.0, mix(INK, DEEP, on));
        // "Off" has faded before "On" appears: the two words never overlap.
        let fonts = &self.context.fonts;
        let alpha = if focused { 0.95 } else { 0.66 };
        let baseline = centred(r.cy(), 24.0);
        text(
            list,
            &fonts.regular,
            "On",
            pill.x - 20.0,
            baseline,
            24.0,
            INK.with_alpha(alpha * clamp01(on * 2.0 - 1.0)),
            Align::Right,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "Off",
            pill.x - 20.0,
            baseline,
            24.0,
            INK.with_alpha(alpha * clamp01(1.0 - on * 2.0)),
            Align::Right,
            0.0,
        );
    }

    /// A value that just changed: the old text leaves against the direction
    /// of travel while the new one arrives from where the press pointed.
    fn draw_changing(
        &self,
        list: &DrawList,
        font: &FontRef,
        state: &Control,
        before: &str,
        now: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
        align: Align,
    ) {
        if !state.change.running {
            text(list, font, now, x, baseline, size, color, align, 0.0);
            return;
        }
        let t = state.change.progress();
        let reach = 30.0 * state.direction * self.travel();
        text(
            list,
            font,
            before,
            x - reach * cubic_in(clamp01(t * 2.2)),
            baseline,
            size,
            color.with_alpha(1.0 - smoothstep(t * 2.2)),
            align,
            0.0,
        );
        let arrive = clamp01((t - 0.2) / 0.8);
        text(
            list,
            font,
            now,
            x + reach * (1.0 - quint_out(arrive)),
            baseline,
            size,
            color.with_alpha(smoothstep(arrive)),
            align,
            0.0,
        );
    }

    /// Stepper: the value between two chevrons. A chevron dims when there is
    /// nothing further that way and nudges outward on the press.
    fn draw_stepper(&self, list: &DrawList, field: Field, r: Rect, focused: bool) {
        let fonts = &self.context.fonts;
        let state = self.control(field);
        let right = Self::control_right(r);
        let cx = right - STEPPER_W * 0.5;
        let cy = r.cy();
        if focused {
            list.rounded_rect(
                Rect::new(
                    cx - STEPPER_W * 0.5 + 34.0,
                    cy - 24.0,
                    STEPPER_W - 68.0,
                    48.0,
                ),
                14.0,
                DEEP.with_alpha(0.35),
            );
        }
        self.draw_changing(
            list,
            &fonts.semibold,
            state,
            Self::choice_text(field, state.previous),
            Self::choice_text(field, state.seen),
            cx,
            centred(cy, 28.0),
            28.0,
            if focused { INK } else { INK.with_alpha(0.84) },
            Align::Center,
        );
        let nudge = 7.0 * state.press.value * self.travel();
        let rest = if focused { 1.0 } else { 0.5 };
        let left_alpha = if state.seen > 0 { rest } else { 0.16 };
        let right_alpha = if state.seen < Self::limit(field) {
            rest
        } else {
            0.16
        };
        let tint = if focused { ACCENT } else { INK };
        // The triangles are glyphs of the monospaced face: sharp at any size.
        text(
            list,
            &fonts.mono,
            "◀",
            cx - STEPPER_W * 0.5 + 12.0 - (if state.direction < 0.0 { nudge } else { 0.0 }),
            centred(cy, 32.0) - 1.0,
            32.0,
            tint.with_alpha(left_alpha),
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.mono,
            "▶",
            cx + STEPPER_W * 0.5 - 12.0 + (if state.direction > 0.0 { nudge } else { 0.0 }),
            centred(cy, 32.0) - 1.0,
            32.0,
            tint.with_alpha(right_alpha),
            Align::Center,
            0.0,
        );
    }

    fn draw_action(&self, list: &DrawList, r: Rect, focused: bool) {
        let right = Self::control_right(r);
        let cy = r.cy();
        let ink = if focused { DANGER } else { INK.with_alpha(0.6) };
        text(
            list,
            &self.context.fonts.regular,
            "Asks before it does anything",
            right - 34.0,
            centred(cy, 24.0),
            24.0,
            INK.with_alpha(if focused { 0.8 } else { 0.55 }),
            Align::Right,
            0.0,
        );
        list.line(right - 12.0, cy - 9.0, right - 3.0, cy, 3.0, ink);
        list.line(right - 12.0, cy + 9.0, right - 3.0, cy, 3.0, ink);
    }

    /// The frame every preview sits in; returns the rectangle of the card.
    fn draw_card(&self, list: &DrawList, index: i32, dy: f32, title: &str) -> Rect {
        let last = row_rect(index, CATEGORIES[index as usize].count - 1);
        let top = last.y + last.h + 24.0;
        let card = Rect::new(last.x, top + dy, last.w, FOOTER_Y - 24.0 - top);
        list.bordered_rect(
            card,
            RADIUS,
            DEEP.with_alpha(0.32),
            1.5,
            INK.with_alpha(0.06),
        );
        text(
            list,
            &self.context.fonts.semibold,
            title,
            card.x + ROW_PAD,
            card.y + 42.0,
            16.0,
            INK.with_alpha(0.5),
            Align::Left,
            3.5,
        );
        card
    }

    /// Audio: what each bus really plays at. The mixer's curve is perceptual
    /// (Settings::gain), so the meters are in decibels, not in slider steps.
    fn draw_levels(&self, list: &DrawList, dy: f32) {
        let fonts = &self.context.fonts;
        let card = self.draw_card(list, 0, dy, "OUTPUT LEVEL");
        let names = ["Music", "Effects", "Menu"];
        const SEGMENTS: i32 = 40;
        let x0 = card.x + 200.0;
        let x1 = card.x + card.w - 180.0;
        let pitch = (x1 - x0) / as_float(SEGMENTS);
        for i in 0_i32..3 {
            let state = &self.controls[i as usize];
            let cy = card.y + 86.0 + as_float(i) * 46.0;
            text(
                list,
                &fonts.regular,
                names[i as usize],
                card.x + ROW_PAD,
                centred(cy, 22.0),
                22.0,
                INK.with_alpha(0.72),
                Align::Left,
                0.0,
            );
            // 0 dB at ten, -48 dB at the left end of the meter.
            let step = state.level.value.max(0.0) / 10.0;
            let db = if step > 0.001 {
                40.0 * step.log10()
            } else {
                -96.0
            };
            let lit = clamp01(1.0 + db / 48.0) * as_float(SEGMENTS);
            for s in 0..SEGMENTS {
                let amount = clamp01(lit - as_float(s));
                let on = mix(
                    mix(ACCENT, SURFACE, 0.4),
                    ACCENT,
                    as_float(s) / as_float(SEGMENTS),
                );
                list.rounded_rect(
                    Rect::new(x0 + as_float(s) * pitch, cy - 8.0, pitch - 4.0, 16.0),
                    3.0,
                    mix(INK.with_alpha(0.1), on, amount),
                );
            }
            // Digits in the monospaced face, the unit in the reading face.
            let right = card.x + card.w - ROW_PAD;
            if state.seen == 0 {
                text(
                    list,
                    &fonts.regular,
                    "Muted",
                    right,
                    centred(cy, 22.0),
                    22.0,
                    INK.with_alpha(0.6),
                    Align::Right,
                    0.0,
                );
                continue;
            }
            let words = format!("{:.0}", 40.0 * (as_float(state.seen) / 10.0).log10());
            text(
                list,
                &fonts.regular,
                "dB",
                right,
                centred(cy, 22.0),
                22.0,
                INK.with_alpha(0.6),
                Align::Right,
                0.0,
            );
            text(
                list,
                &fonts.mono,
                &words,
                right - 36.0,
                centred(cy, 22.0),
                22.0,
                INK.with_alpha(0.9),
                Align::Right,
                0.0,
            );
        }
    }

    /// Display: the chosen picture size in numbers, and the hint size shown on
    /// a sample hint row that grows and shrinks with the setting.
    fn draw_display_preview(&self, list: &DrawList, dy: f32) {
        let fonts = &self.context.fonts;
        let card = self.draw_card(list, 1, dy, "OUTPUT");
        let state = self.control(Field::Resolution);
        let size_text = |index: i32| -> String {
            let mode =
                Settings::RESOLUTIONS[index.max(0).min(Settings::RESOLUTION_COUNT - 1) as usize];
            format!("{} × {}", mode.width, mode.height)
        };
        let before = size_text(state.previous);
        let now = size_text(state.seen);
        self.draw_changing(
            list,
            &fonts.mono,
            state,
            &before,
            &now,
            card.x + ROW_PAD,
            card.y + 118.0,
            40.0,
            INK,
            Align::Left,
        );
        // Honest about when it applies: the running picture is still the one
        // the app started with.
        let pending = state.seen != self.start_resolution;
        list.circle(
            card.x + ROW_PAD + 6.0,
            card.y + 164.0,
            5.0,
            if pending { ACCENT } else { INK.with_alpha(0.3) },
        );
        text(
            list,
            &fonts.regular,
            if pending {
                "Restart the app to switch to this resolution"
            } else {
                "This is the resolution in use now"
            },
            card.x + ROW_PAD + 24.0,
            card.y + 172.0,
            22.0,
            INK.with_alpha(if pending { 0.9 } else { 0.6 }),
            Align::Left,
            0.0,
        );
        let x = card.x + card.w * 0.5 + 40.0;
        list.rounded_rect(
            Rect::new(x - 40.0, card.y + 28.0, 1.5, card.h - 56.0),
            0.0,
            INK.with_alpha(0.08),
        );
        text(
            list,
            &fonts.semibold,
            "HINT PREVIEW",
            x,
            card.y + 42.0,
            16.0,
            INK.with_alpha(0.5),
            Align::Left,
            3.5,
        );
        let hints = [
            Hint {
                button: self.confirm_button(),
                label: "Select",
                ..Hint::default()
            },
            Hint {
                button: self.back_button(),
                label: "Back",
                ..Hint::default()
            },
        ];
        let mut layout = self.hint_layout();
        layout.cy = card.y + 132.0;
        draw_hints(
            list,
            fonts,
            &GlyphStyle::dark(),
            &hints,
            2,
            x,
            false,
            layout,
        );
    }

    /// Controller: a pad drawn from shapes that reacts to all three switches.
    fn draw_pad_preview(&self, list: &DrawList, dy: f32) {
        let fonts = &self.context.fonts;
        let card = self.draw_card(list, 2, dy, "YOUR CONTROLLER");
        let cx = card.x + 300.0;
        let cy = card.cy() + 6.0;
        let swap = clamp01(self.control(Field::Swap).level.value);
        let light = clamp01(self.control(Field::LightBar).level.value);
        let rumble = clamp01(self.control(Field::Vibration).level.value);
        let body = Color::rgb(0x2a444e, 1.0);
        let dark = Color::rgb(0x12232a, 1.0);
        // Vibration: waves beside the grips, which swell when it is switched on.
        if rumble > 0.01 {
            let swell = 0.45 + 0.55 * self.rumble_show.value;
            for i in 0_i32..2 {
                let radius = 74.0 + as_float(i) * 14.0 + 6.0 * self.rumble_show.value;
                let wave = ACCENT.with_alpha(rumble * swell * (if i == 0 { 0.9 } else { 0.5 }));
                list.arc(
                    cx - 96.0,
                    cy + 22.0,
                    radius,
                    3.0,
                    PI * 1.3,
                    PI * 0.4,
                    wave,
                    true,
                );
                list.arc(
                    cx + 96.0,
                    cy + 22.0,
                    radius,
                    3.0,
                    PI * 0.3,
                    PI * 0.4,
                    wave,
                    true,
                );
            }
        }
        // Grips, then the body across them.
        list.rounded_rect(Rect::new(cx - 136.0, cy - 52.0, 72.0, 126.0), 34.0, body);
        list.rounded_rect(Rect::new(cx + 64.0, cy - 52.0, 72.0, 126.0), 34.0, body);
        list.rounded_rect(Rect::new(cx - 136.0, cy - 52.0, 272.0, 84.0), 34.0, body);
        // Touchpad with the light bar along its sides.
        let pad = Rect::new(cx - 48.0, cy - 52.0, 96.0, 50.0);
        let bar = mix(INK.with_alpha(0.14), ACCENT, light);
        list.glow(
            Rect::new(pad.x - 4.0, pad.y + 6.0, pad.w + 8.0, pad.h - 10.0),
            10.0,
            14.0,
            ACCENT.with_alpha(0.5 * light),
        );
        list.rounded_rect(
            Rect::new(pad.x - 4.0, pad.y, pad.w + 8.0, pad.h + 2.0),
            12.0,
            bar,
        );
        list.rounded_rect(pad, 10.0, dark);
        // D-pad and sticks.
        list.rounded_rect(Rect::new(cx - 98.0, cy - 28.0, 10.0, 34.0), 3.0, dark);
        list.rounded_rect(Rect::new(cx - 110.0, cy - 16.0, 34.0, 10.0), 3.0, dark);
        list.circle(cx - 44.0, cy + 26.0, 17.0, dark);
        list.circle(cx + 44.0, cy + 26.0, 17.0, dark);
        list.ring(cx - 44.0, cy + 26.0, 17.0, 2.0, INK.with_alpha(0.12));
        list.ring(cx + 44.0, cy + 26.0, 17.0, 2.0, INK.with_alpha(0.12));
        // Face buttons: Cross below, Circle right. The one that confirms is lit.
        let fx = cx + 93.0;
        let fy = cy - 11.0;
        list.circle(fx, fy - 17.0, 7.5, dark);
        list.circle(fx - 17.0, fy, 7.5, dark);
        list.circle(fx, fy + 17.0, 7.5, mix(ACCENT, dark, swap));
        list.circle(fx + 17.0, fy, 7.5, mix(dark, ACCENT, swap));
        // The legend: the two glyphs trade places when the buttons are swapped.
        let x = card.x + 620.0;
        let top = card.y + 96.0;
        let bottom = card.y + 154.0;
        let style = GlyphStyle::dark();
        text(
            list,
            &fonts.regular,
            "Confirm",
            x + 60.0,
            centred(top, 26.0),
            26.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "Back",
            x + 60.0,
            centred(bottom, 26.0),
            26.0,
            INK,
            Align::Left,
            0.0,
        );
        // They pass on an arc, so they go around each other instead of through.
        let arc = 16.0 * (swap * PI).sin() * self.travel();
        draw_button(
            list,
            fonts,
            &style,
            Button::Cross,
            x + arc,
            lerp(top, bottom, swap),
            40.0,
        );
        draw_button(
            list,
            fonts,
            &style,
            Button::Circle,
            x - arc,
            lerp(bottom, top, swap),
            40.0,
        );
        let sx = card.x + 900.0;
        self.draw_status(list, sx, top, "Vibration", rumble);
        self.draw_status(list, sx, bottom, "Light bar", light);
    }

    /// A lamp and a name: lit when the feature is on.
    fn draw_status(&self, list: &DrawList, x: f32, cy: f32, name: &str, on: f32) {
        list.glow(
            Rect::new(x - 7.0, cy - 7.0, 14.0, 14.0),
            7.0,
            10.0,
            ACCENT.with_alpha(0.5 * on),
        );
        list.circle(x, cy, 7.0, mix(Color::rgb(0x3a4f58, 1.0), ACCENT, on));
        text(
            list,
            &self.context.fonts.regular,
            name,
            x + 26.0,
            centred(cy, 26.0),
            26.0,
            INK.with_alpha(0.6 + 0.4 * on),
            Align::Left,
            0.0,
        );
    }

    /// Accessibility: what "Reduce motion" does, said plainly.
    fn draw_motion_card(&self, list: &DrawList, dy: f32) {
        let card = self.draw_card(list, 3, dy, "WITH REDUCE MOTION ON");
        let on = clamp01(self.control(Field::ReduceMotion).level.value);
        for i in 0_i32..4 {
            let y = card.y + 106.0 + as_float(i) * 50.0;
            list.circle(
                card.x + ROW_PAD + 6.0,
                y - 9.0,
                5.0,
                mix(INK.with_alpha(0.3), ACCENT, on),
            );
            text(
                list,
                &self.context.fonts.regular,
                MOTION_NOTES[i as usize],
                card.x + ROW_PAD + 30.0,
                y,
                25.0,
                INK.with_alpha(0.68 + 0.26 * on),
                Align::Left,
                0.0,
            );
        }
    }

    /// About: four facts as tiles. The frame rate is the live number.
    fn draw_facts(&self, list: &DrawList, dy: f32) {
        let fonts = &self.context.fonts;
        let telemetry = self.context.telemetry.borrow();
        let measured = telemetry.fps > 0.0;
        let designs = format!("{} in this build", DESIGN_COUNT);
        let rate = format!("{:.1} fps", telemetry.fps);
        let frame = format!("{:.2} ms a frame", telemetry.average_ms);
        let labels = ["APPLICATION", "DESIGNS", "RENDERER", "FRAME RATE"];
        let values = [
            "ps5-homebrew-ui",
            designs.as_str(),
            "Rendered with OpenGL 4.6",
            if measured { rate.as_str() } else { "Measuring" },
        ];
        let notes = [
            "A reference for console-grade interfaces",
            "Switch between them with L1 and R1",
            "Every shape on screen is drawn by one shader",
            if measured {
                frame.as_str()
            } else {
                "The first second is still being counted"
            },
        ];
        let area = row_rect(0, 0);
        let w = (area.w - TILE_GAP) * 0.5;
        for i in 0_i32..4 {
            let tile = Rect::new(
                area.x + as_float(i % 2) * (w + TILE_GAP),
                ROWS_Y + as_float(i / 2) * (TILE_H + TILE_GAP) + dy,
                w,
                TILE_H,
            );
            // Numbers that change every second sit in the monospaced face.
            let live = i == 3 && measured;
            list.bordered_rect(
                tile,
                RADIUS,
                DEEP.with_alpha(0.32),
                1.5,
                INK.with_alpha(0.06),
            );
            text(
                list,
                &fonts.semibold,
                labels[i as usize],
                tile.x + ROW_PAD,
                tile.y + 46.0,
                16.0,
                INK.with_alpha(0.5),
                Align::Left,
                3.5,
            );
            text(
                list,
                if live { &fonts.mono } else { &fonts.semibold },
                values[i as usize],
                tile.x + ROW_PAD,
                tile.y + 98.0,
                34.0,
                INK,
                Align::Left,
                0.0,
            );
            text(
                list,
                if live { &fonts.mono } else { &fonts.regular },
                notes[i as usize],
                tile.x + ROW_PAD,
                tile.y + 138.0,
                22.0,
                INK.with_alpha(0.6),
                Align::Left,
                0.0,
            );
        }
    }

    /// The description of whatever is focused, cross-fading as the focus moves.
    fn draw_footer(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        let in_ = stagger(self.age, 7, 0.07, 0.5);
        let x = PANEL.x + PANEL_PAD + ROW_PAD;
        let cy = FOOTER_Y + 42.0;
        let width = PANEL.w - 2.0 * (PANEL_PAD + ROW_PAD) - 44.0;
        list.push_opacity(in_);
        list.ring(x + 13.0, cy, 13.0, 2.0, ACCENT.with_alpha(0.8));
        list.circle(x + 13.0, cy - 5.5, 1.8, ACCENT);
        list.line(x + 13.0, cy - 0.5, x + 13.0, cy + 6.0, 2.4, ACCENT);
        let t = if self.footer.running {
            self.footer.progress()
        } else {
            1.0
        };
        if t < 1.0 {
            text(
                list,
                &fonts.regular,
                &fonts
                    .regular
                    .font
                    .fit(self.footer_previous, 24.0, width, 0.0),
                x + 44.0,
                centred(cy, 24.0),
                24.0,
                INK.with_alpha(0.74 * (1.0 - smoothstep(t * 2.0))),
                Align::Left,
                0.0,
            );
        }
        let arrive = smoothstep((t - 0.45) / 0.55);
        text(
            list,
            &fonts.regular,
            &fonts.regular.font.fit(self.footer_shown, 24.0, width, 0.0),
            x + 44.0 + 12.0 * (1.0 - arrive) * self.travel(),
            centred(cy, 24.0),
            24.0,
            INK.with_alpha(0.74 * arrive),
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }

    /// Glyph and text sizes of the hint row follow the "Hint size" setting,
    /// eased, so the row grows instead of snapping.
    fn hint_layout(&self) -> HintLayout<'static> {
        let mut layout = HintLayout::default();
        let scale = self.hint_scale.value;
        layout.size = 32.0 + 8.0 * scale;
        layout.text_size = 22.0 + 4.0 * scale;
        layout.item_gap = 36.0 + 8.0 * scale;
        layout
    }

    /// The dialog's hints live with the dialog, above the dimmed screen.
    fn hint_list(frame: &Frame, mode: HintMode) -> &DrawList {
        if mode == HintMode::Dialog {
            &frame.overlay
        } else {
            &frame.scene
        }
    }

    /// The hints of one focus context, context-specific ones first so that
    /// "Back" and "Category" keep their place at the right end of the row.
    fn build_hints(&self, mode: HintMode, hints: &mut [Hint]) -> i32 {
        let category = Hint {
            button: Button::L2,
            label: "Category",
            second: Button::R2,
        };
        let back = Hint {
            button: self.back_button(),
            label: "Back",
            ..Hint::default()
        };
        let mut count: i32 = 0;
        match mode {
            HintMode::Rail => {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: Button::Dpad,
                    label: "Choose",
                    ..Hint::default()
                };
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: self.confirm_button(),
                    label: "Open",
                    ..Hint::default()
                };
            }
            HintMode::Slider => {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: Button::Dpad,
                    label: "Adjust",
                    ..Hint::default()
                };
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = back;
            }
            HintMode::Stepper => {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: Button::Dpad,
                    label: "Change",
                    ..Hint::default()
                };
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = back;
            }
            HintMode::ToggleOff => {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: self.confirm_button(),
                    label: "Turn on",
                    ..Hint::default()
                };
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = back;
            }
            HintMode::ToggleOn => {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: self.confirm_button(),
                    label: "Turn off",
                    ..Hint::default()
                };
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = back;
            }
            HintMode::Action => {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: self.confirm_button(),
                    label: "Reset",
                    ..Hint::default()
                };
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = back;
            }
            HintMode::Dialog => {
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: self.confirm_button(),
                    label: "Choose",
                    ..Hint::default()
                };
                hints[({
                    let before = count;
                    count += 1;
                    before
                }) as usize] = Hint {
                    button: self.back_button(),
                    label: "Cancel",
                    ..Hint::default()
                };
            }
        }
        if mode != HintMode::Dialog {
            hints[({
                let before = count;
                count += 1;
                before
            }) as usize] = category;
        }
        count
    }

    /// The hint row. When the context changes, the hints both rows share stay
    /// where they are; only the ones that differ fade out and then in. The row
    /// is right-aligned and changes width with its labels, so two overlapping
    /// rows would be unreadable and a full fade would blink on every switch.
    fn draw_hints(&self, frame: &mut Frame) {
        let fonts = &self.context.fonts;
        let style = GlyphStyle::dark();
        let layout = self.hint_layout();
        let in_ = stagger(self.age, 9, 0.07, 0.5);
        let list = Self::hint_list(frame, self.hints_shown);
        let old_list = Self::hint_list(frame, self.hints_previous);
        let mut now = [Hint::DEFAULT; 4];
        let mut before = [Hint::DEFAULT; 4];
        let now_count = self.build_hints(self.hints_shown, &mut now);
        let before_count = if self.hints.running {
            self.build_hints(self.hints_previous, &mut before)
        } else {
            0
        };
        let mut shared: i32 = 0;
        if self.hints.running && core::ptr::eq(list, old_list) {
            while shared < now_count.min(before_count) {
                let a = now[(now_count - 1 - shared) as usize];
                let b = before[(before_count - 1 - shared) as usize];
                if a.button != b.button || a.second != b.second || a.label.cmp(b.label) as i32 != 0
                {
                    break;
                }
                shared += 1;
            }
        }
        let kept = if self.hints.running {
            shared
        } else {
            now_count
        };
        let mut x = VIRTUAL_WIDTH - MARGIN;
        list.push_opacity(in_);
        let kept_width = draw_hints(
            list,
            fonts,
            &style,
            &now[(now_count - kept) as usize..],
            kept,
            x,
            true,
            layout,
        );
        list.pop_opacity();
        if !self.hints.running {
            return;
        }
        if kept > 0 {
            x -= kept_width + layout.item_gap;
        }
        let t = self.hints.progress();
        old_list.push_opacity(in_ * (1.0 - smoothstep(t * 2.0)));
        draw_hints(
            old_list,
            fonts,
            &style,
            &before,
            before_count - shared,
            x,
            true,
            layout,
        );
        old_list.pop_opacity();
        list.push_opacity(in_ * smoothstep(t * 2.0 - 1.0));
        draw_hints(
            list,
            fonts,
            &style,
            &now,
            now_count - shared,
            x,
            true,
            layout,
        );
        list.pop_opacity();
    }

    fn dialog_button(position: f32) -> Rect {
        const PAD: f32 = 48.0;
        const GAP: f32 = 24.0;
        let w = (DIALOG.w - 2.0 * PAD - GAP) * 0.5;
        Rect::new(
            DIALOG.x + PAD + position * (w + GAP),
            DIALOG.y + DIALOG.h - PAD - 68.0,
            w,
            68.0,
        )
    }

    fn draw_dialog(&self, list: &DrawList, glass: u32) {
        let fonts = &self.context.fonts;
        let t = self.dialog.value;
        list.push_opacity(clamp01(t * 1.5));
        list.push_transform(
            1.0 - 0.06 * (1.0 - t) * self.travel(),
            960.0,
            540.0,
            0.0,
            26.0 * (1.0 - t) * self.travel(),
        );
        list.shadow(
            Rect::new(DIALOG.x, DIALOG.y + 24.0, DIALOG.w, DIALOG.h),
            PANEL_RADIUS,
            60.0,
            Color::rgb(0x000000, 0.55),
        );
        // Frosted panel: the blurred screen, a tint, then a hairline of light.
        list.glass(glass, DIALOG, PANEL_RADIUS, Color::rgb(0xffffff, 1.0));
        list.gradient_rect(
            DIALOG,
            PANEL_RADIUS,
            mix(SURFACE, ACCENT, 0.08).with_alpha(0.5),
            DEEP.with_alpha(0.62),
        );
        list.bordered_rect(DIALOG, PANEL_RADIUS, CLEAR, 1.5, INK.with_alpha(0.24));
        let x = DIALOG.x + 48.0;
        list.ring(x + 24.0, DIALOG.y + 78.0, 24.0, 3.0, DANGER);
        list.line(
            x + 24.0,
            DIALOG.y + 67.0,
            x + 24.0,
            DIALOG.y + 81.0,
            3.5,
            DANGER,
        );
        list.circle(x + 24.0, DIALOG.y + 90.0, 2.4, DANGER);
        text(
            list,
            &fonts.semibold,
            "Reset all settings?",
            x + 68.0,
            DIALOG.y + 92.0,
            40.0,
            INK,
            Align::Left,
            0.0,
        );
        paragraph(
            list,
            &fonts.regular,
            "Volumes, display and controller options go back to how the app first started. This cannot be undone.",
            x,
            DIALOG.y + 164.0,
            26.0,
            DIALOG.w - 96.0,
            38.0,
            INK.with_alpha(0.86),
            2,
            Align::Left,
        );
        // Two buttons, one highlight that springs between them and turns
        // from white to the warning colour as it reaches "Reset".
        let position = self.choice_position.value;
        let mut lit = Self::dialog_button(position);
        lit.x += shake(self.refuse.value, self.clock, 8.0, 9.0);
        let fill = mix(INK, DANGER, clamp01(position));
        list.glow(lit, 34.0, 16.0, fill.with_alpha(0.3));
        list.rounded_rect(lit, 34.0, fill);
        let names = ["Cancel", "Reset"];
        for i in 0_i32..2 {
            let r = Self::dialog_button(as_float(i));
            let focused = i == self.choice;
            if !focused {
                list.bordered_rect(r, 34.0, INK.with_alpha(0.06), 1.5, INK.with_alpha(0.2));
            }
            text(
                list,
                &fonts.semibold,
                names[i as usize],
                r.cx(),
                centred(r.cy(), 28.0),
                28.0,
                if focused {
                    DEEP
                } else if i == 1 {
                    DANGER
                } else {
                    INK.with_alpha(0.9)
                },
                Align::Center,
                0.0,
            );
        }
        list.pop_transform();
        list.pop_opacity();
    }

    /// The toast: a pill that drops in under the top edge, with a check mark
    /// that draws itself. It lives in the overlay so it also shows over the
    /// dialog.
    fn draw_toast(&self, list: &DrawList) {
        let t = self.toast.value;
        if t <= 0.01 {
            return;
        }
        let fonts = &self.context.fonts;
        let w = 84.0 + fonts.semibold.measure(self.toast_message, 24.0, 0.0);
        let pill = Rect::new(
            VIRTUAL_WIDTH - MARGIN - w,
            92.0 - 70.0 * (1.0 - t) * self.travel(),
            w,
            60.0,
        );
        list.push_opacity(clamp01(t * 1.3));
        list.shadow(
            Rect::new(pill.x, pill.y + 12.0, pill.w, pill.h),
            30.0,
            30.0,
            Color::rgb(0x000000, 0.5),
        );
        list.bordered_rect(
            pill,
            30.0,
            mix(SURFACE, ACCENT, 0.1).with_alpha(0.97),
            1.5,
            ACCENT.with_alpha(0.55),
        );
        let cx = pill.x + 32.0;
        let cy = pill.cy();
        list.circle(cx, cy, 17.0, ACCENT);
        // Two strokes, drawn one after the other.
        let stroke = clamp01(self.toast_age / 0.28);
        let first = clamp01(stroke / 0.4);
        let second = clamp01((stroke - 0.4) / 0.6);
        list.line(
            cx - 7.5,
            cy + 0.5,
            cx - 7.5 + 5.0 * first,
            cy + 0.5 + 5.0 * first,
            3.2,
            DEEP,
        );
        if second > 0.0 {
            list.line(
                cx - 2.5,
                cy + 5.5,
                cx - 2.5 + 10.0 * second,
                cy + 5.5 - 11.0 * second,
                3.2,
                DEEP,
            );
        }
        text(
            list,
            &fonts.semibold,
            self.toast_message,
            pill.x + 62.0,
            centred(cy, 24.0),
            24.0,
            INK,
            Align::Left,
            0.0,
        );
        list.pop_opacity();
    }
}

impl Concept for SettingsDesign {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "settings",
            name: "Control Room",
            tagline: "A settings screen with real controls: sliders, switches, steppers, a dialog",
            source: "src/concepts/settings.rs",
            sounds: SoundSet::Glass,
            accent: ACCENT,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
        self.content_age = -0.2; // the rows start after the panel has arrived
        self.leave.running = false;
        self.dialog_open = false;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        let calm = self.context.settings.get().reduced_motion;
        self.age += dt;
        self.clock += dt;
        self.content_age += dt;
        if !calm {
            self.drift += dt;
        } // the backdrop and the idle glow hold still under "Reduce motion"
        if self.dialog_open {
            self.update_dialog(input, feedback);
        } else {
            self.update_screen(input, feedback);
        }
        self.update_toast(dt, feedback);
        // ---- animation state ----
        self.animate_controls(dt, calm);
        self.focus
            .target(if self.column == SettingsDesignColumn::Rail {
                rail_rect(self.category)
            } else {
                row_rect(self.category, self.row[self.category as usize])
            });
        self.focus.update(dt, if calm { 36.0 } else { 20.0 });
        self.marker.target = rail_rect(self.category).y;
        self.marker.update(dt, if calm { 36.0 } else { 16.0 });
        self.refuse.update(dt, 9.0);
        self.leave.update(dt);
        self.hint_scale.target = as_float(self.context.settings.get().hint_size);
        self.hint_scale.update(dt, if calm { 36.0 } else { 14.0 });
        self.dialog.target = if self.dialog_open { 1.0 } else { 0.0 };
        self.dialog.update(dt, if calm { 40.0 } else { 14.0 });
        self.choice_position.target = as_float(self.choice);
        self.choice_position
            .update(dt, if calm { 36.0 } else { 22.0 });
        self.toast.target = if self.toast_left > 0.0 { 1.0 } else { 0.0 };
        self.toast.update(dt, if calm { 40.0 } else { 13.0 });
        self.rumble_show.update(dt, 2.5);
        // The description and the hints follow the focus with a cross-fade.
        {
            let wanted = self.footer_text();
            if wanted != self.footer_shown {
                self.footer_previous = self.footer_shown;
                self.footer_shown = wanted;
                self.footer.start(if calm { 0.12 } else { 0.24 });
            }
        }
        self.footer.update(dt);
        {
            let wanted = self.hint_mode();
            if wanted != self.hints_shown {
                self.hints_previous = self.hints_shown;
                self.hints_shown = wanted;
                self.hints.start(if calm { 0.12 } else { 0.22 });
            }
        }
        self.hints.update(dt);
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Dots;
        frame.backdrop.colors[0] = Color::rgb(0x081319, 1.0);
        frame.backdrop.colors[1] = Color::rgb(0x0e2a30, 1.0);
        frame.backdrop.colors[2] = Color::rgb(0x2f8f86, 1.0);
        frame.backdrop.time = self.drift;
        let list = &frame.scene;
        // The dialog pushes the screen back: it shrinks a little and dims.
        let back = self.dialog.value;
        list.push_transform(1.0 - 0.03 * back * self.travel(), 960.0, 540.0, 0.0, 0.0);
        self.draw_header(list);
        self.draw_rail(list);
        self.draw_panel(list);
        self.draw_focus(list);
        self.draw_rail_labels(list);
        if self.leave.running {
            // The old rows leave quickly; the new ones stagger in behind them.
            let t = self.leave.progress();
            self.draw_category(
                list,
                self.previous,
                1.0 - smoothstep(t * 1.25),
                -self.change_direction * 18.0 * cubic_in(t) * self.travel(),
                10.0,
            );
        }
        self.draw_category(list, self.category, 1.0, 0.0, self.content_age);
        self.draw_footer(list);
        list.pop_transform();
        if back > 0.01 {
            list.rounded_rect(
                Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                0.0,
                DEEP.with_alpha(0.6 * back),
            );
        }
        if back > 0.01 {
            frame.glass = true;
            self.draw_dialog(&frame.overlay, frame.glass_texture);
        }
        self.draw_hints(frame);
        self.draw_toast(&frame.overlay);
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_settings(context: &Context) -> Box<dyn Concept> {
    Box::new(SettingsDesign::new(context))
}
