// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component Library page: TextView, ImageViewer, MediaControls, LoadingScreen.
//!
//! Content and what surrounds it: an article of patch notes on the left, a
//! gallery of covers with zoom and pan at the top right, a player's transport
//! under it, and a button that opens the loading screen over the whole page.
//! The page owns what the components leave to a screen: the playback clock the
//! transport reports to, the load the loading screen shows, and which of the
//! four areas has the focus. Square swaps the knobs of all four together.
//!
//! A real screen would bind the viewer's zoom to the analog triggers. Here L2
//! and R2 turn the gallery's pages, so Triangle steps the zoom instead.

use crate::app::concept::{Context, TourStep};
use crate::concepts::components::page::Page;
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{Spring, inverse_lerp, lerp};
use crate::demo::catalog::{Catalog, Item};
use crate::gfx::draw_list::{CANVAS_UV, Color, Rect};
use crate::gfx::font::Align;
use crate::ui::components::component::{Canvas, Event, default_theme, fit_body, play_cue, refuse};
use crate::ui::components::image_viewer::{ImageViewer, ImageViewerStyle, ViewerImage};
use crate::ui::components::loading_screen::{
    LoadingIndicator, LoadingLayout, LoadingScreen, LoadingScreenStyle, LoadingStage,
};
use crate::ui::components::media_controls::{
    MediaButtons, MediaChapter, MediaCommand, MediaControl, MediaControls, MediaControlsStyle,
    MediaLayout,
};
use crate::ui::components::progress::SpinnerKind;
use crate::ui::components::text_view::{TextBlock, TextView, TextViewStyle};
use crate::ui::feedback::Feedback;
use crate::ui::glyphs::{Button, Hint};
use crate::ui::motion::{Pulse, shake};
use crate::ui::theme::{Corner, Theme};
use crate::ui::widgets::{ButtonKind, Look, Painter};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

const CAPTION_Y: f32 = 268.0;
/// the launcher's row
const ROW_HEIGHT: f32 = 56.0;
const LAUNCH_WIDTH: f32 = 330.0;
const PICTURES: i32 = 10;
const TRACKS: i32 = 6;
const LOAD_SECONDS: f32 = 3.4;
/// The covers are square with their lettering at the top and the bottom; the
/// viewer shows the band between, twice as wide as it is high.
const BAND_UV: Rect = Rect::new(0.0, 0.75, 1.0, -0.5);
const BAND_ASPECT: f32 = 2.0;
/// The same for the loading screen's artwork: a 16:9 band.
const WIDE_UV: Rect = Rect::new(0.0, 0.78125, 1.0, -0.5625);
#[derive(Clone, Copy, Default)]
struct Variant {
    name: &'static str,
    text: Rect,
    viewer: Rect,
    controls: Rect,
    /// the launcher's row, between the viewer and the controls
    row_y: f32,
    text_caption: &'static str,
    viewer_caption: &'static str,
    controls_caption: &'static str,
}

static VARIANTS: [Variant; 3] = [
    Variant {
        name: "Full player, filmstrip",
        text: Rect::new(96.0, 286.0, 600.0, 656.0),
        viewer: Rect::new(736.0, 286.0, 1088.0, 348.0),
        controls: Rect::new(736.0, 712.0, 1088.0, 230.0),
        row_y: 645.0,
        text_caption: "TextView: panel, footer, progress",
        viewer_caption: "ImageViewer: filmstrip, minimap",
        controls_caption: "MediaControls: full",
    },
    Variant {
        name: "Compact bar, contents",
        text: Rect::new(96.0, 286.0, 740.0, 656.0),
        viewer: Rect::new(876.0, 286.0, 948.0, 416.0),
        controls: Rect::new(876.0, 788.0, 948.0, 114.0),
        row_y: 716.0,
        text_caption: "TextView: contents from the headings",
        viewer_caption: "ImageViewer: no strip, wraps around",
        controls_caption: "MediaControls: compact",
    },
    Variant {
        name: "Ghost buttons, reader",
        text: Rect::new(96.0, 286.0, 600.0, 656.0),
        viewer: Rect::new(736.0, 286.0, 1088.0, 358.0),
        controls: Rect::new(736.0, 722.0, 1088.0, 220.0),
        row_y: 655.0,
        text_caption: "TextView: on the page, narrow measure",
        viewer_caption: "ImageViewer: no frame, large thumbnails",
        controls_caption: "MediaControls: ghost, hides in 6 s",
    },
];
const VARIANT_COUNT: i32 = VARIANTS.len() as i32;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Area {
    #[default]
    Text,
    Viewer,
    Launch,
    Controls,
}

static TEXT_HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Scroll",
        second: Button::RightStick,
    },
    Hint {
        button: Button::Triangle,
        label: "Next section",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static VIEWER_HINTS: [Hint; 4] = [
    Hint {
        button: Button::Dpad,
        label: "Browse",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Fit / fill",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Zoom",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static ZOOM_HINTS: [Hint; 4] = [
    Hint {
        button: Button::LeftStick,
        label: "Pan",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Triangle,
        label: "Zoom",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Fit",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static LAUNCH_HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Open",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static CONTROLS_HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Move",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Select",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static SCRUB_HINTS: [Hint; 3] = [
    Hint {
        button: Button::Dpad,
        label: "Seek",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Play / pause",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Square,
        label: "Variant",
        ..Hint::DEFAULT
    },
];
static VOLUME_HINTS: [Hint; 2] = [
    Hint {
        button: Button::Dpad,
        label: "Volume",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Done",
        ..Hint::DEFAULT
    },
];
static LOADING_HINTS: [Hint; 2] = [
    Hint {
        button: Button::Dpad,
        label: "Tips",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Circle,
        label: "Cancel",
        ..Hint::DEFAULT
    },
];
static READY_HINTS: [Hint; 2] = [
    Hint {
        button: Button::Dpad,
        label: "Tips",
        ..Hint::DEFAULT
    },
    Hint {
        button: Button::Cross,
        label: "Continue",
        ..Hint::DEFAULT
    },
];
static TOUR: [TourStep; 22] = [
    TourStep {
        wait: 0.6,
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
        wait: 0.45,
        press: action_bit(Action::North),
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
        nav: Direction::Right,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.8,
        press: action_bit(Action::Confirm),
        nav: Direction::None,
        capture: "media",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.35,
        press: 0,
        nav: Direction::None,
        capture: "",
        stick_x: 0.0,
        stick_y: -0.6,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: action_bit(Action::North),
        nav: Direction::None,
        capture: "media-zoom",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Back),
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
        press: 0,
        nav: Direction::Down,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::West),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.9,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "media-compact",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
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
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "media-reader",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.5,
        press: 0,
        nav: Direction::Up,
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 1.9,
        press: 0,
        nav: Direction::Right,
        capture: "media-loading",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 2.4,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
];
static TIPS: [&str; 5] = [
    "Lanterns you light stay lit: they mark the way back when the fog comes in.",
    "Hold Square while steering to trim the sail without leaving the tiller.",
    "The harbour master buys charts of any coastline you have sailed twice.",
    "Storm glass turns cloudy an hour before the weather does. Trust it over the sky.",
    "A full crew rows faster, but an empty bench carries more cargo.",
];
/// A load is never even: it stalls on some stages and races through others.
fn load_curve(t: f32) -> f32 {
    #[derive(Clone, Copy, Default)]
    struct Knot {
        t: f32,
        value: f32,
    }

    const KNOTS: [Knot; 7] = [
        Knot { t: 0.0, value: 0.0 },
        Knot {
            t: 0.5,
            value: 0.12,
        },
        Knot {
            t: 0.9,
            value: 0.14,
        },
        Knot {
            t: 1.8,
            value: 0.55,
        },
        Knot {
            t: 2.2,
            value: 0.57,
        },
        Knot {
            t: 3.0,
            value: 0.93,
        },
        Knot { t: 3.4, value: 1.0 },
    ];
    for i in 1..KNOTS.len() {
        if t < KNOTS[i].t {
            return lerp(
                KNOTS[i - 1].value,
                KNOTS[i].value,
                inverse_lerp(KNOTS[i - 1].t, KNOTS[i].t, t),
            );
        }
    }
    1.0
}

fn event_name(event: Event) -> &'static str {
    match event {
        Event::Moved => {
            return "moved";
        }
        Event::Changed => {
            return "changed";
        }
        Event::Activated => {
            return "activated";
        }
        Event::Cancelled => {
            return "cancelled";
        }
        Event::Refused => {
            return "refused";
        }
        Event::None => {}
    }
    "none"
}

fn command_name(command: MediaCommand) -> &'static str {
    match command {
        MediaCommand::Play => {
            return "play";
        }
        MediaCommand::Pause => {
            return "pause";
        }
        MediaCommand::Previous => {
            return "previous";
        }
        MediaCommand::Next => {
            return "next";
        }
        MediaCommand::Rewind => {
            return "rewind";
        }
        MediaCommand::Forward => {
            return "forward";
        }
        MediaCommand::Seek => {
            return "seek";
        }
        MediaCommand::Shuffle => {
            return "shuffle";
        }
        MediaCommand::Repeat => {
            return "repeat";
        }
        MediaCommand::Volume => {
            return "volume";
        }
        MediaCommand::Mute => {
            return "mute";
        }
        MediaCommand::None => {}
    }
    "none"
}

fn patch_notes() -> Vec<TextBlock> {
    vec![TextBlock::heading("Update 1.4: Quiet Harbour".to_string(), 1), TextBlock::key_value("Version".to_string(), "1.4.0".to_string()), TextBlock::key_value("Released".to_string(), "2 October".to_string()), TextBlock::key_value("Download".to_string(), "2.3 GB".to_string()), TextBlock::key_value("Save data".to_string(), "Compatible".to_string()), TextBlock::paragraph("The harbour town of Low Wick opens its gates. This update adds a new region, a calmer way to sail at night and a long list of fixes from your reports. Thank you for every one of them.".to_string()), TextBlock::image("Low Wick at dusk, seen from the breakwater".to_string(), 150.0, 9), TextBlock::heading("Highlights".to_string(), 2), TextBlock::bullet("Low Wick: a harbour town with eleven new errands and a night market.".to_string()), TextBlock::bullet("Night sailing: lanterns on the bow light the water ahead of you.".to_string()), TextBlock::bullet("Photo mode keeps its settings between sessions.".to_string()), TextBlock::bullet("Loading a save is about a third faster on every console.".to_string()), TextBlock::heading("Balance".to_string(), 2), TextBlock::paragraph("Storms were punishing small boats more than we meant them to. Three changes, in the order you will notice them:".to_string()), TextBlock::numbered("Waves build over forty seconds instead of fifteen.".to_string(), String::new()), TextBlock::numbered("A reefed sail now holds in a gale; before, it tore at once.".to_string(), String::new()), TextBlock::numbered("Repairs at sea cost rope, not planks.".to_string(), String::new()), TextBlock::quote("We would rather you lose a race to the weather than a boat. The sea should be a rival, not a trap.".to_string()), TextBlock::heading("Fixes".to_string(), 2), TextBlock::heading("Crashes".to_string(), 3), TextBlock::bullet("Opening the chart during a cutscene no longer closes the game.".to_string()), TextBlock::bullet("A save made while capsizing loads the right way up.".to_string()), TextBlock::heading("Sound and picture".to_string(), 3), TextBlock::bullet("Gulls no longer follow the camera indoors.".to_string()), TextBlock::bullet("Rain stops under bridges, as rain should.".to_string()), TextBlock::bullet("The compass rose is readable on bright sand.".to_string()), TextBlock::heading("For modders".to_string(), 2), TextBlock::paragraph("Weather tables moved to a plain text format. A storm front is now four lines:".to_string()), TextBlock::code("front \"autumn gale\"\n  wind   38 kn  from west\n  swell  4.5 m\n  builds 40 s".to_string()), TextBlock::divider(), TextBlock::heading("Known issues".to_string(), 2), TextBlock::bullet("The night market's music can start a few seconds late.".to_string()), TextBlock::bullet("Very long boat names overflow the harbour ledger.".to_string()), TextBlock::paragraph("Both are fixed in 1.4.1, due next week. Fair winds.".to_string())]
}

struct MediaPage {
    context: Context,
    theme: Theme,
    reduced: bool,
    text: TextView,
    viewer: ImageViewer,
    controls: MediaControls,
    loader: LoadingScreen,
    area: Area,
    /// where "right" from the article returns to
    right_area: Area,
    variant: i32,
    clock: f32,
    /// The player.
    track: i32,
    playing: bool,
    position: f32,
    duration: f32,
    /// The load.
    load_clock: f32,
    launch_focus: Spring,
    launch_press: Pulse,
    edge: Pulse,
    status: String,
}

impl MediaPage {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            theme: *default_theme(),
            reduced: false,
            text: TextView::default(),
            viewer: ImageViewer::default(),
            controls: MediaControls::default(),
            loader: LoadingScreen::default(),
            area: Area::Text,
            right_area: Area::Viewer,
            variant: 0,
            clock: 0.0,
            track: 0,
            playing: true,
            position: 0.0,
            duration: 0.0,
            load_clock: 0.0,
            launch_focus: Spring::default(),
            launch_press: Pulse::default(),
            edge: Pulse::default(),
            status: String::new(),
        };
        this.text.set_content(patch_notes());

        let mut images: Vec<ViewerImage> = Vec::new();
        for i in 0..PICTURES {
            let item = this.context.catalog.at(i as usize);
            let image = ViewerImage {
                title: item.title.to_string(),
                caption: format!("{} · {}", item.genre, item.studio),
                texture: item.cover,
                uv: BAND_UV,
                aspect: BAND_ASPECT,
                pixel_width: Catalog::COVER_SIZE as f32,
                top: item.mid,
                bottom: item.dark,
                ..ViewerImage::default()
            };
            images.push(image);
        }
        this.viewer.set_images(images);

        this.controls.set_volume(0.7, false);
        this.loader.set_stages(vec![
            LoadingStage {
                name: "Reading save data".to_string(),
                weight: 1.0,
            },
            LoadingStage {
                name: "Compiling shaders".to_string(),
                weight: 3.0,
            },
            LoadingStage {
                name: "Building the harbour".to_string(),
                weight: 2.0,
            },
            LoadingStage {
                name: "Lighting the lanterns".to_string(),
                weight: 1.0,
            },
        ]);
        let mut tips: Vec<String> = Vec::new();
        for &tip in &TIPS {
            tips.push(tip.to_string());
        }
        this.loader.set_tips(tips);
        this.set_track(0);
        this.playing = true;
        this.restyle(default_theme(), false);
        // The article is wrapped at its first draw unless it is told the
        // fonts earlier; input can arrive before a frame is drawn.
        this.text.layout(&this.context.fonts);
        this.apply_focus();
        this
    }

    /// The loading screen's picture: the one the viewer shows.
    fn draw_loader_art(&self, canvas: &Canvas<'_>, screen: Rect) {
        let item = self.context.catalog.at(self.viewer.index() as usize);
        if item.cover != 0 {
            canvas
                .list
                .image(item.cover, screen, WIDE_UV, Color::rgb(0xffffff, 1.0), 0.0);
        } else {
            canvas.list.gradient_rect(screen, 0.0, item.mid, item.dark);
        }
    }

    fn track_item(&self) -> &Item {
        // The tracks are the catalogue read from its far end, so the player
        // and the viewer do not show the same covers.
        self.context
            .catalog
            .at(self.context.catalog.size() - 1 - self.track as usize)
    }

    fn launch_rect(&self) -> Rect {
        let v = &VARIANTS[self.variant as usize];
        Rect::new(
            v.viewer.x + v.viewer.w - LAUNCH_WIDTH,
            v.row_y,
            LAUNCH_WIDTH,
            ROW_HEIGHT,
        )
    }

    fn set_track(&mut self, index: i32) {
        self.track = (index + TRACKS) % TRACKS;
        let item = *self.track_item();
        self.controls.art = Some(Rc::new(
            move |canvas: &Canvas<'_>, box_: Rect, radius: f32| {
                if item.cover != 0 {
                    canvas.list.image(
                        item.cover,
                        box_,
                        CANVAS_UV,
                        Color::rgb(0xffffff, 1.0),
                        radius,
                    );
                } else {
                    canvas.list.gradient_rect(box_, radius, item.mid, item.dark);
                }
            },
        ));
        self.duration = 168.0 + 23.0 * (self.track * 5 % 7) as f32;
        self.position = 0.0;
        self.controls.title = item.title.to_string();
        self.controls.artist = item.studio.to_string();
        self.controls.set_duration(self.duration);
        self.controls.set_position(0.0, true);
        self.controls.set_buffered(45.0);
        self.controls.set_chapters(vec![
            MediaChapter {
                time: 0.0,
                title: "Opening".to_string(),
            },
            MediaChapter {
                time: self.duration * 0.22,
                title: "First light".to_string(),
            },
            MediaChapter {
                time: self.duration * 0.55,
                title: "Open water".to_string(),
            },
            MediaChapter {
                time: self.duration * 0.82,
                title: "Landfall".to_string(),
            },
        ]);
    }

    /// Every style starts from its defaults: a variant is a whole set of
    /// knobs, and nothing of the last one may linger. The components keep
    /// their scroll, picture, zoom and focus through it.
    fn apply_variant(&mut self) {
        let v = &VARIANTS[self.variant as usize];
        let mut text = TextViewStyle::default();
        let mut viewer = ImageViewerStyle::default();
        let mut controls = MediaControlsStyle::default();
        let mut loader = LoadingScreenStyle::default();
        loader.base.theme = self.theme;
        controls.base.theme = self.theme;
        viewer.base.theme = self.theme;
        text.base.theme = self.theme;
        viewer.base.reduced_motion = self.reduced;
        text.base.reduced_motion = self.reduced;
        loader.base.reduced_motion = self.reduced;
        controls.base.reduced_motion = self.reduced;
        // What the page needs whatever the variant: the gallery owns L2 / R2,
        // and the edges that lead to a neighbour hand the focus on.
        viewer.trigger_zoom = false;
        viewer.exits.down = true;
        viewer.exits.up = true;
        viewer.exits.left = true;
        controls.exits.left = true;
        controls.exits.up = true;
        viewer.thumb_size = 52.0;
        // The gallery draws its hint row over a modal layer: keep clear of it.
        loader.bottom = 152.0;

        match self.variant {
            1 => {
                text.toc = true;
                text.body_size = 23.0;
                text.toc_width = 210.0;
                viewer.filmstrip = false;
                viewer.wrap = true;
                viewer.minimap_size = 200.0;
                controls.layout = MediaLayout::Compact;
                controls.play_size = controls.button_size;
                controls.show_skip = false;
                controls.title_size = 24.0;
                loader.layout = LoadingLayout::Center;
                loader.indicator = LoadingIndicator::Bar;
            }
            2 => {
                text.panel = false;
                text.footer = false;
                text.heading_rule = false;
                text.max_width = 520.0;
                text.body_size = 26.0;
                text.padding = 8.0;
                viewer.frame = false;
                viewer.thumb_size = 70.0;
                viewer.arrows = false;
                controls.buttons = MediaButtons::Ghost;
                controls.panel = false;
                controls.show_art = false;
                controls.show_shuffle = false;
                controls.show_repeat = false;
                controls.remaining = false;
                controls.auto_hide = 6.0;
                controls.padding = 8.0;
                loader.indicator = LoadingIndicator::Spinner;
                loader.spinner = SpinnerKind::Dots;
                loader.spinner_size = 36.0;
            }
            // draw_modal() gives this one a picture.
            _ => {}
        }
        self.text.style = text;
        self.viewer.style = viewer;
        self.controls.style = controls;
        self.loader.style = loader.clone();
        self.text.set_bounds(v.text);
        self.viewer.set_bounds(v.viewer);
        self.controls.set_bounds(v.controls);
        self.controls.wake();
    }

    fn apply_focus(&mut self) {
        self.text.set_active(self.area == Area::Text);
        self.viewer.set_active(self.area == Area::Viewer);
        self.controls.set_active(self.area == Area::Controls);
    }

    fn focus(&mut self, area: Area, feedback: &mut Feedback) {
        self.area = area;
        if area != Area::Text {
            self.right_area = area;
        }
        // Controls that hid themselves come back when the focus arrives.
        if area == Area::Controls {
            self.controls.wake();
        }
        self.apply_focus();
        let v = &VARIANTS[self.variant as usize];
        let x = if area == Area::Text {
            v.text.cx()
        } else {
            v.viewer.cx()
        };
        play_cue(
            feedback,
            &self.text.style.base,
            self.text.style.base.sounds.move_,
            x,
            1.0,
            1.0,
        );
    }

    fn report(&mut self, who: &str, event: Event, detail: &str) {
        if event == Event::None {
            return;
        }
        self.status = format!("{} · Event::{}", who, event_name(event));
        if !detail.is_empty() {
            self.status.push_str(&format!(" · {}", detail));
        }
    }

    fn update_text(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let v = &VARIANTS[self.variant as usize];
        if input.nav == Direction::Left {
            refuse(
                feedback,
                &self.text.style.base,
                input,
                &mut self.edge,
                v.text.cx(),
            );
        } else if input.nav == Direction::Right {
            self.focus(self.right_area, feedback);
        } else {
            let event = if input.is_pressed(Action::North) {
                self.text.next_heading(1, feedback)
            } else {
                self.text.handle(input, feedback)
            };
            let detail = format!(
                "{}% read",
                (self.text.scroll() / self.text.scroll_limit().max(1.0) * 100.0 + 0.5) as i32
            );
            self.report("TextView", event, &detail);
        }
    }

    fn update_viewer(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let v = &VARIANTS[self.variant as usize];
        let event = if input.is_pressed(Action::North) {
            self.viewer.cycle_zoom(feedback)
        } else {
            self.viewer.handle(input, feedback)
        };
        if !input.is_pressed(Action::North) {
            match self.viewer.exit() {
                Direction::Left => {
                    self.focus(Area::Text, feedback);
                    return;
                }
                Direction::Down => {
                    self.focus(Area::Launch, feedback);
                    return;
                }
                Direction::Up => {
                    refuse(
                        feedback,
                        &self.viewer.style.base,
                        input,
                        &mut self.edge,
                        v.viewer.cx(),
                    );
                    return;
                }
                _ => {}
            }
        }
        let detail = format!(
            "picture {}, {}%",
            self.viewer.index() + 1,
            self.viewer.percent()
        );
        self.report("ImageViewer", event, &detail);
    }

    fn update_launch(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let button = self.launch_rect();
        if input.is_pressed(Action::Confirm) {
            self.launch_press.trigger(1.0);
            let item = self.context.catalog.at(self.viewer.index() as usize);
            self.loader.title = item.title.to_string();
            self.loader.subtitle = format!("{} · {}", item.genre, item.studio);
            self.load_clock = 0.0;
            self.loader.show(feedback);
            self.status = "LoadingScreen · show()".to_string();
            return;
        }
        match input.nav {
            Direction::Up => {
                self.focus(Area::Viewer, feedback);
            }
            Direction::Down => {
                self.focus(Area::Controls, feedback);
            }
            Direction::Left => {
                self.focus(Area::Text, feedback);
            }
            Direction::Right => {
                refuse(
                    feedback,
                    &self.text.style.base,
                    input,
                    &mut self.edge,
                    button.cx(),
                );
            }
            Direction::None => {}
        }
    }

    fn update_controls(&mut self, input: &InputFrame, feedback: &mut Feedback) {
        let event = self.controls.handle(input, feedback);
        if self.controls.exit() == Direction::Up {
            self.focus(Area::Launch, feedback);
            return;
        }
        if self.controls.exit() == Direction::Left {
            self.focus(Area::Text, feedback);
            return;
        }
        // The transport asks; the player (this page's clock) acts.
        match self.controls.command() {
            MediaCommand::Play => {
                self.playing = true;
            }
            MediaCommand::Pause => {
                self.playing = false;
            }
            MediaCommand::Next => {
                self.set_track(self.track + 1);
            }
            MediaCommand::Previous => {
                if self.position > 3.0 {
                    self.position = 0.0;
                } else {
                    self.set_track(self.track - 1);
                }
            }
            MediaCommand::Seek | MediaCommand::Rewind | MediaCommand::Forward => {
                self.position = self.controls.seek_position();
            }
            _ => {}
        }
        if event == Event::Changed || event == Event::Activated {
            self.report(
                "MediaControls",
                event,
                &format!("{}{}", "command ", command_name(self.controls.command())),
            );
        } else {
            self.report("MediaControls", event, "");
        }
    }

    fn update_loader(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        // The load the screen shows. It is fake, but the screen is told the
        // truth about it: progress as it goes, ready only when it is done.
        self.load_clock += dt;
        if !self.loader.ready() {
            self.loader.set_progress(load_curve(self.load_clock));
            if self.load_clock >= LOAD_SECONDS {
                self.loader.set_ready(true);
            }
        }
        let event = self.loader.handle(input, feedback);
        if event == Event::Cancelled {
            self.loader.hide();
        }
        self.report("LoadingScreen", event, "");
    }
}

impl Page for MediaPage {
    fn title(&self) -> &'static str {
        "Media"
    }

    fn summary(&self) -> &'static str {
        "Articles, pictures, a player's transport and the loading screen"
    }

    fn variant(&self) -> &'static str {
        VARIANTS[self.variant as usize].name
    }

    fn restyle(&mut self, theme: &Theme, reduced_motion: bool) {
        self.theme = *theme;
        let catalog = self.context.catalog.clone();
        let radius = if theme.corner == Corner::Round {
            theme.radius.min(12.0)
        } else {
            0.0
        };
        self.text.image = Some(Rc::new(
            move |canvas: &Canvas<'_>, box_: Rect, block: &TextBlock, _: i32| {
                let item = catalog.at(block.tag as usize);
                // The band is cut to the box's own shape, so nothing is squeezed.
                let share = (box_.h / box_.w).min(1.0);
                let uv = Rect::new(0.0, 0.5 + share * 0.5, 1.0, -share);
                if item.cover != 0 {
                    canvas
                        .list
                        .image(item.cover, box_, uv, Color::rgb(0xffffff, 1.0), radius);
                } else {
                    canvas.list.gradient_rect(box_, radius, item.mid, item.dark);
                }
            },
        ));
        self.reduced = reduced_motion;
        self.apply_variant();
    }

    fn enter(&mut self) {
        self.loader.hide();
        self.status.clear();
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.clock += dt;
        if self.loader.is_open() {
            self.update_loader(input, dt, feedback);
        } else if input.is_pressed(Action::West) {
            self.variant = (self.variant + 1) % VARIANT_COUNT;
            self.apply_variant();
            play_cue(
                feedback,
                &self.text.style.base,
                self.text.style.base.sounds.change,
                -1.0,
                1.0,
                1.0,
            );
        } else {
            match self.area {
                Area::Text => {
                    self.update_text(input, feedback);
                }
                Area::Viewer => {
                    self.update_viewer(input, feedback);
                }
                Area::Launch => {
                    self.update_launch(input, feedback);
                }
                Area::Controls => {
                    self.update_controls(input, feedback);
                }
            }
        }
        // The playback the transport reports to: a clock, six tracks.
        if self.playing {
            self.position += dt;
            if self.position >= self.duration {
                self.set_track((self.track + 1) % TRACKS);
            }
        }
        self.controls.set_playing(self.playing);
        self.controls.set_position(self.position, false);
        self.controls
            .set_buffered(self.duration.min(self.position + 45.0));
        self.text.update(dt);
        self.viewer.update(dt);
        self.controls.update(dt);
        self.loader.update(dt);
        self.launch_focus.target = if self.area == Area::Launch { 1.0 } else { 0.0 };
        self.launch_focus.update(dt, 18.0);
        self.launch_press.update(dt, 9.0);
        self.edge.update(dt, 9.0);
    }

    fn draw(&self, canvas: &Canvas<'_>) {
        let v = &VARIANTS[self.variant as usize];
        let paint = Painter::new(canvas.list, canvas.fonts, &self.theme, canvas.glass);
        let nudge = shake(self.edge.value, self.clock, 10.0, 9.0);
        let caption = |words: &str, x: f32, baseline: f32, area: Area| -> f32 {
            let active = self.area == area || area == Area::Controls && self.area == Area::Launch;
            paint.label(
                words,
                x + (if self.area == area { nudge } else { 0.0 }),
                baseline,
                20.0,
                if active {
                    paint.page_text()
                } else {
                    paint.page_text_muted()
                },
                Align::Left,
            )
        };
        caption(v.text_caption, v.text.x, CAPTION_Y, Area::Text);
        caption(v.viewer_caption, v.viewer.x, CAPTION_Y, Area::Viewer);
        let row_baseline = v.row_y + ROW_HEIGHT * 0.5 + 7.0;
        let taken = caption(
            v.controls_caption,
            v.controls.x,
            row_baseline,
            Area::Controls,
        );
        self.text.draw(canvas);
        self.viewer.draw(canvas);
        self.controls.draw(canvas);
        let button = self.launch_rect();
        let look = Look {
            focus: self.launch_focus.value,
            press: self.launch_press.value,
            ..Look::default()
        };
        paint.button(button, "Loading screen", ButtonKind::Secondary, look);
        // What the focused component last reported, between caption and button.
        let room = button.x - 28.0 - (v.controls.x + taken + 28.0);
        if !self.status.is_empty() && room > 120.0 {
            paint.body(
                &fit_body(&paint, &self.status, 20.0, room),
                button.x - 28.0,
                row_baseline,
                20.0,
                paint.page_text_muted(),
                Align::Right,
            );
        }
    }

    fn draw_modal(&self, canvas: &Canvas<'_>) {
        let art = |canvas: &Canvas<'_>, screen: Rect, _: f32| self.draw_loader_art(canvas, screen);
        self.loader.draw_with(
            canvas,
            if matches!(self.variant, 1 | 2) {
                None
            } else {
                Some(&art)
            },
        );
    }

    fn hints(&self) -> &[Hint] {
        if self.loader.is_open() {
            if self.loader.ready() {
                return &READY_HINTS;
            }
            return &LOADING_HINTS;
        }
        match self.area {
            Area::Text => {
                return &TEXT_HINTS;
            }
            Area::Viewer => {
                if self.viewer.zoomed() {
                    return &ZOOM_HINTS;
                }
                return &VIEWER_HINTS;
            }
            Area::Launch => {
                return &LAUNCH_HINTS;
            }
            Area::Controls => {}
        }
        if self.controls.adjusting() {
            return &VOLUME_HINTS;
        }
        if self.controls.focus() == MediaControl::Scrubber {
            return &SCRUB_HINTS;
        }
        &CONTROLS_HINTS
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_media_page(context: &Context) -> Box<dyn Page> {
    Box::new(MediaPage::new(context))
}
