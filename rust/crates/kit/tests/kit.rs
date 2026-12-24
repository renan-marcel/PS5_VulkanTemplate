// SPDX-License-Identifier: GPL-3.0-or-later
//! The parts that every design uses.
use kit::{
    core::{
        input::{Action, Direction, InputTracker, PadSample},
        settings::Settings,
    },
    gfx::{
        draw_list::{Color, DrawList, Rect, fit_viewport},
        font::{Align, Font},
    },
    ui::theme::themes,
};

const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);

/// Two letters, "A" and "V", closer to each other in the word "AV".
fn file() -> Vec<u8> {
    let mut file = Vec::new();
    let mut words = |words: &[u32]| file.extend(words.iter().flat_map(|w| w.to_le_bytes()));
    let real = f32::to_bits;
    words(&[u32::from_le_bytes(*b"PZPF"), 1, 4 | 4 << 16]);
    words(&[10.0, 2.0, 8.0, -2.0, 1.0].map(real));
    words(&[2, 1]);
    for letter in ['A', 'V'] {
        words(&[letter as u32, 1 | 1 << 16, 2 | 2 << 16]);
        words(&[0.0, -8.0, 6.0].map(real));
    }
    words(&['A' as u32, 'V' as u32, real(-1.0)]);
    file.extend([255; 16]);
    file
}

#[test]
fn fonts_measure_and_place_letters() {
    let font = Font::load(&file()).unwrap();
    assert_eq!(font.measure("A", 10.0, 0.0), 6.0);
    assert_eq!(font.measure("AA", 20.0, 0.0), 24.0);
    assert_eq!(font.measure("AV", 10.0, 0.0), 11.0);
    let list = DrawList::default();
    list.text(&font, 7, "AV", 100.0, 50.0, 10.0, WHITE, Align::Left, 0.0);
    assert_eq!(list.instances().len(), 2);
}

#[test]
fn broken_fonts_are_refused() {
    let good = file();
    for size in 0..good.len() {
        assert!(Font::load(&good[..size]).is_err(), "{size}");
    }
    // One wrong byte may only change numbers.
    for at in 0..good.len() {
        let mut bad = good.clone();
        bad[at] ^= 0xff;
        if let Ok(font) = Font::load(&bad) {
            font.measure("AV", 10.0, 0.0);
            font.wrap("AV AV", 10.0, 8.0);
        }
    }
}

#[test]
fn clips_and_pictures_split_the_list() {
    let list = DrawList::default();
    let place = Rect::new(0.0, 0.0, 10.0, 10.0);
    list.rounded_rect(place, 2.0, WHITE);
    list.circle(5.0, 5.0, 3.0, WHITE);
    assert_eq!(list.recording().runs.len(), 1);
    list.push_clip(Rect::new(0.0, 0.0, 5.0, 5.0));
    list.rounded_rect(place, 2.0, WHITE);
    list.pop_clip();
    list.image(3, place, Rect::new(0.0, 0.0, 1.0, 1.0), WHITE, 0.0);
    list.polygon(&[0.0, 0.0, 9.0, 0.0, 9.0, 9.0, 0.0, 9.0], 4, WHITE);
    let shown = list.recording();
    let runs: Vec<_> = (shown.runs.iter())
        .map(|run| (run.mesh, run.texture, run.count, run.clip.is_some()))
        .collect();
    let expected = [
        (false, 0, 2, false),
        (false, 0, 1, true),
        (false, 3, 1, false),
        (true, 0, 6, false),
    ];
    assert_eq!(runs, expected);
    drop(shown);
    list.clear();
    assert!(list.empty());
}

#[test]
fn the_canvas_keeps_its_shape() {
    let wide = fit_viewport(3840, 1080, 1920.0, 1080.0);
    assert_eq!(
        (wide.scale, wide.offset_x, wide.offset_y),
        (1.0, 960.0, 0.0)
    );
}

#[test]
fn held_directions_repeat_and_buttons_do_not() {
    let mut tracker = InputTracker::default();
    let (cross, down) = (0x4000, 0x40);
    let pad = |buttons, now| PadSample {
        buttons,
        left_x: 128,
        left_y: 128,
        right_x: 128,
        right_y: 128,
        connected: true,
        timestamp_us: now,
        ..PadSample::default()
    };
    tracker.update(&[pad(0, 0)], 0);
    let (mut confirms, mut moves) = (0, 0);
    for frame in 1..=60 {
        let now = frame * 16_667;
        let input = tracker.update(&[pad(cross | down, now)], now);
        confirms += u32::from(input.is_pressed(Action::Confirm));
        moves += u32::from(input.nav == Direction::Down);
        assert!(input.is_held(Action::Confirm));
    }
    assert_eq!(confirms, 1);
    assert!(moves > 3, "{moves}");
}

#[test]
fn the_buttons_can_change_places() {
    let circle = PadSample {
        buttons: 0x2000,
        ..PadSample::default()
    };
    let normal = InputTracker::map_buttons(circle, false);
    let swapped = InputTracker::map_buttons(circle, true);
    assert_ne!(normal, swapped);
    assert!(!Settings::default().swap_confirm);
}

#[test]
fn themes_have_different_names() {
    let mut names: Vec<_> = themes().iter().map(|theme| theme.id).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), themes().len());
    assert!(names.contains(&"tiles"));
}
