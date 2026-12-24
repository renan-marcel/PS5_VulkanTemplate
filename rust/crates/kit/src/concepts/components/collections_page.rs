// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: Carousel, GridView and the Card they draw.
//!
//! A shelf across the top and a grid below it, both filled with the invented
//! catalogue. Square swaps the whole layout: every variant is the same two
//! components with other style values (mode, sizes, text placement, focus
//! treatment), and one of them hands the drawing of an item to a slot. The
//! page only decides which of the two has the focus: the shelf ignores up and
//! down, and the grid reports when the focus leaves through its top edge.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::{PAGE_AREA, Page};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::components::card::{CardCorner, CardItem, CardText};
use crate::ui::components::carousel::{Carousel, CarouselMode, CarouselStyle};
use crate::ui::components::component::{Canvas, Event, default_theme, fit_body, play_cue, refuse};
use crate::ui::components::grid::{GridStyle, GridView, GridWrap};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, Theme};
use crate::ui::widgets::Painter;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

/// baseline of the shelf's caption
const CAPTION: f32 = 262.0;
const SHELF_TOP: f32 = 284.0;
/// from the shelf to the grid's caption
const CAPTION_GAP: f32 = 36.0;
/// from that caption to the grid
const GRID_GAP: f32 = 16.0;
const BOTTOM: f32 = 948.0;
/// the grid's scroll thumb sits outside its bounds
const THUMB_ROOM: f32 = 16.0;
/// The part of a sample cover without lettering, as a canvas uv (top row last).
const COVER_BAND_TOP: f32 = 0.13;
const COVER_BAND_HEIGHT: f32 = 0.6;
const COVER_BAND: Rect = Rect::new(0.0, 1.0 - COVER_BAND_TOP, 1.0, -COVER_BAND_HEIGHT);
#[derive(Clone, Copy, Default)]
struct Variant {
    name: &'static str,
    shelf: &'static str,
    grid: &'static str,
}

static VARIANTS: [Variant; 4] = [
    Variant {
        name: "Shelf + poster grid",
        shelf: "Carousel: leading, the row scrolls under the focus",
        grid: "GridView: ten columns of posters, text over the art",
    },
    Variant {
        name: "Centered wheel + wide tiles",
        shelf: "Carousel: centered, wraps around, lit in the item's colour",
        grid: "GridView: 16:9 tiles, text below, reading-order wrap",
    },
    Variant {
        name: "Paged + compact squares",
        shelf: "Carousel: paged, four to a page, text over the art",
        grid: "GridView: compact squares, dimmed neighbours, confirm selects",
    },
    Variant {
        name: "Hero pager + plated cards",
        shelf: "Carousel: one item to a page, drawn by a slot",
        grid: "GridView: cards on a themed plate, rows wrap around",
    },
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
static HINTS: [Hint; 3] = [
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
        label: "Layout",
        ..Hint::DEFAULT
    },
];
const CONFIRM: u32 = action_bit(Action::Confirm);
const NEXT: u32 = action_bit(Action::West);
static TOUR: [TourStep; 25] = [
    TourStep {
        wait: 0.6,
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
        wait: 0.25,
        press: 0,
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: CONFIRM,
        nav: Direction::None,
        capture: "collections",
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
        wait: 0.25,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: NEXT,
        nav: Direction::None,
        capture: "collections-posters",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.2,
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
        wait: 0.3,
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
        wait: 0.7,
        press: NEXT,
        nav: Direction::None,
        capture: "collections-wheel",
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
        wait: 0.25,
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
        wait: 0.3,
        press: CONFIRM,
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
        press: CONFIRM,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: NEXT,
        nav: Direction::None,
        capture: "collections-paged",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.7,
        press: NEXT,
        nav: Direction::None,
        capture: "collections-hero",
        ..TourStep::DEFAULT
    },
];
struct CollectionsPage {
    context: Context,
    theme: Theme,
    reduced: bool,
    shelf: Carousel,
    grid: GridView,
    on_grid: bool,
    variant: i32,
    clock: f32,
    edge: Pulse,
    status: String,
}

impl CollectionsPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            shelf: Carousel::default(),
            grid: GridView::default(),
            on_grid: false,
            variant: 0,
            clock: 0.0,
            edge: Pulse::default(),
            status: String::new(),
        };
        let mut items: Vec<CardItem> = Vec::new();
        for i in 0..this.context.catalog.size() {
            let title = this.context.catalog.at(i);
            let mut item = CardItem {
                title: title.title.to_string(),
                subtitle: title.genre.to_string(),
                texture: title.cover,
                ..CardItem::default()
            };
            // The sample covers carry their own lettering; the cards show the
            // band between the name of the studio and the title.
            item.uv = COVER_BAND;
            item.image_aspect = 1.0 / COVER_BAND_HEIGHT;
            item.top = title.mid;
            item.bottom = title.dark;
            item.accent = title.accent;
            item.tag = i as i32;
            items.push(item);
        }
        this.shelf.set_items(items.clone());
        for item in &mut items {
            if this.context.catalog.at(item.tag as usize).year >= 2026 {
                item.badge = "NEW".to_string();
            }
        }
        this.grid.set_items(items);
        this.apply(false);
        this
    }

    fn focus_grid(&mut self, on_grid: bool) {
        self.on_grid = on_grid;
        self.shelf.set_active(!self.on_grid);
        self.grid.set_active(self.on_grid);
    }

    fn report(&mut self, who: &str, event: Event, title: &str) {
        let what = match event {
            Event::Moved => "moved",
            Event::Changed => "changed",
            Event::Activated => "activated",
            Event::Cancelled => "cancelled",
            Event::Refused => "refused",
            _ => {
                return;
            }
        };
        self.status = format!("{}  ·  Event::{}", who, what);
        if event != Event::Cancelled && !title.is_empty() {
            self.status.push_str(&format!("  ·  {}", title));
        }
    }

    /// Every variant starts from the components' defaults, so each block below
    /// is the complete recipe of its look.
    fn apply(&mut self, replay: bool) {
        let mut shelf = CarouselStyle::default();
        let mut grid = GridStyle::default();
        grid.base.theme = self.theme;
        shelf.base.theme = self.theme;
        grid.base.reduced_motion = self.reduced;
        shelf.base.reduced_motion = self.reduced;
        grid.exits.up = true; // the shelf is above: let the focus go there
        self.shelf.title.clear();
        self.shelf.content = None;
        let mut progress = false;
        match self.variant {
            0 => {
                self.shelf.title = "Continue playing".to_string();
                shelf.mode = CarouselMode::Leading;
                shelf.item_width = 248.0;
                shelf.card.art_aspect = 16.0 / 9.0;
                shelf.card.focus_scale = 1.08;
                progress = true;
                grid.columns = 10;
                grid.gap_y = 18.0;
                grid.gap_x = 18.0;
                grid.card.art_aspect = 3.0 / 4.0;
                grid.card.text = CardText::Over;
                grid.card.title_size = 20.0;
                grid.card.subtitle_size = 0.0;
                grid.card.text_inset = 12.0;
                grid.card.badge_corner = CardCorner::TopRight;
            }
            1 => {
                shelf.mode = CarouselMode::Centered;
                shelf.item_width = 184.0;
                shelf.gap = 24.0;
                shelf.wrap = true;
                shelf.neighbour_fade = 0.2;
                shelf.card.focus_scale = 1.3;
                shelf.card.lift = 0.0;
                shelf.card.align = Align::Center;
                shelf.card.title_size = 22.0;
                shelf.card.subtitle_size = 0.0;
                shelf.card.glow = true;
                grid.columns = 6;
                grid.wrap = GridWrap::Flow;
                grid.card.art_aspect = 16.0 / 9.0;
                grid.card.title_size = 22.0;
                grid.card.subtitle_size = 19.0;
            }
            2 => {
                self.shelf.title = "New this week".to_string();
                shelf.mode = CarouselMode::Paged;
                shelf.per_page = 4;
                shelf.peek = 44.0;
                shelf.gap = 20.0;
                shelf.card.art_aspect = 2.2;
                shelf.card.text = CardText::Over;
                shelf.card.focus_scale = 1.04;
                shelf.card.lift = 4.0;
                grid.columns = 10;
                grid.gap_y = 16.0;
                grid.gap_x = 16.0;
                grid.select_on_confirm = true;
                grid.card.text = CardText::Over;
                grid.card.title_size = 20.0;
                grid.card.subtitle_size = 0.0;
                grid.card.text_inset = 12.0;
                grid.card.focus_scale = 1.04;
                grid.card.dim = 0.35;
                grid.card.badge_corner = CardCorner::TopLeft;
            }
            _ => {
                shelf.mode = CarouselMode::Paged;
                shelf.per_page = 1;
                shelf.peek = 0.0;
                shelf.item_height = 190.0;
                shelf.card.focus_scale = 1.0;
                shelf.card.lift = 0.0;
                let (context, theme) = (self.context.clone(), self.theme);
                self.shelf.content = Some(Rc::new(
                    move |canvas: &Canvas<'_>, r: Rect, item: &CardItem, _: i32, _: f32| {
                        draw_hero(&context, &theme, canvas, r, item);
                    },
                ));
                grid.columns = 8;
                grid.gap_y = 18.0;
                grid.gap_x = 18.0;
                grid.wrap = GridWrap::Rows;
                grid.card.plate = true;
                grid.card.align = Align::Center;
                grid.card.title_size = 20.0;
                grid.card.subtitle_size = 0.0;
                grid.card.focus_scale = 1.05;
            }
        }
        self.shelf.style = shelf;
        self.grid.style = grid;
        {
            let mut i: usize = 0;
            while i < self.shelf.items().len() {
                let played = self.context.catalog.at(i).progress;
                self.shelf.item(i as i32).progress = if progress && played > 0.0 && played < 1.0 {
                    played
                } else {
                    -1.0
                };
                i += 1;
            }
        }
        // The shelf says how tall it is in this look; the grid takes the rest.
        self.shelf
            .set_bounds(Rect::new(PAGE_AREA.x, SHELF_TOP, PAGE_AREA.w, 100.0));
        let shelf_h = self.shelf.preferred_height().ceil();
        self.shelf
            .set_bounds(Rect::new(PAGE_AREA.x, SHELF_TOP, PAGE_AREA.w, shelf_h));
        let grid_top = SHELF_TOP + shelf_h + CAPTION_GAP + GRID_GAP;
        self.grid.set_bounds(Rect::new(
            PAGE_AREA.x,
            grid_top,
            PAGE_AREA.w - THUMB_ROOM,
            BOTTOM - grid_top,
        ));
        self.focus_grid(self.on_grid);
        if replay {
            self.shelf.enter();
            self.grid.enter();
        }
    }
}

/// The title of the item that has the focus.
fn title_of(items: &[CardItem], focus: i32) -> String {
    items
        .get(focus as usize)
        .map_or_else(String::new, |item| item.title.clone())
}

/// The slot of the fourth variant: a banner per title, built from the
/// theme's own surface, heading, text and progress bar.
fn draw_hero(context: &Context, theme: &Theme, canvas: &Canvas<'_>, r: Rect, item: &CardItem) {
    let list = canvas.list;
    let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
    let title = context.catalog.at(item.tag as usize);
    let radius = theme.radius_card.min(r.h * 0.22);
    let body = paint.surface(r, radius, theme.surface, theme.outline, 1.0, -1.0);
    let art = Rect::new(body.x, body.y, body.h, body.h).inset(18.0);
    let corner = if theme.corner == Corner::Round {
        theme.radius.min(14.0)
    } else {
        0.0
    };
    if item.texture != 0 {
        list.image(
            item.texture,
            art,
            CANVAS_UV,
            Color::rgb(0xffffff, 1.0),
            corner,
        );
    } else {
        list.gradient_rect(art, corner, title.mid, title.dark);
    }
    let x = art.x + art.w + 30.0;
    let right = body.x + body.w - 36.0;
    let mut line = format!("{}  ·  {}  ·  {}", title.genre, title.studio, title.year);
    paint.label(&line, x, body.y + 48.0, 19.0, theme.text_muted, Align::Left);
    paint.heading_color(
        title.title,
        x,
        body.y + 100.0,
        44.0,
        theme.text,
        Align::Left,
    );
    paint.body(
        &fit_body(&paint, title.blurb, 22.0, right - x - 240.0),
        x,
        body.y + 138.0,
        22.0,
        theme.text_muted,
        Align::Left,
    );
    // What the right end says: how far the story is, and the hours behind it.
    line = format!("{} h played", title.hours);
    paint.body(&line, right, body.y + 100.0, 22.0, theme.text, Align::Right);
    // Languages that fill a bar with blocks need a taller one to hold them.
    let bar = 12.0 + 2.0 * theme.border;
    paint.progress(
        Rect::new(right - 200.0, body.y + 124.0 - bar * 0.5, 200.0, bar),
        title.progress,
    );
    line = format!("{}% of the story", (title.progress * 100.0 + 0.5) as i32);
    paint.body(
        &line,
        right,
        body.y + 160.0,
        20.0,
        theme.text_muted,
        Align::Right,
    );
}

impl Page for CollectionsPage {
    fn title(&self) -> &'static str {
        "Collections"
    }

    fn summary(&self) -> &'static str {
        "ui::Carousel, ui::GridView and the ui::Card they draw: modes, sizes, text, focus"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize].name
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        self.reduced = reduced_motion;
        self.apply(false);
    }

    fn enter(&mut self) {
        self.shelf.enter();
        self.grid.enter();
        self.status.clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        if input.is_pressed(Action::West) {
            self.variant = (self.variant + 1) % VARIANT_COUNT;
            self.apply(true);
            play_cue(
                feedback,
                &self.shelf.style.base,
                self.shelf.style.base.sounds.change,
                -1.0,
                1.0,
                1.0,
            );
        } else if self.on_grid {
            let event = self.grid.handle(input, feedback);
            let title = title_of(self.grid.items(), self.grid.focus());
            self.report("GridView", event, &title);
            if self.grid.exit() == Direction::Up {
                self.focus_grid(false);
                play_cue(
                    feedback,
                    &self.shelf.style.base,
                    self.shelf.style.base.sounds.move_,
                    self.shelf.item_rect(self.shelf.focus()).cx(),
                    1.05,
                    1.0,
                );
            }
        } else if input.nav == Direction::Down {
            self.focus_grid(true);
            play_cue(
                feedback,
                &self.grid.style.base,
                self.grid.style.base.sounds.move_,
                self.grid.cell_rect(self.grid.focus()).cx(),
                0.95,
                1.0,
            );
        } else if input.nav == Direction::Up {
            // Nothing above the shelf: the page answers for it.
            let at = self.shelf.bounds().cx();
            refuse(feedback, &self.shelf.style.base, input, &mut self.edge, at);
        } else {
            let event = self.shelf.handle(input, feedback);
            let title = title_of(self.shelf.items(), self.shelf.focus());
            self.report("Carousel", event, &title);
        }
        self.shelf.update(dt);
        self.grid.update(dt);
        self.edge.update(dt, 9.0);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let nudge = shake(self.edge.value, self.clock, 10.0, 9.0);
        let now = &VARIANTS[self.variant as usize];
        let grid_caption = self.grid.bounds().y - GRID_GAP;
        paint.label(
            now.shelf,
            PAGE_AREA.x + nudge,
            CAPTION,
            20.0,
            if self.on_grid {
                paint.page_text_muted()
            } else {
                paint.page_text()
            },
            Align::Left,
        );
        paint.label(
            now.grid,
            PAGE_AREA.x,
            grid_caption,
            20.0,
            if self.on_grid {
                paint.page_text()
            } else {
                paint.page_text_muted()
            },
            Align::Left,
        );
        if !self.status.is_empty() {
            paint.body(
                &self.status,
                PAGE_AREA.x + PAGE_AREA.w,
                grid_caption,
                20.0,
                paint.page_text_muted(),
                Align::Right,
            );
        }
        self.shelf.draw(canvas);
        self.grid.draw(canvas);
    }

    fn hints(&self) -> &[Hint] {
        &HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_collections_page(context: &Context) -> Box<dyn Page> {
    Box::new(CollectionsPage::new(context))
}
