#![allow(dead_code)]
//! Shared glass UI primitives, adapted for LuaTools from Heronite's design language.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::icons::Icon;
use super::theme;

pub fn icon(ic: Icon, size: Pixels, color: impl Into<Hsla>) -> Svg {
    svg()
        .path(ic.asset_path())
        .size(size)
        .flex_none()
        .text_color(color.into())
}

/// Glass surface with border, shadow and top highlight.
pub fn glass_panel(radius: f32) -> Div {
    div()
        .relative()
        .rounded(px(radius))
        .bg(theme::surface_fill())
        .border_1()
        .border_color(theme::surface_border())
        .shadow(theme::glass_shadow())
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(radius))
                .right(px(radius))
                .h(px(1.))
                .bg(theme::glass_highlight()),
        )
}

pub fn glass_menu(radius: f32) -> Div {
    div()
        .relative()
        .rounded(px(radius))
        .bg(theme::surface_solid())
        .border_1()
        .border_color(theme::surface_border())
        .shadow(theme::glass_shadow_sm())
}

/// Recessed card used inside pages.
pub fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(theme::R_CARD))
        .bg(theme::card_fill())
        .border_1()
        .border_color(theme::card_border())
}

pub fn card_box() -> Div {
    card().px(px(18.)).py(px(14.))
}

pub fn caption(text: impl Into<SharedString>) -> Div {
    div()
        .mt(px(14.))
        .mx(px(4.))
        .mb(px(6.))
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(theme::text_muted())
        .child(text.into())
}

pub fn kicker(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(11.))
        .text_color(theme::accent())
        .child(SharedString::from(text.to_uppercase()))
}

pub fn page_heading(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(theme::font_heading())
        .text_size(px(28.))
        .line_height(px(34.))
        .font_weight(theme::W_BOLD)
        .text_color(theme::text_primary())
        .child(text.into())
}

pub fn dialog_title(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(theme::font_heading())
        .text_size(px(22.))
        .line_height(px(27.))
        .font_weight(theme::W_BOLD)
        .text_color(theme::text_primary())
        .child(text.into())
}

pub fn help_text(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(18.))
        .text_color(theme::text_muted())
        .child(text.into())
}

pub fn meta_text(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(theme::text_dim())
        .child(text.into())
}

pub fn field_label(text: impl Into<SharedString>) -> Div {
    div()
        .mb(px(6.))
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(theme::text_muted())
        .child(text.into())
}

pub fn labeled(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(field_label(label))
        .child(control)
}

pub fn pill(text: impl Into<SharedString>, fg: impl Into<Hsla>, bg: impl Into<Hsla>) -> Div {
    let fg: Hsla = fg.into();
    let bg: Hsla = bg.into();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .px(px(8.))
        .py(px(3.))
        .rounded_full()
        .bg(bg)
        .text_color(fg)
        .text_size(px(11.))
        .font_weight(theme::W_BOLD)
        .child(text.into())
}

pub fn status_pill(text: impl Into<SharedString>, color: Rgba) -> Div {
    pill(text, color, Rgba { a: 0.14, ..color })
}

pub fn banner(text: impl Into<SharedString>, fg: Rgba, bg: Hsla, border: Hsla) -> Div {
    let text: SharedString = text.into();
    div()
        .flex()
        .items_start()
        .gap(px(8.))
        .w_full()
        .min_w_0()
        .px(px(12.))
        .py(px(9.))
        .rounded(px(10.))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(px(12.5))
        .line_height(px(17.))
        .text_color(fg)
        .child(div().flex_1().min_w_0().child(text))
}

pub fn error_banner(text: impl Into<SharedString>) -> Div {
    banner(
        text,
        theme::danger_text(),
        theme::danger_fill(),
        theme::danger_fill_hover(),
    )
}

pub fn success_banner(text: impl Into<SharedString>) -> Div {
    banner(
        text,
        theme::success(),
        theme::accent_alpha(0.10).into(),
        theme::accent_alpha(0.22).into(),
    )
}

pub fn info_banner(text: impl Into<SharedString>) -> Div {
    banner(
        text,
        theme::text_primary(),
        theme::accent_wash(),
        theme::accent_wash_border(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonKind {
    Primary,
    Glass,
    Ghost,
    Danger,
}

pub fn button_base(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    ic: Option<Icon>,
    label: SharedString,
    small: bool,
    enabled: bool,
) -> Stateful<Div> {
    let b = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(if small {
            theme::BUTTON_H_SM
        } else {
            theme::BUTTON_H
        }))
        .px(px(if small { 12. } else { 16. }))
        .rounded_full()
        .whitespace_nowrap()
        .text_size(px(13.))
        .when_some(ic, |b, ic| {
            let color: Hsla = match kind {
                ButtonKind::Primary => theme::on_accent().into(),
                ButtonKind::Glass => theme::button_text().into(),
                ButtonKind::Ghost => theme::text_muted().into(),
                ButtonKind::Danger => theme::danger_text().into(),
            };
            b.child(icon(ic, px(if small { 15. } else { 16. }), color))
        })
        .child(label);
    let b = match kind {
        ButtonKind::Glass => b
            .bg(theme::button_fill())
            .border_1()
            .border_color(theme::button_border())
            .text_color(theme::button_text()),
        ButtonKind::Primary => b
            .bg(theme::accent())
            .text_color(theme::on_accent())
            .font_weight(theme::W_BOLD),
        ButtonKind::Ghost => b.text_color(theme::text_muted()),
        ButtonKind::Danger => b.bg(theme::danger_fill()).text_color(theme::danger_text()),
    };
    if !enabled {
        return b.opacity(0.45).cursor_not_allowed();
    }
    let b = b.cursor_pointer();
    match kind {
        ButtonKind::Glass => b.hover(|s| s.bg(theme::button_fill_hover())),
        ButtonKind::Primary => b.hover(|s| s.bg(theme::accent_overlay())),
        ButtonKind::Ghost => {
            b.hover(|s| s.bg(theme::ink_a(0.06)).text_color(theme::text_primary()))
        }
        ButtonKind::Danger => b.hover(|s| s.bg(theme::danger_fill_hover())),
    }
}

pub fn button(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    button_base(id, kind, None, label.into(), false, true)
}

pub fn button_sm(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    button_base(id, kind, None, label.into(), true, true)
}

pub fn button_enabled(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    button_base(id, kind, None, label.into(), false, enabled)
}

pub fn button_sm_enabled(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    button_base(id, kind, None, label.into(), true, enabled)
}

pub fn action_button(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    label: impl Into<SharedString>,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let b = button_base(id, kind, None, label.into(), false, enabled);
    if enabled {
        b.on_click(on_click)
    } else {
        b
    }
}

pub fn action_button_sm(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    label: impl Into<SharedString>,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let b = button_base(id, kind, None, label.into(), true, enabled);
    if enabled {
        b.on_click(on_click)
    } else {
        b
    }
}

pub fn icon_action_button(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    ic: Icon,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    button_base(id, kind, Some(ic), label.into(), false, true).on_click(on_click)
}

pub fn icon_button_sm(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    ic: Icon,
    label: impl Into<SharedString>,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let b = button_base(id, kind, Some(ic), label.into(), true, enabled);
    if enabled {
        b.on_click(on_click)
    } else {
        b
    }
}

/// Round icon-only button.
pub fn icon_button(
    id: impl Into<ElementId>,
    ic: Icon,
    size: f32,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let b = div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(30.))
        .rounded_full()
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(theme::ink_a(0.09)))
                .on_click(on_click)
        })
        .when(!enabled, |d| d.opacity(0.3))
        .child(icon(ic, px(size), theme::text_muted()));
    b
}

pub fn toggle(id: impl Into<ElementId>, on: bool, disabled: bool) -> Stateful<Div> {
    let left = if on {
        theme::TOGGLE_W - theme::TOGGLE_KNOB - 3.
    } else {
        3.
    };
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(theme::TOGGLE_W))
        .h(px(theme::TOGGLE_H))
        .rounded_full()
        .bg(if on {
            theme::accent().into()
        } else {
            theme::toggle_off()
        })
        .when(disabled, |d| d.opacity(0.4).cursor_not_allowed())
        .when(!disabled, |d| d.cursor_pointer())
        .child(
            div()
                .absolute()
                .top(px(3.))
                .left(px(left))
                .size(px(theme::TOGGLE_KNOB))
                .rounded_full()
                .bg(theme::white_a(1.))
                .shadow(vec![BoxShadow {
                    color: theme::shadow_a(0.4),
                    offset: point(px(0.), px(1.)),
                    blur_radius: px(3.),
                    spread_radius: px(0.),
                    inset: false,
                }]),
        )
}

/// Segmented pill tabs.
pub fn tabs<T: Copy + PartialEq + 'static, L: Clone + Into<SharedString>>(
    id: &str,
    items: &[(T, L)],
    active: T,
    on_select: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let on_select = Rc::new(on_select);
    let mut track = div()
        .id(SharedString::from(format!("{id}-seg")))
        .flex()
        .items_center()
        .gap(px(2.))
        .p(px(4.))
        .flex_wrap()
        .max_w_full()
        .rounded(px(18.))
        .bg(theme::seg_track());
    for (i, (value, label)) in items.iter().enumerate() {
        let is_active = *value == active;
        let v = *value;
        let cb = on_select.clone();
        track = track.child(
            div()
                .id(SharedString::from(format!("{id}-tab-{i}")))
                .flex_none()
                .px(px(12.))
                .py(px(6.))
                .rounded_full()
                .text_size(px(13.))
                .whitespace_nowrap()
                .text_color(if is_active {
                    theme::text_bright()
                } else {
                    theme::seg_text().into()
                })
                .when(is_active, |d| d.bg(theme::seg_active()))
                .cursor_pointer()
                .on_click(move |_ev, w, cx| cb(v, w, cx))
                .when(!is_active, |d| {
                    d.hover(|s| s.text_color(theme::text_bright()))
                })
                .child(label.clone().into()),
        );
    }
    div().flex().min_w_0().child(track)
}

/// The glass input surface shared by inputs, textareas and selects.
pub fn input_surface() -> Div {
    div()
        .rounded(px(theme::R_INPUT))
        .bg(theme::input_fill())
        .border_1()
        .border_color(theme::input_border())
        .font_family(theme::font_body())
        .text_size(px(14.))
        .text_color(theme::text_primary())
}

pub fn new_input(
    window: &mut Window,
    cx: &mut App,
    value: &str,
    placeholder: &str,
) -> Entity<InputState> {
    new_input_with_mask(window, cx, value, placeholder, false)
}

pub fn new_input_with_mask(
    window: &mut Window,
    cx: &mut App,
    value: &str,
    placeholder: &str,
    masked: bool,
) -> Entity<InputState> {
    let (value, placeholder) = (value.to_string(), placeholder.to_string());
    cx.new(|cx| {
        let mut s = InputState::new(window, cx);
        if masked {
            s.set_masked(true, window, cx);
        }
        s.set_placeholder(placeholder, window, cx);
        s.set_value(value, window, cx);
        s
    })
}

pub fn new_textarea(
    window: &mut Window,
    cx: &mut App,
    value: &str,
    rows: usize,
) -> Entity<TextareaState> {
    let value = value.to_string();
    cx.new(|cx| {
        let mut s = TextareaState::new(window, cx).rows(rows);
        s.set_value(value, window, cx);
        s
    })
}

pub fn on_commit<V: 'static>(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<V>,
    on_commit: impl Fn(&mut V, String, &mut Window, &mut Context<V>) + 'static,
) {
    cx.subscribe_in(
        input,
        window,
        move |this, state, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                let value = state.read(cx).value().trim().to_string();
                on_commit(this, value, window, cx);
            }
        },
    )
    .detach();
}

pub fn input_box(input: &Entity<InputState>, disabled: bool) -> Div {
    input_surface()
        .relative()
        .flex()
        .items_center()
        .w_full()
        .h(px(theme::INPUT_H))
        .px(px(12.))
        .when(disabled, |d| d.opacity(0.5))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(Input::new(input).appearance(false).disabled(disabled)),
        )
}

pub fn search_box(input: &Entity<InputState>) -> Div {
    input_surface()
        .relative()
        .flex()
        .items_center()
        .gap(px(8.))
        .w_full()
        .h(px(theme::INPUT_H))
        .px(px(12.))
        .child(icon(Icon::Search, px(15.), theme::text_muted()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(Input::new(input).appearance(false)),
        )
}

pub fn textarea_box(state: &Entity<TextareaState>, rows: usize) -> Div {
    input_surface()
        .relative()
        .w_full()
        .h(px(rows as f32 * 20. + 22.))
        .px(px(12.))
        .py(px(10.))
        .child(Textarea::new(state).appearance(false).h_full())
}

pub fn switch_row(
    id: &'static str,
    title: impl Into<SharedString>,
    description: Option<&str>,
    on: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let title: SharedString = title.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .w_full()
        .py(px(10.))
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(theme::text_primary())
                        .child(title),
                )
                .when_some(description.map(str::to_string), |d, desc| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(theme::text_dim())
                            .child(desc),
                    )
                }),
        )
        .child(toggle(SharedString::from(format!("{id}-sw")), on, false))
}

pub fn divider() -> Div {
    div().h(px(1.)).w_full().bg(theme::row_separator())
}

/// Modal glass dialog with backdrop. `on_close` is called by the X button and backdrop click.
pub fn dialog(
    id: SharedString,
    title: impl Into<SharedString>,
    width: f32,
    body: AnyElement,
    footer: Option<AnyElement>,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let on_close = Rc::new(on_close);
    let close_cb = on_close.clone();
    let close_id = SharedString::from(format!("{id}-close"));
    let header = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .pl(px(26.))
        .pr(px(20.))
        .pt(px(22.))
        .pb(px(14.))
        .child(dialog_title(title))
        .child(
            div()
                .id(close_id)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(32.))
                .rounded_full()
                .bg(theme::ink_a(0.08))
                .cursor_pointer()
                .hover(|s| s.bg(theme::ink_a(0.14)))
                .on_click(move |_, w, cx| close_cb(w, cx))
                .child(icon(Icon::Close, px(16.), theme::text_primary())),
        );
    let content = div()
        .id(SharedString::from(format!("{id}-content")))
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px(px(26.))
        .pb(px(22.))
        .child(body);
    let mut card = glass_panel(theme::R_SHEET)
        .occlude()
        .flex()
        .flex_col()
        .w(px(width))
        .max_h(relative(0.94))
        .text_color(theme::text_primary())
        .font_family(theme::font_body())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(header)
        .child(content);
    if let Some(footer) = footer {
        card = card.child(
            div()
                .flex()
                .flex_none()
                .justify_end()
                .items_center()
                .gap(px(10.))
                .px(px(26.))
                .pb(px(22.))
                .child(footer),
        );
    }
    let backdrop_close = on_close.clone();
    deferred(
        div()
            .id(SharedString::from(format!("{id}-backdrop")))
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::glass_veil())
            .on_mouse_down(MouseButton::Left, move |_, w, cx| backdrop_close(w, cx))
            .child(card),
    )
    .with_priority(30)
    .into_any_element()
}

/// Thin scrollable content column with a centered max width.
pub fn page_scroll(id: &'static str, child: impl IntoElement) -> Stateful<Div> {
    div().id(id).size_full().overflow_y_scroll().child(
        div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(1180.))
            .mx_auto()
            .px(px(28.))
            .pt(px(22.))
            .pb(px(48.))
            .gap(px(12.))
            .child(child),
    )
}

pub fn page_header(title: impl Into<SharedString>, subtitle: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .mb(px(6.))
        .child(page_heading(title))
        .child(help_text(subtitle))
}

pub fn empty_card(text: impl Into<SharedString>) -> Div {
    card_box()
        .items_center()
        .justify_center()
        .py(px(28.))
        .text_size(px(13.))
        .text_color(theme::text_muted())
        .child(text.into())
}

pub fn row_label_value(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .py(px(8.))
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme::text_muted())
                .child(label.into()),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme::text_primary())
                .child(value.into()),
        )
}

pub fn kbd(text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(5.))
        .bg(theme::ink_a(0.08))
        .border_1()
        .border_color(theme::ink_a(0.12))
        .font_family(theme::font_mono())
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(theme::text_muted())
        .child(text.into())
}

pub fn _unused(_: Duration) {}

pub fn progress_bar(fraction: f32, label: Option<SharedString>) -> Div {
    let frac = fraction.clamp(0.0, 1.0);
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .w_full()
        .children(label.map(|l| {
            div()
                .text_size(px(11.5))
                .text_color(theme::text_muted())
                .child(l)
        }))
        .child(
            div()
                .w_full()
                .h(px(6.))
                .rounded_full()
                .bg(theme::recess_a(0.4))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(frac))
                        .rounded_full()
                        .bg(theme::accent()),
                ),
        )
}

/// Small rounded checkbox used in dense tables.
pub fn checkbox_small(
    id: impl Into<ElementId>,
    checked: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(18.))
        .rounded(px(5.))
        .border_1()
        .border_color(if checked {
            theme::accent().into()
        } else {
            theme::ink_a(0.22)
        })
        .bg(if checked {
            theme::accent().into()
        } else {
            theme::recess_a(0.2)
        })
        .when(disabled, |d| d.opacity(0.4).cursor_not_allowed())
        .when(!disabled, |d| d.cursor_pointer().on_click(on_click))
        .when(checked, |d| {
            d.child(icon(Icon::Check, px(13.), theme::on_accent()))
        })
}
