// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: Form, Stepper, ChoicePicker and TextField.
//!
//! A settings screen in two columns. On the left a ui::Form with every row
//! kind, long enough to scroll. On the right a panel that shows what the form's
//! values mean (a small screen that dims with Brightness, volume meters, the
//! current choices) and the three parts of the form that also work on their
//! own: a Stepper, a ChoicePicker and a TextField.
//!
//! The one design problem of such a screen is left and right: most rows use
//! them to edit, so they cannot also mean "go to the other column". The rule
//! here: Triangle always changes column, and left / right change column only
//! where the focused thing has no use for them (Form::uses_horizontal()).

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, cubic_out};
use crate::gfx::draw_list::{Color, Rect};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::choice::{ChoicePicker, ChoiceStyle};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, HighlightKind, default_theme, fit_body, play_cue, refuse,
};
use crate::ui::components::form::{Form, FormRow, FormRowKind, FormStyle};
use crate::ui::components::stepper::{Stepper, StepperButtons, StepperStyle};
use crate::ui::components::text_field::{TextField, TextFieldStyle};
use crate::ui::feedback::Feedback;
use crate::ui::fonts::text;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::Theme;
use crate::ui::widgets::Painter;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;

const FORM_BOUNDS: Rect = Rect::new(96.0, 290.0, 900.0, 590.0);
const FORM_BOUNDS_WITH_HELP: Rect = Rect::new(96.0, 290.0, 900.0, 506.0);
const HELP: Rect = Rect::new(96.0, 816.0, 900.0, 64.0);
const PANEL: Rect = Rect::new(1044.0, 290.0, 780.0, 590.0);
const INSET: f32 = 30.0;
const LEFT: f32 = PANEL.x + INSET;
const WIDTH: f32 = PANEL.w - 2.0 * INSET;
const SCREEN: Rect = Rect::new(LEFT + 6.0, 352.0, 300.0, 169.0);
const METERS: f32 = LEFT + 348.0;
const RULE: f32 = 548.0;
/// where the standalone controls start
const CONTROL: f32 = LEFT + 250.0;
const STEPPER: Rect = Rect::new(CONTROL, 566.0, 300.0, 56.0);
const PICKER: Rect = Rect::new(CONTROL, 636.0, WIDTH - 250.0, 56.0);
const FIELD: f32 = 708.0;
const CAPTION: f32 = 268.0;
const STATUS: f32 = 930.0;
const HDR: i32 = 1;
const RESOLUTION: i32 = 2;
const REFRESH: i32 = 3;
const BRIGHTNESS: i32 = 4;
const SCREEN_SIZE: i32 = 5;
const MASTER: i32 = 6;
const MUSIC: i32 = 7;
const EFFECTS: i32 = 8;
const OUTPUT: i32 = 9;
const NIGHT: i32 = 10;
const VIBRATION: i32 = 11;
const DEAD_ZONE: i32 = 12;
const INVERT: i32 = 13;
const MOTION: i32 = 14;
const PROFILE: i32 = 15;
const STORAGE: i32 = 16;
const RESTORE: i32 = 17;
const SIGN_OUT: i32 = 18;
const ERASE: i32 = 19;
const PART_STEPPER: i32 = 0;
const PART_PICKER: i32 = 1;
const PART_FIELD: i32 = 2;
const PARTS: i32 = 3;
static PART_NAMES: [&str; 3] = ["Players", "Difficulty", ""];
/// Typed one letter at a time when the text field is confirmed. The last one
/// is longer than the field allows, to show the refusal and the error line.
static NAMES: [&str; 3] = ["Marlowe", "Quillon", "Nightjar of the North"];
const NAME_COUNT: i32 = NAMES.len() as i32;
const NAME_LIMIT: i32 = 12;
const TYPE_EVERY: f32 = 0.085;
static VARIANTS: [&str; 4] = [
    "Comfortable, tint highlight",
    "Compact, dividers, in a panel",
    "Wide labels, bar, values at the left",
    "Theme ring, help line, masked field",
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
static HINTS_EDIT: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Move, edit",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Choose",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Other column",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static HINTS_CROSS: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Move, other column",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Choose",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Other column",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static TOUR: [TourStep; 22] = [
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Left,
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
        wait: 0.25,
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
        wait: 0.2,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::North),
        nav: Direction::None,
        capture: "forms",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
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
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: action_bit(Action::North),
        nav: Direction::None,
        capture: "forms-panel",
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
        wait: 0.25,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "forms-compact",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "forms-wide",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "forms-help",
        ..TourStep::DEFAULT
    },
];
fn percent(value: f32) -> String {
    let text = format!("{} %", (value * 100.0).round() as i64 as i32);
    text
}

struct FormsPage {
    context: Context,
    theme: Theme,
    reduced: bool,
    form: Form,
    players: Stepper,
    difficulty: ChoicePicker,
    name: TextField,
    column: i32,
    part: i32,
    variant: i32,
    next_name: i32,
    /// the rest of the name being typed
    typing: Option<&'static str>,
    type_timer: f32,
    clock: f32,
    help_age: f32,
    edge: Pulse,
    status: String,
    brightness: Spring,
    hdr: Spring,
    size: Spring,
    meter: [Spring; 3],
}

impl FormsPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            form: Form::default(),
            players: Stepper::default(),
            difficulty: ChoicePicker::default(),
            name: TextField::default(),
            column: 0,
            part: PART_STEPPER,
            variant: 0,
            next_name: 0,
            typing: None,
            type_timer: 0.0,
            clock: 0.0,
            help_age: 10.0,
            edge: Pulse::default(),
            status: String::new(),
            brightness: Spring::default(),
            hdr: Spring::default(),
            size: Spring::default(),
            meter: [Spring::DEFAULT; 3],
        };
        this.build_form();
        this.players.set_range(1, 4, 1);
        this.players.set_value(2);
        this.players.format = Some(Rc::new(|value: i32| -> String {
            if value == 1 {
                "1 player".to_string()
            } else {
                format!("{} players", value)
            }
        }));
        this.players.set_bounds(STEPPER);
        this.difficulty.set_options(vec![
            "Story".to_string(),
            "Balanced".to_string(),
            "Veteran".to_string(),
            "Merciless".to_string(),
        ]);
        this.difficulty.set_index(1);
        this.difficulty.set_bounds(PICKER);
        this.name.set_label("Profile name".to_string());
        this.name
            .set_placeholder("Confirm to type a name".to_string());
        this.name
            .set_helper("A screen opens its keyboard here; this page types for you".to_string());
        this.restyle(default_theme(), false);
        this.snap_preview();
        this
    }

    fn build_form(&mut self) {
        self.form.add_header("Display".to_string());
        self.form
            .add_toggle(HDR, "HDR".to_string(), true)
            .description =
            "A wider range of light and colour, on televisions that support it".to_string();
        self.form
            .add_choice(
                RESOLUTION,
                "Resolution".to_string(),
                vec![
                    "1080p".to_string(),
                    "1440p".to_string(),
                    "2160p".to_string(),
                ],
                2,
            )
            .description = "The picture is scaled to what the television accepts".to_string();
        self.form.add_choice(
            REFRESH,
            "Refresh rate".to_string(),
            vec!["60 Hz".to_string(), "120 Hz".to_string()],
            0,
        );
        {
            let row =
                self.form
                    .add_slider(BRIGHTNESS, "Brightness".to_string(), 70.0, 0.0, 100.0, 5.0);
            row.unit = " %".to_string();
            row.description =
                "Raise it until the darkest part of the picture is just visible".to_string();
        }
        {
            let row = self
                .form
                .add_stepper(SCREEN_SIZE, "Screen size".to_string(), 94, 80, 100, 2);
            row.stepper.set_suffix(" %".to_string());
            row.description = "Shrink the picture if the television cuts its edges".to_string();
        }
        self.form.add_header("Sound".to_string());
        {
            let row =
                self.form
                    .add_slider(MASTER, "Master volume".to_string(), 80.0, 0.0, 100.0, 1.0);
            row.unit = " %".to_string();
            row.description =
                "Hold a direction: after a moment it moves four steps at a time".to_string();
        }
        self.form
            .add_slider(MUSIC, "Music".to_string(), 6.0, 0.0, 10.0, 1.0);
        {
            // No step: a continuous value, shown through a format of its own.
            let row = self
                .form
                .add_slider(EFFECTS, "Effects".to_string(), 0.76, 0.0, 1.0, 0.0);
            row.format = Some(Rc::new(percent));
        }
        self.form.add_choice(
            OUTPUT,
            "Output".to_string(),
            vec![
                "Stereo".to_string(),
                "Surround".to_string(),
                "Headphones".to_string(),
            ],
            1,
        );
        self.form
            .add_toggle(NIGHT, "Night mode".to_string(), false)
            .description = "Softens loud sounds and lifts quiet ones".to_string();
        self.form.add_header("Controller".to_string());
        self.form.add_choice(
            VIBRATION,
            "Vibration".to_string(),
            vec!["Off".to_string(), "Light".to_string(), "Strong".to_string()],
            2,
        );
        self.form
            .add_stepper(DEAD_ZONE, "Stick dead zone".to_string(), 12, 0, 30, 2)
            .stepper
            .set_suffix(" %".to_string());
        self.form
            .add_toggle(INVERT, "Invert vertical look".to_string(), false);
        {
            let row = self
                .form
                .add_toggle(MOTION, "Motion aiming".to_string(), false);
            row.disabled = true;
            row.description = "Connect a controller with a motion sensor to use this".to_string();
        }
        self.form.add_header("Account".to_string());
        self.form
            .add_value(PROFILE, "Signed in as".to_string(), "Guest".to_string());
        self.form.add_value(
            STORAGE,
            "Saved data".to_string(),
            "18.4 GB of 64 GB".to_string(),
        );
        self.form
            .add_action(RESTORE, "Restore defaults".to_string())
            .description = "Puts every setting on this page back as it was".to_string();
        self.form
            .add_action(SIGN_OUT, "Sign out".to_string())
            .chevron = true;
        {
            let row = self.form.add_action(ERASE, "Erase saved data".to_string());
            row.danger = true;
            row.description = "This cannot be undone".to_string();
        }
    }

    fn restore_defaults(&mut self) {
        // The setters are silent and the form animates to the new values.
        self.form.set_toggle(HDR, true);
        self.form.set_choice(RESOLUTION, 2);
        self.form.set_choice(REFRESH, 0);
        self.form.set_slider(BRIGHTNESS, 70.0);
        self.form.set_stepper(SCREEN_SIZE, 94);
        self.form.set_slider(MASTER, 80.0);
        self.form.set_slider(MUSIC, 6.0);
        self.form.set_slider(EFFECTS, 0.76);
        self.form.set_choice(OUTPUT, 1);
        self.form.set_toggle(NIGHT, false);
        self.form.set_choice(VIBRATION, 2);
        self.form.set_stepper(DEAD_ZONE, 12);
        self.form.set_toggle(INVERT, false);
    }

    /// Square: the same components with other knobs. Every style starts from
    /// its defaults again, so a variant only names what it changes. Values,
    /// focus and scroll are not part of a style and survive.
    fn apply_variant(&mut self) {
        let mut form = FormStyle::default();
        let mut stepper = StepperStyle::default();
        let mut picker = ChoiceStyle::default();
        let mut field = TextFieldStyle {
            max_length: NAME_LIMIT,
            ..TextFieldStyle::default()
        };
        let mut bounds = FORM_BOUNDS;
        match self.variant {
            1 => {
                form.compact = true;
                form.dividers = true;
                form.panel = true;
                form.stepper_buttons = StepperButtons::Plain;
                form.focus_shift = 0.0;
                stepper.buttons = StepperButtons::Plain;
                stepper.boxed = true;
                picker.dots = true;
                field.counter = false;
            }
            2 => {
                form.values_right = false;
                form.label_ratio = 0.5;
                form.control_width = 300.0;
                form.highlight.kind = HighlightKind::Bar;
                form.header_rule = false;
                stepper.boxed = true;
                picker.boxed = false;
                picker.dots = true;
                picker.wrap = false;
            }
            3 => {
                form.highlight.kind = HighlightKind::Ring;
                form.description_inline = false;
                form.focus_values = true;
                form.toggle_text = false;
                form.row_height = 66.0;
                picker.confirm_cycles = false;
                field.password = true;
                bounds = FORM_BOUNDS_WITH_HELP;
            }
            _ => {}
        }
        let themed = |style: &mut ComponentStyle| {
            style.theme = self.theme;
            style.reduced_motion = self.reduced;
        };
        themed(&mut form.base);
        themed(&mut stepper.base);
        themed(&mut picker.base);
        themed(&mut field.base);
        self.form.style = form;
        self.players.style = stepper;
        self.difficulty.style = picker;
        self.name.style = field.clone();
        self.form.set_bounds(bounds);
        self.name
            .set_bounds(Rect::new(LEFT, FIELD, WIDTH, self.name.preferred_height()));
    }

    fn set_column(&mut self, column: i32, feedback: &mut Feedback) {
        self.column = column;
        play_cue(
            feedback,
            &self.form.style.base,
            self.form.style.base.sounds.move_,
            if self.column == 0 {
                FORM_BOUNDS.cx()
            } else {
                PANEL.cx()
            },
            1.0,
            1.0,
        );
    }

    fn update_form(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let sideways = input.nav == Direction::Left || input.nav == Direction::Right;
        if sideways && !self.form.uses_horizontal() {
            if input.nav == Direction::Right {
                self.set_column(1, feedback);
            } else {
                refuse(
                    feedback,
                    &self.form.style.base,
                    input,
                    &mut self.edge,
                    FORM_BOUNDS.cx(),
                );
            }
            return;
        }
        let event = self.form.handle(input, feedback);
        if event == Event::Moved {
            self.help_age = 0.0;
        }
        if event == Event::None {
            return;
        }
        let row = self.form.row_at(self.form.focus());
        match event {
            Event::Changed => {
                self.status = format!("Event::changed  ·  {} = {}", row.label, self.value_of(row));
            }
            Event::Activated => {
                self.status = format!("Event::activated  ·  {}", row.label);
                if self.form.changed_id() == RESTORE {
                    self.restore_defaults();
                }
            }
            Event::Refused => {
                self.status = format!("Event::refused  ·  {}", row.label);
            }
            Event::Cancelled => {
                self.status = "Event::cancelled".to_string();
            }
            _ => {
                self.status = format!("Event::moved  ·  {}", row.label);
            }
        }
    }

    fn value_of(&self, row: &FormRow) -> String {
        match row.kind {
            FormRowKind::Toggle => (if row.on { "on" } else { "off" }).to_string(),
            FormRowKind::Choice => row.choice.value().to_string(),
            FormRowKind::Slider => self.form.slider_text(row),
            FormRowKind::Stepper => row.stepper.text(),
            _ => row.text.clone(),
        }
    }

    fn update_panel(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let at = if self.part == PART_STEPPER {
            STEPPER
        } else if self.part == PART_PICKER {
            PICKER
        } else {
            self.name.bounds()
        };
        if input.nav == Direction::Up || input.nav == Direction::Down {
            let next = self.part + (if input.nav == Direction::Down { 1 } else { -1 });
            if !(0..PARTS).contains(&next) {
                refuse(
                    feedback,
                    &self.form.style.base,
                    input,
                    &mut self.edge,
                    at.cx(),
                );
                return;
            }
            self.part = next;
            play_cue(
                feedback,
                &self.form.style.base,
                self.form.style.base.sounds.move_,
                at.cx(),
                1.0,
                1.0,
            );
            return;
        }
        let event;
        if self.part == PART_STEPPER {
            event = self.players.handle(input, feedback);
            if event == Event::Changed {
                self.status = format!("Stepper  ·  Event::changed  ·  {}", self.players.text());
            }
        } else if self.part == PART_PICKER {
            event = self.difficulty.handle(input, feedback);
            if event == Event::Changed {
                self.status = format!(
                    "ChoicePicker  ·  Event::changed  ·  {}",
                    self.difficulty.value()
                );
            } else if event == Event::Activated {
                self.status =
                    "ChoicePicker  ·  Event::activated (confirm_cycles is off)".to_string();
            }
        } else {
            // The text field has no use for left and right: they change column.
            if input.nav == Direction::Left {
                self.set_column(0, feedback);
                return;
            }
            if input.nav == Direction::Right {
                refuse(
                    feedback,
                    &self.form.style.base,
                    input,
                    &mut self.edge,
                    at.cx(),
                );
                return;
            }
            event = self.name.handle(input, feedback);
            if event == Event::Activated {
                // Where a real screen opens its keyboard, this one starts typing.
                self.name.clear();
                self.name.set_error("".to_string());
                self.typing = Some(NAMES[self.next_name as usize]);
                self.next_name = (self.next_name + 1) % NAME_COUNT;
                self.type_timer = 0.0;
                self.status = "TextField  ·  Event::activated  ·  typing with insert()".to_string();
            }
        }
        if event == Event::Refused {
            self.status = "Event::refused".to_string();
        } else if event == Event::Cancelled {
            self.status = "Event::cancelled".to_string();
        }
    }

    /// The stand-in for a keyboard: one insert() per tick, with the field's
    /// own type cue. The first character that does not fit ends it.
    fn type_name(&mut self, dt: f32, feedback: &mut Feedback) {
        if self.typing.is_none() {
            return;
        }
        self.type_timer += dt;
        while self.typing.is_some() && self.type_timer >= TYPE_EVERY {
            self.type_timer -= TYPE_EVERY;
            let Some((letter, rest)) = self.typing.and_then(|text| text.split_at_checked(1)) else {
                self.typing = None;
                break;
            };
            self.typing = Some(rest);
            if self.name.insert_feedback(letter.as_bytes()[0], feedback) == Event::Refused {
                let text = format!("{} characters at most", NAME_LIMIT);
                self.name.set_error(text);
                self.typing = None;
            }
        }
        self.form.set_value_text(
            PROFILE,
            if self.name.text().is_empty() {
                "Guest".to_string()
            } else {
                self.name.text().to_string()
            },
        );
    }

    fn preview_targets(&mut self) {
        self.brightness.target = self.form.slider_value(BRIGHTNESS) / 100.0;
        self.hdr.target = if self.form.toggle_value(HDR) {
            1.0
        } else {
            0.0
        };
        self.size.target = self.form.stepper_value(SCREEN_SIZE) as f32 / 100.0;
        let master = self.form.slider_value(MASTER) / 100.0;
        self.meter[0].target = master;
        self.meter[1].target = master * self.form.slider_value(MUSIC) / 10.0;
        self.meter[2].target = master * self.form.slider_value(EFFECTS);
    }

    fn snap_preview(&mut self) {
        self.preview_targets();
        self.brightness.snap(self.brightness.target);
        self.hdr.snap(self.hdr.target);
        self.size.snap(self.size.target);
        for meter in &mut self.meter {
            meter.snap(meter.target);
        }
    }

    fn update_preview(&mut self, dt: f32) {
        self.preview_targets();
        let omega = if self.reduced { 60.0 } else { 14.0 };
        self.brightness.update(dt, omega);
        self.hdr.update(dt, omega);
        self.size.update(dt, omega);
        for meter in &mut self.meter {
            meter.update(dt, omega);
        }
    }

    fn draw_preview(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let list = canvas.list;
        paint.label(
            "LIVE PREVIEW",
            LEFT,
            330.0,
            18.0,
            self.theme.text_muted,
            Align::Left,
        );
        // A small television: the picture dims with Brightness, gains a bright
        // highlight with HDR and shrinks with Screen size.
        let bezel = SCREEN.inset(-6.0);
        list.rounded_rect(bezel, 10.0, Color::rgb(0x08090c, 1.0));
        let size = self.size.value;
        let picture = Rect::new(
            SCREEN.cx() - SCREEN.w * size * 0.5,
            SCREEN.cy() - SCREEN.h * size * 0.5,
            SCREEN.w * size,
            SCREEN.h * size,
        );
        let title = self.context.catalog.at(0);
        if title.cover != 0 {
            list.image(
                title.cover,
                picture,
                Rect::new(0.0, 0.78, 1.0, -0.5625),
                Color::rgb(0xffffff, 1.0),
                5.0,
            );
        } else {
            list.gradient_rect(picture, 5.0, title.mid, title.dark);
        }
        let glare = self.hdr.value;
        if glare > 0.01 {
            list.glow(
                Rect::new(
                    picture.x + picture.w * 0.7,
                    picture.y + picture.h * 0.24,
                    2.0,
                    2.0,
                ),
                1.0,
                46.0 * size,
                title.accent.with_alpha(0.75 * glare),
            );
        }
        list.rounded_rect(
            picture,
            5.0,
            Color::rgb(0x000000, 0.82 * (1.0 - self.brightness.value)),
        );
        if glare > 0.01 {
            let badge = Rect::new(picture.x + picture.w - 62.0, picture.y + 10.0, 52.0, 26.0);
            list.rounded_rect(badge, 6.0, Color::rgb(0xffffff, 0.92 * glare));
            text(
                list,
                &canvas.fonts.semibold,
                "HDR",
                badge.cx(),
                badge.cy() + 6.5,
                18.0,
                Color::rgb(0x101216, glare),
                Align::Center,
                0.0,
            );
        }
        let mode = format!(
            "{}  ·  {}",
            self.form.choice_text(RESOLUTION),
            self.form.choice_text(REFRESH)
        );
        text(
            list,
            &canvas.fonts.semibold,
            &mode,
            picture.x + 12.0,
            picture.y + picture.h - 12.0,
            20.0,
            Color::rgb(0xffffff, 0.92),
            Align::Left,
            0.0,
        );
        // Volume meters: each bus is the master times its own level.
        const BUS: [&str; 3] = ["Master", "Music", "Effects"];
        let right = LEFT + WIDTH;
        for i in 0_i32..3 {
            let y = 360.0 + 40.0 * i as f32;
            paint.label(
                BUS[i as usize],
                METERS,
                y + 7.0,
                20.0,
                self.theme.text_muted,
                Align::Left,
            );
            paint.progress(
                Rect::new(METERS + 116.0, y - 8.0, right - METERS - 116.0, 16.0),
                self.meter[i as usize].value,
            );
        }
        let sound = format!(
            "{}{}",
            self.form.choice_text(OUTPUT),
            if self.form.toggle_value(NIGHT) {
                ", night mode"
            } else {
                ""
            }
        );
        paint.body(
            &fit_body(paint, &sound, 21.0, right - METERS),
            METERS,
            488.0,
            21.0,
            self.theme.text,
            Align::Left,
        );
        let pad = format!(
            "Vibration {}, dead zone {} %{}",
            self.form.choice_text(VIBRATION),
            self.form.stepper_value(DEAD_ZONE),
            if self.form.toggle_value(INVERT) {
                ", inverted"
            } else {
                ""
            }
        );
        paint.body(
            &fit_body(paint, &pad, 21.0, right - METERS),
            METERS,
            518.0,
            21.0,
            self.theme.text_muted,
            Align::Left,
        );
    }

    fn draw_parts(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        for i in 0..PART_FIELD {
            let at = if i == PART_STEPPER { STEPPER } else { PICKER };
            let focused = self.column == 1 && self.part == i;
            paint.label(
                PART_NAMES[i as usize],
                LEFT,
                at.cy() + 8.0,
                24.0,
                if focused {
                    self.theme.text
                } else {
                    self.theme.text_muted
                },
                Align::Left,
            );
        }
        self.players.draw(canvas);
        self.difficulty.draw(canvas);
        self.name.draw(canvas);
    }

    /// Variant 3 turns the inline description off and shows Form::help_text()
    /// in a place of the screen's own.
    fn draw_help(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let help = self.form.help_text();
        paint.well(HELP, paint.control_radius(HELP), self.theme.surface_high);
        let shown = if self.reduced {
            1.0
        } else {
            cubic_out(self.help_age / 0.25)
        };
        canvas.list.push_opacity(shown);
        paint.body(
            &fit_body(
                paint,
                &(if help.is_empty() {
                    "This row needs no explanation".to_string()
                } else {
                    help.to_string()
                }),
                22.0,
                HELP.w - 48.0,
            ),
            HELP.x + 24.0,
            HELP.cy() + 8.0,
            22.0,
            if help.is_empty() {
                self.theme.text_muted
            } else {
                self.theme.text
            },
            Align::Left,
        );
        canvas.list.pop_opacity();
    }
}

impl Page for FormsPage {
    fn title(&self) -> &'static str {
        "Forms"
    }

    fn summary(&self) -> &'static str {
        "ui::Form, and its parts on their own: Stepper, ChoicePicker, TextField"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize]
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        self.reduced = reduced_motion;
        self.apply_variant();
    }

    fn enter(&mut self) {
        self.form.enter();
        self.status.clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        self.help_age += dt;
        if input.is_pressed(Action::West) {
            self.variant = (self.variant + 1) % VARIANT_COUNT;
            self.apply_variant();
            play_cue(
                feedback,
                &self.form.style.base,
                self.form.style.base.sounds.change,
                -1.0,
                1.0,
                1.0,
            );
        } else if input.is_pressed(Action::North) {
            self.set_column(1 - self.column, feedback);
        } else if self.column == 0 {
            self.update_form(input, feedback);
        } else {
            self.update_panel(input, feedback);
        }
        self.type_name(dt, feedback);
        self.form.set_active(self.column == 0);
        self.players
            .set_active(self.column == 1 && self.part == PART_STEPPER);
        self.difficulty
            .set_active(self.column == 1 && self.part == PART_PICKER);
        self.name
            .set_active(self.column == 1 && self.part == PART_FIELD);
        self.form.update(dt);
        self.players.update(dt);
        self.difficulty.update(dt);
        self.name.update(dt);
        self.edge.update(dt, 9.0);
        self.update_preview(dt);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let nudge = if self.reduced {
            0.0
        } else {
            shake(self.edge.value, self.clock, 10.0, 9.0)
        };
        paint.label(
            "A settings form: every row kind, sections, descriptions",
            FORM_BOUNDS.x + (if self.column == 0 { nudge } else { 0.0 }),
            CAPTION,
            20.0,
            if self.column == 0 {
                paint.page_text()
            } else {
                paint.page_text_muted()
            },
            Align::Left,
        );
        paint.label(
            "What the values mean, and the form's parts on their own",
            PANEL.x + (if self.column == 1 { nudge } else { 0.0 }),
            CAPTION,
            20.0,
            if self.column == 1 {
                paint.page_text()
            } else {
                paint.page_text_muted()
            },
            Align::Left,
        );
        self.form.draw(canvas);
        if self.variant == 3 {
            self.draw_help(canvas, &paint);
        }
        paint.panel(PANEL);
        self.draw_preview(canvas, &paint);
        canvas.list.rounded_rect(
            Rect::new(LEFT, RULE, WIDTH, 1.5),
            0.0,
            self.theme.text_muted.with_alpha(0.22),
        );
        self.draw_parts(canvas, &paint);
        if !self.status.is_empty() {
            paint.body(
                &fit_body(&paint, &self.status, 22.0, FORM_BOUNDS.w),
                PAGE_AREA.x,
                STATUS,
                22.0,
                paint.page_text_muted(),
                Align::Left,
            );
        }
        paint.body(
            &fit_body(
                &paint,
                "Left / right change column where the row has no use for them",
                20.0,
                PANEL.w,
            ),
            PANEL.x,
            STATUS,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
    }

    fn hints(&self) -> &[Hint] {
        let edits = if self.column == 0 {
            self.form.uses_horizontal()
        } else {
            self.part != PART_FIELD
        };
        if edits { &HINTS_EDIT } else { &HINTS_CROSS }
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_forms_page(context: &Context) -> Box<dyn Page> {
    Box::new(FormsPage::new(context))
}
