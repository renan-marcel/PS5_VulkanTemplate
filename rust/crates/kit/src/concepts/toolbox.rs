// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Design "Toolbox": the kit on one screen.
//!
//! Not a product UI but a living style guide: every shape the renderer draws,
//! the four fonts, the easing curves and springs in motion, the controller
//! glyphs lighting up with real input, and a sound board that plays every cue
//! of both sound sets. Start here to see what the other designs are made of.

use crate::app::concept::{Concept, ConceptInfo, Context, Frame, TourStep};
use crate::audio::cues::{CUE_COUNT, Cue, CueEvent, SoundSet, cue_name};
use crate::core::input::{Action, Direction, InputFrame, action_bit};
use crate::core::tween::{
    Bounce, Spring, back_out, clamp01, cubic_out, elastic_out, quint_out, stagger,
};
use crate::gfx::backdrop_spec::BackdropMode;
use crate::gfx::draw_list::{CANVAS_UV, Color, DrawList, Rect, mix};
use crate::gfx::font::Align;
use crate::math::Math;
use crate::ui::feedback::Feedback;
use crate::ui::fonts::text;
use crate::ui::glyphs::{
    Button, GlyphStyle, Hint, HintLayout, button_width, draw_button, draw_hints,
};
use crate::ui::motion::{Pulse, SpringRect, pan_for_x, shake};
use alloc::boxed::Box;
use core::f32::consts::TAU;

const INK: Color = Color::rgb(0xeef1ff, 1.0);
const MUTED: Color = Color::rgb(0x8f97c2, 1.0);
const PANEL: Color = Color::rgb(0x161a33, 0.78);
const ACCENT: Color = Color::rgb(0x7cf0c8, 1.0);
const WARM: Color = Color::rgb(0xffc56b, 1.0);
const COLUMNS: i32 = 6;
const CHIP_W: f32 = 128.0;
const CHIP_H: f32 = 48.0;
const CHIP_GAP: f32 = 8.0;
const BOARD_X: f32 = 1008.0;
const BOARD_Y: f32 = 452.0;
static TECHNIQUES: [&str; 5] = [
    "Every DrawList shape: rounded and rotated rectangles, gradients, arcs, stars, shadows, glows",
    "Four baked distance-field fonts, sharp at any size, with letter tracking",
    "Easing curves and the two spring types, plotted and running",
    "Controller glyphs drawn from shapes, lit by the buttons you hold",
    "A sound board: every cue of both sound sets, panned by where it sits",
];
static TOUR: [TourStep; 7] = [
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
        wait: 0.2,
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
        wait: 0.5,
        press: action_bit(Action::West),
        nav: Direction::None,
        capture: "board",
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.6,
        press: action_bit(Action::Confirm),
        ..TourStep::DEFAULT
    },
    TourStep {
        wait: 0.4,
        press: 0,
        nav: Direction::None,
        capture: "glass-set",
        ..TourStep::DEFAULT
    },
];
fn chip_rect(index: i32) -> Rect {
    let column = index % COLUMNS;
    let row = index / COLUMNS;
    Rect::new(
        BOARD_X + column as f32 * (CHIP_W + CHIP_GAP),
        BOARD_Y + row as f32 * (CHIP_H + CHIP_GAP),
        CHIP_W,
        CHIP_H,
    )
}

#[derive(Clone, Copy)]
struct Curve {
    name: &'static str,
    ease: fn(f32) -> f32,
}

static CURVES: [Curve; 4] = [
    Curve {
        name: "cubic_out",
        ease: cubic_out,
    },
    Curve {
        name: "quint_out",
        ease: quint_out,
    },
    Curve {
        name: "back_out",
        ease: back_out,
    },
    Curve {
        name: "elastic_out",
        ease: elastic_out,
    },
];
struct Toolbox {
    context: Context,
    /// seconds since the design was entered
    age: f32,
    /// seconds since the app started showing it at all
    clock: f32,
    held: u32,
    stick_x: f32,
    stick_y: f32,
    focus: i32,
    played: i32,
    set: SoundSet,
    ring: SpringRect,
    flash: Pulse,
    edge: Pulse,
    set_blend: Spring,
    spring: Spring,
    bounce: Bounce,
}

impl Toolbox {
    fn new(context: &Context) -> Self {
        let mut this = Self {
            context: context.clone(),
            age: 0.0,
            clock: 0.0,
            held: 0,
            stick_x: 0.0,
            stick_y: 0.0,
            focus: 0,
            played: -1,
            set: SoundSet::Glass,
            ring: SpringRect::default(),
            flash: Pulse::default(),
            edge: Pulse::default(),
            set_blend: Spring::default(),
            spring: Spring::default(),
            bounce: Bounce::default(),
        };
        this.ring.snap(chip_rect(0));
        this.set_blend.snap(1.0);
        this
    }

    fn section(&self, list: &DrawList, label: &str, x: f32, y: f32) {
        text(
            list,
            &self.context.fonts.semibold,
            label,
            x,
            y,
            18.0,
            ACCENT,
            Align::Left,
            3.0,
        );
    }

    fn caption(&self, list: &DrawList, label: &str, cx: f32, y: f32) {
        text(
            list,
            &self.context.fonts.regular,
            label,
            cx,
            y,
            15.0,
            MUTED,
            Align::Center,
            0.0,
        );
    }

    fn draw_shapes(&self, list: &DrawList) {
        self.section(list, "SHAPES", 96.0, 262.0);
        let t = self.clock;
        #[derive(Clone, Copy, Default)]
        struct Cell {
            name: &'static str,
        }

        const TOP: [Cell; 8] = [
            Cell { name: "rounded" },
            Cell { name: "gradient" },
            Cell { name: "gradient_h" },
            Cell { name: "bordered" },
            Cell { name: "rotated" },
            Cell { name: "circle" },
            Cell { name: "ring" },
            Cell { name: "arc" },
        ];
        const BOTTOM: [Cell; 8] = [
            Cell { name: "line" },
            Cell { name: "triangle" },
            Cell { name: "star" },
            Cell { name: "shadow" },
            Cell { name: "glow" },
            Cell { name: "image" },
            Cell { name: "polygon" },
            Cell { name: "clip" },
        ];
        for i in 0_i32..8 {
            let cx = 136.0 + i as f32 * 100.0;
            let cy: f32 = 320.0;
            let r = Rect::new(cx - 32.0, cy - 32.0, 64.0, 64.0);
            match i {
                0 => {
                    list.rounded_rect(r, 16.0, ACCENT);
                }
                1 => {
                    list.gradient_rect(r, 16.0, ACCENT, Color::rgb(0x2b6cff, 1.0));
                }
                2 => {
                    list.gradient_rect_h(r, 16.0, WARM, Color::rgb(0xff5fa2, 1.0));
                }
                3 => {
                    list.bordered_rect(r, 16.0, Color::rgb(0x1d2347, 1.0), 3.0, ACCENT);
                }
                4 => {
                    list.rotated_rect(r.inset(6.0), 12.0, t * 0.8, WARM);
                }
                5 => {
                    list.circle(cx, cy, 32.0, Color::rgb(0xff5fa2, 1.0));
                }
                6 => {
                    list.ring(cx, cy, 32.0, 6.0, ACCENT);
                }
                _ => {
                    list.arc(cx, cy, 32.0, 8.0, 0.0, TAU, Color::rgb(0x2a3060, 1.0), true);
                    list.arc(
                        cx,
                        cy,
                        32.0,
                        8.0,
                        0.0,
                        TAU * (0.5 + 0.5 * (t * 0.9).sin()),
                        ACCENT,
                        true,
                    );
                }
            }
            self.caption(list, TOP[i as usize].name, cx, 384.0);
        }
        for i in 0_i32..8 {
            let cx = 136.0 + i as f32 * 100.0;
            let cy: f32 = 446.0;
            let r = Rect::new(cx - 32.0, cy - 32.0, 64.0, 64.0);
            match i {
                0 => {
                    list.line(cx - 28.0, cy + 24.0, cx + 28.0, cy - 24.0, 8.0, ACCENT);
                }
                1 => {
                    list.triangle(r.inset(4.0), WARM, 0.0, 0.0);
                }
                2 => {
                    list.star(cx, cy, 34.0, WARM, 0.0);
                }
                3 => {
                    list.shadow(
                        Rect::new(r.x, r.y + 8.0, r.w, r.h),
                        16.0,
                        18.0,
                        Color::rgb(0x000000, 0.7),
                    );
                    list.rounded_rect(r, 16.0, Color::rgb(0x2a3060, 1.0));
                }
                4 => {
                    list.glow(
                        r.inset(8.0),
                        16.0,
                        22.0,
                        ACCENT.with_alpha(0.5 + 0.3 * (t * 2.0).sin()),
                    );
                    list.rounded_rect(r.inset(8.0), 12.0, ACCENT);
                }
                5 => {
                    list.image(
                        self.context.catalog.at(1).cover,
                        r,
                        CANVAS_UV,
                        Color::rgb(0xffffff, 1.0),
                        14.0,
                    );
                }
                6 => {
                    let points = [
                        cx - 30.0,
                        cy + 26.0,
                        cx - 12.0,
                        cy - 28.0,
                        cx + 4.0,
                        cy + 4.0,
                        cx + 20.0,
                        cy - 22.0,
                        cx + 32.0,
                        cy + 26.0,
                    ];
                    list.polygon(&points, 5, Color::rgb(0x2b6cff, 1.0));
                }
                _ => {
                    list.push_clip(r);
                    list.circle(
                        cx - 18.0 + 22.0 * t.sin(),
                        cy - 6.0,
                        34.0,
                        Color::rgb(0xff5fa2, 1.0),
                    );
                    list.circle(cx + 20.0, cy + 18.0, 26.0, ACCENT);
                    list.pop_clip();
                    list.bordered_rect(
                        r,
                        0.0,
                        Color::rgb(0x000000, 0.0),
                        1.5,
                        MUTED.with_alpha(0.6),
                    );
                }
            }
            self.caption(list, BOTTOM[i as usize].name, cx, 510.0);
        }
    }

    fn draw_type(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        self.section(list, "TYPE", 96.0, 574.0);
        text(
            list,
            &fonts.display,
            "Montserrat Medium",
            96.0,
            632.0,
            46.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.semibold,
            "Inter SemiBold for titles and buttons",
            96.0,
            678.0,
            30.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "Inter Regular for body text, readable from the sofa",
            96.0,
            718.0,
            24.0,
            INK.with_alpha(0.86),
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.mono,
            "DejaVu Sans Mono 0123456789 16.67 ms",
            96.0,
            754.0,
            21.0,
            WARM.with_alpha(0.95),
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.semibold,
            "TRACKED CAPS FOR SMALL LABELS",
            96.0,
            788.0,
            16.0,
            MUTED,
            Align::Left,
            4.0,
        );
    }

    fn draw_motion(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        self.section(list, "MOTION", 96.0, 842.0);
        let phase = self.clock % 2.2 / 1.6; // 1.6 s run, then a rest
        for i in 0_i32..4 {
            let x = 96.0 + i as f32 * 150.0;
            let r = Rect::new(x, 862.0, 132.0, 84.0);
            list.rounded_rect(r, 12.0, PANEL);
            // The curve, as short segments.
            let mut px = r.x + 12.0;
            let mut py = r.y + r.h - 16.0;
            for s in 1_i32..=24 {
                let u = s as f32 / 24.0;
                let nx = r.x + 12.0 + u * (r.w - 24.0);
                let ny = r.y + r.h - 16.0 - (CURVES[i as usize].ease)(u) * (r.h - 36.0);
                list.line(px, py, nx, ny, 2.0, MUTED);
                px = nx;
                py = ny;
            }
            let u = clamp01(phase);
            list.circle(
                r.x + 12.0 + u * (r.w - 24.0),
                r.y + r.h - 16.0 - (CURVES[i as usize].ease)(u) * (r.h - 36.0),
                6.0,
                ACCENT,
            );
            text(
                list,
                &fonts.regular,
                CURVES[i as usize].name,
                r.cx(),
                r.y + r.h + 22.0,
                15.0,
                MUTED,
                Align::Center,
                0.0,
            );
        }
        // Critically damped spring against the bouncy one, same target.
        let track_x: f32 = 716.0;
        let track_w: f32 = 190.0;
        for i in 0_i32..2 {
            let y = 884.0 + i as f32 * 44.0;
            let value = if i == 0 {
                self.spring.value
            } else {
                self.bounce.value
            };
            list.rounded_rect(
                Rect::new(track_x, y - 3.0, track_w, 6.0),
                3.0,
                Color::rgb(0x2a3060, 1.0),
            );
            list.circle(
                track_x + value * track_w,
                y,
                12.0,
                if i == 0 { ACCENT } else { WARM },
            );
        }
        text(
            list,
            &fonts.regular,
            "Spring / Bounce",
            track_x + track_w * 0.5,
            968.0,
            15.0,
            MUTED,
            Align::Center,
            0.0,
        );
    }

    fn draw_controller(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        self.section(list, "CONTROLLER", BOARD_X, 262.0);
        #[derive(Clone, Copy, Default)]
        struct Key {
            button: Button,
            actions: u32,
        }

        let keys = [
            Key {
                button: Button::Cross,
                actions: action_bit(Action::Confirm),
            },
            Key {
                button: Button::Circle,
                actions: action_bit(Action::Back),
            },
            Key {
                button: Button::Square,
                actions: action_bit(Action::West),
            },
            Key {
                button: Button::Triangle,
                actions: action_bit(Action::North),
            },
            Key {
                button: Button::L1,
                actions: 0,
            },
            Key {
                button: Button::R1,
                actions: 0,
            },
            Key {
                button: Button::L2,
                actions: action_bit(Action::JumpPrev),
            },
            Key {
                button: Button::R2,
                actions: action_bit(Action::JumpNext),
            },
            Key {
                button: Button::Options,
                actions: action_bit(Action::Menu),
            },
            Key {
                button: Button::Dpad,
                actions: action_bit(Action::Up)
                    | action_bit(Action::Down)
                    | action_bit(Action::Left)
                    | action_bit(Action::Right),
            },
            Key {
                button: Button::LeftStick,
                actions: action_bit(Action::L3),
            },
            Key {
                button: Button::RightStick,
                actions: action_bit(Action::R3),
            },
            Key {
                button: Button::Touchpad,
                actions: 0,
            },
        ];
        let style = GlyphStyle::dark();
        let mut x = BOARD_X;
        for &key in &keys {
            let w = button_width(key.button, 44.0);
            let mut dx: f32 = 0.0;
            let mut dy: f32 = 0.0;
            if key.button == Button::LeftStick {
                dx = self.stick_x * 8.0; // the glyph leans with the real stick
                dy = self.stick_y * 8.0;
            }
            if self.held & key.actions != 0 {
                list.glow(
                    Rect::new(x + dx - 4.0, 316.0 + dy - 26.0, w + 8.0, 52.0),
                    26.0,
                    16.0,
                    ACCENT.with_alpha(0.8),
                );
            }
            draw_button(list, fonts, &style, key.button, x + dx, 316.0 + dy, 44.0);
            x += w + 12.0;
        }
        text(
            list,
            &fonts.regular,
            "Hold a button: its glyph lights up.",
            BOARD_X,
            378.0,
            20.0,
            MUTED,
            Align::Left,
            0.0,
        );
    }

    fn draw_board(&self, list: &DrawList) {
        let fonts = &self.context.fonts;
        self.section(list, "SOUND BOARD", BOARD_X, 428.0);
        // The set switch: a pill whose thumb springs between the two names.
        let toggle = Rect::new(1560.0, 404.0, 264.0, 34.0);
        list.rounded_rect(toggle, 17.0, PANEL);
        list.rounded_rect(
            Rect::new(
                toggle.x + 3.0 + self.set_blend.value * 130.0,
                toggle.y + 3.0,
                128.0,
                28.0,
            ),
            14.0,
            mix(WARM, ACCENT, self.set_blend.value),
        );
        text(
            list,
            &fonts.semibold,
            "paper",
            toggle.x + 67.0,
            toggle.y + 24.0,
            18.0,
            mix(Color::rgb(0x10122a, 1.0), MUTED, self.set_blend.value),
            Align::Center,
            0.0,
        );
        text(
            list,
            &fonts.semibold,
            "glass",
            toggle.x + 197.0,
            toggle.y + 24.0,
            18.0,
            mix(MUTED, Color::rgb(0x10122a, 1.0), self.set_blend.value),
            Align::Center,
            0.0,
        );
        let nudge = shake(self.edge.value, self.clock, 6.0, 11.0);
        for i in 0..CUE_COUNT as i32 {
            let r = chip_rect(i);
            let appear = stagger(self.age, i, 0.012, 0.3);
            list.push_opacity(appear);
            list.rounded_rect(
                Rect::new(r.x, r.y + 10.0 * (1.0 - appear), r.w, r.h),
                12.0,
                PANEL,
            );
            if i == self.played && self.flash.value > 0.0 {
                list.rounded_rect(r, 12.0, ACCENT.with_alpha(0.55 * self.flash.value));
            }
            text(
                list,
                &fonts.regular,
                &fonts
                    .regular
                    .font
                    .fit(cue_name(Cue::ALL[i as usize]), 18.0, r.w - 16.0, 0.0),
                r.cx(),
                r.y + 31.0 + 10.0 * (1.0 - appear),
                18.0,
                if i == self.focus {
                    INK
                } else {
                    INK.with_alpha(0.72)
                },
                Align::Center,
                0.0,
            );
            list.pop_opacity();
        }
        let mut ring = self.ring.value();
        ring.x += nudge;
        list.glow(ring, 12.0, 14.0, ACCENT.with_alpha(0.35));
        list.bordered_rect(
            ring.inset(-3.0),
            14.0,
            Color::rgb(0x000000, 0.0),
            3.0,
            ACCENT,
        );
    }
}

impl Concept for Toolbox {
    fn info(&self) -> &ConceptInfo {
        const INFO: ConceptInfo = ConceptInfo {
            id: "toolbox",
            name: "Toolbox",
            tagline: "The kit on one screen: shapes, type, motion, glyphs and every sound",
            source: "src/concepts/toolbox.rs",
            sounds: SoundSet::Glass,
            accent: ACCENT,
            techniques: &TECHNIQUES,
        };
        &INFO
    }

    fn enter(&mut self) {
        self.age = 0.0;
    }

    fn update(&mut self, input: &InputFrame, dt: f32, feedback: &mut Feedback) {
        self.age += dt;
        self.clock += dt;
        self.held = input.held;
        self.stick_x = input.stick_x;
        self.stick_y = input.stick_y;
        let count = CUE_COUNT as i32;
        let mut next = self.focus;
        match input.nav {
            Direction::Left => {
                next = if self.focus % COLUMNS > 0 {
                    self.focus - 1
                } else {
                    self.focus
                };
            }
            Direction::Right => {
                next = if self.focus % COLUMNS < COLUMNS - 1 && self.focus + 1 < count {
                    self.focus + 1
                } else {
                    self.focus
                };
            }
            Direction::Up => {
                next = if self.focus >= COLUMNS {
                    self.focus - COLUMNS
                } else {
                    self.focus
                };
            }
            Direction::Down => {
                next = if self.focus + COLUMNS < count {
                    self.focus + COLUMNS
                } else {
                    self.focus
                };
            }
            Direction::None => {}
        }
        if next != self.focus {
            self.focus = next;
            feedback.play(Cue::Focus, 1.0, pan_for_x(chip_rect(self.focus).cx()), 1.0);
        } else if input.nav != Direction::None && !input.nav_repeat {
            // The edge of the grid answers too: a soft refusal and a nudge.
            feedback.play(Cue::Error, 1.0, 0.0, 0.5);
            self.edge.trigger(1.0);
        }
        if input.is_pressed(Action::Confirm) {
            let event = CueEvent {
                cue: Cue::ALL[self.focus as usize],
                pan: pan_for_x(chip_rect(self.focus).cx()),
                set: self.set,
                pitch: 1.0,
                gain: 1.0,
            };
            feedback.cues.push(event);
            self.played = self.focus;
            self.flash.trigger(1.0);
        }
        if input.is_pressed(Action::West) {
            self.set = if self.set == SoundSet::Paper {
                SoundSet::Glass
            } else {
                SoundSet::Paper
            };
            let event = CueEvent {
                cue: Cue::Toggle,
                set: self.set,
                pitch: 1.0,
                pan: 0.0,
                gain: 1.0,
            };
            feedback.cues.push(event);
        }
        self.ring.target(chip_rect(self.focus));
        self.ring.update(dt, 22.0);
        self.flash.update(dt, 5.0);
        self.edge.update(dt, 10.0);
        self.set_blend.target = if self.set == SoundSet::Glass {
            1.0
        } else {
            0.0
        };
        self.set_blend.update(dt, 14.0);
        // The spring demo: its target hops every 1.4 seconds.
        let right = self.clock % 2.8 > 1.4;
        self.spring.target = if right { 1.0 } else { 0.0 };
        self.bounce.target = self.spring.target;
        self.spring.update(dt, 10.0);
        self.bounce.update(dt, 14.0, 0.35);
    }

    fn draw(&self, frame: &mut Frame) {
        frame.backdrop.mode = BackdropMode::Gradient;
        frame.backdrop.colors[0] = Color::rgb(0x0b0e20, 1.0);
        frame.backdrop.colors[1] = Color::rgb(0x161032, 1.0);
        frame.backdrop.colors[2] = Color::rgb(0x2a3a8c, 1.0);
        frame.backdrop.params[0] = 0.2;
        frame.backdrop.params[1] = 0.1;
        frame.backdrop.params[2] = 0.55;
        frame.backdrop.time = self.clock;
        let list = &frame.scene;
        let fonts = &self.context.fonts;
        let intro = cubic_out(self.age / 0.5);
        list.push_opacity(intro);
        text(
            list,
            &fonts.display,
            "Toolbox",
            96.0,
            150.0,
            60.0,
            INK,
            Align::Left,
            0.0,
        );
        text(
            list,
            &fonts.regular,
            "Everything the other designs are built from.",
            98.0,
            192.0,
            24.0,
            MUTED,
            Align::Left,
            0.0,
        );
        self.draw_shapes(list);
        self.draw_type(list);
        self.draw_motion(list);
        self.draw_controller(list);
        self.draw_board(list);
        let hints = [
            Hint {
                button: Button::Dpad,
                label: "Choose a sound",
                ..Hint::default()
            },
            Hint {
                button: Button::Cross,
                label: "Play",
                ..Hint::default()
            },
            Hint {
                button: Button::Square,
                label: "Sound set",
                ..Hint::default()
            },
            Hint {
                button: Button::Touchpad,
                label: "About this design",
                ..Hint::default()
            },
        ];
        draw_hints(
            list,
            fonts,
            &GlyphStyle::dark(),
            &hints,
            4,
            1824.0,
            true,
            HintLayout::default(),
        );
        list.pop_opacity();
    }

    fn tour(&self) -> &[TourStep] {
        &TOUR
    }
}

pub fn make_toolbox(context: &Context) -> Box<dyn Concept> {
    Box::new(Toolbox::new(context))
}
