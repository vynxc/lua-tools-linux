use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::widgets::*;
use super::super::{theme, AppView};
use crate::controller::Page;
use crate::lua;
use crate::vault::LuaVault;

impl AppView {
    pub fn page_manage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let search = self.controller.manage.search.clone();
        self.sync_input("manage_search", &search, window, cx);
        let search_input = self.input(
            "manage_search",
            &search,
            "Search by name or App ID…",
            window,
            cx,
        );
        let filter_open = self.controller.manage.filter_open;
        let has_filters = self.controller.manage.has_active_filters();
        let loading = self.controller.manage.loading;
        let total_games = self.controller.manage.games.len();
        let (page_games, total_results, total_pages) = self.controller.manage_visible_games();
        let page = self.controller.manage.page;
        let page_size = self.controller.manage.page_size;
        let selected_id = self.controller.manage.selected;
        let selected_game = selected_id.and_then(|id| {
            self.controller
                .manage
                .games
                .iter()
                .find(|g| g.app_id == id)
                .cloned()
        });
        let (types, genres, years) = self.controller.manage_filter_options();

        let mut content = div().flex().flex_col().gap(px(12.)).child(page_header(
            "Installed",
            "Your added games — filter, sort, inspect depots and jump into tools",
        ));

        // Toolbar
        content = content.child(
            card_box().child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .child(input_box(&search_input, false)),
                    )
                    .child(
                        button(
                            "manage-filters",
                            if filter_open || has_filters {
                                ButtonKind::Primary
                            } else {
                                ButtonKind::Glass
                            },
                            if has_filters {
                                "Filters •"
                            } else {
                                "Filters"
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.controller.manage.filter_open =
                                !this.controller.manage.filter_open;
                            cx.notify();
                        })),
                    )
                    .child(icon_button(
                        "manage-refresh",
                        super::super::icons::Icon::Refresh,
                        16.,
                        !loading,
                        cx.listener(|this, _, _, cx| {
                            this.controller.manage_refresh();
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child(format!("{total_games} games")),
                    ),
            ),
        );

        if filter_open {
            let weak = cx.entity().downgrade();
            let with_any = |values: Vec<String>| -> Vec<String> {
                let mut out = vec!["Any".to_string()];
                out.extend(values);
                out
            };
            let type_opts = with_any(types);
            let genre_opts = with_any(genres);
            let year_opts = with_any(years);
            let price_opts = vec!["Any".to_string(), "Free".to_string(), "Paid".to_string()];
            let content_opts = vec![
                "Any".to_string(),
                "Hide adult".to_string(),
                "Adult only".to_string(),
            ];
            let sort_opts = vec![
                "Recently added".to_string(),
                "Name (A-Z)".to_string(),
                "Release date (newest)".to_string(),
                "Metacritic".to_string(),
                "Most reviewed".to_string(),
            ];
            let page_sizes = [("12", 12), ("24", 24), ("48", 48), ("All", 0)];

            let field =
                |title: &'static str,
                 opts: Vec<String>,
                 current: String,
                 setter: fn(&mut crate::controller::Controller, String)| {
                    let items: Vec<(usize, String)> = opts
                        .iter()
                        .cloned()
                        .enumerate()
                        .map(|(i, s)| (i, s))
                        .collect();
                    let active = opts.iter().position(|o| o == &current).unwrap_or(0);
                    let weak = weak.clone();
                    let opts_for_cb = opts.clone();
                    let tabs_el = tabs(title, &items, active, move |idx, _, cx| {
                        let Some(value) = opts_for_cb.get(idx).cloned() else {
                            return;
                        };
                        weak.update(cx, |this, cx| {
                            setter(&mut this.controller, value);
                            this.controller.manage.page = 0;
                            cx.notify();
                        })
                        .ok();
                    });
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(caption(title))
                        .child(tabs_el)
                };

            let mut panel = card_box().gap(px(4.));
            panel = panel
                .child(field(
                    "TYPE",
                    type_opts,
                    self.controller.manage.selected_type.clone(),
                    |c, v| {
                        c.manage.selected_type = v;
                    },
                ))
                .child(field(
                    "GENRE",
                    genre_opts,
                    self.controller.manage.selected_genre.clone(),
                    |c, v| {
                        c.manage.selected_genre = v;
                    },
                ))
                .child(field(
                    "YEAR",
                    year_opts,
                    self.controller.manage.selected_year.clone(),
                    |c, v| {
                        c.manage.selected_year = v;
                    },
                ))
                .child(field(
                    "PRICE",
                    price_opts,
                    self.controller.manage.selected_price.clone(),
                    |c, v| {
                        c.manage.selected_price = v;
                    },
                ))
                .child(field(
                    "CONTENT",
                    content_opts,
                    self.controller.manage.selected_content.clone(),
                    |c, v| {
                        c.manage.selected_content = v;
                    },
                ))
                .child(field(
                    "SORT BY",
                    sort_opts,
                    self.controller.manage.selected_sort.clone(),
                    |c, v| {
                        c.manage.selected_sort = v;
                    },
                ));
            // Page size row
            let weak_ps = cx.entity().downgrade();
            let ps_items: Vec<(i32, String)> = page_sizes
                .iter()
                .map(|(label, value)| (*value, label.to_string()))
                .collect();
            let ps_active = page_size;
            panel = panel
                .child(caption("RESULTS PER PAGE"))
                .child(tabs(
                    "manage-pagesize",
                    &ps_items,
                    ps_active,
                    move |value, _, cx| {
                        weak_ps
                            .update(cx, |this, cx| {
                                this.controller.manage_set_page_size(value);
                                cx.notify();
                            })
                            .ok();
                    },
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .mt(px(6.))
                        .child(
                            button_enabled(
                                "manage-clear",
                                ButtonKind::Glass,
                                "Clear filters",
                                has_filters,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.manage_clear_filters();
                                cx.notify();
                            })),
                        )
                        .when(
                            self.controller.manage.selected_content == "Hide adult",
                            |d| d.child(meta_text("Adult (18+) titles hidden")),
                        ),
                );
            content = content.child(panel);
        }

        if total_games == 0 && !loading {
            content = content.child(empty_card(
                "No games added yet. Open Discover to add your first title.",
            ));
            return page_scroll("manage-scroll", content).into_any_element();
        }

        // Split list + detail
        let mut split = div().flex().gap(px(12.)).items_start();

        // Left list
        let mut list_col = div().flex().flex_col().gap(px(4.)).w(px(300.)).flex_none();
        let mut list_scroll = div()
            .id("manage-games-list")
            .flex()
            .flex_col()
            .gap(px(4.))
            .max_h(px(560.))
            .overflow_y_scroll();
        for g in &page_games {
            let active = selected_id == Some(g.app_id);
            let id = g.app_id;
            list_scroll = list_scroll.child(
                card()
                    .id(SharedString::from(format!("manage-game-{}", g.app_id)))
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
                        this.controller.manage_select(id);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(if active {
                                        theme::text_bright()
                                    } else {
                                        theme::text_primary().into()
                                    })
                                    .truncate()
                                    .child(g.name.clone()),
                            )
                            .when_some(g.badge.clone(), |d, b| {
                                d.child(pill(b, theme::accent(), theme::accent_tint()))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme::text_muted())
                            .child(format!("App {}", g.app_id)),
                    ),
            );
        }
        list_col = list_col.child(list_scroll);
        if total_pages > 1 {
            list_col = list_col.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        button_sm_enabled("manage-prev", ButtonKind::Glass, "Prev", page > 0)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.manage_prev_page();
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme::text_muted())
                            .child(format!("{} / {}", page + 1, total_pages)),
                    )
                    .child(
                        button_sm_enabled(
                            "manage-next",
                            ButtonKind::Glass,
                            "Next",
                            page + 1 < total_pages,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.controller.manage_next_page();
                            cx.notify();
                        })),
                    ),
            );
        }
        split = split.child(list_col);

        // Right detail
        let mut detail = div().flex().flex_col().gap(px(10.)).flex_1().min_w_0();
        if let Some(game) = selected_game {
            let url = self.controller.game_header_url(game.app_id);
            let cover = self.cover(Some(&url));
            let parsed = lua::parse_file(&game.path, game.app_id);
            let vault = LuaVault::new(self.controller.core.lua_dir());
            let active_variant = vault.get_active_variant(game.app_id);
            let overview = self.controller.core.app_info.get_overview(game.app_id);
            let full_details = self.controller.core.app_info.get_full_details(game.app_id);
            let app_id = game.app_id;
            let game_name = game.name.clone();
            let lua_path = game.path.clone();

            let mut head = card_box().gap(px(8.)).child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .font_family(theme::font_heading())
                                            .text_size(px(22.))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::text_primary())
                                            .child(game.name.clone()),
                                    )
                                    .when_some(active_variant.clone(), |d, active| {
                                        d.child(pill(
                                            active.display_label(),
                                            theme::accent(),
                                            theme::accent_tint(),
                                        ))
                                        .when(active.is_pinned(), |d| {
                                            d.child(status_pill("PINNED", theme::warning()))
                                        })
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(theme::text_muted())
                                            .child(format!("App ID: {}", game.app_id)),
                                    )
                                    .child(
                                        button_sm("manage-copy", ButtonKind::Ghost, "Copy")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    app_id.to_string(),
                                                ));
                                                this.controller.copy_notice(&app_id.to_string());
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        button("manage-delete", ButtonKind::Danger, "Delete .lua").on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.controller
                                    .confirm_delete_lua(app_id, game_name.clone());
                                cx.notify();
                            }),
                        ),
                    ),
            );
            if let Some(c) = &parsed {
                head = head.child(meta_text(format!(
                    "{} depots · {} DLC entries · {} active pins · {} commented pins · {} disabled",
                    c.depot_count(),
                    c.dlc_count(),
                    c.active_pins.len(),
                    c.commented_pins.len(),
                    c.disabled_entries.len()
                )));
            }
            if let Some(cover) = cover {
                head = head.child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(120.))
                        .rounded(px(12.))
                        .overflow_hidden()
                        .child(
                            img(ImageSource::Render(cover))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        ),
                );
            }
            if let Some(o) = &overview {
                if let Some(desc) = &o.short_description {
                    head = head.child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(18.))
                            .text_color(theme::text_primary())
                            .child(desc.clone()),
                    );
                }
                let mut meta = Vec::new();
                if !o.developers.is_empty() {
                    meta.push(format!("Developer: {}", o.developers.join(", ")));
                }
                if !o.publishers.is_empty() {
                    meta.push(format!("Publisher: {}", o.publishers.join(", ")));
                }
                if !o.genres.is_empty() {
                    meta.push(format!("Genres: {}", o.genres.join(", ")));
                }
                if !meta.is_empty() {
                    head = head.child(meta_text(meta.join("  ·  ")));
                }
            } else if full_details.is_none() {
                head = head.child(meta_text("Fetching details…"));
            }
            head = head.child(
                div()
                    .font_family(theme::font_mono())
                    .text_size(px(11.))
                    .text_color(theme::text_dim())
                    .child(game.path.to_string_lossy().to_string()),
            );
            head = head.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .mt(px(4.))
                    .child(
                        button(
                            "manage-redownload",
                            ButtonKind::Primary,
                            "Update / re-download",
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.controller.manage_update_game(app_id);
                            cx.notify();
                        })),
                    )
                    .child(
                        button("manage-depots", ButtonKind::Glass, "Depots").on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.controller.manage_open_builds(app_id);
                                cx.notify();
                            },
                        )),
                    )
                    .child(button("manage-tools", ButtonKind::Glass, "Tools").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.controller.manage_open_tools(app_id);
                            cx.notify();
                        }),
                    ))
                    .child(
                        button("manage-play", ButtonKind::Glass, "Open in Steam").on_click(
                            cx.listener(move |this, _, _, _| {
                                this.controller
                                    .open_url(&format!("steam://rungameid/{app_id}"));
                            }),
                        ),
                    )
                    .child(
                        button("manage-store", ButtonKind::Glass, "Store page").on_click(
                            cx.listener(move |this, _, _, _| {
                                this.controller.open_url(&format!(
                                    "https://store.steampowered.com/app/{app_id}/"
                                ));
                            }),
                        ),
                    )
                    .child(
                        button("manage-show-lua", ButtonKind::Ghost, "Show .lua").on_click(
                            cx.listener(move |this, _, _, _| {
                                this.controller.reveal_path(&lua_path);
                            }),
                        ),
                    ),
            );
            detail = detail.child(head);

            // Entries table
            let mut entries_card = card_box().gap(px(6.)).child(
                div()
                    .text_size(px(14.))
                    .font_weight(theme::W_BOLD)
                    .text_color(theme::text_primary())
                    .child("Depots & DLC in this lua"),
            );
            match &parsed {
                Some(c) => {
                    let mut table = div()
                        .id("manage-entries")
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .max_h(px(300.))
                        .overflow_y_scroll();
                    table = table.child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .px(px(4.))
                            .py(px(4.))
                            .text_size(px(11.))
                            .text_color(theme::text_muted())
                            .child(div().w(px(78.)).child("ID"))
                            .child(div().w(px(64.)).child("TYPE"))
                            .child(div().w(px(150.)).child("MANIFEST"))
                            .child(div().w(px(150.)).child("COMMENTED"))
                            .child(div().flex_1().child("COMMENT")),
                    );
                    for e in &c.entries {
                        let kind = if e.has_key() {
                            ("DEPOT", theme::success())
                        } else if e.id == c.base_app_id {
                            ("BASE", theme::accent())
                        } else {
                            ("DLC", theme::accent())
                        };
                        table = table.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .px(px(4.))
                                .py(px(5.))
                                .rounded(px(6.))
                                .hover(|s| s.bg(theme::ink_a(0.03)))
                                .child(
                                    div()
                                        .w(px(78.))
                                        .font_family(theme::font_mono())
                                        .text_size(px(11.5))
                                        .text_color(theme::text_primary())
                                        .child(e.id.to_string()),
                                )
                                .child(div().w(px(64.)).child(status_pill(kind.0, kind.1)))
                                .child(
                                    div()
                                        .w(px(150.))
                                        .font_family(theme::font_mono())
                                        .text_size(px(11.5))
                                        .text_color(if e.manifest_id.is_some() {
                                            theme::warning()
                                        } else {
                                            theme::text_dim()
                                        })
                                        .child(e.manifest_id.clone().unwrap_or_else(|| "-".into())),
                                )
                                .child(
                                    div()
                                        .w(px(150.))
                                        .font_family(theme::font_mono())
                                        .text_size(px(11.5))
                                        .text_color(theme::text_dim())
                                        .child(
                                            e.commented_manifest_id
                                                .clone()
                                                .unwrap_or_else(|| "-".into()),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(11.5))
                                        .text_color(theme::text_muted())
                                        .child(e.comment.clone().unwrap_or_default()),
                                ),
                        );
                    }
                    entries_card = entries_card.child(table);
                }
                None => {
                    entries_card =
                        entries_card.child(error_banner("This lua file could not be parsed."));
                }
            }
            detail = detail.child(entries_card);
        } else {
            detail = detail.child(empty_card("Select a game on the left."));
        }
        split = split.child(detail);
        content = content.child(split);
        content = content.child(meta_text(format!(
            "{total_results} result(s) · page size {}",
            if page_size == 0 {
                "All".into()
            } else {
                page_size.to_string()
            }
        )));

        let _ = Page::Manage;
        page_scroll("manage-scroll", content).into_any_element()
    }
}
