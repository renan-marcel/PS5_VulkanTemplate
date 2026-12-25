// SPDX-License-Identifier: GPL-3.0-or-later
//! The interface kit over a 3D scene: what a game shows while it runs, and its
//! pause menu.
use super::{Entry, Group, starter::Scene};
use crate::{
    Context, Platform, Result, Sample,
    draw::Target,
    input::Input,
    ui::{self, GLASS, Kit, Layer, Leave},
};
use alloc::{boxed::Box, string::String};
use kit::{
    audio::cues::{Cue, SoundSet},
    core::input::Action,
    gfx::draw_list::{Color, DrawList, FULL_UV, Rect, VIRTUAL_HEIGHT, VIRTUAL_WIDTH},
    ui::{
        components::{
            component::{Canvas, Event, default_theme},
            hud::{HealthBar, HudBacking, ObjectiveTracker},
            list::ListItem,
            overlay::StatusKind,
            pause_menu::PauseMenu,
            toast::ToastStack,
        },
        feedback::Feedback,
    },
};
use ps5_vulkan::{Recording, vk};

pub const ENTRY: Entry = Entry {
    name: "uioverlay",
    group: Group::Graphics,
    title: "UI over a game",
    about: "The interface kit over a 3D scene, which its plates blur",
    needs: |_| true,
    whole_pad: true,
    // The first step of the original is as long as three.
    frames: 302,
    controls: "left stick turns, right stick zooms, Options pauses, holding Options for a second \
               comes back to this menu",
    create,
};

/// The kit's lists read the scene from an image of this format.
const SCENE: vk::Format = vk::Format::R8G8B8A8_UNORM;
const BACKGROUND: [f32; 4] = [0.05, 0.06, 0.09, 1.0];
const SCREEN: Rect = Rect::new(0.0, 0.0, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);

/// The rows of the pause menu.
const RESUME: i32 = 0;
const SPIN: i32 = 1;
const HIT: i32 = 2;
const OBJECTIVE: i32 = 3;
const HEAL: i32 = 4;
const ROWS: [&str; 5] = [
    "Resume",
    "Spin the lantern",
    "Take a hit",
    "Complete an objective",
    "Heal",
];

struct Overlay {
    kit: Kit,
    scene: Scene,
    target: Target,
    /// The scene, what is over it, the pause menu and the plate for leaving.
    lists: [DrawList; 4],
    health: HealthBar,
    objectives: ObjectiveTracker,
    toasts: ToastStack,
    pause: PauseMenu,
    feedback: Feedback,
    leave: Leave,
    /// The objective that can be completed.
    lantern: Option<i32>,
    spin: bool,
    clock: f32,
    /// Play the events of the original's test run.
    scripted: bool,
}

fn create(context: &Context<'_>) -> Result<Box<dyn Sample>> {
    let mut kit = Kit::new(context)?;
    let scene = Scene::new(context, SCENE)?;
    let depth = Some(context.depth);
    let target = Target::sized(context.device, context.extent, &[SCENE], depth)?;
    let picture = kit.paint.show(&target.colors[0])?;
    let lists: [DrawList; 4] = Default::default();
    lists[0].image(picture, SCREEN, FULL_UV, Color::rgb(0xff_ffff, 1.0), 0.0);

    let theme = *default_theme();
    let mut health = HealthBar::default();
    health.style.base.base.theme = theme;
    health.title = "Warden".into();
    health.set_max(100.0);
    health.set_value(100.0, true);
    health.set_bounds(Rect::new(64.0, 968.0, 440.0, 56.0));

    let mut objectives = ObjectiveTracker::default();
    objectives.style.base.base.theme = theme;
    objectives.style.base.backing = HudBacking::Plate;
    objectives.title = "Objective".into();
    objectives.set_bounds(Rect::new(1440.0, 64.0, 416.0, 190.0));
    let lantern = objectives.add("Find the lantern".into(), String::new(), None);
    objectives.add("Light the hollow".into(), "120 m".into(), None);
    objectives.add("Reach the old bridge".into(), "340 m".into(), None);

    let mut toasts = ToastStack::default();
    toasts.style.base.theme = theme;
    toasts.set_bounds(Rect::new(64.0, 64.0, 480.0, 300.0));

    let mut pause = PauseMenu::default();
    pause.style.base.theme = theme;
    pause.title = "The lantern".into();
    pause.subtitle = "A 3D scene under the kit's HUD".into();
    let rows = ROWS.map(|title| ListItem {
        title: title.into(),
        ..ListItem::default()
    });
    pause.set_items(rows.into());
    pause.item(SPIN).value = "On".into();
    pause.set_bounds(SCREEN);

    Ok(Box::new(Overlay {
        kit,
        scene,
        target,
        lists,
        health,
        objectives,
        toasts,
        pause,
        feedback: Feedback::default(),
        leave: Leave::default(),
        lantern: Some(lantern),
        spin: true,
        clock: 0.0,
        scripted: context.reference,
    }))
}

impl Overlay {
    fn take_hit(&mut self) {
        let health = (self.health.value() - 28.0).max(0.0);
        self.health.set_value(health, false);
        self.feedback.play(Cue::Error, 1.0, 0.0, 1.0);
        self.feedback.rumble(0.7, 0.12);
    }

    fn complete_objective(&mut self) {
        let Some(lantern) = self.lantern.take() else {
            return;
        };
        self.objectives.complete(lantern, Some(&mut self.feedback));
        let (title, body) = ("Objective complete".into(), "Find the lantern".into());
        self.toasts.push(StatusKind::Success, title, body, 3.0);
    }

    fn choose(&mut self, row: i32) {
        match row {
            RESUME => self.pause.close(&mut self.feedback),
            SPIN => {
                self.spin = !self.spin;
                let words = if self.spin { "On" } else { "Off" };
                self.pause.item(SPIN).value = words.into();
            }
            HIT => self.take_hit(),
            OBJECTIVE => self.complete_objective(),
            HEAL => {
                self.health.set_value(self.health.max(), false);
                self.feedback.play(Cue::Complete, 1.0, 0.0, 1.0);
            }
            _ => {}
        }
    }

    /// The events of the original's test run, at the same times.
    fn play(&mut self, before: f32) {
        let now = |time| before < time && self.clock >= time;
        let (hit, objective, open, close) = (now(1.0), now(1.5), now(2.0), now(4.0));
        if hit {
            self.take_hit();
        }
        if objective {
            self.complete_objective();
        }
        if open {
            self.pause.open(&mut self.feedback);
        }
        if close {
            self.pause.close(&mut self.feedback);
        }
    }
}

impl Sample for Overlay {
    fn step(&mut self, pad: &Input, seconds: f32) {
        self.leave.step(pad, seconds);
        let (input, seconds) = self.kit.step(pad, seconds);
        self.feedback.clear();
        let before = self.clock;
        self.clock += seconds;
        if self.scripted {
            self.play(before);
        }
        if self.pause.is_open() {
            if self.pause.handle(&input, &mut self.feedback) == Event::Activated {
                self.choose(self.pause.focus());
            }
        } else {
            if input.is_pressed(Action::Menu) {
                self.pause.open(&mut self.feedback);
            }
            self.leave.done |= input.is_pressed(Action::Back);
            self.scene.camera.step(pad, seconds);
            if self.spin {
                self.scene.model_angle += 0.4 * seconds;
            }
        }
        self.health.update(seconds);
        self.objectives.update(seconds);
        self.toasts.update(seconds, &mut self.feedback);
        self.pause.update(seconds);
    }

    fn act(&mut self, platform: &dyn Platform) {
        let design = (SoundSet::Glass, None);
        let leaving = self.leave.done;
        self.kit.act(platform, &self.feedback, design, leaving);
    }

    fn left(&self) -> bool {
        self.leave.done
    }

    unsafe fn prepare(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        // The lists read the scene after its pass.
        unsafe {
            self.target.begin_over(frame, BACKGROUND);
            self.scene.draw(frame, slot, false)?;
            self.target.end(frame);
        }
        let fonts = &self.kit.context.fonts;
        let [scene, hud, menu, plate] = &self.lists;
        for list in [hud, menu, plate] {
            list.clear();
        }
        let canvas = |list| Canvas {
            list,
            fonts,
            glass: GLASS,
            time: self.clock,
        };
        let over = canvas(hud);
        self.health.draw(&over);
        self.objectives.draw(&over);
        self.toasts.draw(&over);
        self.pause.draw(&canvas(menu));
        self.leave.draw(plate, fonts, ui::theme());
        let layers = [
            Layer::List(scene),
            Layer::Glass,
            Layer::List(hud),
            Layer::List(menu),
            Layer::List(plate),
        ];
        unsafe { self.kit.paint.prepare(frame, slot, &layers) }
    }

    unsafe fn draw(&mut self, frame: &mut Recording, slot: usize) -> Result<()> {
        unsafe { self.kit.paint.draw(frame, slot) };
        Ok(())
    }
}
