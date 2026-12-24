// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: the layout pieces, as one master-detail screen.
//!
//! This page is built only from the layout group, so it doubles as its
//! tutorial. Nothing here has a hand-written "if left then ..." in it:
//!
//!   - every rectangle comes from a layout helper (Row, Column, GridLayout,
//!     Wrap, split, inset) and passes through a ui::SpringLayout, so pressing
//!     "Re-flow" animates the whole arrangement;
//!   - every focusable thing (three buttons, six panels of different sizes,
//!     the cards) is one item of a single ui::FocusGroup, which decides where
//!     the D-pad leads, owns the gliding ring and remembers the last item of
//!     each pane;
//!   - a ui::SplitView places the two panes and dims the one without the
//!     focus; a ui::ScrollArea scrolls the cards and follows the focus;
//!   - ui::Panel, ui::Divider and ui::SectionHeader are the furniture, and a
//!     ui::Transition pushes one collection's cards out as the next comes in.
//!
//! The modal (draw_modal) pushes a focus scope: the D-pad stays inside it and
//! the focus returns to the button that opened it. Square changes the knobs.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::Page;
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::clamp01;
use crate::demo::catalog::Item;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::gfx::font::Align;
use crate::ui::components::card::{
    CardItem, CardLook, CardState, CardText, card_radius, draw_card,
};
use crate::ui::components::component::{
    Canvas, ComponentStyle, Event, HighlightKind, default_theme, fit_body, fit_label, play_cue,
};
use crate::ui::components::focus_group::{FocusGroup, FocusItem};
use crate::ui::components::layout::{
    Column, Edges, GridLayout, GridSpan, LayoutAlign, LayoutChild, LayoutSize, Row, Side,
    SpringLayout, Wrap, aspect_fit, bounds_of, inset, inset_horizontal, split,
};
use crate::ui::components::overlay::{draw_overlay_panel, wrap_body};
use crate::ui::components::progress::Status;
use crate::ui::components::scroll_area::{ScrollArea, ScrollAxes};
use crate::ui::components::split_view::{SplitAxis, SplitPreset, SplitView};
use crate::ui::components::surface::{
    Divider, DividerLine, Panel, PanelKind, SectionHeader, Spacer, draw_divider,
};
use crate::ui::components::transition::{Transition, TransitionKind, TransitionPhase};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::Pulse;
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

const BAR: Rect = Rect::new(96.0, 244.0, 1728.0, 56.0);
const SPLIT: Rect = Rect::new(96.0, 324.0, 1728.0, 618.0);
const BUTTON_WIDTH: f32 = 196.0;
/// between the master's panels
const GAP: f32 = 14.0;
/// a pane's section header
const HEADER: f32 = 44.0;
/// beside the scroll view, for its thumb
const THUMB_ROOM: f32 = 16.0;
const SCREEN: Rect = Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
const MODAL: Rect = Rect::new(620.0, 330.0, 680.0, 392.0);
/// The part of a sample cover without lettering, as a canvas uv (top row last).
const COVER_BAND_TOP: f32 = 0.13;
const COVER_BAND_HEIGHT: f32 = 0.6;
const COVER_BAND: Rect = Rect::new(0.0, 1.0 - COVER_BAND_TOP, 1.0, -COVER_BAND_HEIGHT);
const SCOPE_BAR: i32 = 0;
const SCOPE_MASTER: i32 = 1;
const SCOPE_DETAIL: i32 = 2;
const SCOPE_MODAL: i32 = 3;
/// Focus ids.
const RATIO_BUTTON: i32 = 0;
const REFLOW_BUTTON: i32 = 1;
const MODAL_BUTTON: i32 = 2;
const FIRST_PANEL: i32 = 10;
const FIRST_CARD: i32 = 100;
const RESET_BUTTON: i32 = 200;
const DONE_BUTTON: i32 = 201;
#[derive(Clone, Copy, Default)]
struct Collection {
    name: &'static str,
    note: &'static str,
    /// index into the catalogue
    first: i32,
    count: i32,
}

static COLLECTIONS: [Collection; 6] = [
    Collection {
        name: "Continue",
        note: "Where you left off",
        first: 0,
        count: 8,
    },
    Collection {
        name: "Favourites",
        note: "Starred by you",
        first: 3,
        count: 11,
    },
    Collection {
        name: "Co-op",
        note: "Two players or more",
        first: 7,
        count: 6,
    },
    Collection {
        name: "Short",
        note: "A weekend each",
        first: 12,
        count: 9,
    },
    Collection {
        name: "New",
        note: "Added this month",
        first: 16,
        count: 5,
    },
    Collection {
        name: "All",
        note: "The whole shelf",
        first: 0,
        count: 14,
    },
];
const COLLECTION_COUNT: i32 = COLLECTIONS.len() as i32;
#[derive(Clone, Copy, Default)]
struct Variant {
    name: &'static str,
    axis: SplitAxis,
    line: DividerLine,
    item_kind: PanelKind,
    highlight: HighlightKind,
    guides: bool,
    panels: bool,
    third: f32,
    ratio: f32,
}

static VARIANTS: [Variant; 4] = [
    Variant {
        name: "Master-detail",
        axis: SplitAxis::Horizontal,
        line: DividerLine::Solid,
        item_kind: PanelKind::Plain,
        highlight: HighlightKind::Ring,
        guides: false,
        panels: false,
        third: 0.0,
        ratio: 0.36,
    },
    Variant {
        name: "Stacked, dashed, wells",
        axis: SplitAxis::Vertical,
        line: DividerLine::Dashed,
        item_kind: PanelKind::Well,
        highlight: HighlightKind::Tint,
        guides: false,
        panels: false,
        third: 0.0,
        ratio: 0.34,
    },
    Variant {
        name: "Layout guides",
        axis: SplitAxis::Horizontal,
        line: DividerLine::Inset,
        item_kind: PanelKind::Plain,
        highlight: HighlightKind::Ring,
        guides: true,
        panels: false,
        third: 0.0,
        ratio: 0.36,
    },
    Variant {
        name: "Three panes on panels",
        axis: SplitAxis::Horizontal,
        line: DividerLine::Solid,
        item_kind: PanelKind::Well,
        highlight: HighlightKind::Ring,
        guides: false,
        panels: true,
        third: 0.25,
        ratio: 0.3,
    },
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
static RATIO_NAMES: [&str; 3] = ["regular", "balanced", "collapsed"];
const RATIO_COUNT: i32 = RATIO_NAMES.len() as i32;
static HINTS: [Hint; 4] = [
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
        button: Button::RightStick,
        label: "Scroll",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static MODAL_HINTS: [Hint; 3] = [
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
        button: Button::Circle,
        label: "Close",
        ..Hint::DEFAULT
    },
];
const CONFIRM: u32 = action_bit(Action::Confirm);
const BACK: u32 = action_bit(Action::Back);
const WEST: u32 = action_bit(Action::West);
static TOUR: [TourStep; 23] = [
    TourStep {
        wait: 0.7,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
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
        wait: 0.4,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Left,
        capture: "layout",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: 0,
        nav: Direction::Left,
        capture: "layout-modal",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: BACK,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: WEST,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: WEST,
        nav: Direction::None,
        capture: "layout-stacked",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: WEST,
        nav: Direction::None,
        capture: "layout-guides",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: WEST,
        nav: Direction::None,
        capture: "layout-panes",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Left,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
];
#[derive(Clone, Copy, Default)]
struct LayoutPageGuide {
    rect: Rect,
    label: &'static str,
}

struct LayoutPage {
    context: Context,
    theme: Theme,
    reduced: bool,
    /// the page's own cues and the cards
    style: ComponentStyle,
    focus: FocusGroup,
    split: SplitView,
    scroll: ScrollArea,
    master_springs: SpringLayout,
    card_springs: SpringLayout,
    hero: Panel,
    item_panel: Panel,
    inspector: Panel,
    modal_panel: Panel,
    master_header: SectionHeader,
    detail_header: SectionHeader,
    guide: Divider,
    enter: Transition,
    swap: Transition,
    modal: Transition,
    cards_look: CardLook,
    cards: Vec<CardItem>,
    old_cards: Vec<CardItem>,
    guides: Vec<LayoutPageGuide>,
    bar_rects: [Rect; 4],
    modal_buttons: [Rect; 2],
    old_scroll_x: f32,
    old_scroll_y: f32,
    variant: i32,
    ratio: i32,
    /// the collection on show
    current: i32,
    /// ... and the one it replaced
    previous: i32,
    inspected: i32,
    reflow: bool,
    modal_open: bool,
    reveal: bool,
    snap_cards: bool,
    clock: f32,
    press: Pulse,
    status: String,
    /// a painter needs one, even to ask a colour
    scratch: DrawList,
}

impl LayoutPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            style: ComponentStyle::default(),
            focus: FocusGroup::default(),
            split: SplitView::default(),
            scroll: ScrollArea::default(),
            master_springs: SpringLayout::default(),
            card_springs: SpringLayout::default(),
            hero: Panel::default(),
            item_panel: Panel::default(),
            inspector: Panel::default(),
            modal_panel: Panel::default(),
            master_header: SectionHeader::default(),
            detail_header: SectionHeader::default(),
            guide: Divider::default(),
            enter: Transition::default(),
            swap: Transition::default(),
            modal: Transition::default(),
            cards_look: CardLook::default(),
            cards: Vec::new(),
            old_cards: Vec::new(),
            guides: Vec::new(),
            bar_rects: [Rect::DEFAULT; 4],
            modal_buttons: [Rect::DEFAULT; 2],
            old_scroll_x: 0.0,
            old_scroll_y: 0.0,
            variant: 0,
            ratio: 0,
            current: 0,
            previous: 0,
            inspected: 0,
            reflow: false,
            modal_open: false,
            reveal: false,
            snap_cards: false,
            clock: 0.0,
            press: Pulse::default(),
            status: String::new(),
            scratch: DrawList::default(),
        };
        this.focus.add(&FocusItem {
            id: RATIO_BUTTON,
            rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            scope: SCOPE_BAR,
            ..FocusItem::default()
        });
        this.focus.add(&FocusItem {
            id: REFLOW_BUTTON,
            rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            scope: SCOPE_BAR,
            ..FocusItem::default()
        });
        this.focus.add(&FocusItem {
            id: MODAL_BUTTON,
            rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            scope: SCOPE_BAR,
            ..FocusItem::default()
        });
        for i in 0..COLLECTION_COUNT {
            this.focus.add(&FocusItem {
                id: FIRST_PANEL + i,
                rect: Rect::new(0.0, 0.0, 0.0, 0.0),
                scope: SCOPE_MASTER,
                ..FocusItem::default()
            });
        }
        // The first panel is a titled one: its count sits in the title bar's
        // slot, and the page draws a few covers in its content rectangle.

        this.restyle(default_theme(), false);
        this.show_collection(0, Direction::None);
        this.swap.show();
        this.modal.hide(); // closed until its button opens it
        this.focus.set_focus(FIRST_PANEL, true);
        this.place(0.0, true);
        this
    }

    fn draw_modal_footer(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let mut look = Look {
            press: if self.focus.focus() == RESET_BUTTON {
                clamp01(self.press.value)
            } else {
                0.0
            },
            ..Look::default()
        };
        paint.button(self.modal_buttons[0], "Reset", ButtonKind::Secondary, look);
        look.press = if self.focus.focus() == DONE_BUTTON {
            clamp01(self.press.value)
        } else {
            0.0
        };
        paint.button(self.modal_buttons[1], "Done", ButtonKind::Primary, look);
    }

    fn draw_inspector_footer(&self, canvas: &Canvas<'_>, area: Rect) {
        if self.cards.is_empty() {
            return;
        }
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let title = self.item_of(self.current, self.inspected);
        let mut text = format!("{} h played", title.hours);
        paint.body(
            &text,
            area.x,
            area.cy() + 8.0,
            21.0,
            self.theme.text_muted,
            Align::Left,
        );
        text = format!("{}", title.year);
        paint.label(
            &text,
            area.x + area.w,
            area.cy() + 8.0,
            21.0,
            self.theme.text,
            Align::Right,
        );
    }

    fn stacked(&self) -> bool {
        VARIANTS[self.variant as usize].axis == SplitAxis::Vertical
    }

    fn item_of(&self, collection: i32, index: i32) -> &Item {
        let group = &COLLECTIONS[collection as usize];
        self.context.catalog.at((group.first + index) as usize)
    }

    fn apply_variant(&mut self, restart: bool) {
        let knobs = VARIANTS[self.variant as usize];
        let themed = |style: &mut ComponentStyle| {
            style.theme = self.theme;
            style.reduced_motion = self.reduced;
        };
        themed(&mut self.style);
        themed(&mut self.focus.style.base);
        themed(&mut self.split.style.base);
        themed(&mut self.scroll.style.base);
        themed(&mut self.hero.style.base);
        themed(&mut self.item_panel.style.base);
        themed(&mut self.inspector.style.base);
        themed(&mut self.modal_panel.style.base);
        themed(&mut self.master_header.style.base);
        themed(&mut self.detail_header.style.base);
        themed(&mut self.guide.style.base);
        themed(&mut self.enter.style.base);
        themed(&mut self.swap.style.base);
        themed(&mut self.modal.style.base);
        self.focus.style.highlight.kind = knobs.highlight;
        // A tint is a plate: a little larger than the item, its edge shows
        // around a picture too.
        self.focus.style.highlight.grow = if knobs.highlight == HighlightKind::Tint {
            6.0
        } else {
            0.0
        };
        self.split.style.axis = knobs.axis;
        self.split.style.line = knobs.line;
        self.split.style.panels = knobs.panels;
        self.split.style.third = knobs.third;
        self.split.style.regular = knobs.ratio;
        self.split.style.gap = if knobs.panels { 20.0 } else { 32.0 };
        self.split.style.dim = 0.35;
        self.split.set_bounds(SPLIT);
        self.scroll.style.axes = if self.stacked() {
            ScrollAxes::Horizontal
        } else {
            ScrollAxes::Vertical
        };
        self.scroll.style.on_panel = knobs.panels;
        self.hero.style.kind = PanelKind::Titled;
        self.hero.style.padding_x = 18.0;
        self.hero.style.padding_y = 14.0;
        self.hero.style.title_size = 24.0;
        self.hero.style.subtitle_size = 18.0;
        self.hero.style.header_slot = 60.0;
        self.hero.style.rule = knobs.line;
        self.hero.title = COLLECTIONS[0].name.to_string();
        self.hero.subtitle = COLLECTIONS[0].note.to_string();
        self.item_panel.style.kind = knobs.item_kind;
        self.item_panel.style.padding_x = 18.0;
        self.item_panel.style.padding_y = 14.0;
        // The third pane's panel is the split view's: this one adds only the
        // title bar and the footer.
        self.inspector.style.kind = PanelKind::Titled;
        self.inspector.style.surface = false;
        self.inspector.style.padding_x = 0.0;
        self.inspector.style.padding_y = 16.0;
        self.inspector.style.footer_height = 48.0;
        self.inspector.style.accent_bar = true;
        self.modal_panel.style.kind = PanelKind::Titled;
        self.modal_panel.style.surface = false;
        self.modal_panel.style.padding_x = 36.0;
        self.modal_panel.style.padding_y = 26.0;
        self.modal_panel.style.title_size = 30.0;
        self.modal_panel.style.subtitle_size = 20.0;
        self.modal_panel.style.footer_height = 104.0;
        self.modal_panel.title = "A focus scope".to_string();
        self.modal_panel.subtitle = "Drawn in draw_modal(), above the page".to_string();
        self.master_header.title = "Collections".to_string();
        self.master_header.set_count(COLLECTION_COUNT);
        self.master_header.style.on_panel = knobs.panels;
        self.master_header.style.line = knobs.line;
        self.detail_header.style.on_panel = knobs.panels;
        self.detail_header.style.line = knobs.line;
        self.detail_header.style.count_kind = Status::Primary;
        self.detail_header.action = "Scroll".to_string();
        self.detail_header.action_button = Button::RightStick;
        self.guide.style.line = DividerLine::Dashed;
        self.guide.style.thickness = 2.0;
        self.guide.style.dash = 8.0;
        self.guide.style.dash_gap = 6.0;
        // In the page's own ink: the one colour every theme makes readable there.
        self.guide.style.color = Painter::new(&self.scratch, &self.context.fonts, &self.theme, 0)
            .page_text()
            .with_alpha(0.55);
        self.swap.style.clip = true;
        self.modal.style.scale = 0.94;
        self.cards_look = CardLook::default();
        self.cards_look.art_aspect = 0.0;
        self.cards_look.text = CardText::Over;
        self.cards_look.title_size = 22.0;
        self.cards_look.subtitle_size = 18.0;
        self.cards_look.focus_scale = 1.0; // the focus group's ring is the indicator
        self.cards_look.lift = 0.0;
        self.cards_look.ring = false;
        self.cards_look.on_panel = knobs.panels;
        if restart {
            // Another axis is another screen: nothing glides between the two.
            self.ratio = 0;
            self.split.set_preset(SplitPreset::Regular, true);
            self.enter.start(TransitionKind::Fade, Direction::None);
            self.scroll.scroll_to(0.0, 0.0, true);
            self.place(0.0, true);
        }
    }

    fn update_screen(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        if input.is_pressed(Action::West) {
            self.variant = (self.variant + 1) % VARIANT_COUNT;
            self.apply_variant(true);
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.change,
                -1.0,
                1.0,
                1.0,
            );
            self.status = "Square  ·  the same pieces, other knobs".to_string();
            return;
        }
        // The right stick scrolls the cards whatever has the focus.
        self.scroll.handle(input, feedback);
        let event = self.focus.handle(input, feedback);
        let id = self.focus.focus();
        if event == Event::Moved {
            self.on_moved(input.nav);
        } else if event == Event::Refused {
            self.status = "Event::refused  ·  nothing lies that way".to_string();
        } else if event == Event::Activated {
            self.press.trigger(1.0);
            if id == RATIO_BUTTON {
                self.ratio = (self.ratio + 1) % RATIO_COUNT;
                let presets = [
                    SplitPreset::Regular,
                    SplitPreset::Balanced,
                    SplitPreset::Collapsed,
                ];
                self.split.set_preset(presets[self.ratio as usize], false);
                self.reveal = true;
                self.status = format!(
                    "{}{}",
                    "SplitView::set_preset  ·  ", RATIO_NAMES[self.ratio as usize]
                );
            } else if id == REFLOW_BUTTON {
                self.reflow = !self.reflow;
                self.reveal = true;
                self.status = "SpringLayout  ·  every rectangle has a new target".to_string();
            } else if id == MODAL_BUTTON {
                // A layer's items exist while it is open: the group would
                // otherwise find them by geometry like any others.
                self.modal_open = true;
                self.modal.start(TransitionKind::Scale, Direction::None);
                self.focus.add(&FocusItem {
                    id: RESET_BUTTON,
                    rect: self.modal_buttons[0],
                    scope: SCOPE_MODAL,
                    ..FocusItem::default()
                });
                self.focus.add(&FocusItem {
                    id: DONE_BUTTON,
                    rect: self.modal_buttons[1],
                    scope: SCOPE_MODAL,
                    ..FocusItem::default()
                });
                self.focus.push_scope(SCOPE_MODAL, DONE_BUTTON, false);
                play_cue(
                    feedback,
                    &self.style,
                    self.style.sounds.open,
                    -1.0,
                    1.0,
                    1.0,
                );
                self.status = "FocusGroup::push_scope  ·  the dialog owns the focus".to_string();
            } else if id >= FIRST_CARD {
                self.status = format!(
                    "{}{}",
                    "Event::activated  ·  ",
                    self.item_of(self.current, id - FIRST_CARD).title
                );
            } else {
                self.status = format!(
                    "{}{}",
                    "Event::activated  ·  ",
                    COLLECTIONS[(id - FIRST_PANEL) as usize].name
                );
            }
        }
    }

    fn on_moved(&mut self, nav: Direction) {
        let id = self.focus.focus();
        let scope = self.focus.focus_scope();
        if scope == SCOPE_MASTER {
            self.split.set_focus(0, false);
            if id - FIRST_PANEL != self.current {
                self.show_collection(id - FIRST_PANEL, nav);
            }
            self.status = format!(
                "{}{}",
                "Event::moved  ·  ", COLLECTIONS[self.current as usize].name
            );
        } else if scope == SCOPE_DETAIL {
            self.split.set_focus(1, false);
            self.inspected = id - FIRST_CARD;
            self.reveal = true;
            self.status = format!(
                "{}{}",
                "Event::moved  ·  ",
                self.item_of(self.current, self.inspected).title
            );
        } else {
            // The focus left the split view: neither pane is "the other one".
            self.split.set_focus(-1, false);
            self.status = "Event::moved  ·  the buttons".to_string();
        }
    }

    fn update_modal(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.focus.handle(input, feedback);
        if event == Event::Activated {
            self.press.trigger(1.0);
            if self.focus.focus() == RESET_BUTTON {
                self.reflow = false;
                self.ratio = 0;
                self.split.set_preset(SplitPreset::Regular, false);
                self.reveal = true;
            }
        }
        if event != Event::Activated && event != Event::Cancelled {
            return;
        }
        self.modal.leave(TransitionKind::Scale, Direction::None);
        self.close_modal(false);
        if event == Event::Activated {
            play_cue(
                feedback,
                &self.style,
                self.style.sounds.close,
                -1.0,
                1.0,
                1.0,
            );
        }
        self.status = "FocusGroup::pop_scope  ·  the focus is back where it was".to_string();
    }

    fn close_modal(&mut self, snap: bool) {
        self.modal_open = false;
        self.focus.pop_scope(snap);
        self.focus.remove(RESET_BUTTON);
        self.focus.remove(DONE_BUTTON);
    }

    /// Another collection: its cards replace the others, pushed along the way
    /// the focus moved.
    fn show_collection(&mut self, index: i32, nav: Direction) {
        self.old_cards = core::mem::take(&mut self.cards);
        self.old_scroll_x = self.scroll.offset_x();
        self.old_scroll_y = self.scroll.offset_y();
        for i in 0..self.old_cards.len() {
            self.focus.remove(FIRST_CARD + i as i32);
        }
        self.previous = self.current;
        self.current = index;
        self.inspected = 0;
        let group = &COLLECTIONS[index as usize];
        self.cards.clear();
        for i in 0..group.count {
            let title = self.item_of(index, i);
            let mut card = CardItem {
                title: title.title.to_string(),
                subtitle: title.genre.to_string(),
                texture: title.cover,
                ..CardItem::default()
            };
            // The sample covers carry their own lettering; the cards show the
            // band between the name of the studio and the title.
            card.uv = COVER_BAND;
            card.image_aspect = 1.0 / COVER_BAND_HEIGHT;
            card.top = title.mid;
            card.bottom = title.dark;
            card.accent = title.accent;
            self.cards.push(card);
            let mut item = FocusItem {
                id: FIRST_CARD + i,
                rect: Rect::new(0.0, 0.0, 0.0, 0.0),
                scope: SCOPE_DETAIL,
                ..FocusItem::default()
            };
            item.picture = true;
            self.focus.add(&item);
        }
        self.focus.forget(SCOPE_DETAIL);
        self.scroll.scroll_to(0.0, 0.0, true);
        self.snap_cards = true;
        self.detail_header.title = group.name.to_string();
        self.detail_header.set_count(group.count);
        // Down a list is up: the content travels against the focus.
        let mut travel = Direction::Left;
        if nav == Direction::Down {
            travel = Direction::Up;
        } else if nav == Direction::Up {
            travel = Direction::Down;
        } else if nav == Direction::Left {
            travel = Direction::Right;
        }
        self.swap.start(TransitionKind::Push, travel);
    }

    /// Six panels of different sizes. Each arrangement is a few stacks; the
    /// focus group needs to know nothing about either.
    fn master_layout(&mut self, area: Rect) -> Vec<Rect> {
        let mut out = vec![Rect::default(); COLLECTION_COUNT as usize];

        let row = Row::new(GAP, Edges::default());
        let column = Column::new(GAP, Edges::default());
        if !self.stacked() && !self.reflow {
            let rows = [
                LayoutChild::flexible(1.3, 0.0, 1000000000.0),
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
            ];
            let two = [
                LayoutChild::flexible(1.6, 0.0, 1000000000.0),
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
            ];
            let three = [
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
                LayoutChild::flexible(1.2, 0.0, 1000000000.0),
            ];
            let lines = column.base.layout(area, &rows);
            out[0] = lines[0];
            row.base.layout_out(lines[1], &two, &mut out[1..1 + 2]);
            row.base.layout_out(lines[2], &three, &mut out[3..3 + 3]);
            for &line in &lines {
                self.guides.push(LayoutPageGuide {
                    rect: line,
                    label: "Column",
                });
            }
        } else if !self.stacked() {
            let sides = [
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
                LayoutChild::flexible(1.15, 0.0, 1000000000.0),
            ];
            let left = [
                LayoutChild::flexible(1.7, 0.0, 1000000000.0),
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
            ];
            let columns = row.base.layout(area, &sides);
            let first = column.base.layout(columns[0], &left);
            let second = column.base.layout_count(columns[1], 3);
            let pair = row.base.layout_count(second[2], 2);
            out[0] = first[0];
            out[3] = first[1];
            out[1] = second[0];
            out[2] = second[1];
            out[4] = pair[0];
            out[5] = pair[1];
            for &side in &columns {
                self.guides.push(LayoutPageGuide {
                    rect: side,
                    label: "Row",
                });
            }
        } else if !self.reflow {
            let weights = [
                LayoutChild::flexible(1.5, 0.0, 1000000000.0),
                LayoutChild::flexible(1.25, 0.0, 1000000000.0),
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
                LayoutChild::flexible(0.9, 0.0, 1000000000.0),
                LayoutChild::flexible(0.8, 0.0, 1000000000.0),
            ];
            row.base.layout_out(area, &weights, &mut out);
            self.guides.push(LayoutPageGuide {
                rect: area,
                label: "Row",
            });
        } else {
            let groups = [
                LayoutChild::flexible(1.5, 0.0, 1000000000.0),
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
                LayoutChild::flexible(1.2, 0.0, 1000000000.0),
                LayoutChild::flexible(1.0, 0.0, 1000000000.0),
            ];
            let cells = row.base.layout(area, &groups);
            let first = column.base.layout_count(cells[1], 2);
            let second = column.base.layout_count(cells[3], 2);
            out[0] = cells[0];
            out[1] = first[0];
            out[2] = first[1];
            out[3] = cells[2];
            out[4] = second[0];
            out[5] = second[1];
            for &cell in &cells {
                self.guides.push(LayoutPageGuide {
                    rect: cell,
                    label: "Row",
                });
            }
        }
        out
    }

    /// The cards of a collection, in the scroll area's content coordinates.
    fn card_layout(&self, view: Rect, count: i32) -> Vec<Rect> {
        let n = count as usize;
        if !self.stacked() && !self.reflow {
            // A grid whose first card is a feature, two cells each way.
            let grid = GridLayout {
                columns: (((view.w + 16.0) / 236.0) as i32).clamp(2, 6),
                cell_aspect: 1.2,
                ..GridLayout::default()
            };
            let mut spans = vec![GridSpan::default(); n];
            if grid.columns >= 3 && n > 0 {
                spans[0] = GridSpan {
                    columns: 2,
                    rows: 2,
                };
            }
            return grid.layout(Rect::new(0.0, 0.0, view.w, 0.0), &spans);
        }
        if !self.stacked() {
            // A flow of tiles of different widths; every line is filled.
            let wrap = Wrap {
                gap_x: GAP,
                gap_y: GAP,
                line: LayoutAlign::Stretch,
                ..Wrap::default()
            };
            let mut sizes = vec![LayoutSize::default(); n];
            for i in 0..n {
                sizes[i] = LayoutSize {
                    w: 190.0 + 46.0 * ((i * 5 + 1) % 4) as f32,
                    h: 138.0,
                };
            }
            return wrap.layout(Rect::new(0.0, 0.0, view.w, 0.0), &sizes);
        }
        let row = Row::new(16.0, Edges::default());
        if !self.reflow {
            // One shelf, wider than the view: the area scrolls sideways.
            let shelf = vec![LayoutChild::fixed(view.h * 0.86, -1.0); n];
            return row.base.layout(
                Rect::new(0.0, 0.0, row.base.content_size(&shelf), view.h),
                &shelf,
            );
        }
        // Two shelves of tiles of different widths.
        let mut upper: Vec<LayoutChild> = Vec::new();
        let mut lower: Vec<LayoutChild> = Vec::new();
        {
            let mut i: usize = 0;
            while i < n {
                let width = 340.0 + 70.0 * ((i * 2 + 1) % 3) as f32;
                (if i.is_multiple_of(2) {
                    &mut upper
                } else {
                    &mut lower
                })
                .push(LayoutChild::fixed(width, -1.0));
                i += 1;
            }
        }
        let width = row
            .base
            .content_size(&upper)
            .max(row.base.content_size(&lower));
        let lines = Column::new(GAP, Edges::default())
            .base
            .layout_count(Rect::new(0.0, 0.0, width, view.h), 2);
        let top = row.base.layout(lines[0], &upper);
        let bottom = row.base.layout(lines[1], &lower);
        let mut out = vec![Rect::default(); n];
        for i in 0..n {
            out[i] = (if i % 2 == 0 { &top } else { &bottom })[i / 2];
        }
        out
    }

    /// Where the cards' view is inside the detail pane.
    fn detail_view(&self, pane: Rect) -> Rect {
        let body = split(pane, Side::Top, HEADER, 16.0).rest;
        if self.stacked() {
            inset(
                body,
                Edges {
                    left: 0.0,
                    top: 0.0,
                    right: 0.0,
                    bottom: THUMB_ROOM,
                },
            )
        } else {
            inset(
                body,
                Edges {
                    left: 0.0,
                    top: 0.0,
                    right: THUMB_ROOM,
                    bottom: 0.0,
                },
            )
        }
    }

    /// Computes every rectangle of the page from its state, lets the springs
    /// chase them and tells the focus group where its items are now.
    fn place(&mut self, dt: f32, snap: bool) {
        self.guides.clear();
        // The buttons: three fixed children, then a spacer that takes the
        // rest (the status line is drawn in it).
        let bar = [
            LayoutChild::fixed(BUTTON_WIDTH, -1.0),
            LayoutChild::fixed(BUTTON_WIDTH, -1.0),
            LayoutChild::fixed(BUTTON_WIDTH, -1.0),
            Spacer::flex(1.0),
        ];
        Row::new(GAP, Edges::default())
            .base
            .layout_out(BAR, &bar, &mut self.bar_rects);
        for i in 0_i32..3 {
            self.focus
                .set_rect(RATIO_BUTTON + i, self.bar_rects[i as usize]);
        }
        self.guides.push(LayoutPageGuide {
            rect: BAR,
            label: "Row",
        });
        // The master pane: a header strip, then the panels.
        let hidden = self.split.collapsed();
        let master = split(self.split.pane_rect(0), Side::Top, HEADER, 12.0);
        self.master_header.set_bounds(master.strip);
        let panels = self.master_layout(master.rest);
        self.master_springs.stagger = if self.reduced { 0.0 } else { 0.02 };
        if snap {
            self.master_springs.snap(&panels);
        } else {
            self.master_springs.target(&panels);
        }
        self.master_springs.update(dt, &self.style);
        for i in 0..COLLECTION_COUNT {
            let r = self.master_springs.rect(i);
            self.focus.set_rect(FIRST_PANEL + i, r);
            self.focus.set_enabled(FIRST_PANEL + i, !hidden);
            // The ring takes the panel's corner, not a control's.
            self.focus.set_radius(
                FIRST_PANEL + i,
                self.theme.radius_card.min(r.w.min(r.h) * 0.5),
            );
        }
        self.guides.push(LayoutPageGuide {
            rect: self.split.pane_rect(0),
            label: "pane_rect(0)",
        });
        // The detail pane: a header strip, then the scroll area.
        let pane = self.split.pane_rect(1);
        self.detail_header
            .set_bounds(split(pane, Side::Top, HEADER, 0.0).strip);
        let view = self.detail_view(pane);
        self.scroll.set_bounds(view);
        let cards = self.card_layout(view, self.cards.len() as i32);
        let content = bounds_of(&cards);
        self.scroll
            .set_content_size(content.x + content.w, content.y + content.h);
        if snap || self.snap_cards {
            self.card_springs.snap(&cards);
        } else {
            self.card_springs.target(&cards);
        }
        self.snap_cards = false;
        self.card_springs.update(dt, &self.style);
        // Follow the focused card when it or the layout moved; the stick is
        // free to scroll away from it otherwise.
        let focused = self.focus.focus() - FIRST_CARD;
        if (self.reveal || self.split.moving())
            && focused >= 0
            && focused < self.card_springs.count()
        {
            self.scroll
                .reveal(self.card_springs.target_rect(focused), false);
        }
        self.reveal = false;
        self.scroll.update(dt);
        for i in 0..self.card_springs.count() {
            let on_screen = self.scroll.to_screen(self.card_springs.rect(i));
            self.focus.set_rect(FIRST_CARD + i, on_screen);
            self.focus.set_clip(FIRST_CARD + i, view);
            self.focus.set_radius(
                FIRST_CARD + i,
                card_radius(&self.style, &self.cards_look, on_screen),
            );
        }
        self.guides.push(LayoutPageGuide {
            rect: pane,
            label: "pane_rect(1)",
        });
        self.guides.push(LayoutPageGuide {
            rect: view,
            label: "ScrollArea",
        });
        // The modal's two buttons: a row pushed to the right by a spacer.
        let buttons = [
            Spacer::flex(1.0),
            LayoutChild::fixed(190.0, -1.0),
            LayoutChild::fixed(190.0, -1.0),
        ];
        let mut cells = [Rect::DEFAULT; 3];
        Row::new(16.0, Edges::default()).base.layout_out(
            inset_horizontal(self.modal_panel.footer_rect_bounds(MODAL), 0.0, 22.0),
            &buttons,
            &mut cells,
        );
        self.modal_buttons[0] = cells[1];
        self.modal_buttons[1] = cells[2];
        self.focus.set_rect(RESET_BUTTON, self.modal_buttons[0]);
        self.focus.set_rect(DONE_BUTTON, self.modal_buttons[1]);
    }

    fn cover(&self, canvas: &Canvas<'_>, title: &Item, art: Rect, radius: f32) {
        if title.cover != 0 {
            canvas.list.image(
                title.cover,
                art,
                CANVAS_UV,
                Color::rgb(0xffffff, 1.0),
                radius,
            );
        } else {
            canvas
                .list
                .gradient_rect(art, radius, title.mid, title.dark);
        }
    }

    fn draw_bar(&self, paint: &Painter<'_>) {
        const LABELS: [&str; 3] = ["Ratio", "Re-flow", "Modal"];
        for i in 0_i32..3 {
            let mut look = Look::default();
            if self.focus.focus() == RATIO_BUTTON + i {
                look.press = clamp01(self.press.value);
            }
            paint.button(
                self.bar_rects[i as usize],
                LABELS[i as usize],
                ButtonKind::Secondary,
                look,
            );
        }
        // The spacer's room: what the last input did.
        let room = inset_horizontal(self.bar_rects[3], 12.0, 0.0);
        if !self.status.is_empty() {
            paint.body(
                &fit_body(paint, &self.status, 22.0, room.w),
                room.x + room.w,
                room.cy() + 8.0,
                22.0,
                paint.page_text_muted(),
                Align::Right,
            );
        }
    }

    fn draw_collection(&self, canvas: &Canvas<'_>, paint: &Painter<'_>, index: i32, r: Rect) {
        let group = &COLLECTIONS[index as usize];
        let well = self.item_panel.style.kind == PanelKind::Well;
        // The collection on show keeps a bar in the accent colour, so the
        // master still says what the detail is while the focus is elsewhere.
        let marker = || {
            if index == self.current {
                paint.fill(
                    Rect::new(r.x + 7.0, r.y + 14.0, 4.0, (r.h - 28.0).max(0.0)),
                    if self.theme.corner == Corner::Round {
                        2.0
                    } else {
                        0.0
                    },
                    self.theme.accent,
                );
            }
        };
        if index == 0 && !well && r.h >= 150.0 {
            self.hero.draw_bounds(canvas, r);
            marker();
            // Its covers flow through the content rectangle: one line where
            // the panel is wide, several where it is narrow and tall.
            let room = self.hero.content_rect_bounds(r);
            let size = room.h.min(84.0);
            if size < 28.0 {
                return;
            }
            let flow = Wrap {
                gap_x: 10.0,
                gap_y: 10.0,
                ..Wrap::default()
            };
            let sizes = vec![LayoutSize { w: size, h: size }; group.count as usize];
            let covers = flow.layout(room, &sizes);
            for i in 0..covers.len() {
                if covers[i].y + covers[i].h > room.y + room.h + 0.5 {
                    break;
                } // the lines that do not fit are left out
                self.cover(
                    canvas,
                    self.item_of(index, i as i32),
                    covers[i],
                    self.theme.radius.min(10.0),
                );
            }
            return;
        }
        self.item_panel.draw_bounds(canvas, r);
        marker();
        let room = self.item_panel.content_rect_bounds(r);
        if room.w < 30.0 || room.h < 20.0 {
            return;
        }
        let tall = room.h >= 76.0;
        let baseline = if tall { room.y + 24.0 } else { room.cy() + 9.0 };
        paint.label(
            &fit_label(paint, group.name, 24.0, room.w),
            room.x,
            baseline,
            24.0,
            self.theme.text,
            Align::Left,
        );
        if tall && room.w >= 150.0 {
            paint.body(
                &fit_body(paint, group.note, 19.0, room.w),
                room.x,
                baseline + 28.0,
                19.0,
                self.theme.text_muted,
                Align::Left,
            );
        }
        if room.h >= 104.0 {
            let text = if room.w >= 170.0 {
                format!("{} titles", group.count)
            } else {
                format!("{}", group.count)
            };
            paint.label(
                &text,
                room.x + room.w,
                room.y + room.h - 2.0,
                19.0,
                self.theme.text_muted,
                Align::Right,
            );
        }
    }

    fn draw_cards(
        &self,
        canvas: &Canvas<'_>,
        cards: &[CardItem],
        still: Option<&Vec<Rect>>,
        live: bool,
    ) {
        for i in 0..cards.len() {
            let index = i as i32;
            let r = if let Some(still) = still {
                still[i]
            } else {
                self.card_springs.rect(index)
            };
            let visible = self.scroll.visibility(r);
            if visible <= 0.01 {
                continue;
            }
            let mut look = self.cards_look;
            // A small tile has room for a title and nothing else.
            if r.h < 150.0 || r.w < 200.0 {
                look.subtitle_size = 0.0;
            }
            let state = CardState {
                focus: if live {
                    self.focus.focus_amount(FIRST_CARD + index)
                } else {
                    0.0
                },
                marks: false,
                ..CardState::default()
            };
            canvas.list.push_opacity(visible);
            draw_card(canvas, &self.style, &look, r, &cards[i], state, &None);
            canvas.list.pop_opacity();
        }
    }

    fn draw_detail(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let head = self.detail_header.bounds();
        let view = self.scroll.bounds();
        let window = self.scroll.visible();
        // The header and the cards change together, pushed the same way.
        if self.swap.running() {
            let mut old = self.detail_header.clone();
            old.title = COLLECTIONS[self.previous as usize].name.to_string();
            old.set_count(COLLECTIONS[self.previous as usize].count);
            self.swap.begin(canvas, head, TransitionPhase::Outgoing);
            old.draw(canvas);
            self.swap.end(canvas);
            // The old cards keep the scroll position they were left at.
            let rects = self.card_layout(view, self.old_cards.len() as i32);
            list.push_clip(view.inset(-10.0));
            list.push_transform(
                1.0,
                0.0,
                0.0,
                view.x - self.old_scroll_x,
                view.y - self.old_scroll_y,
            );
            self.swap.begin(
                canvas,
                Rect::new(self.old_scroll_x, self.old_scroll_y, view.w, view.h),
                TransitionPhase::Outgoing,
            );
            self.draw_cards(canvas, &self.old_cards, Some(&rects), false);
            self.swap.end(canvas);
            list.pop_transform();
            list.pop_clip();
        }
        self.swap.begin(canvas, head, TransitionPhase::Incoming);
        self.detail_header.draw(canvas);
        self.swap.end(canvas);
        self.scroll.begin(canvas);
        self.swap.begin(canvas, window, TransitionPhase::Incoming);
        self.draw_cards(canvas, &self.cards, None, true);
        if VARIANTS[self.variant as usize].guides {
            for i in 0..self.card_springs.count() {
                self.outline(canvas, self.card_springs.target_rect(i).inset(-4.0));
            }
        }
        self.swap.end(canvas);
        self.scroll.end(canvas);
        self.scroll.draw(canvas);
    }

    /// The third pane: what the focused card is, on the split view's own panel.
    fn draw_inspector(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        let pane = self.split.pane_rect(2);
        if pane.w < 120.0 || self.cards.is_empty() {
            return;
        }
        let title = self.item_of(self.current, self.inspected);
        let mut panel = self.inspector.clone();
        panel.title = title.title.to_string();
        panel.subtitle = title.studio.to_string();
        panel.draw_bounds_with(
            canvas,
            pane,
            Some(&|canvas: &Canvas<'_>, area: Rect| self.draw_inspector_footer(canvas, area)),
        );
        let room = panel.content_rect_bounds(pane);
        let art = aspect_fit(split(room, Side::Top, room.h * 0.44, 0.0).strip, 1.0);
        self.cover(
            canvas,
            title,
            Rect::new(room.x, art.y, art.w, art.h),
            self.theme.radius_card.min(14.0),
        );
        let mut y = art.y + art.h + 36.0;
        paint.label(
            &fit_label(paint, title.genre, 22.0, room.w),
            room.x,
            y,
            22.0,
            self.theme.text,
            Align::Left,
        );
        y += 34.0;
        for line in &wrap_body(paint, title.blurb, 20.0, room.w, 5) {
            if y > room.y + room.h {
                break;
            }
            paint.body(line, room.x, y, 20.0, self.theme.text_muted, Align::Left);
            y += 28.0;
        }
    }

    /// A dashed rectangle from four dividers.
    fn outline(&self, canvas: &Canvas<'_>, r: Rect) {
        let mut across = self.guide.style;
        across.vertical = false;
        let mut down = self.guide.style;
        down.vertical = true;
        draw_divider(canvas, &across, Rect::new(r.x, r.y - 1.0, r.w, 2.0), "");
        draw_divider(
            canvas,
            &across,
            Rect::new(r.x, r.y + r.h - 1.0, r.w, 2.0),
            "",
        );
        draw_divider(canvas, &down, Rect::new(r.x - 1.0, r.y, 2.0, r.h), "");
        draw_divider(canvas, &down, Rect::new(r.x + r.w - 1.0, r.y, 2.0, r.h), "");
    }

    fn draw_guides(&self, canvas: &Canvas<'_>, paint: &Painter<'_>) {
        for &guide in &self.guides {
            if guide.rect.w < 24.0 || guide.rect.h < 24.0 {
                continue;
            }
            let r = guide.rect.inset(-6.0);
            self.outline(canvas, r);
            // The helper's name on a plate of the page colour, on the line.
            let width = paint.label_width(guide.label, 16.0) + 16.0;
            let plate = Rect::new(r.x + 14.0, r.y - 11.0, width, 22.0);
            canvas.list.rounded_rect(
                plate,
                0.0,
                Color::new(self.theme.page.r, self.theme.page.g, self.theme.page.b, 1.0),
            );
            paint.label(
                guide.label,
                plate.x + 8.0,
                plate.y + 16.0,
                16.0,
                paint.page_text(),
                Align::Left,
            );
        }
    }
}

impl Page for LayoutPage {
    fn title(&self) -> &'static str {
        "Layout"
    }

    fn summary(&self) -> &'static str {
        "FocusGroup, layout helpers, SplitView, ScrollArea, Panel, Transition"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize].name
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        let theme = self.theme;
        self.hero.header_right = Some(Rc::new(move |canvas: &Canvas<'_>, area: Rect| {
            let paint = Painter::new(canvas.list, canvas.fonts, &theme, canvas.glass);
            let text = format!("{}", COLLECTIONS[0].count);
            paint.label(
                &text,
                area.x + area.w,
                area.cy() + 9.0,
                26.0,
                theme.text_muted,
                Align::Right,
            );
        }));
        self.reduced = reduced_motion;
        self.apply_variant(false);
    }

    fn enter(&mut self) {
        if self.modal_open {
            self.close_modal(true);
        }
        self.modal.hide();
        self.enter.start(TransitionKind::Slide, Direction::Up);
        self.status.clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        if self.modal_open {
            self.update_modal(input, feedback);
        } else {
            self.update_screen(input, feedback);
        }
        self.place(dt, false);
        self.focus.update(dt);
        self.split.update(dt);
        self.master_header.update(dt);
        self.detail_header.update(dt);
        self.enter.update(dt);
        self.swap.update(dt);
        self.modal.update(dt);
        self.press.update(dt, 8.0);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.theme, canvas.glass);
        let knobs = VARIANTS[self.variant as usize];
        self.draw_bar(&paint);
        self.enter.begin(canvas, SPLIT, TransitionPhase::Incoming);
        self.split.draw(canvas);
        if !self.split.collapsed() {
            self.split.begin_pane(canvas, 0);
            self.master_header.draw(canvas);
            for i in 0..COLLECTION_COUNT {
                self.draw_collection(canvas, &paint, i, self.master_springs.rect(i));
            }
            self.split.end_pane(canvas, 0);
        }
        self.split.begin_pane(canvas, 1);
        self.draw_detail(canvas);
        self.split.end_pane(canvas, 1);
        if knobs.third > 0.0 {
            self.draw_inspector(canvas, &paint);
        }
        if knobs.guides {
            self.draw_guides(canvas, &paint);
        }
        self.enter.end(canvas);
        // One highlight for everything on the page. A ring goes on top.
        if !self.modal_open {
            self.focus.draw(canvas);
        }
    }

    fn draw_modal(&self, canvas: &Canvas<'_>) {
        if !self.modal.visible() {
            return;
        }
        let list = canvas.list;
        let paint = Painter::new(list, canvas.fonts, &self.theme, canvas.glass);
        let shown = self.modal.opacity(TransitionPhase::Incoming);
        list.rounded_rect(SCREEN, 0.0, Color::rgb(0x000000, 0.5 * shown));
        self.modal.begin(canvas, MODAL, TransitionPhase::Incoming);
        draw_overlay_panel(
            canvas,
            &self.theme,
            MODAL,
            self.theme.style == SurfaceStyle::Glass,
            0.55,
            -1.0,
        );
        self.modal_panel.draw_bounds_with(
            canvas,
            MODAL,
            Some(&|canvas: &Canvas<'_>, _: Rect| self.draw_modal_footer(canvas)),
        );
        let body = self.modal_panel.content_rect_bounds(MODAL);
        let mut y = body.y + 22.0;
        for line in &wrap_body(
            &paint,
            "push_scope() keeps the D-pad among these two buttons. Closing pops the scope, and the focus glides back to the button that opened this.",
            22.0,
            body.w,
            4,
        ) {
            paint.body(line, body.x, y, 22.0, self.theme.text, Align::Left);
            y += 32.0;
        }
        self.modal.end(canvas);
        if self.modal_open {
            self.focus.draw(canvas);
        }
    }

    fn hints(&self) -> &[Hint] {
        if self.modal_open {
            return &MODAL_HINTS;
        }
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_layout_page(context: &Context) -> Box<dyn Page> {
    Box::new(LayoutPage::new(context))
}
