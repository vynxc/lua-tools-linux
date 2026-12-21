use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::icons::Icon;
use super::super::widgets::*;
use super::super::{theme, AppView};
use crate::controller::{loader_name, mode_display_name, Page};
use crate::steam::LoaderHint;

impl AppView {
    pub fn page_home(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let signed_in = self.controller.auth.is_signed_in;
        let _account_name = self
            .controller
            .auth
            .display_name
            .clone()
            .or_else(|| self.controller.auth.email.clone())
            .unwrap_or_else(|| "Guest".into());
        let usage = self.controller.usage;
        let supporter = self.controller.supporter;
        let steam_found = self.controller.steam_found;
        let steam_path = self.controller.steam_path.clone().unwrap_or_default();
        let loader = self.controller.mode.loader;
        let selected_mode = self
            .controller
            .core
            .settings
            .selected_mode()
            .unwrap_or_else(|| {
                if steam_found {
                    "SteamFreebooter".into()
                } else {
                    "None".into()
                }
            });
        let game_count = self.controller.home.game_count;
        let recent = self.controller.home.recent.clone();
        let source_summary = if signed_in {
            "LuaTools connected"
        } else {
            "LuaTools not connected"
        };
        let source_detail = if signed_in {
            match usage {
                Some(u) if supporter => format!("{} uses today · Unlimited", u.used),
                Some(u) => format!("{} / {} today", u.used, u.limit),
                None => "Connected".into(),
            }
        } else {
            "Connect in Sources".into()
        };

        let hero = glass_panel(24.)
            .p(px(24.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(20.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_family(theme::font_heading())
                            .text_size(px(25.))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::text_primary())
                            .child("Your Steam library, organised."),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(19.))
                            .text_color(theme::text_muted())
                            .child("Connect sources, inspect depots and keep Steam ready for every game you add."),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .mt(px(6.))
                            .child(
                                button("home-add", ButtonKind::Primary, "Discover games")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.controller.set_page(Page::Add);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                button("home-manage", ButtonKind::Glass, "Installed")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.controller.set_page(Page::Manage);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                button("home-depots", ButtonKind::Ghost, "Depots")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.controller.set_page(Page::Builds);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .flex_none()
                    .px(px(10.))
                    .child(
                        div()
                            .font_family(theme::font_heading())
                            .text_size(px(44.))
                            .line_height(px(48.))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::accent())
                            .child(game_count.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child("games in your library"),
                    ),
            );

        let stat_card = |title: &'static str, value: String, detail: String, accent: Rgba| {
            card_box()
                .flex()
                .flex_col()
                .gap(px(4.))
                .flex_1()
                .min_w(px(200.))
                .child(kicker(title))
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(theme::W_BOLD)
                        .text_color(accent)
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(16.))
                        .text_color(theme::text_dim())
                        .child(detail),
                )
        };

        let status_cards = div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .child(stat_card(
                "Source",
                source_summary.into(),
                source_detail,
                if signed_in {
                    theme::success()
                } else {
                    theme::text_muted()
                },
            ))
            .child(stat_card(
                "Steam",
                if steam_found {
                    "Detected".into()
                } else {
                    "Not found".into()
                },
                if steam_found {
                    steam_path
                } else {
                    "Set the Steam folder in Settings".into()
                },
                if steam_found {
                    theme::success()
                } else {
                    theme::danger_text()
                },
            ))
            .child(stat_card(
                "Loader",
                mode_display_name(&selected_mode),
                match loader {
                    LoaderHint::None => "No backend detected".into(),
                    other => format!("Detected: {}", loader_name(other)),
                },
                theme::text_primary(),
            ))
            .child(
                card_box()
                    .id("home-connections")
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .flex_1()
                    .min_w(px(200.))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::ink_a(0.06)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.controller.set_page(Page::Sources);
                        cx.notify();
                    }))
                    .child(kicker("Connections"))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::text_primary())
                            .child("Manage sources"),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme::text_dim())
                            .child("LuaTools, Hubcap, extra providers"),
                    ),
            );

        let mut recent_section = div().flex().flex_col().gap(px(8.));
        recent_section = recent_section.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .font_family(theme::font_heading())
                        .text_size(px(18.))
                        .font_weight(theme::W_BOLD)
                        .text_color(theme::text_primary())
                        .child("Recently added"),
                )
                .child(
                    button("home-view-all", ButtonKind::Ghost, "View all").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.controller.set_page(Page::Manage);
                            cx.notify();
                        },
                    )),
                ),
        );
        if recent.is_empty() {
            recent_section = recent_section.child(empty_card(
                "No games yet. Open Discover to add your first title.",
            ));
        } else {
            let mut grid = div().flex().flex_wrap().gap(px(12.));
            for tile in &recent {
                let url = self.controller.game_header_url(tile.app_id);
                let cover = self.cover(Some(&url));
                let app_id = tile.app_id;
                let card = card()
                    .id(SharedString::from(format!("home-recent-{}", tile.app_id)))
                    .w(px(228.))
                    .flex_none()
                    .overflow_hidden()
                    .cursor_pointer()
                    .hover(|s| s.border_color(theme::accent_tint_border()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.controller.manage_select(app_id);
                        this.controller.set_page(Page::Manage);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(104.))
                            .overflow_hidden()
                            .child(match cover {
                                Some(img_src) => img(ImageSource::Render(img_src))
                                    .size_full()
                                    .object_fit(ObjectFit::Cover)
                                    .into_any_element(),
                                None => div()
                                    .size_full()
                                    .bg(theme::accent_wash())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .font_family(theme::font_heading())
                                            .text_size(px(30.))
                                            .text_color(theme::accent())
                                            .child(
                                                tile.name.chars().next().unwrap_or('?').to_string(),
                                            ),
                                    )
                                    .into_any_element(),
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .p(px(12.))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(theme::text_primary())
                                    .truncate()
                                    .child(tile.name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(theme::text_muted())
                                            .child(format!("App {}", tile.app_id)),
                                    )
                                    .when_some(tile.badge.clone(), |d, badge| {
                                        d.child(pill(badge, theme::accent(), theme::accent_tint()))
                                    }),
                            ),
                    );
                grid = grid.child(card);
            }
            recent_section = recent_section.child(grid);
        }

        let drop_hint = card_box()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(icon(Icon::Download, px(20.), theme::accent()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::text_primary())
                            .child("Drop files anywhere"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child(
                            "Drop .lua, .manifest or .zip files onto this window to install them.",
                        ),
                    ),
            );

        page_scroll(
            "home-scroll",
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(page_header(
                    "Home",
                    "Your library, connections and recent activity at a glance",
                ))
                .child(hero)
                .child(status_cards)
                .child(recent_section)
                .child(drop_hint),
        )
        .into_any_element()
    }
}
