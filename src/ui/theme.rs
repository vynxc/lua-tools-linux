#![allow(dead_code)]
//! Heronite-inspired glass theme: deep slate, ice-blue accent, Cabin/Rubik type.

use gpui_kit::{hsla, px, rgb, BoxShadow, Hsla, Rgba, SharedString};

pub const FONT_MONO: &str = "Noto Sans Mono";
pub const R_CARD: f32 = 16.;
pub const R_SHEET: f32 = 26.;
pub const R_MENU: f32 = 14.;
pub const R_ITEM: f32 = 10.;
pub const R_INPUT: f32 = 12.;
pub const INPUT_H: f32 = 40.;
pub const BUTTON_H: f32 = 36.;
pub const BUTTON_H_SM: f32 = 30.;
pub const TOGGLE_W: f32 = 40.;
pub const TOGGLE_H: f32 = 24.;
pub const TOGGLE_KNOB: f32 = 18.;

use gpui_kit::FontWeight;
pub const W_500: FontWeight = FontWeight::NORMAL;
pub const W_BOLD: FontWeight = FontWeight::SEMIBOLD;

pub fn font_body() -> SharedString {
    "Cabin".into()
}
pub fn font_heading() -> SharedString {
    "Rubik".into()
}
pub fn font_mono() -> SharedString {
    FONT_MONO.into()
}

pub fn white_a(a: f32) -> Hsla {
    hsla(0., 0., 1., a)
}
pub fn black_a(a: f32) -> Hsla {
    hsla(0., 0., 0., a)
}
pub fn rgb_a(r: u8, g: u8, b: u8, a: f32) -> Rgba {
    Rgba {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a,
    }
}
pub fn rgba_hsla(r: u8, g: u8, b: u8, a: f32) -> Hsla {
    rgb_a(r, g, b, a).into()
}
pub fn ink_a(a: f32) -> Hsla {
    white_a(a)
}
pub fn recess_a(a: f32) -> Hsla {
    black_a(a)
}
pub fn shadow_a(a: f32) -> Hsla {
    black_a(a)
}
pub fn accent_alpha(a: f32) -> Rgba {
    Rgba { a, ..accent() }
}

pub fn accent() -> Rgba {
    rgb(0xa5dceb)
}
pub fn accent_overlay() -> Rgba {
    rgb(0xcbeef8)
}
pub fn on_accent() -> Rgba {
    rgb(0x0c1a20)
}
pub fn accent_tint() -> Hsla {
    accent_alpha(0.16).into()
}
pub fn accent_tint_border() -> Hsla {
    accent_alpha(0.40).into()
}
pub fn accent_wash() -> Hsla {
    accent_alpha(0.06).into()
}
pub fn accent_wash_border() -> Hsla {
    accent_alpha(0.20).into()
}

pub fn page_bg() -> Rgba {
    rgb(0x07090c)
}
pub fn sidebar_fill() -> Hsla {
    rgba_hsla(13, 17, 23, 0.92)
}
pub fn surface_fill() -> Hsla {
    rgba_hsla(19, 24, 33, 0.86)
}
pub fn surface_solid() -> Hsla {
    rgba_hsla(20, 25, 34, 0.97)
}
pub fn surface_border() -> Hsla {
    white_a(0.09)
}
pub fn glass_highlight() -> Hsla {
    white_a(0.08)
}
pub fn glass_veil() -> Hsla {
    black_a(0.60)
}
pub fn card_fill() -> Hsla {
    ink_a(0.045)
}
pub fn card_border() -> Hsla {
    ink_a(0.075)
}
pub fn row_separator() -> Hsla {
    ink_a(0.06)
}
pub fn button_fill() -> Hsla {
    ink_a(0.09)
}
pub fn button_fill_hover() -> Hsla {
    ink_a(0.14)
}
pub fn button_border() -> Hsla {
    ink_a(0.10)
}
pub fn button_text() -> Rgba {
    rgb(0xeef2f7)
}
pub fn danger_fill() -> Hsla {
    rgba_hsla(191, 97, 106, 0.20)
}
pub fn danger_fill_hover() -> Hsla {
    rgba_hsla(191, 97, 106, 0.30)
}
pub fn danger_text() -> Rgba {
    rgb(0xf2a5ad)
}
pub fn success() -> Rgba {
    rgb(0x94f1ab)
}
pub fn warning() -> Rgba {
    rgb(0xebcb8b)
}
pub fn dim() -> Rgba {
    rgb(0x8c97a8)
}
pub fn muted() -> Rgba {
    rgb(0x9aa6b6)
}
pub fn primary() -> Rgba {
    rgb(0xe8edf4)
}
pub fn bright() -> Hsla {
    white_a(1.)
}
pub fn text_primary() -> Rgba {
    primary()
}
pub fn text_muted() -> Rgba {
    muted()
}
pub fn text_dim() -> Rgba {
    dim()
}
pub fn text_bright() -> Hsla {
    bright()
}
pub fn danger() -> Rgba {
    danger_text()
}

pub fn input_fill() -> Hsla {
    black_a(0.25)
}
pub fn input_border() -> Hsla {
    white_a(0.08)
}
pub fn input_border_focus() -> Hsla {
    accent_alpha(0.6).into()
}
pub fn toggle_off() -> Hsla {
    ink_a(0.16)
}
pub fn seg_track() -> Hsla {
    recess_a(0.28)
}
pub fn seg_active() -> Hsla {
    white_a(0.14)
}
pub fn seg_text() -> Rgba {
    rgb(0xb5bfcc)
}
pub fn menu_item_hover() -> Hsla {
    ink_a(0.07)
}
pub fn nav_text() -> Rgba {
    rgb(0xc3cbd8)
}
pub fn toast_fill() -> Hsla {
    rgba_hsla(18, 22, 28, 0.95)
}
pub fn selected_ring() -> Rgba {
    rgb(0xa5dceb)
}
pub fn stage_ink_a(a: f32) -> Hsla {
    rgba_hsla(7, 9, 12, a)
}

pub fn glass_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: shadow_a(0.45),
        offset: gpui_kit::point(px(0.), px(24.)),
        blur_radius: px(60.),
        spread_radius: px(0.),
        inset: false,
    }]
}
pub fn glass_shadow_sm() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: shadow_a(0.4),
        offset: gpui_kit::point(px(0.), px(12.)),
        blur_radius: px(30.),
        spread_radius: px(0.),
        inset: false,
    }]
}

pub fn readable(c: impl Into<Hsla>) -> Hsla {
    c.into()
}

/// Keep gpui-component's Input/Textarea widgets in our palette.
pub fn apply_component_theme(cx: &mut gpui_kit::App) {
    use gpui_kit::component::theme::{Theme, ThemeMode};
    Theme::change(ThemeMode::Dark, None, cx);
    let t = Theme::global_mut(cx);
    t.font_family = font_body();
    let foreground = text_primary().into();
    let highlight: Hsla = accent().into();
    let c = &mut t.colors;
    c.background = page_bg().into();
    c.foreground = foreground;
    c.input = ink_a(0.18);
    c.ring = highlight;
    c.caret = ink_a(0.9);
    c.selection = hsla(200. / 360., 0.75, 0.6, 0.35);
    c.primary = highlight;
    c.slider_bar = highlight;
    c.slider_thumb = highlight;
    c.popover = surface_solid().into();
    c.popover_foreground = foreground;
    c.border = ink_a(0.12);
    c.muted_foreground = ink_a(0.38);
}
