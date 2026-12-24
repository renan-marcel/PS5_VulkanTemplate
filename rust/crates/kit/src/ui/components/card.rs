// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! Component: Card, one piece of content as artwork and a few words.
//!
//! A card is the unit the collection components (GridView, Carousel) repeat:
//! artwork, a title, a subtitle and up to three marks on the art (a badge, a
//! progress bar, a "selected" check). It has no state of its own: the owner
//! says how focused and how pressed it is and the card draws that, so one card
//! can be drawn alone, forty times in a grid, or by your own layout.

use crate::core::input::Direction;
use crate::core::tween::{back_out, clamp01};
use crate::gfx::draw_list::{Color, FULL_UV, Rect, mix};
use crate::gfx::font::Align;
use crate::ui::components::component::{Canvas, ComponentStyle, fit_body, fit_label};
use crate::ui::motion::breathe;
use crate::ui::theme::{Corner, SurfaceStyle, Theme};
use crate::ui::widgets::Painter;
use alloc::rc::Rc;
use alloc::string::String;

/// What one card shows. Everything but the title is optional.
#[derive(Clone)]
pub struct CardItem {
    pub title: String,
    pub subtitle: String,
    /// a short pill in a corner of the art ("NEW", "4K")
    pub badge: String,
    /// the artwork; 0 draws the placeholder gradient
    pub texture: u32,
    /// gfx::kCanvasUv for textures you rendered into
    pub uv: Rect,
    /// width / height of the picture inside `uv`
    pub image_aspect: f32,
    /// placeholder gradient; alpha 0 uses the theme's well colour
    pub top: Color,
    /// ... its lower end; alpha 0 repeats `top`
    pub bottom: Color,
    /// the colour of its glow; alpha 0 uses the theme's focus
    pub accent: Color,
    /// 0..1 draws a bar along the bottom of the art
    pub progress: f32,
    /// draws the check
    pub selected: bool,
    /// dimmed; containers refuse confirm on it
    pub disabled: bool,
    /// yours
    pub tag: i32,
}

impl Default for CardItem {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            badge: String::new(),
            texture: 0,
            uv: FULL_UV,
            image_aspect: 1.0,
            top: Color::new(0.0, 0.0, 0.0, 0.0),
            bottom: Color::new(0.0, 0.0, 0.0, 0.0),
            accent: Color::new(0.0, 0.0, 0.0, 0.0),
            progress: -1.0,
            selected: false,
            disabled: false,
            tag: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardText {
    /// title and subtitle under the art
    #[default]
    Below,
    /// on the art's lower edge, on a scrim
    Over,
    /// artwork only
    None,
}

impl CardText {
    /// Every value, in order.
    pub const ALL: [Self; 3] = [Self::Below, Self::Over, Self::None];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardCorner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl CardCorner {
    /// Every value, in order.
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];
}

/// The knobs of a card. GridStyle and CarouselStyle carry one as `card`.
#[derive(Clone, Copy)]
pub struct CardLook {
    /// width / height of the art; 0 fills what the text leaves
    pub art_aspect: f32,
    /// corners of the art; negative: the theme's card radius
    pub radius: f32,
    /// a themed surface behind art and text
    pub plate: bool,
    /// between that surface and the art
    pub plate_padding: f32,
    pub text: CardText,
    pub align: Align,
    pub title_size: f32,
    /// 0 leaves the subtitle out (and its room)
    pub subtitle_size: f32,
    /// between the art and the title (CardText::below)
    pub text_gap: f32,
    /// from the art's edges to the text (CardText::over)
    pub text_inset: f32,
    /// What CardText::over darkens the art with; the text takes whichever of
    /// black and white reads on it.
    pub scrim: Color,
    /// the card sits on a themed panel, not on the page
    pub on_panel: bool,
    pub badge_size: f32,
    pub badge_corner: CardCorner,
    pub progress_height: f32,
    pub check_size: f32,
    /// size at full focus; 1 keeps it still
    pub focus_scale: f32,
    /// pixels it rises at full focus
    pub lift: f32,
    /// how far a press pushes it back in
    pub press_scale: f32,
    /// a soft shadow grows under it (soft, flat and glass themes)
    pub shadow: bool,
    /// the theme's focus indicator around it
    pub ring: bool,
    /// light in the item's accent colour around it
    pub glow: bool,
    /// alpha 0: the item's accent, else the theme's focus
    pub glow_color: Color,
    /// 0..1: how far cards without the focus fade
    pub dim: f32,
}

impl CardLook {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        art_aspect: 1.0,
        radius: -1.0,
        plate: false,
        plate_padding: 10.0,
        text: CardText::Below,
        align: Align::Left,
        title_size: 24.0,
        subtitle_size: 20.0,
        text_gap: 12.0,
        text_inset: 14.0,
        scrim: Color::rgb(0x000000, 0.78),
        on_panel: false,
        badge_size: 16.0,
        badge_corner: CardCorner::TopLeft,
        progress_height: 6.0,
        check_size: 30.0,
        focus_scale: 1.06,
        lift: 6.0,
        press_scale: 0.04,
        shadow: true,
        ring: true,
        glow: false,
        glow_color: Color::new(0.0, 0.0, 0.0, 0.0),
        dim: 0.0,
    };
}

impl Default for CardLook {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The animated state of one card, eased by its owner.
#[derive(Clone, Copy)]
pub struct CardState {
    /// 0..1
    pub focus: f32,
    /// 0..1
    pub press: f32,
    /// 0..1 for an animated check; negative reads item.selected
    pub selected: f32,
    /// 0..1: how much of focus_scale applies; negative: same as focus
    pub emphasis: f32,
    /// opacity of the title and subtitle: a shelf fades the words of
    pub text: f32,
    /// an item its edge cuts, since half a word is worse than none
    /// draw the ring and the glow; false when the owner draws one
    pub marks: bool,
}

impl CardState {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        focus: 0.0,
        press: 0.0,
        selected: -1.0,
        emphasis: -1.0,
        text: 1.0,
        marks: true,
    };
}

impl Default for CardState {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The room the text takes under the art (0 unless CardText::below).
pub fn card_text_height(look: &CardLook) -> f32 {
    if look.text != CardText::Below {
        return 0.0;
    }
    let subtitle = if look.subtitle_size > 0.0 {
        look.subtitle_size * 1.3
    } else {
        0.0
    };
    look.text_gap + look.title_size * 1.1 + subtitle + 2.0
}

/// How tall a card of this width is. Needs art_aspect > 0.
pub fn card_height(look: &CardLook, width: f32) -> f32 {
    let pad = if look.plate { look.plate_padding } else { 0.0 };
    let aspect = if look.art_aspect > 0.0 {
        look.art_aspect
    } else {
        1.0
    };
    (width - 2.0 * pad) / aspect + card_text_height(look) + 2.0 * pad
}

/// Where the artwork sits inside a card.
pub fn card_art(look: &CardLook, card: Rect) -> Rect {
    let in_ = if look.plate {
        card.inset(look.plate_padding)
    } else {
        card
    };
    let room = (in_.h - card_text_height(look)).max(0.0);
    let height = if look.art_aspect > 0.0 {
        (in_.w / look.art_aspect).min(room)
    } else {
        room
    };
    Rect::new(in_.x, in_.y, in_.w, height)
}

/// What the focus surrounds: the plate when there is one, the art otherwise.
pub fn card_frame(look: &CardLook, card: Rect) -> Rect {
    if look.plate {
        card
    } else {
        card_art(look, card)
    }
}

/// The corner of that frame in this theme.
pub fn card_radius(style: &ComponentStyle, look: &CardLook, frame: Rect) -> f32 {
    let wanted = if look.radius >= 0.0 {
        look.radius
    } else {
        style.theme.radius_card
    };
    // Very round languages stay round, but a small card never turns into a blob.
    wanted.min(frame.w.min(frame.h) * 0.22)
}

/// The scale and the rise of a card in a state (1 and 0 under reduced motion).
pub fn card_scale(style: &ComponentStyle, look: &CardLook, state: CardState) -> f32 {
    if style.reduced_motion {
        return 1.0;
    }
    let emphasis = if state.emphasis < 0.0 {
        state.focus
    } else {
        state.emphasis
    };
    1.0 + (look.focus_scale - 1.0) * clamp01(emphasis) - look.press_scale * clamp01(state.press)
}

pub fn card_lift(style: &ComponentStyle, look: &CardLook, state: CardState) -> f32 {
    if style.reduced_motion {
        0.0
    } else {
        look.lift * clamp01(state.focus)
    }
}

/// How far the focus indicator reaches past the frame: the room a container
/// keeps around its cells so a ring is never clipped.
pub fn card_ring_reach(theme: &Theme) -> f32 {
    match theme.style {
        SurfaceStyle::Hard => 2.0 * theme.border + 3.0 + theme.shadow_offset,
        SurfaceStyle::Bevel => 12.0,
        SurfaceStyle::Glow => 7.0,
        _ => theme.focus_gap + theme.focus_width,
    }
}

/// A card into `card`, scaled about its centre and lifted as its state says.
pub fn draw_card(
    canvas: &Canvas<'_>,
    style: &ComponentStyle,
    look: &CardLook,
    card: Rect,
    item: &CardItem,
    state: CardState,
    art: &Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32, &CardItem, f32)>>,
) {
    let theme = &style.theme;
    let list = canvas.list;
    let paint = Painter::new(list, canvas.fonts, theme, canvas.glass);
    let focus = clamp01(state.focus);
    let press = clamp01(state.press);
    let checked = if state.selected < 0.0 {
        if item.selected { 1.0 } else { 0.0 }
    } else {
        clamp01(state.selected)
    };
    let opacity = (if item.disabled { 0.42 } else { 1.0 }) * (1.0 - look.dim * (1.0 - focus));
    list.push_opacity(opacity);
    list.push_transform(
        card_scale(style, look, state),
        card.cx(),
        card.cy(),
        0.0,
        -card_lift(style, look, state),
    );
    let frame = card_frame(look, card);
    let radius = card_radius(style, look, frame);
    // ---- under the card: its shadow and its light ----
    if look.shadow && focus > 0.01 && casts_soft_shadow(theme) {
        let dark = Color::new(
            theme.shadow.r,
            theme.shadow.g,
            theme.shadow.b,
            theme.shadow.a.max(0.34) * focus,
        );
        list.shadow(
            Rect::new(
                frame.x + 4.0,
                frame.y + 10.0 + 8.0 * focus,
                frame.w - 8.0,
                frame.h,
            ),
            radius,
            22.0 + 16.0 * focus,
            dark,
        );
    }
    if state.marks {
        draw_card_halo(canvas, style, look, frame, item.accent, focus);
    }
    // ---- the plate and the art ----
    let mut body = card;
    if look.plate {
        body = paint.surface(
            card,
            radius,
            theme.surface,
            theme.outline,
            1.0 - press,
            -1.0,
        );
    }
    let mut picture = card_art(look, body);
    let mut picture_radius = if look.plate {
        (radius - look.plate_padding).max(0.0)
    } else {
        radius
    };
    let well = if item.top.a > 0.0 {
        item.top
    } else {
        theme.surface_high
    };
    if !look.plate {
        // The art is a surface of the theme: it gets the language's shadow,
        // edge and pressed state, and shows through until a picture arrives.
        picture = paint.surface(picture, radius, well, theme.outline, 1.0 - press, -1.0);
    }
    let bed = picture; // the themed shape the picture lies in
    if framed(theme) {
        picture = picture.inset(theme.border);
    }
    picture_radius = image_radius(theme, picture, picture_radius);
    if art.is_some() {
        (art.as_ref().unwrap())(canvas, picture, picture_radius, item, focus);
    } else if item.texture != 0 {
        list.image(
            item.texture,
            picture,
            cover_uv(item.uv, item.image_aspect, picture),
            WHITE,
            picture_radius,
        );
    } else if item.top.a > 0.0 {
        list.gradient_rect(
            picture,
            picture_radius,
            item.top,
            if item.bottom.a > 0.0 {
                item.bottom
            } else {
                item.top
            },
        );
    } else if look.plate {
        paint.well(picture, picture_radius, well);
    }
    // ---- text over the art ----
    let bar = item.progress >= 0.0;
    let bar_room = if bar {
        look.progress_height + 10.0
    } else {
        0.0
    };
    let words = clamp01(state.text);
    if look.text == CardText::Over && !item.title.is_empty() && words > 0.0 {
        list.push_opacity(words);
        let two = look.subtitle_size > 0.0 && !item.subtitle.is_empty();
        let block = look.title_size * 1.15 + (if two { look.subtitle_size * 1.3 } else { 0.0 });
        let height = picture
            .h
            .min(block + look.text_inset + bar_room + look.title_size * 2.2);
        let shade = Rect::new(picture.x, picture.y + picture.h - height, picture.w, height);
        list.gradient_rect(
            shade,
            picture_radius.min(height * 0.5),
            look.scrim.with_alpha(0.0),
            look.scrim,
        );
        let ink = Painter::on(Color::new(look.scrim.r, look.scrim.g, look.scrim.b, 1.0));
        let room = (picture.w - 2.0 * look.text_inset).max(20.0);
        let x = text_x(look.align, picture, look.text_inset);
        let mut baseline = picture.y + picture.h - look.text_inset - bar_room;
        if two {
            paint.body(
                &fit_body(&paint, &item.subtitle, look.subtitle_size, room),
                x,
                baseline - look.subtitle_size * 0.2,
                look.subtitle_size,
                ink.with_alpha(0.78),
                look.align,
            );
            baseline -= look.subtitle_size * 1.3;
        }
        paint.label(
            &fit_label(&paint, &item.title, look.title_size, room),
            x,
            baseline - look.title_size * 0.2,
            look.title_size,
            ink,
            look.align,
        );
        list.pop_opacity();
    }
    // ---- marks on the art ----
    let edge = (picture_radius * 0.45).max(10.0);
    if bar {
        let track = Rect::new(
            picture.x + edge,
            picture.y + picture.h - edge - look.progress_height + 2.0,
            picture.w - 2.0 * edge,
            look.progress_height,
        );
        let round = if theme.corner == Corner::Round && theme.radius >= 2.0 {
            track.h * 0.5
        } else {
            0.0
        };
        // The track takes the colour that reads against the fill, so the bar
        // shows on any picture.
        list.rounded_rect(track, round, Painter::on(theme.accent).with_alpha(0.5));
        let filled = track.w * clamp01(item.progress);
        if filled > 1.0 {
            list.rounded_rect(
                Rect::new(track.x, track.y, filled, track.h),
                round,
                theme.accent,
            );
        }
    }
    if !item.badge.is_empty() {
        let size = look.badge_size;
        let width = paint.label_width(&item.badge, size) + size * 1.4;
        let height = size + 14.0;
        let right = look.badge_corner == CardCorner::TopRight
            || look.badge_corner == CardCorner::BottomRight;
        let low = look.badge_corner == CardCorner::BottomLeft
            || look.badge_corner == CardCorner::BottomRight;
        let pill = Rect::new(
            if right {
                picture.x + picture.w - edge - width
            } else {
                picture.x + edge
            },
            if low {
                picture.y + picture.h - edge - height - bar_room
            } else {
                picture.y + edge
            },
            width,
            height,
        );
        mark(&paint, theme, pill, chip_radius(theme, pill), theme.accent);
        paint.label(
            &item.badge,
            pill.cx(),
            pill.cy() + size * 0.35,
            size,
            Painter::on(theme.accent),
            Align::Center,
        );
    }
    if checked > 0.01 {
        // The check pops: it overshoots its size once and settles.
        let size = look.check_size
            * (if style.reduced_motion {
                1.0
            } else {
                back_out(checked)
            });
        let left = look.badge_corner == CardCorner::TopRight;
        let cx = if left {
            picture.x + edge + look.check_size * 0.5
        } else {
            picture.x + picture.w - edge - look.check_size * 0.5
        };
        let cy = picture.y + edge + look.check_size * 0.5;
        let box_ = Rect::new(cx - size * 0.5, cy - size * 0.5, size, size);
        list.push_opacity(clamp01(checked * 2.0));
        mark(
            &paint,
            theme,
            box_,
            if theme.radius < 2.0 { 0.0 } else { size * 0.5 },
            theme.accent,
        );
        let ink = Painter::on(theme.accent);
        let width = (size * 0.11).max(3.0);
        list.line(
            box_.x + size * 0.27,
            box_.y + size * 0.52,
            box_.x + size * 0.44,
            box_.y + size * 0.68,
            width,
            ink,
        );
        list.line(
            box_.x + size * 0.44,
            box_.y + size * 0.68,
            box_.x + size * 0.74,
            box_.y + size * 0.34,
            width,
            ink,
        );
        list.pop_opacity();
    }
    // The outline again, over the picture that has just covered it.
    if !look.plate && !framed(theme) && theme.border > 0.0 {
        paint.stroke(
            bed,
            radius,
            theme.border,
            if theme.style == SurfaceStyle::Glass {
                theme.light
            } else {
                theme.outline
            },
        );
    }
    // ---- text under the art ----
    if look.text == CardText::Below && !item.title.is_empty() && words > 0.0 {
        list.push_opacity(words);
        let ink = if look.plate || look.on_panel {
            theme.text
        } else {
            paint.page_text()
        };
        let quiet = if look.plate || look.on_panel {
            theme.text_muted
        } else {
            paint.page_text_muted()
        };
        let in_ = if look.plate {
            body.inset(look.plate_padding)
        } else {
            body
        };
        let inset = if look.align == Align::Left && !look.plate {
            2.0
        } else {
            0.0
        };
        let room = (in_.w - 2.0 * inset).max(20.0);
        let x = text_x(look.align, in_, inset);
        let first = bed.y + bed.h + look.text_gap + look.title_size * 0.82;
        paint.label(
            &fit_label(&paint, &item.title, look.title_size, room),
            x,
            first,
            look.title_size,
            ink,
            look.align,
        );
        if look.subtitle_size > 0.0 && !item.subtitle.is_empty() {
            paint.body(
                &fit_body(&paint, &item.subtitle, look.subtitle_size, room),
                x,
                first + look.subtitle_size * 1.3,
                look.subtitle_size,
                mix(quiet, ink, focus * 0.5),
                look.align,
            );
        }
        list.pop_opacity();
    }
    if state.marks {
        draw_card_ring(
            canvas,
            style,
            look,
            if look.plate { body } else { bed },
            focus,
        );
    }
    list.pop_transform();
    list.pop_opacity();
}

/// The two halves of the focus indicator, for owners that draw one for all
/// their cards: the halo goes under the focused card, the ring over it.
/// `frame` is card_frame() after the card's scale and lift.
pub fn draw_card_halo(
    canvas: &Canvas<'_>,
    style: &ComponentStyle,
    look: &CardLook,
    frame: Rect,
    glow: Color,
    mut amount: f32,
) {
    amount = clamp01(amount);
    if amount <= 0.01 {
        return;
    }
    let theme = &style.theme;
    let radius = card_radius(style, look, frame);
    let idle = if style.reduced_motion {
        1.0
    } else {
        0.8 + 0.2 * breathe(canvas.time, 2.4)
    };
    if look.glow {
        let color = if look.glow_color.a > 0.0 {
            look.glow_color
        } else if glow.a > 0.0 {
            glow
        } else {
            theme.focus
        };
        canvas
            .list
            .glow(frame, radius, 34.0, color.with_alpha(0.6 * amount * idle));
    }
    if look.ring && theme.style == SurfaceStyle::Bevel {
        // A dotted rectangle alone is lost beside a picture. Old desktops
        // also put the selection colour behind the chosen icon: so does this.
        canvas
            .list
            .rounded_rect(frame.inset(-6.0), 0.0, theme.primary.with_alpha(amount));
    } else if look.ring && ring_has_light(theme) {
        let lit = theme.style == SurfaceStyle::Glow;
        canvas.list.glow(
            frame,
            radius,
            if lit { 22.0 } else { 14.0 },
            theme
                .focus
                .with_alpha((if lit { 0.55 } else { 0.35 }) * amount),
        );
    }
}

pub fn draw_card_ring(
    canvas: &Canvas<'_>,
    style: &ComponentStyle,
    look: &CardLook,
    frame: Rect,
    mut amount: f32,
) {
    amount = clamp01(amount);
    if !look.ring || amount <= 0.01 {
        return;
    }
    let theme = &style.theme;
    let paint = Painter::new(canvas.list, canvas.fonts, theme, canvas.glass);
    let radius = card_radius(style, look, frame);
    if theme.style == SurfaceStyle::Bevel {
        // The dotted rectangle is drawn inside its target: over a picture
        // it would be lost, so it goes around the card and its selection block.
        paint.focus_ring(frame.inset(-17.0), 0.0, amount);
    } else if ring_has_light(theme) {
        // The stroke of Painter::focus_ring without its (filled) glow.
        let lit = theme.style == SurfaceStyle::Glow;
        let reach = if lit {
            5.0
        } else {
            theme.focus_gap + theme.focus_width
        };
        let width = if lit { 2.0 } else { theme.focus_width };
        paint.stroke(
            frame.inset(-reach),
            if radius > 0.0 { radius + reach } else { 0.0 },
            width,
            theme.focus.with_alpha(amount),
        );
    } else {
        paint.focus_ring(frame, radius, amount);
    }
}

/// `frame` as a card of this scale and lift shows it (scaled about `card`).
pub fn card_placed(card: Rect, frame: Rect, scale: f32, lift: f32) -> Rect {
    Rect::new(
        card.cx() + (frame.x - card.cx()) * scale,
        card.cy() + (frame.y - card.cy()) * scale - lift,
        frame.w * scale,
        frame.h * scale,
    )
}

/// Which edges of a collection hand the focus back to the screen instead of
/// refusing. The component then reports the edge through exit().
#[derive(Clone, Copy, Default)]
pub struct EdgeExits {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

impl EdgeExits {
    /// The values it starts with.
    pub const DEFAULT: Self = Self {
        up: false,
        down: false,
        left: false,
        right: false,
    };

    pub fn allows(&self, direction: Direction) -> bool {
        direction == Direction::Up && self.up
            || direction == Direction::Down && self.down
            || direction == Direction::Left && self.left
            || direction == Direction::Right && self.right
    }
}

#[derive(Clone, Copy, Default)]
pub struct CardStyle {
    /// What it shares with others.
    pub base: ComponentStyle,
    /// What it shares with others.
    pub look: CardLook,
}

/// One card on its own: a "continue" tile, a featured item, a detail header.
///
///   ui::Card card;
///   card.style.theme = theme;
///   card.style.text = ui::CardText::over;
///   card.draw(canvas, {96, 300, 420, 236}, item, focus.value, press.value);
#[derive(Clone, Default)]
pub struct Card {
    pub style: CardStyle,
    /// draws the artwork yourself
    pub art: Option<Rc<dyn Fn(&Canvas<'_>, Rect, f32, &CardItem, f32)>>,
}

impl Card {
    pub fn draw_focus(
        &self,
        canvas: &Canvas<'_>,
        card: Rect,
        item: &CardItem,
        focus: f32,
        press: f32,
    ) {
        let state = CardState {
            focus,
            press,
            ..CardState::default()
        };
        draw_card(
            canvas,
            &self.style.base,
            &self.style.look,
            card,
            item,
            state,
            &self.art,
        );
    }

    /// The same with every part of the state given.
    pub fn draw(&self, canvas: &Canvas<'_>, card: Rect, item: &CardItem, state: CardState) {
        draw_card(
            canvas,
            &self.style.base,
            &self.style.look,
            card,
            item,
            state,
            &self.art,
        );
    }

    pub fn height_for(&self, width: f32) -> f32 {
        card_height(&self.style.look, width)
    }
}

const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);
/// Languages whose surfaces draw their own edge inside the rectangle: the
/// picture is set inside that edge instead of covering it.
fn framed(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Bevel
        || theme.style == SurfaceStyle::Pixel
        || theme.corner == Corner::Pixel
}

/// Languages in which elevation is a soft shadow. The others (offset shadows,
/// outlines, pixels, pen strokes) say "focused" with their ring alone.
fn casts_soft_shadow(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Flat
        || theme.style == SurfaceStyle::Soft
        || theme.style == SurfaceStyle::Gloss
        || theme.style == SurfaceStyle::Glass
}

/// Painter::focus_ring lights these styles with a glow, and a glow is filled:
/// over a picture it would tint the picture. The card splits it instead, the
/// light under the art and the stroke over it.
fn ring_has_light(theme: &Theme) -> bool {
    theme.style == SurfaceStyle::Glow
        || (theme.style == SurfaceStyle::Soft
            || theme.style == SurfaceStyle::Gloss
            || theme.style == SurfaceStyle::Glass)
            && theme.focus.a > 0.9
}

/// The corner a picture needs so it stays inside the themed outline.
fn image_radius(theme: &Theme, image: Rect, radius: f32) -> f32 {
    let limit = image.w.min(image.h) * 0.5;
    if framed(theme) {
        return 0.0;
    }
    // A circle of this radius touches the 45 degree cut from the inside.
    if theme.corner == Corner::Chamfer {
        return (radius * 1.71).min(limit);
    }
    radius.min(limit)
}

/// The part of `uv` that fills a rectangle of another shape without
/// stretching: the middle of the picture, cropped ("cover" fit).
fn cover_uv(uv: Rect, image_aspect: f32, target: Rect) -> Rect {
    if target.h <= 0.0 || image_aspect <= 0.0 {
        return uv;
    }
    let wanted = target.w / target.h;
    let mut out = uv;
    if wanted > image_aspect {
        let keep = image_aspect / wanted;
        out.y = uv.y + uv.h * (1.0 - keep) * 0.5;
        out.h = uv.h * keep;
    } else {
        let keep = wanted / image_aspect;
        out.x = uv.x + uv.w * (1.0 - keep) * 0.5;
        out.w = uv.w * keep;
    }
    out
}

fn chip_radius(theme: &Theme, r: Rect) -> f32 {
    if theme.pill_chips {
        r.h * 0.5
    } else {
        theme.radius.min(r.h * 0.5)
    }
}

/// A small themed plate for a mark that sits on the picture.
fn mark(paint: &Painter<'_>, theme: &Theme, r: Rect, radius: f32, fill: Color) {
    paint.fill(r, radius, fill);
    // Languages built on outlines outline their marks too.
    if theme.style == SurfaceStyle::Hard
        || theme.style == SurfaceStyle::Pixel
        || theme.style == SurfaceStyle::Sketch
    {
        paint.stroke(r, radius, theme.border.min(2.5), theme.outline);
    }
}

fn text_x(align: Align, r: Rect, inset: f32) -> f32 {
    if align == Align::Center {
        return r.cx();
    }
    if align == Align::Right {
        r.x + r.w - inset
    } else {
        r.x + inset
    }
}
