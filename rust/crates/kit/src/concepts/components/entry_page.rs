// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: the keyboard and the other entry components.
//!
//! Everything a screen needs to take text and buttons from a controller. On
//! the left a TextField, the Keyboard and a PinEntry; in the middle a
//! SearchField over the catalogue and the button that opens an InputPrompt; on
//! the right a KeyBinder.
//!
//! The one design problem of such a screen is that three fields want one
//! keyboard, and the keyboard wants the D-pad the fields are reached with. The
//! rule here is the one TextField was built for: the D-pad moves between the
//! fields; Cross on a field hands the focus to the keyboard, which then types
//! into that field; Circle or the Done key hands it back. The field keeps its
//! caret meanwhile, so the player sees where the text goes. Triangle on a
//! field lets the page type for the player through Keyboard::tap(), which is
//! also how the tour types.

use crate::app::concept::{Context, TourStep};
use crate::audio::cues::Cue;
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, clamp01};
use crate::gfx::draw_list::Rect;
use crate::gfx::font::Align;
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, HighlightKind, default_theme, fit_body, fit_label, play_cue,
    refuse,
};
use crate::ui::components::input_prompt::{InputPrompt, InputPromptStyle};
use crate::ui::components::key_binder::{BindConflict, KeyBinder, KeyBinderStyle, KeyBinding};
use crate::ui::components::keyboard::{Keyboard, KeyboardLayout, KeyboardStyle};
use crate::ui::components::pin_entry::{PinEntry, PinEntryStyle, PinState};
use crate::ui::components::search_field::{SearchField, SearchFieldStyle, Suggestion};
use crate::ui::components::text_field::{TextField, TextFieldStyle};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::Theme;
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

const NAME: Rect = Rect::new(96.0, 290.0, 800.0, 92.0);
const KEYS: Rect = Rect::new(96.0, 398.0, 800.0, 330.0);
const PIN: Rect = Rect::new(96.0, 746.0, 800.0, 160.0);
const SEARCH: Rect = Rect::new(936.0, 290.0, 440.0, 380.0);
const BUTTON: Rect = Rect::new(936.0, 752.0, 300.0, 56.0);
const BINDER: Rect = Rect::new(1412.0, 290.0, 412.0, 470.0);
const CAPTION: f32 = 268.0;
const STATUS: f32 = 930.0;
/// one key of the numeric pad
const PAD_KEY: f32 = 100.0;
const STOP_NAME: i32 = 0;
const STOP_PIN: i32 = 1;
const STOP_SEARCH: i32 = 2;
const STOP_PROMPT: i32 = 3;
const STOP_BINDER: i32 = 4;
const JUMP: i32 = 1;
const DODGE: i32 = 2;
const ATTACK: i32 = 3;
const INTERACT: i32 = 4;
const MAP: i32 = 5;
const PHOTO: i32 = 6;
const NAME_LIMIT: i32 = 14;
const SEARCH_LIMIT: i32 = 24;
/// the page's own typing, one key per tick
const TYPE_EVERY: f32 = 0.13;
const DEMO_NAME: &str = "Marlowe";
const DEMO_QUERY: &str = "ar";
const FOCUS_RULE: &str = "Cross on a field gives the keyboard the focus; Circle gives it back";
static VARIANTS: [&str; 3] = [
    "Surface keys, plate",
    "Numeric pad, masked PIN",
    "Flat keys, underline",
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
/// the PIN is typed on a numeric pad
const PAD_VARIANT: i32 = 1;
static HINTS_FIELD: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Type",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Type for me",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static HINTS_TYPING: [Hint; 5] = [
    Hint {
        button: Button::Dpad,
        label: "Keys",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Press",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Space",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "To the field",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static HINTS_STOP: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Choose",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static HINTS_PIN_EDIT: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Digit, box",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Next",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Leave",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static HINTS_LIST: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Pick",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "To the field",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static HINTS_LISTENING: [Hint; 1] = [Hint {
    button: Button::Circle,
    label: "Keep the old button",
    ..Hint::DEFAULT
}];
static HINTS_PROMPT: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Keys",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Press",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Space",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Cancel",
        ..Hint::DEFAULT
    },
];
static TOUR: [TourStep; 25] = [
    TourStep {
        wait: 0.6,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.3,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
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
        wait: 0.6,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "entry",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Left,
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
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "entry-pin",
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
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "entry-prompt",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::North),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.6,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "entry-numeric",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.25,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.0,
        press: action_bit(Action::North),
        nav: Direction::None,
        capture: "entry-flat",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
];
fn button_name(action: Action) -> &'static str {
    match action {
        Action::Confirm => "Cross",
        Action::Back => "Circle",
        Action::North => "Triangle",
        Action::West => "Square",
        Action::Up => "D-pad up",
        Action::Down => "D-pad down",
        Action::Left => "D-pad left",
        Action::Right => "D-pad right",
        Action::L3 => "L3",
        Action::R3 => "R3",
        _ => "nothing",
    }
}

struct EntryPage {
    theme: Theme,
    reduced: bool,
    name: TextField,
    keyboard: Keyboard,
    pin: PinEntry,
    search: SearchField,
    binder: KeyBinder,
    prompt: InputPrompt,
    stop: i32,
    variant: i32,
    /// the keyboard has the focus and feeds the stop
    typing: bool,
    /// the code has the D-pad
    pin_editing: bool,
    /// the keyboard shows the numeric pad
    pad: bool,
    /// the rest of what the page is typing
    demo: Option<&'static str>,
    demo_timer: f32,
    clock: f32,
    button_focus: Spring,
    button_press: Pulse,
    edge: Pulse,
    status: String,
    answer: String,
    saved: String,
}

impl EntryPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            theme: *default_theme(),
            reduced: false,
            name: TextField::default(),
            keyboard: Keyboard::default(),
            pin: PinEntry::default(),
            search: SearchField::default(),
            binder: KeyBinder::default(),
            prompt: InputPrompt::default(),
            stop: STOP_NAME,
            variant: 0,
            typing: false,
            pin_editing: false,
            pad: false,
            demo: None,
            demo_timer: 0.0,
            clock: 0.0,
            button_focus: Spring::default(),
            button_press: Pulse::default(),
            edge: Pulse::default(),
            status: String::new(),
            answer: String::new(),
            saved: String::new(),
        };
        this.name.set_label("Profile name".to_string());
        this.name
            .set_placeholder("Cross to type, Triangle to watch".to_string());
        this.search
            .set_placeholder("Search the library".to_string());
        this.search.set_recent(vec![
            "paper kites".to_string(),
            "racing".to_string(),
            "tide".to_string(),
        ]);
        // The lambda holds a reference to the catalogue, which outlives the
        // page, and nothing of the page itself.

        let catalog = context.catalog.clone();
        this.search.provider = Some(Rc::new(move |query: &str, out: &mut Vec<Suggestion>| {
            for item in catalog.items() {
                if Self::contains(item.title, query) {
                    out.push(Suggestion {
                        text: item.title.to_string(),
                        detail: item.genre.to_string(),
                        tag: 0,
                    });
                }
            }
        }));
        this.binder.set_bindings(vec![
            KeyBinding {
                id: JUMP,
                label: "Jump".to_string(),
                action: Action::Confirm,
                fallback: Action::Count,
                locked: false,
            },
            KeyBinding {
                id: DODGE,
                label: "Dodge".to_string(),
                action: Action::Back,
                fallback: Action::Count,
                locked: false,
            },
            KeyBinding {
                id: ATTACK,
                label: "Attack".to_string(),
                action: Action::West,
                fallback: Action::Count,
                locked: false,
            },
            KeyBinding {
                id: INTERACT,
                label: "Interact".to_string(),
                action: Action::North,
                fallback: Action::Count,
                locked: false,
            },
            KeyBinding {
                id: MAP,
                label: "Open the map".to_string(),
                action: Action::Up,
                fallback: Action::Count,
                locked: false,
            },
            KeyBinding {
                id: PHOTO,
                label: "Photo mode".to_string(),
                action: Action::R3,
                fallback: Action::Count,
                locked: false,
            },
        ]);
        this.prompt.set_title("Name this save".to_string());
        this.prompt.field.set_placeholder("Untitled".to_string());
        this.restyle(default_theme(), false);
        this
    }

    /// True if `text` contains `query`, ignoring ASCII case.
    fn contains(text: &str, query: &str) -> bool {
        if query.is_empty() || query.len() > text.len() {
            return false;
        }
        let lower = |c: u8| -> u8 {
            if c.is_ascii_uppercase() {
                (c as i32 - b'A' as i32 + b'a' as i32) as u8
            } else {
                c
            }
        };
        {
            let mut at: usize = 0;
            while at + query.len() <= text.len() {
                let mut same: usize = 0;
                while same < query.len()
                    && lower(text.as_bytes()[at + same]) == lower(query.as_bytes()[same])
                {
                    same += 1;
                }
                if same == query.len() {
                    return true;
                }
                at += 1;
            }
        }
        false
    }

    fn code(&self) -> &'static str {
        if self.variant == PAD_VARIANT {
            "258025"
        } else {
            "2580"
        }
    }

    /// Square: the same components with other knobs. Every style starts from
    /// its defaults again, so a variant only names what it changes. Text,
    /// digits, bindings and focus are not part of a style and survive.
    fn apply_variant(&mut self) {
        let mut field = TextFieldStyle::default();
        let mut keys = KeyboardStyle::default();
        let mut pin = PinEntryStyle::default();
        let mut search = SearchFieldStyle::default();
        let mut binder = KeyBinderStyle::default();
        let mut prompt = InputPromptStyle::default();
        field.max_length = NAME_LIMIT;
        field.on_page = true;
        keys.bindings.space = Action::North; // Square is the page's variant button
        pin.on_page = true;
        search.on_page = true;
        search.keep_open = true;
        search.fill_on_pick = false;
        search.max_length = SEARCH_LIMIT;
        search.exits.left = true;
        search.exits.right = true;
        search.exits.down = true;
        binder.on_page = true;
        binder.exits.left = true;
        prompt.max_length = 16;
        let mut prompt_keys = keys.clone();
        match self.variant {
            PAD_VARIANT => {
                keys.highlight.kind = HighlightKind::Ring;
                pin.length = 6;
                pin.group = 3;
                pin.masked = true;
                pin.spin = false;
                pin.enter = Cue::Count;
                pin.erase = Cue::Count;
                search.pill = true;
                search.highlight.kind = HighlightKind::Bar;
                binder.conflict = BindConflict::Refuse;
                binder.panel = true;
                binder.dividers = false;
                binder.row_height = 56.0;
                binder.highlight.kind = HighlightKind::Bar;
                prompt_keys.highlight.kind = HighlightKind::Ring;
            }
            2 => {
                keys.surfaces = false;
                keys.panel = false;
                keys.highlight.kind = HighlightKind::Underline;
                keys.key_width = 66.0;
                keys.key_height = 52.0;
                keys.gap = 6.0;
                keys.label_size = 27.0;
                pin.box_width = 54.0;
                pin.box_height = 64.0;
                pin.digit_size = 31.0;
                search.list_panel = false;
                search.row_icons = false;
                search.row_height = 46.0;
                search.highlight.kind = HighlightKind::Underline;
                binder.highlight.kind = HighlightKind::Underline;
                binder.dividers = false;
                binder.glyph_size = 34.0;
                binder.row_height = 54.0;
                prompt_keys.surfaces = false;
                prompt_keys.highlight.kind = HighlightKind::Underline;
                prompt.buttons = false;
            }
            _ => {}
        }
        let themed = |style: &mut ComponentStyle| {
            style.theme = self.theme;
            style.reduced_motion = self.reduced;
        };
        themed(&mut field.base);
        themed(&mut keys.base);
        themed(&mut pin.base);
        themed(&mut search.base);
        themed(&mut binder.base);
        themed(&mut prompt.base);
        self.name.style = field.clone();
        self.keyboard.style = keys.clone();
        self.pin.style = pin;
        self.search.style = search.clone();
        self.binder.style = binder.clone();
        self.prompt.style = prompt.clone();
        // The prompt gives its keyboard the theme and the sizes; the look of
        // the keys is ours to choose.
        self.prompt.keyboard.style.surfaces = prompt_keys.surfaces;
        self.prompt.keyboard.style.highlight = prompt_keys.highlight;
        self.prompt.keyboard.style.bindings = prompt_keys.bindings;
        self.name.set_bounds(Rect::new(
            NAME.x,
            NAME.y,
            NAME.w,
            self.name.preferred_height(),
        ));
        let label = format!("Parental code (it is {})", self.code());
        self.pin.set_label(label);
        self.pin.set_bounds(PIN);
        self.search.set_bounds(SEARCH);
        self.binder.set_bounds(Rect::new(
            BINDER.x,
            BINDER.y,
            BINDER.w,
            self.binder.preferred_height(),
        ));
        self.aim_keyboard();
    }

    /// The keyboard follows the field it serves: a numeric pad for the code
    /// (in the pad variant), letters for everything else, and the limits of
    /// the text it feeds.
    fn aim_keyboard(&mut self) {
        let pad = self.variant == PAD_VARIANT && self.stop == STOP_PIN;
        if pad != self.pad {
            self.pad = pad;
            if pad {
                self.keyboard.set_layouts(vec![KeyboardLayout::numeric()]);
            } else {
                self.keyboard
                    .set_layouts(vec![KeyboardLayout::letters(), KeyboardLayout::symbols()]);
            }
        }
        if pad {
            self.keyboard.style.key_width = PAD_KEY;
            let width = self.keyboard.preferred_width();
            self.keyboard
                .set_bounds(Rect::new(KEYS.cx() - width * 0.5, KEYS.y, width, KEYS.h));
        } else {
            if self.variant != 2 {
                self.keyboard.style.key_width = 0.0;
            }
            self.keyboard.set_bounds(KEYS);
        }
        self.keyboard.style.auto_capital = self.stop == STOP_NAME;
        if self.stop == STOP_NAME {
            self.keyboard.style.max_length = NAME_LIMIT;
            self.keyboard.set_length(self.name.length());
        } else if self.stop == STOP_SEARCH {
            self.keyboard.style.max_length = SEARCH_LIMIT;
            self.keyboard.set_length(self.search.length());
        } else {
            // The code keeps its own count.
            self.keyboard.style.max_length = 0;
            self.keyboard.set_length(-1);
        }
    }

    fn next_variant(&mut self, feedback: &mut Feedback) {
        self.variant = (self.variant + 1) % VARIANT_COUNT;
        // A code of another length is another code.
        self.pin.reset();
        self.pin_editing = false;
        if self.stop == STOP_PIN {
            self.typing = false;
        }
        self.demo = None;
        self.apply_variant();
        play_cue(
            feedback,
            &self.name.style.base,
            self.name.style.base.sounds.change,
            -1.0,
            1.0,
            1.0,
        );
    }

    fn go(&mut self, stop: i32, at: Rect, feedback: &mut Feedback) {
        self.stop = stop;
        self.demo = None;
        play_cue(
            feedback,
            &self.name.style.base,
            self.name.style.base.sounds.move_,
            at.cx(),
            1.0,
            1.0,
        );
    }

    fn edge(&mut self, input: &InputFrame, at: Rect, feedback: &mut Feedback) {
        refuse(
            feedback,
            &self.name.style.base,
            input,
            &mut self.edge,
            at.cx(),
        );
    }

    /// What the keyboard sent out goes into the field that has the focus.
    fn feed(&mut self, feedback: &mut Feedback) {
        let typed = self.keyboard.typed();
        let erased = self.keyboard.erased();
        if typed.is_empty() && erased == 0 {
            return;
        }
        if self.stop == STOP_NAME {
            for _ in 0..erased {
                self.name.backspace();
            }
            self.name.insert_utf8(typed);
            self.status = format!("Keyboard  ·  Event::changed  ·  {}", self.name.text());
        } else if self.stop == STOP_SEARCH {
            for _ in 0..erased {
                self.search.backspace();
            }
            self.search.insert_utf8(typed);
            self.status = format!("Keyboard  ·  Event::changed  ·  {}", self.search.text());
        } else if self.stop == STOP_PIN {
            for _ in 0..erased {
                self.pin.backspace(feedback);
            }
            if !typed.is_empty() && self.pin.insert_digits(typed, feedback) == Event::Activated {
                self.verify(feedback);
            }
        }
    }

    fn verify(&mut self, feedback: &mut Feedback) {
        if self.pin.value() == self.code() {
            self.pin.accept(feedback);
            self.status = "PinEntry  ·  Event::activated  ·  accepted".to_string();
            self.pin_editing = false;
            self.typing = false;
        } else {
            self.pin.reject(feedback, String::new());
            self.status = "PinEntry  ·  Event::activated  ·  rejected, try again".to_string();
        }
    }

    fn start_demo(&mut self, feedback: &mut Feedback) {
        if self.stop == STOP_NAME {
            self.name.clear();
            self.demo = Some(DEMO_NAME);
        } else if self.stop == STOP_SEARCH {
            self.search.clear();
            self.demo = Some(DEMO_QUERY);
        } else {
            self.pin.reset();
            self.demo = Some(self.code());
        }
        self.demo_timer = 0.0;
        self.aim_keyboard();
        play_cue(
            feedback,
            &self.name.style.base,
            self.name.style.base.sounds.activate,
            -1.0,
            1.0,
            1.0,
        );
    }

    /// The page as a player: one tap() per tick. The keyboard moves its
    /// highlight to the key, dips it and plays the cue, as for a real press.
    fn run_demo(&mut self, dt: f32, feedback: &mut Feedback) {
        if self.demo.is_none() {
            return;
        }
        self.demo_timer += dt;
        while self.demo.is_some() && self.demo_timer >= TYPE_EVERY {
            self.demo_timer -= TYPE_EVERY;
            let Some((key, rest)) = self.demo.and_then(|text| text.split_at_checked(1)) else {
                self.demo = None;
                break;
            };
            self.demo = Some(rest);
            self.aim_keyboard();
            self.keyboard.tap(key, feedback);
            self.feed(feedback);
        }
    }

    fn update_typing(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        self.aim_keyboard();
        let event = self.keyboard.handle(input, feedback);
        self.feed(feedback);
        if event == Event::Activated || event == Event::Cancelled {
            self.typing = false;
            self.status = (if event == Event::Activated {
                "Keyboard  ·  Event::activated (Done)"
            } else {
                "Keyboard  ·  Event::cancelled"
            })
            .to_string();
        } else if event == Event::Refused {
            self.status = "Keyboard  ·  Event::refused".to_string();
        }
    }

    fn update_stop(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        match self.stop {
            STOP_NAME => {
                self.update_name(input, feedback);
            }
            STOP_PIN => {
                self.update_pin(input, feedback);
            }
            STOP_SEARCH => {
                self.update_search(input, feedback);
            }
            STOP_PROMPT => {
                self.update_button(input, feedback);
            }
            _ => {
                self.update_binder(input, feedback);
            }
        }
    }

    fn update_name(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Down {
            self.go(STOP_PIN, PIN, feedback);
        } else if input.nav == Direction::Right {
            self.go(STOP_SEARCH, SEARCH, feedback);
        } else if input.nav != Direction::None {
            self.edge(input, NAME, feedback);
        } else if input.is_pressed(Action::North) {
            self.start_demo(feedback);
        } else if self.name.handle(input, feedback) == Event::Activated {
            self.typing = true;
        }
    }

    fn update_pin(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if self.pin_editing {
            // The component has the pad: up and down spin, left and right
            // change box, confirm moves on and submits.
            let event = self.pin.handle(input, feedback);
            if event == Event::Activated {
                self.verify(feedback);
            } else if event == Event::Cancelled {
                self.pin_editing = false;
            } else if event == Event::Changed {
                self.status = format!("PinEntry  ·  Event::changed  ·  {}", self.pin.value());
            }
            return;
        }
        if input.nav == Direction::Up {
            self.go(STOP_NAME, NAME, feedback);
        } else if input.nav == Direction::Right {
            self.go(STOP_PROMPT, BUTTON, feedback);
        } else if input.nav != Direction::None {
            self.edge(input, PIN, feedback);
        } else if input.is_pressed(Action::North) && self.variant == PAD_VARIANT {
            self.start_demo(feedback);
        } else if input.is_pressed(Action::Confirm) {
            if self.pin.state() == PinState::Success {
                self.pin.reset();
            }
            if self.variant == PAD_VARIANT {
                self.typing = true;
            } else {
                self.pin_editing = true;
            }
            play_cue(
                feedback,
                &self.pin.style.base,
                self.pin.style.base.sounds.activate,
                PIN.x + 140.0,
                1.0,
                1.0,
            );
        }
    }

    fn update_search(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::North) && !self.search.in_list() {
            self.start_demo(feedback);
            return;
        }
        let event = self.search.handle(input, feedback);
        if event == Event::Activated {
            if self.search.has_pick() {
                self.status = format!(
                    "SearchField  ·  Event::activated  ·  picked {}",
                    self.search.picked().text
                );
            } else {
                self.typing = true;
            }
        } else if event == Event::Changed {
            self.status = "SearchField  ·  Event::changed  ·  cleared".to_string();
        } else if event == Event::None {
            if self.search.exit() == Direction::Left {
                self.go(STOP_NAME, NAME, feedback);
            } else if self.search.exit() == Direction::Right {
                self.go(STOP_BINDER, BINDER, feedback);
            } else if self.search.exit() == Direction::Down {
                self.go(STOP_PROMPT, BUTTON, feedback);
            }
        }
    }

    fn update_button(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.nav == Direction::Up {
            self.go(STOP_SEARCH, SEARCH, feedback);
        } else if input.nav == Direction::Left {
            self.go(STOP_PIN, PIN, feedback);
        } else if input.nav == Direction::Right {
            self.go(STOP_BINDER, BINDER, feedback);
        } else if input.nav != Direction::None {
            self.edge(input, BUTTON, feedback);
        } else if input.is_pressed(Action::Confirm) {
            self.button_press.trigger(1.0);
            self.prompt.open(feedback, &self.saved);
        }
    }

    fn update_binder(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.binder.handle(input, feedback);
        if event == Event::Changed {
            let id = self.binder.changed_id();
            if id == KeyBinder::RESET_ID {
                self.status = "KeyBinder  ·  Event::changed  ·  defaults restored".to_string();
            } else {
                for row in self.binder.bindings() {
                    if row.id == id {
                        self.status = format!(
                            "KeyBinder  ·  Event::changed  ·  {} is on {}",
                            row.label,
                            button_name(row.action)
                        );
                    }
                }
            }
        } else if event == Event::Activated {
            self.status = "KeyBinder  ·  Event::activated  ·  listening".to_string();
        } else if event == Event::Refused {
            self.status = "KeyBinder  ·  Event::refused".to_string();
        } else if event == Event::None && self.binder.exit() == Direction::Left {
            self.go(STOP_SEARCH, SEARCH, feedback);
        }
    }

    fn update_prompt(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.prompt.handle(input, feedback);
        if event == Event::Activated {
            self.saved = self.prompt.text().to_string();
            self.answer = format!("Saved as \"{}\"", self.saved);
            self.status = format!("InputPrompt  ·  Event::activated  ·  {}", self.saved);
        } else if event == Event::Cancelled {
            self.answer = "Cancelled: nothing changed".to_string();
            self.status = "InputPrompt  ·  Event::cancelled".to_string();
        }
    }
}

impl Page for EntryPage {
    fn title(&self) -> &'static str {
        "Entry"
    }

    fn summary(&self) -> &'static str {
        "Typing with a pad: Keyboard, PinEntry, SearchField, KeyBinder, InputPrompt"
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
        self.typing = false;
        self.pin_editing = false;
        self.demo = None;
        self.prompt.dismiss();
        self.binder.stop_listening();
        self.keyboard.enter();
        self.status.clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        if self.prompt.is_open() {
            self.update_prompt(input, feedback);
        } else if self.binder.listening() {
            self.update_binder(input, feedback);
        } else if input.is_pressed(Action::West) {
            self.next_variant(feedback);
        } else if self.typing {
            self.update_typing(input, feedback);
        } else {
            self.update_stop(input, feedback);
        }
        self.run_demo(dt, feedback);
        self.aim_keyboard();
        // One focus at a time: while the keys have it, the field they feed
        // keeps its caret and gives up its ring.
        let keys = self.typing || self.demo.is_some();
        self.name.style.base.theme.focus.a = if keys { 0.0 } else { self.theme.focus.a };
        self.search.style.focus_ring = !keys;
        self.name.set_active(self.stop == STOP_NAME);
        self.pin.set_active(self.stop == STOP_PIN);
        self.search.set_active(self.stop == STOP_SEARCH);
        self.binder.set_active(self.stop == STOP_BINDER);
        self.keyboard.set_active(self.typing || self.demo.is_some());
        self.name.update(dt);
        self.keyboard.update(dt);
        self.pin.update(dt);
        self.search.update(dt);
        self.binder.update(dt);
        self.prompt.update(dt);
        self.button_focus.target = if self.stop == STOP_PROMPT { 1.0 } else { 0.0 };
        self.button_focus.update(dt, 18.0);
        self.button_press.update(dt, 9.0);
        self.edge.update(dt, 9.0);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let nudge = if self.reduced {
            0.0
        } else {
            shake(self.edge.value, self.clock, 10.0, 9.0)
        };
        let column = if self.stop == STOP_BINDER {
            2
        } else if self.stop >= STOP_SEARCH {
            1
        } else {
            0
        };
        let caption = |index: i32, text: &str, area: Rect| {
            let active = index == column;
            paint.label(
                &fit_label(&paint, text, 20.0, area.w),
                area.x + (if active { nudge } else { 0.0 }),
                CAPTION,
                20.0,
                if active {
                    paint.page_text()
                } else {
                    paint.page_text_muted()
                },
                Align::Left,
            );
        };
        caption(0, "One keyboard for every field", NAME);
        caption(1, "Search with suggestions", SEARCH);
        caption(2, "Remap: Cross, then a button", BINDER);
        self.name.draw(canvas);
        self.keyboard.draw(canvas);
        self.pin.draw(canvas);
        self.binder.draw(canvas);
        let legend = self.binder.bounds().y + self.binder.bounds().h + 40.0;
        paint.body(
            &fit_body(
                &paint,
                if self.variant == PAD_VARIANT {
                    "A taken button is refused"
                } else {
                    "A taken button swaps the two rows"
                },
                20.0,
                BINDER.w,
            ),
            BINDER.x,
            legend,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
        paint.body(
            &fit_body(&paint, "A row listens for four seconds", 20.0, BINDER.w),
            BINDER.x,
            legend + 30.0,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
        paint.label(
            &fit_label(&paint, "The overlay most screens want", 20.0, SEARCH.w),
            BUTTON.x,
            BUTTON.y - 18.0,
            20.0,
            if self.stop == STOP_PROMPT {
                paint.page_text()
            } else {
                paint.page_text_muted()
            },
            Align::Left,
        );
        let look = Look {
            focus: self.button_focus.value,
            press: clamp01(self.button_press.value),
            ..Look::default()
        };
        paint.button(
            BUTTON,
            &fit_label(&paint, "Name a save", 24.0, BUTTON.w - 28.0),
            ButtonKind::Secondary,
            look,
        );
        if !self.answer.is_empty() {
            paint.body(
                &fit_body(&paint, &self.answer, 21.0, SEARCH.w),
                BUTTON.x,
                BUTTON.y + BUTTON.h + 38.0,
                21.0,
                paint.page_text_muted(),
                Align::Left,
            );
        }
        // The search field is drawn last in its column: its list floats.
        self.search.draw(canvas);
        if !self.status.is_empty() {
            paint.body(
                &fit_body(&paint, &self.status, 22.0, NAME.w),
                PAGE_AREA.x,
                STATUS,
                22.0,
                paint.page_text_muted(),
                Align::Left,
            );
        }
        let right = PAGE_AREA.x + PAGE_AREA.w;
        paint.body(
            &fit_body(&paint, FOCUS_RULE, 20.0, right - SEARCH.x),
            SEARCH.x,
            STATUS,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
    }

    fn draw_modal(&self, canvas: &Canvas<'_>) {
        self.prompt.draw(canvas);
    }

    fn hints(&self) -> &[Hint] {
        if self.prompt.is_open() {
            return &HINTS_PROMPT;
        }
        if self.binder.listening() {
            return &HINTS_LISTENING;
        }
        if self.typing {
            return &HINTS_TYPING;
        }
        if self.pin_editing {
            return &HINTS_PIN_EDIT;
        }
        if self.stop == STOP_SEARCH && self.search.in_list() {
            return &HINTS_LIST;
        }
        if self.stop == STOP_NAME
            || self.stop == STOP_SEARCH && !self.search.in_list()
            || self.stop == STOP_PIN && self.variant == PAD_VARIANT
        {
            return &HINTS_FIELD;
        }
        &HINTS_STOP
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_entry_page(context: &Context) -> Box<dyn Page> {
    Box::new(EntryPage::new(context))
}
