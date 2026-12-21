use std::collections::HashMap;

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::widgets::*;
use super::super::{theme, AppView};
use crate::steam;

impl AppView {
    pub fn page_fixes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let listings = self.controller.fixes.listings.clone();
        let loading = self.controller.fixes.loading;
        let error = self.controller.fixes.error.clone();
        let applied = self.controller.fixes.applied.clone();
        let selected_app = self.controller.fixes.selected_app;
        let selected_name = self.controller.fixes.selected_name.clone();
        let fixes_loading = self.controller.fixes.fixes_loading;
        let fixes_resp = self.controller.fixes.fixes.clone();
        let search = self.controller.fixes.search.clone();
        self.sync_input("fixes_search", &search, window, cx);
        let search_input = self.input("fixes_search", &search, "Search fixes…", window, cx);

        let mut content = div().flex().flex_col().gap(px(12.)).child(page_header(
            "Fixes",
            "Game fixes and manifests from the LuaTools source",
        ));

        if let Some(listings) = listings.clone() {
            let installed: HashMap<i64, String> = self
                .controller
                .installed_lua_tiles()
                .into_iter()
                .map(|t| (t.app_id, t.name))
                .collect();
            let my_games: Vec<_> = listings
                .games
                .iter()
                .filter(|g| {
                    g.appid
                        .parse::<i64>()
                        .map(|id| installed.contains_key(&id))
                        .unwrap_or(false)
                })
                .cloned()
                .collect();
            content = content.child(caption("My games"));
            if my_games.is_empty() {
                content = content.child(empty_card(
                    "No games added yet — add a game to see fixes for it here.",
                ));
            } else {
                let mut row = div().flex().flex_wrap().gap(px(8.));
                for g in my_games {
                    let app_id = g.appid.parse::<i64>().unwrap_or(0);
                    let active = selected_app == Some(app_id);
                    let name = g.name.clone();
                    row = row.child(
                        card()
                            .id(SharedString::from(format!("fix-mygame-{}", g.appid)))
                            .flex_none()
                            .px(px(12.))
                            .py(px(9.))
                            .cursor_pointer()
                            .when(active, |d| {
                                d.bg(theme::accent_tint())
                                    .border_color(theme::accent_tint_border())
                            })
                            .hover(|s| s.bg(theme::ink_a(0.04)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.controller.select_fix_game(app_id, name.clone());
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(theme::text_primary())
                                    .child(g.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme::text_muted())
                                    .child(format!("{} fixes · App {}", g.fix_count, g.appid)),
                            ),
                    );
                }
                content = content.child(row);
            }

            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .mt(px(6.))
                    .child(caption("All fixes"))
                    .child(div().w(px(220.)).child(search_box(&search_input))),
            );
            let query = search.trim().to_lowercase();
            let filtered: Vec<_> = listings
                .games
                .iter()
                .filter(|g| {
                    query.is_empty()
                        || g.name.to_lowercase().contains(&query)
                        || g.appid.contains(&query)
                })
                .cloned()
                .collect();
            let mut grid = div()
                .id("fixes-list")
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .max_h(px(260.))
                .overflow_y_scroll();
            for g in filtered {
                let app_id = g.appid.parse::<i64>().unwrap_or(0);
                let active = selected_app == Some(app_id);
                let name = g.name.clone();
                grid = grid.child(
                    card()
                        .id(SharedString::from(format!("fix-game-{}", g.appid)))
                        .w(px(220.))
                        .flex_none()
                        .px(px(12.))
                        .py(px(9.))
                        .cursor_pointer()
                        .when(active, |d| {
                            d.bg(theme::accent_tint())
                                .border_color(theme::accent_tint_border())
                        })
                        .hover(|s| s.bg(theme::ink_a(0.04)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.controller.select_fix_game(app_id, name.clone());
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(theme::W_BOLD)
                                .text_color(theme::text_primary())
                                .truncate()
                                .child(g.name.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(meta_text(g.appid.clone()))
                                .child(status_pill(
                                    format!(
                                        "{} FIX{}",
                                        g.fix_count,
                                        if g.fix_count == 1 { "" } else { "ES" }
                                    ),
                                    theme::accent(),
                                )),
                        ),
                );
            }
            content = content.child(grid);
        } else if loading {
            content = content.child(meta_text("Loading fixes…"));
        }
        if let Some(err) = error {
            content = content.child(error_banner(err));
        }

        if let Some(app_id) = selected_app {
            let name = selected_name.unwrap_or_else(|| format!("App {app_id}"));
            let installed = self
                .controller
                .core
                .valid_steam_root()
                .and_then(|root| steam::get_install_dir(&root, app_id))
                .is_some();
            let mut card_el = card_box().gap(px(8.)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_family(theme::font_heading())
                                    .text_size(px(19.))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(theme::text_primary())
                                    .child(name.clone()),
                            )
                            .child(meta_text(format!("App ID: {app_id}"))),
                    )
                    .child(
                        button_sm("fixes-store", ButtonKind::Glass, "Open store page").on_click(
                            cx.listener(move |this, _, _, _| {
                                this.controller.open_url(&format!(
                                    "https://store.steampowered.com/app/{app_id}/"
                                ));
                            }),
                        ),
                    ),
            );
            if !installed {
                card_el = card_el.child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::warning())
                        .child("Install the game in Steam first to apply file fixes. Manifests can still be installed."),
                );
            }
            if fixes_loading {
                card_el = card_el.child(meta_text("Loading fixes…"));
            }
            if let Some(resp) = fixes_resp.clone() {
                if resp.fixes.is_empty() {
                    card_el = card_el.child(meta_text("No fixes available yet."));
                }
                for fix in &resp.fixes {
                    let applied_fix = applied
                        .iter()
                        .find(|a| a.app_id == app_id && a.fix_id == fix.id)
                        .cloned();
                    let mut row = div().flex().flex_col().gap(px(4.)).child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(theme::text_primary())
                                    .child(fix.title.clone()),
                            )
                            .when(applied_fix.is_some(), |d| {
                                d.child(status_pill("APPLIED", theme::success()))
                            })
                            .children(
                                fix.tags
                                    .iter()
                                    .map(|tag| status_pill(tag.name.clone(), theme::accent())),
                            ),
                    );
                    if let Some(desc) = &fix.description {
                        if !desc.trim().is_empty() {
                            row = row.child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(17.))
                                    .text_color(theme::text_muted())
                                    .child(desc.trim().to_string()),
                            );
                        }
                    }
                    let fix_actions = if applied_fix.is_some() {
                        row = row.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme::warning())
                                .child("This fix is already applied. Revert it if you want to install another."),
                        );
                        let fix_id = fix.id.clone();
                        let title = fix.title.clone();
                        let n = name.clone();
                        div().flex().items_center().gap(px(6.)).child(
                            button_sm("fixes-revert", ButtonKind::Glass, "Revert").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.controller.confirm_revert_fix(
                                        app_id,
                                        n.clone(),
                                        fix_id.clone(),
                                        title.clone(),
                                    );
                                    cx.notify();
                                }),
                            ),
                        )
                    } else {
                        let mut actions = div().flex().items_center().gap(px(6.));
                        if fix.has_fix {
                            let f = fix.clone();
                            actions = actions.child(
                                button_sm_enabled(
                                    "fixes-fix",
                                    ButtonKind::Primary,
                                    "Fix",
                                    !fixes_loading,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.controller.start_fix_job(&f, "fix");
                                        cx.notify();
                                    },
                                )),
                            );
                        }
                        if fix.has_manifest {
                            let f = fix.clone();
                            actions = actions.child(
                                button_sm("fixes-manifest", ButtonKind::Glass, "Manifest")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.controller.start_fix_job(&f, "manifest");
                                        cx.notify();
                                    })),
                            );
                        }
                        actions
                    };
                    row = row.child(fix_actions);
                    card_el = card_el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .p(px(12.))
                            .rounded(px(12.))
                            .bg(theme::ink_a(0.025))
                            .border_1()
                            .border_color(theme::row_separator())
                            .child(row),
                    );
                }
            }
            content = content.child(card_el);
        }

        page_scroll("fixes-scroll", content).into_any_element()
    }
}
