// SPDX-License-Identifier: GPL-3.0-or-later
//! Components at the edges of what they can show.
use kit::{
    core::input::{Action, Direction, InputFrame, action_bit},
    gfx::{
        draw_list::{DrawList, Rect},
        font::Font,
    },
    ui::{
        components::{
            component::{Canvas, Event, default_theme},
            hud::AmmoCounter,
            list::ListItem,
            overlay::{StatusKind, wrap_body},
            pause_menu::PauseMenu,
            toast::ToastStack,
        },
        feedback::Feedback,
        fonts::{FontRef, Fonts},
        widgets::Painter,
    },
};
use std::rc::Rc;

const STEP: f32 = 1.0 / 60.0;

/// Fonts whose letters are as wide as the text is high.
fn fonts() -> Fonts {
    let letters: std::collections::BTreeSet<char> = "açãoé .netw".chars().collect();
    let mut file = Vec::new();
    let mut words = |words: &[u32]| file.extend(words.iter().flat_map(|w| w.to_le_bytes()));
    let real = f32::to_bits;
    words(&[u32::from_le_bytes(*b"PZPF"), 1, 1 | 1 << 16]);
    words(&[1.0, 1.0, 1.0, 0.0, 0.0].map(real));
    words(&[letters.len() as u32, 0]);
    for letter in letters {
        words(&[letter as u32, 0, 1 | 1 << 16]);
        words(&[0.0, -1.0, 1.0].map(real));
    }
    file.push(255);
    let font = Rc::new(Font::load(&file).unwrap());
    let face = || FontRef {
        font: font.clone(),
        texture: 1,
    };
    Fonts {
        regular: face(),
        semibold: face(),
        display: face(),
        mono: face(),
        pixel: face(),
        hand: face(),
    }
}

#[test]
fn long_texts_are_cut_between_characters() {
    let (list, fonts) = (DrawList::default(), fonts());
    let paint = Painter::new(&list, &fonts, default_theme(), 0);
    let wrap = |text, lines| wrap_body(&paint, text, 1.0, 8.5, lines);
    assert_eq!(wrap("ação é ação é ação", 2), ["ação é", "ação..."]);
    assert_eq!(wrap("açãoéoéoéoéoé", 1), ["açãoé..."]);
    assert_eq!(wrap("one\ntwo", 3), ["one", "two"]);
}

#[test]
fn an_empty_magazine_can_be_drawn() {
    let (list, fonts) = (DrawList::default(), fonts());
    let mut ammo = AmmoCounter::default();
    ammo.set_capacity(30);
    for rounds in [0, 7, 30] {
        ammo.set_ammo(rounds, 0);
        ammo.update(STEP);
        ammo.draw(&Canvas {
            list: &list,
            fonts: &fonts,
            glass: 0,
            time: 0.0,
        });
    }
}

#[test]
fn toasts_wait_for_a_place() {
    let (mut toasts, mut feedback) = (ToastStack::default(), Feedback::default());
    toasts.style.max_visible = 1;
    for title in ["first", "second"] {
        toasts.push(StatusKind::Info, title.into(), String::new(), 0.5);
    }
    toasts.update(STEP, &mut feedback);
    assert_eq!((toasts.visible_count(), toasts.queued_count()), (1, 1));
    for _ in 0..240 {
        toasts.update(STEP, &mut feedback);
    }
    assert!(toasts.empty());
}

#[test]
fn the_pause_menu_chooses_a_row() {
    let (mut pause, mut feedback) = (PauseMenu::default(), Feedback::default());
    pause.set_bounds(Rect::new(0.0, 0.0, 1920.0, 1080.0));
    pause.set_items(vec![ListItem::default(); 3]);
    pause.open(&mut feedback);
    let press = |nav, actions| InputFrame {
        nav,
        pressed: actions,
        held: actions,
        ..InputFrame::default()
    };
    pause.handle(&press(Direction::Down, 0), &mut feedback);
    let confirm = press(Direction::None, action_bit(Action::Confirm));
    assert_eq!(pause.handle(&confirm, &mut feedback), Event::Activated);
    assert_eq!(pause.focus(), 1);
    pause.handle(
        &press(Direction::None, action_bit(Action::Back)),
        &mut feedback,
    );
    assert!(!pause.is_open());
}
