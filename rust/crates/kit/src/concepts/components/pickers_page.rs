// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: the pickers, as a "create your profile" board.
//!
//! Every component that chooses a value from a set, in use on one board:
//! Select (region, language), RadioGroup, CheckGroup, TagSelect, DatePicker,
//! TimePicker, RangeSlider, ColorPicker and Slider, with a card that sums up
//! the profile as it is edited.
//!
//! The design problem of such a board is the D-pad: it has to move between ten
//! components, and most of them want it for themselves. The rule here:
//!
//!   - groups, chips and swatches use the directions inside and let the focus
//!     out through their edges (ui::EdgeExits);
//!   - sliders use left and right, so up and down move on;
//!   - the wheels and the colour field use all four with no edge to leave by,
//!     so they are entered with Cross and left with Circle; until then the
//!     D-pad passes over them;
//!   - an open Select is modal.
//!
//! The hint row always says which of these applies to the focused component.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::EdgeExits;
use crate::ui::components::choice_group::{
    CheckGroup, ChoiceGroupStyle, ChoiceItem, ChoiceLayout, RadioGroup,
};
use crate::ui::components::color_picker::{ColorPicker, ColorPickerKind, ColorPickerStyle};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, HighlightKind, default_theme, fit_body, fit_label, play_cue,
    refuse,
};
use crate::ui::components::range_slider::{BubbleMode, RangeSlider, Slider, SliderStyle};
use crate::ui::components::select::{Select, SelectLabel, SelectOption, SelectStyle};
use crate::ui::components::tag_select::{TagOption, TagSelect, TagSelectStyle, TagShape};
use crate::ui::components::wheel_picker::{
    DateOrder, DatePicker, DatePickerStyle, MonthStyle, TimePicker, TimePickerStyle,
};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::{Pulse, SpringColor, shake};
use crate::ui::theme::Theme;
use crate::ui::widgets::Painter;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cell::Cell;

const TOP: f32 = 290.0;
const BOTTOM: f32 = 880.0;
/// inside a panel
const PAD: f32 = 24.0;
/// between components of a column
const GAP: f32 = 20.0;
static COLUMN: [Rect; 3] = [
    Rect::new(96.0, TOP, 500.0, BOTTOM - TOP),
    Rect::new(620.0, TOP, 600.0, BOTTOM - TOP),
    Rect::new(1244.0, TOP, 580.0, BOTTOM - TOP),
];
/// the title line and three rows of chips
const TAGS_HEIGHT: f32 = 182.0;
/// the title line and three rows of swatches
const COLOR_HEIGHT: f32 = 186.0;
const DATE_WIDTH: f32 = 300.0;
const CAPTION: f32 = 268.0;
const STATUS: f32 = 930.0;
static CAPTIONS: [&str; 3] = [
    "Select, RadioGroup, CheckGroup",
    "TagSelect, DatePicker, TimePicker, RangeSlider",
    "ColorPicker, Slider, the profile so far",
];
const REGION: i32 = 0;
const LANGUAGE: i32 = 1;
const STYLE: i32 = 2;
const NOTIFY: i32 = 3;
const TAGS: i32 = 4;
const DATE: i32 = 5;
const TIME: i32 = 6;
const RANGE: i32 = 7;
const COLOR: i32 = 8;
const VOLUME: i32 = 9;
static NODE_NAMES: [&str; 10] = [
    "Select",
    "Select",
    "RadioGroup",
    "CheckGroup",
    "TagSelect",
    "DatePicker",
    "TimePicker",
    "RangeSlider",
    "ColorPicker",
    "Slider",
];
/// Where each direction leads from a component (-1: the board ends there).
#[derive(Clone, Copy, Default)]
struct Links {
    up: i32,
    down: i32,
    left: i32,
    right: i32,
}

static LINKS: [Links; 10] = [
    Links {
        up: -1,
        down: LANGUAGE,
        left: -1,
        right: TAGS,
    },
    Links {
        up: REGION,
        down: STYLE,
        left: -1,
        right: TAGS,
    },
    Links {
        up: LANGUAGE,
        down: NOTIFY,
        left: -1,
        right: DATE,
    },
    Links {
        up: STYLE,
        down: -1,
        left: -1,
        right: RANGE,
    },
    Links {
        up: -1,
        down: DATE,
        left: REGION,
        right: COLOR,
    },
    Links {
        up: TAGS,
        down: RANGE,
        left: STYLE,
        right: TIME,
    },
    Links {
        up: TAGS,
        down: RANGE,
        left: DATE,
        right: VOLUME,
    },
    Links {
        up: DATE,
        down: -1,
        left: NOTIFY,
        right: VOLUME,
    },
    Links {
        up: -1,
        down: VOLUME,
        left: TAGS,
        right: -1,
    },
    Links {
        up: COLOR,
        down: -1,
        left: TIME,
        right: -1,
    },
];
static REGIONS: [&str; 22] = [
    "Northern Isles",
    "Amber Coast",
    "Lantern Pass",
    "Glass Harbour",
    "Saltmarsh",
    "High Steppe",
    "Ember Reach",
    "Quiet Fjords",
    "Old Capital",
    "Windward Keys",
    "Copper Hills",
    "Mistral Bay",
    "Thornwood",
    "Sunken Vale",
    "Starfall Ridge",
    "Low Country",
    "Granite Shore",
    "Meadowlands",
    "Far Atolls",
    "Iron Delta",
    "Cloud Terraces",
    "Outer Banks",
];
static REGION_NOTES: [&str; 22] = [
    "Cold, quiet, fast servers",
    "Warm and crowded",
    "Mountain relay",
    "The newest data centre",
    "Low tide, low ping",
    "Wide open plains",
    "Late-night players",
    "Small and friendly",
    "The busiest of all",
    "Island hopping",
    "Old mines, new cables",
    "A steady sea breeze",
    "Deep forest relay",
    "Slow but scenic",
    "Clear skies most nights",
    "Flat, fast and central",
    "Hard rock, soft landing",
    "Family friendly",
    "Closed for the season",
    "Heavy industry",
    "Above the weather",
    "The edge of the map",
];
static LANGUAGES: [&str; 24] = [
    "English",
    "German",
    "Spanish",
    "French",
    "Italian",
    "Portuguese",
    "Dutch",
    "Polish",
    "Swedish",
    "Norwegian",
    "Danish",
    "Finnish",
    "Czech",
    "Hungarian",
    "Romanian",
    "Turkish",
    "Greek",
    "Japanese",
    "Korean",
    "Arabic",
    "Hindi",
    "Thai",
    "Vietnamese",
    "Indonesian",
];
static STYLES: [&str; 3] = ["Solo", "Co-op", "Versus"];
static STYLE_NOTES: [&str; 3] = ["On your own", "With friends", "Against them"];
static NOTICES: [&str; 4] = ["Friends", "Invites", "Updates", "Events"];
static GENRES: [&str; 12] = [
    "Action", "Puzzle", "Racing", "RPG", "Indie", "Co-op", "Horror", "Sports", "Arcade", "Rhythm",
    "Stealth", "Sim",
];
#[derive(Clone, Copy, Default)]
struct Variant {
    name: &'static str,
}

static VARIANTS: [Variant; 3] = [
    Variant {
        name: "Lists, swatches, 24 h",
    },
    Variant {
        name: "Rows, pills, HSV, 12 h, wrap",
    },
    Variant {
        name: "Compact, fill, square chips",
    },
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
static HINTS_MOVE: [Hint; 3] = [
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
static HINTS_ENTER: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Enter",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static HINTS_WHEEL: [Hint; 2] = [
    Hint {
        button: Button::Dpad,
        label: "Turn, column",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Leave",
        ..Hint::DEFAULT
    },
];
static HINTS_FIELD: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Adjust",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::LeftStick,
        label: "Fine",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Field / hue",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Leave",
        ..Hint::DEFAULT
    },
];
static HINTS_LIST: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Pick",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Choose",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Close",
        ..Hint::DEFAULT
    },
];
static HINTS_SLIDER: [Hint; 2] = [
    Hint {
        button: Button::Dpad,
        label: "Adjust, move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static HINTS_RANGE: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Adjust, move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Other thumb",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static TOUR: [TourStep; 21] = [
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.35,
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
        wait: 0.8,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "pickers-select",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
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
        wait: 0.25,
        press: 0,
        nav: Direction::Right,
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
        wait: 0.3,
        press: 0,
        nav: Direction::Down,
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
        wait: 0.25,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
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
        wait: 0.25,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::Back),
        nav: Direction::None,
        capture: "pickers",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.3,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "pickers-hsv",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "pickers-compact",
        ..TourStep::DEFAULT
    },
];
fn hours(value: f32) -> String {
    let text = format!("{:02}:00", value.round() as i64 as i32);
    text
}

struct PickersPage {
    context: Context,
    theme: Theme,
    reduced: bool,
    region: Select,
    language: Select,
    style: RadioGroup,
    notify: CheckGroup,
    tags: TagSelect,
    date: DatePicker,
    time: TimePicker,
    range: RangeSlider,
    color: ColorPicker,
    volume: Slider,
    tools: Rect,
    card: Rect,
    focus: i32,
    variant: i32,
    entered: bool,
    regions_described: bool,
    clock: f32,
    edge: Pulse,
    summary_color: SpringColor,
    status: String,
}

impl PickersPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            region: Select::default(),
            language: Select::default(),
            style: RadioGroup::default(),
            notify: CheckGroup::default(),
            tags: TagSelect::default(),
            date: DatePicker::default(),
            time: TimePicker::default(),
            range: RangeSlider::default(),
            color: ColorPicker::default(),
            volume: Slider::default(),
            tools: COLUMN[2],
            card: COLUMN[2],
            focus: REGION,
            variant: 0,
            entered: false,
            regions_described: false,
            clock: 0.0,
            edge: Pulse::default(),
            summary_color: SpringColor::default(),
            status: String::new(),
        };
        this.build();
        this.restyle(default_theme(), false);
        this.summary_color.snap(this.color.color());
        this
    }

    fn build(&mut self) {
        let mut regions: Vec<SelectOption> = Vec::new();
        for i in 0..REGIONS.len() {
            let mut option = SelectOption {
                label: REGIONS[i].to_string(),
                ..SelectOption::default()
            };
            option.disabled = i == 18; // "Closed for the season"
            regions.push(option);
        }
        self.region.set_label("Region".to_string());
        self.region.set_options(regions);
        self.region.set_index(1);
        let mut languages: Vec<SelectOption> = Vec::new();
        for &name in &LANGUAGES {
            let option = SelectOption {
                label: name.to_string(),
                ..SelectOption::default()
            };
            languages.push(option);
        }
        self.language.set_label("Language".to_string());
        self.language.set_options(languages);
        self.language.set_index(0);
        let mut styles: Vec<ChoiceItem> = Vec::new();
        for i in 0..STYLES.len() {
            styles.push(ChoiceItem::new(STYLES[i].to_string(), String::new(), false));
        }
        self.style.base.set_title("Play style".to_string());
        self.style.base.set_items(styles);
        self.style.set_selected(1);
        let mut notices: Vec<ChoiceItem> = Vec::new();
        for &name in &NOTICES {
            notices.push(ChoiceItem::new(name.to_string(), String::new(), false));
        }
        self.notify.base.set_title("Notify me about".to_string());
        self.notify.base.set_items(notices);
        self.notify.set_checked(0, true);
        self.notify.set_checked(1, true);
        let mut genres: Vec<TagOption> = Vec::new();
        for &name in &GENRES {
            genres.push(TagOption::new(name.to_string(), false));
        }
        self.tags.set_title("Favourite genres".to_string());
        self.tags.set_options(genres);
        self.tags.set_selected(1, true);
        self.tags.set_selected(4, true);
        self.date.set_title("Birthday".to_string());
        self.date.set_years(1950, 2030);
        self.date.set_date(1998, 3, 14);
        self.time.set_title("Daily reminder".to_string());
        self.time.set_time(19, 30);
        self.range.set_label("Play window".to_string());
        self.range.set_range(0.0, 24.0, 1.0);
        self.range.set_min_gap(1.0);
        self.range.set_values(18.0, 23.0);
        self.range.format = Some(Rc::new(hours));
        self.color.set_title("Accent colour".to_string());
        self.color.set_index(8);
        self.volume.set_label("Voice volume".to_string());
        self.volume.set_range(0.0, 100.0, 5.0);
        self.volume.set_unit(" %".to_string());
        self.volume.set_value(70.0);
    }

    /// The region list gains its second line only in the last variant: the
    /// options are data, so they are set again, keeping the choice.
    fn describe_regions(&mut self, described: bool) {
        if described == self.regions_described {
            return;
        }
        self.regions_described = described;
        let mut regions = self.region.options().to_vec();
        {
            let mut i: usize = 0;
            while i < regions.len() {
                regions[i].description = (if described { REGION_NOTES[i] } else { "" }).to_string();
                i += 1;
            }
        }
        self.region.set_options(regions);
    }

    /// Square: the same components with other knobs. Every style starts from
    /// its defaults again, so a variant only names what it changes; values and
    /// focus are not part of a style and survive.
    fn apply_variant(&mut self) {
        let mut select = SelectStyle::default();
        let mut radio = ChoiceGroupStyle::default();
        let mut check = ChoiceGroupStyle::default();
        let mut tags = TagSelectStyle::default();
        let mut date = DatePickerStyle::default();
        let mut time = TimePickerStyle::default();
        let mut range = SliderStyle::default();
        let mut volume = SliderStyle::default();
        let mut color = ColorPickerStyle::default();
        let all = EdgeExits {
            up: true,
            down: true,
            left: true,
            right: true,
        };
        select.label = SelectLabel::Inside;
        select.field_height = 56.0;
        select.scrim = 0.25;
        radio.exits = all;
        radio.row_height = 44.0;
        check.exits = all;
        check.row_height = 44.0;
        check.layout = ChoiceLayout::Grid;
        check.select_all = true;
        tags.exits = all;
        tags.max_selected = 5;
        // Twelve chips in three rows, also in the faces with wide capitals.
        tags.chip_padding = 14.0;
        tags.gap = 8.0;
        tags.text_size = 19.0;
        tags.check_size = 14.0;
        date.base.row_height = 34.0;
        time.base.row_height = 34.0;
        time.minute_step = 5;
        color.exits = all;
        match self.variant {
            1 => {
                select.label = SelectLabel::Above;
                select.max_rows = 8;
                select.row_height = 48.0;
                radio.layout = ChoiceLayout::Horizontal;
                radio.padding = 8.0;
                radio.box_gap = 10.0;
                radio.column_gap = 4.0;
                radio.label_size = 22.0;
                check.layout = ChoiceLayout::Vertical;
                check.select_all = false;
                check.highlight.kind = HighlightKind::Bar;
                radio.highlight.kind = HighlightKind::Bar;
                tags.shape = TagShape::Pill;
                tags.align = Align::Center;
                tags.max_selected = 0;
                date.base.wrap = true;
                date.order = DateOrder::MonthDayYear;
                time.base.wrap = true;
                time.twelve_hour = true;
                range.bubble = BubbleMode::Focused;
                range.ticks = 13;
                volume.bubble = BubbleMode::Focused;
                volume.ticks = 11;
                color.kind = ColorPickerKind::Hsv;
                color.exits = EdgeExits::default();
            }
            2 => {
                select.step_closed = true;
                select.max_rows = 5;
                select.highlight.kind = HighlightKind::Fill;
                radio.highlight.kind = HighlightKind::Fill;
                radio.select_on_move = true;
                radio.row_height = 40.0;
                check.highlight.kind = HighlightKind::Ring;
                check.gap = 8.0;
                tags.shape = TagShape::Square;
                tags.check = false;
                tags.flow = true;
                tags.max_selected = 4;
                tags.chip_height = 40.0;
                date.base.visible = 3;
                date.base.row_height = 44.0;
                date.base.highlight.kind = HighlightKind::Fill;
                date.order = DateOrder::YearMonthDay;
                date.months = MonthStyle::Number;
                time.base.visible = 3;
                time.base.row_height = 44.0;
                time.base.highlight.kind = HighlightKind::Fill;
                time.minute_step = 1;
                range.bubble = BubbleMode::Never;
                range.end_labels = true;
                volume.bubble = BubbleMode::Never;
                volume.end_labels = true;
                volume.ticks = 5;
                color.columns = 9;
                color.swatch_size = 34.0;
                color.swatch_gap = 8.0;
                color.swatch_radius = 100.0;
            }
            _ => {}
        }
        self.describe_regions(self.variant == 2);
        let themed = |style: &mut ComponentStyle| {
            style.theme = self.theme;
            style.reduced_motion = self.reduced;
        };
        themed(&mut select.base);
        themed(&mut radio.base);
        themed(&mut check.base);
        themed(&mut tags.base);
        themed(&mut date.base.base);
        themed(&mut time.base.base);
        themed(&mut range.base);
        themed(&mut volume.base);
        themed(&mut color.base);
        self.region.style = select;
        self.language.style = select;
        self.style.base.style = radio.clone();
        self.notify.base.style = check.clone();
        self.tags.style = tags;
        self.date.style = date;
        self.time.style = time.clone();
        self.range.style = range;
        self.volume.style = volume;
        self.color.style = color;
        // A picker that is not entered in this variant cannot stay entered.
        if self.entered && !self.enters(self.focus) {
            self.entered = false;
        }
        self.place();
    }

    /// Stacks every column from the heights its components ask for.
    fn place(&mut self) {
        let limits = Rect::new(PAGE_AREA.x, PAGE_AREA.y, PAGE_AREA.w, PAGE_AREA.h);
        self.region.set_limits(limits);
        self.language.set_limits(limits);
        // ---- first column ----
        let mut x = COLUMN[0].x + PAD;
        let mut w = COLUMN[0].w - 2.0 * PAD;
        let mut y = TOP + PAD;
        self.region
            .set_bounds(Rect::new(x, y, w, self.region.preferred_height()));
        y += self.region.preferred_height() + 12.0;
        self.language
            .set_bounds(Rect::new(x, y, w, self.language.preferred_height()));
        y += self.language.preferred_height() + GAP;
        self.style.base.set_bounds(Rect::new(x, y, w, 1.0));
        self.style
            .base
            .set_bounds(Rect::new(x, y, w, self.style.base.preferred_height()));
        y += self.style.base.preferred_height() + GAP;
        self.notify.base.set_bounds(Rect::new(x, y, w, 1.0));
        self.notify
            .base
            .set_bounds(Rect::new(x, y, w, self.notify.base.preferred_height()));
        // ---- second column ----
        x = COLUMN[1].x + PAD;
        w = COLUMN[1].w - 2.0 * PAD;
        y = TOP + PAD;
        self.tags.set_bounds(Rect::new(x, y, w, TAGS_HEIGHT));
        y += TAGS_HEIGHT + GAP;
        self.date
            .set_bounds(Rect::new(x, y, DATE_WIDTH, self.date.preferred_height()));
        self.time.set_bounds(Rect::new(
            x + DATE_WIDTH + GAP,
            y,
            w - DATE_WIDTH - GAP,
            self.time.preferred_height(),
        ));
        // The wheels of the first variant are the tallest: the slider under
        // them keeps its place in the others.
        y += 30.0 + 5.0 * 34.0 + 12.0 + GAP;
        self.range
            .set_bounds(Rect::new(x, y, w, self.range.preferred_height()));
        // ---- third column: the tools, then the card in what is left ----
        x = COLUMN[2].x + PAD;
        w = COLUMN[2].w - 2.0 * PAD;
        y = TOP + PAD;
        self.color.set_bounds(Rect::new(x, y, w, COLOR_HEIGHT));
        y += COLOR_HEIGHT + GAP;
        self.volume
            .set_bounds(Rect::new(x, y, w, self.volume.preferred_height()));
        y += self.volume.preferred_height() + PAD;
        self.tools = Rect::new(COLUMN[2].x, TOP, COLUMN[2].w, y - TOP);
        self.card = Rect::new(COLUMN[2].x, y + 16.0, COLUMN[2].w, BOTTOM - y - 16.0);
    }

    /// Components the player enters before the D-pad edits them.
    fn enters(&self, node: i32) -> bool {
        node == DATE
            || node == TIME
            || node == COLOR && self.color.style.kind == ColorPickerKind::Hsv
    }

    fn column_of(node: i32) -> i32 {
        if node <= NOTIFY {
            0
        } else if node <= RANGE {
            1
        } else {
            2
        }
    }

    fn rect_of(&self, node: i32) -> Rect {
        match node {
            REGION => self.region.bounds(),
            LANGUAGE => self.language.bounds(),
            STYLE => self.style.base.bounds(),
            NOTIFY => self.notify.base.bounds(),
            TAGS => self.tags.bounds(),
            DATE => self.date.bounds(),
            TIME => self.time.bounds(),
            RANGE => self.range.bounds(),
            COLOR => self.color.bounds(),
            _ => self.volume.bounds(),
        }
    }

    fn voice(&self) -> &ComponentStyle {
        &self.region.style.base
    }

    fn next_variant(&mut self, feedback: &mut Feedback) {
        self.variant = (self.variant + 1) % VARIANT_COUNT;
        self.apply_variant();
        play_cue(
            feedback,
            self.voice(),
            self.voice().sounds.change,
            -1.0,
            1.0,
            1.0,
        );
    }

    /// Moves the board's focus one component in a direction.
    fn go(&mut self, direction: Direction, input: &InputFrame, feedback: &mut Feedback) {
        let links = LINKS[self.focus as usize];
        let next = if direction == Direction::Up {
            links.up
        } else if direction == Direction::Down {
            links.down
        } else if direction == Direction::Left {
            links.left
        } else {
            links.right
        };
        let x = self.rect_of(self.focus).cx();
        if next < 0 {
            refuse(feedback, &self.region.style.base, input, &mut self.edge, x);
            return;
        }
        self.focus = next;
        play_cue(
            feedback,
            self.voice(),
            self.voice().sounds.move_,
            self.rect_of(self.focus).cx(),
            1.0,
            1.0,
        );
        self.status = format!("{}{}", "Focus  ·  ", NODE_NAMES[self.focus as usize]);
    }

    fn report(&mut self, name: &str, event: Event, detail: &str) {
        let what = if event == Event::Changed {
            "Event::changed"
        } else if event == Event::Moved {
            "Event::moved"
        } else if event == Event::Activated {
            "Event::activated"
        } else if event == Event::Refused {
            "Event::refused"
        } else if event == Event::Cancelled {
            "Event::cancelled"
        } else {
            ""
        };
        if what.is_empty() {
            return;
        }
        self.status = format!("{}  ·  {}", name, what);
        if !detail.is_empty() {
            self.status.push_str(&format!("  ·  {}", detail));
        }
    }

    fn update_list(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let select = if self.region.is_open() {
            &mut self.region
        } else {
            &mut self.language
        };
        let event = select.handle(input, feedback);
        if event == Event::Changed {
            let value = select.value().to_string();
            self.report("Select", event, &value);
        } else if event == Event::Cancelled {
            self.report("Select", event, "closed without a change");
        } else if event == Event::Refused {
            self.report("Select", event, "");
        }
    }

    fn update_entered(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::Back) {
            self.entered = false;
            play_cue(
                feedback,
                self.voice(),
                self.voice().sounds.cancel,
                self.rect_of(self.focus).cx(),
                1.0,
                1.0,
            );
            self.status = format!("{}  ·  left", NODE_NAMES[self.focus as usize]);
            return;
        }
        if self.focus == DATE {
            let event = self.date.handle(input, feedback);
            self.report("DatePicker", event, &self.date.text());
            if event == Event::Activated {
                self.entered = false;
            }
        } else if self.focus == TIME {
            let event = self.time.handle(input, feedback);
            self.report("TimePicker", event, &self.time.text());
            if event == Event::Activated {
                self.entered = false;
            }
        } else {
            let event = self.color.handle(input, feedback);
            let shown = self.color.hex();
            self.report("ColorPicker", event, &shown);
        }
    }

    fn update_board(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let nav = input.nav;
        let vertical = nav == Direction::Up || nav == Direction::Down;
        if self.enters(self.focus) {
            if nav != Direction::None {
                self.go(nav, input, feedback);
            } else if input.is_pressed(Action::Confirm) {
                self.entered = true;
                play_cue(
                    feedback,
                    self.voice(),
                    self.voice().sounds.activate,
                    self.rect_of(self.focus).cx(),
                    1.0,
                    1.0,
                );
                self.status = format!("{}  ·  entered", NODE_NAMES[self.focus as usize]);
            }
            return;
        }
        'done1: {
            match self.focus {
                REGION | LANGUAGE => {
                    let select = if self.focus == REGION {
                        &mut self.region
                    } else {
                        &mut self.language
                    };
                    let steps = select.style.step_closed
                        && (nav == Direction::Left || nav == Direction::Right);
                    if nav != Direction::None && !steps {
                        self.go(nav, input, feedback);
                        break 'done1;
                    }
                    let event = select.handle(input, feedback);
                    let shown = if event == Event::Activated {
                        "list opened".to_string()
                    } else {
                        select.value().to_string()
                    };
                    self.report("Select", event, &shown);
                }
                STYLE => {
                    let event = self.style.handle(input, feedback);
                    if self.style.base.exit() != Direction::None {
                        self.go(self.style.base.exit(), input, feedback);
                    } else {
                        self.report(
                            "RadioGroup",
                            event,
                            if self.style.selected() >= 0 {
                                STYLES[self.style.selected() as usize]
                            } else {
                                "none"
                            },
                        );
                    }
                }
                NOTIFY => {
                    let event = self.notify.handle(input, feedback);
                    if self.notify.base.exit() != Direction::None {
                        self.go(self.notify.base.exit(), input, feedback);
                    } else {
                        self.report(
                            "CheckGroup",
                            event,
                            &format!("{} checked", self.notify.checked_count()),
                        );
                    }
                }
                TAGS => {
                    let event = self.tags.handle(input, feedback);
                    if self.tags.exit() != Direction::None {
                        self.go(self.tags.exit(), input, feedback);
                    } else {
                        self.report(
                            "TagSelect",
                            event,
                            if event == Event::Refused && nav == Direction::None {
                                "the limit is reached"
                            } else {
                                GENRES[self.tags.focus() as usize]
                            },
                        );
                    }
                }
                COLOR => {
                    let event = self.color.handle(input, feedback);
                    if self.color.exit() != Direction::None {
                        self.go(self.color.exit(), input, feedback);
                    } else {
                        self.report("ColorPicker", event, &self.color.hex());
                    }
                }
                RANGE => {
                    if vertical {
                        self.go(nav, input, feedback);
                    } else {
                        let event = self.range.handle(input, feedback);
                        let shown = self.range.text();
                        self.report("RangeSlider", event, &shown);
                    }
                }
                _ => {
                    if vertical {
                        self.go(nav, input, feedback);
                    } else {
                        let event = self.volume.handle(input, feedback);
                        let shown = self.volume.text();
                        self.report("Slider", event, &shown);
                    }
                }
            }
        }
    }

    fn draw_card(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let list = canvas.list;
        let in_ = self.card.inset(22.0);
        let tile = in_.h.min(84.0);
        let art = Rect::new(in_.x, in_.y, tile, tile);
        let accent = self.summary_color.value(1.0);
        let radius = self.theme.radius_card.min(tile * 0.3);
        paint.fill(art, radius, accent);
        paint.stroke(
            art,
            radius,
            self.theme.border.max(1.5),
            if self.theme.outline.a > 0.2 {
                self.theme.outline
            } else {
                self.theme.text_muted.with_alpha(0.4)
            },
        );
        let title = self.context.catalog.at(0);
        let cover = art.inset(10.0);
        if title.cover != 0 {
            list.image(
                title.cover,
                cover,
                CANVAS_UV,
                Color::rgb(0xffffff, 1.0),
                (radius - 6.0).max(0.0),
            );
        } else {
            list.gradient_rect(cover, (radius - 6.0).max(0.0), title.mid, title.dark);
        }
        let x = in_.x + tile + 20.0;
        let room = (in_.x + in_.w - x).max(60.0);
        let y = Cell::new(in_.y + 24.0);
        paint.label(
            &fit_label(
                paint,
                &format!("{}  ·  {}", self.region.value(), self.language.value()),
                24.0,
                room,
            ),
            x,
            y.get(),
            24.0,
            self.theme.text,
            Align::Left,
        );
        let line = |text: &str| {
            y.set(y.get() + 28.0);
            if y.get() > self.card.y + self.card.h - 14.0 {
                return;
            }
            paint.body(
                &fit_body(paint, text, 21.0, room),
                x,
                y.get(),
                21.0,
                self.theme.text_muted,
                Align::Left,
            );
        };
        let mut genres = String::new();
        for index in self.tags.selection() {
            genres.push_str(&format!(
                "{}{}",
                if genres.is_empty() { "" } else { ", " },
                GENRES[index as usize]
            ));
        }
        let style = self.style.selected();
        line(&format!(
            "{}, {} kinds of notice",
            (if style >= 0 {
                STYLE_NOTES[style as usize]
            } else {
                "No play style"
            }),
            self.notify.checked_count()
        ));
        line(
            &(if genres.is_empty() {
                "No genres yet".to_string()
            } else {
                genres.clone()
            }),
        );
        line(&format!(
            "Born {}, reminder {}",
            self.date.text(),
            self.time.text()
        ));
        line(&format!(
            "Plays {}, voice {}",
            self.range.text(),
            self.volume.text()
        ));
        // Under the tile, when the card is tall enough: the colour by name.
        if in_.h >= tile + 30.0 {
            paint.label(
                &fit_label(paint, &self.color.hex(), 19.0, tile + 14.0),
                art.cx(),
                art.y + tile + 26.0,
                19.0,
                self.theme.text_muted,
                Align::Center,
            );
        }
    }
}

impl Page for PickersPage {
    fn title(&self) -> &'static str {
        "Pickers"
    }

    fn summary(&self) -> &'static str {
        "Choosing from a set: Select, groups, chips, colours, wheels and ranges"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize].name
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        self.reduced = reduced_motion;
        self.apply_variant();
    }

    fn enter(&mut self) {
        self.region.dismiss();
        self.language.dismiss();
        self.entered = false;
        self.status.clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        if self.region.is_open() || self.language.is_open() {
            self.update_list(input, feedback);
        } else if input.is_pressed(Action::West) {
            self.next_variant(feedback);
        } else if self.entered {
            self.update_entered(input, feedback);
        } else {
            self.update_board(input, feedback);
        }
        self.region.set_active(self.focus == REGION);
        self.language.set_active(self.focus == LANGUAGE);
        self.style.base.set_active(self.focus == STYLE);
        self.notify.base.set_active(self.focus == NOTIFY);
        self.tags.set_active(self.focus == TAGS);
        self.date.set_active(self.focus == DATE);
        self.date.set_engaged(self.entered);
        self.time.set_active(self.focus == TIME);
        self.time.set_engaged(self.entered);
        self.range.set_active(self.focus == RANGE);
        self.color.set_active(self.focus == COLOR);
        self.color.set_engaged(!self.enters(COLOR) || self.entered);
        self.volume.set_active(self.focus == VOLUME);
        self.region.update(dt);
        self.language.update(dt);
        self.style.base.update(dt);
        self.notify.base.update(dt);
        self.tags.update(dt);
        self.date.update(dt);
        self.time.update(dt);
        self.range.update(dt);
        self.color.update(dt);
        self.volume.update(dt);
        self.edge.update(dt, 9.0);
        self.summary_color.target(self.color.color());
        self.summary_color
            .update(dt, if self.reduced { 60.0 } else { 12.0 });
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let nudge = if self.reduced {
            0.0
        } else {
            shake(self.edge.value, self.clock, 10.0, 9.0)
        };
        let column = Self::column_of(self.focus);
        for i in 0_i32..3 {
            let active = i == column;
            paint.label(
                &fit_label(&paint, CAPTIONS[i as usize], 20.0, COLUMN[i as usize].w),
                COLUMN[i as usize].x + (if active { nudge } else { 0.0 }),
                CAPTION,
                20.0,
                if active {
                    paint.page_text()
                } else {
                    paint.page_text_muted()
                },
                Align::Left,
            );
        }
        paint.panel(COLUMN[0]);
        paint.panel(COLUMN[1]);
        paint.panel(self.tools);
        paint.panel(self.card);
        self.region.draw(canvas);
        self.language.draw(canvas);
        self.style.base.draw(canvas);
        self.notify.base.draw(canvas);
        self.tags.draw(canvas);
        self.date.draw(canvas);
        self.time.draw(canvas);
        self.range.draw(canvas);
        self.color.draw(canvas);
        self.volume.draw(canvas);
        self.draw_card(canvas, &paint);
        if !self.status.is_empty() {
            paint.body(
                &fit_body(&paint, &self.status, 22.0, COLUMN[1].x + COLUMN[1].w - 96.0),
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
                "Cross enters wheels and field, Circle leaves",
                20.0,
                COLUMN[2].w,
            ),
            COLUMN[2].x,
            STATUS,
            20.0,
            paint.page_text_muted(),
            Align::Left,
        );
    }

    fn draw_modal(&self, canvas: &Canvas<'_>) {
        self.region.draw_popover(canvas);
        self.language.draw_popover(canvas);
    }

    fn hints(&self) -> &[Hint] {
        if self.region.is_open() || self.language.is_open() {
            return &HINTS_LIST;
        }
        if self.entered {
            return if self.focus == COLOR {
                &HINTS_FIELD
            } else {
                &HINTS_WHEEL
            };
        }
        if self.enters(self.focus) {
            return &HINTS_ENTER;
        }
        if self.focus == RANGE {
            return &HINTS_RANGE;
        }
        if self.focus == VOLUME {
            return &HINTS_SLIDER;
        }
        &HINTS_MOVE
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_pickers_page(context: &Context) -> Box<dyn Page> {
    Box::new(PickersPage::new(context))
}
