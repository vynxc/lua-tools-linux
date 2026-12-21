use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::widgets::*;
use super::super::{theme, AppView};
use crate::sources;

impl AppView {
    pub fn page_add(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let search_text = self.controller.add.search_text.clone();
        self.sync_input("add_search", &search_text, window, cx);
        let search_input = self.input(
            "add_search",
            &search_text,
            "Enter App ID, paste a Steam link, or search by name…",
            window,
            cx,
        );
        let searching = self.controller.add.searching;
        let results_open = self.controller.add.results_open;
        let results = self.controller.add.results.clone();
        let details = self.controller.add.details.clone();
        let error = self.controller.add.error.clone();
        let install_status = self.controller.add.install_status.clone();
        let install_failed = self.controller.add.install_failed;
        let dlc_loading = self.controller.add.dlc_loading;
        let dlc_info = self.controller.add.dlc_info.clone();
        let checking = self.controller.add.checking;
        let sources_loaded = self.controller.add.sources_loaded;
        let sources_rows = self.controller.add.sources.clone();
        let fast_fetch = self.controller.add.fast_fetch;

        let mut content = div().flex().flex_col().gap(px(14.)).child(page_header(
            "Discover",
            "Search Steam or paste an App ID / link to add a game",
        ));

        // Search bar
        content = content.child(
            card_box()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().flex_1().child(search_box(&search_input)))
                        .child(
                            button_enabled("add-search", ButtonKind::Primary, "Search", !searching)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.controller.submit_add_search();
                                    cx.notify();
                                })),
                        ),
                )
                .when(searching, |d| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child("Searching…"),
                    )
                }),
        );

        if results_open && !results.is_empty() {
            let mut list = card_box().gap(px(2.)).child(caption("Search results"));
            for r in &results {
                let item = r.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("add-result-{}", r.app_id)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .px(px(10.))
                        .py(px(7.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::menu_item_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.controller.select_search_result(&item);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .text_color(theme::text_primary())
                                .child(r.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::text_muted())
                                .child(r.app_id.to_string()),
                        ),
                );
            }
            content = content.child(list);
        }

        // Error / status
        if let Some(err) = error.clone() {
            content = content.child(error_banner(err));
        }
        if let Some(status) = install_status.clone() {
            content = content.child(if install_failed {
                error_banner(status)
            } else {
                success_banner(status)
            });
        }

        if let Some(details) = details.clone() {
            let header_url = details
                .header_image
                .clone()
                .unwrap_or_else(|| self.controller.game_header_url(details.appid));
            let cover = self.cover(Some(&header_url));
            let is_dlc = details.is_dlc();
            let app_id = details.appid;
            let fetch_enabled = !checking && !dlc_loading;
            let info = div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(match cover {
                    Some(img_src) => div()
                        .flex_none()
                        .w(px(210.))
                        .h(px(98.))
                        .rounded(px(10.))
                        .overflow_hidden()
                        .child(
                            img(ImageSource::Render(img_src))
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        )
                        .into_any_element(),
                    None => div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(210.))
                        .h(px(98.))
                        .rounded(px(10.))
                        .bg(theme::accent_wash())
                        .child(
                            div()
                                .font_family(theme::font_heading())
                                .text_size(px(40.))
                                .text_color(theme::accent())
                                .child(details.name.chars().next().unwrap_or('?').to_string()),
                        )
                        .into_any_element(),
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .font_family(theme::font_heading())
                                        .text_size(px(21.))
                                        .font_weight(theme::W_BOLD)
                                        .text_color(theme::text_primary())
                                        .child(details.name.clone()),
                                )
                                .when(is_dlc, |d| d.child(status_pill("DLC", theme::accent()))),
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
                                        .child(format!("App ID: {}", details.appid)),
                                )
                                .child(
                                    button_sm("add-copy-id", ButtonKind::Ghost, "Copy").on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                app_id.to_string(),
                                            ));
                                            this.controller.copy_notice(&app_id.to_string());
                                            cx.notify();
                                        }),
                                    ),
                                )
                                .when(!details.genres.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(theme::text_muted())
                                            .child(format!("· {}", details.genres.join(", "))),
                                    )
                                }),
                        )
                        .when_some(details.release_date.clone(), |d, rel| {
                            d.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::text_dim())
                                    .child(format!("Released {rel}")),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .mt(px(4.))
                                .child(
                                    button_enabled(
                                        "add-fetch",
                                        ButtonKind::Primary,
                                        if is_dlc { "Check DLC" } else { "Fetch" },
                                        fetch_enabled,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.controller.fetch_sources();
                                            cx.notify();
                                        },
                                    )),
                                )
                                .when(!is_dlc, |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(theme::text_dim())
                                            .child("Auto-download from the first available source"),
                                    )
                                    .child(
                                        toggle("add-fast-toggle", fast_fetch, false).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.controller.set_add_fast_fetch(!fast_fetch);
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                }),
                        ),
                );
            content = content.child(card_box().child(info));
            if dlc_loading {
                content = content.child(meta_text("Checking DLC depots…"));
            }
            if let Some(dlc) = dlc_info.clone() {
                let can_generate = dlc.have_count > 0 || dlc.missing_count == 0;
                let mut deps = div().flex().flex_col().gap(px(4.));
                for d in dlc
                    .depots
                    .iter()
                    .filter(|d| d.included)
                    .chain(dlc.depots.iter().filter(|d| !d.included))
                {
                    deps = deps.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(if d.included {
                                status_pill("HAVE", theme::success()).into_any_element()
                            } else {
                                status_pill("MISSING", theme::warning()).into_any_element()
                            })
                            .child(
                                div()
                                    .font_family(theme::font_mono())
                                    .text_size(px(12.))
                                    .text_color(theme::text_primary())
                                    .child(d.depot_id.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::text_muted())
                                    .child(d.meta()),
                            ),
                    );
                }
                content = content.child(
                    card_box()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .font_weight(theme::W_BOLD)
                                        .text_color(theme::text_primary())
                                        .child(format!("{} · DLC depots", dlc.name)),
                                )
                                .child(status_pill(
                                    format!("{} have / {} missing", dlc.have_count, dlc.missing_count),
                                    if dlc.missing_count == 0 {
                                        theme::success()
                                    } else {
                                        theme::warning()
                                    },
                                )),
                        )
                        .child(help_text(format!(
                            "Put the .lua into the active lua folder and make sure the base game is added too. Counts toward your daily limit ({}/day).",
                            crate::config::DAILY_DOWNLOAD_LIMIT
                        )))
                        .child(
                            button_enabled(
                                "add-dlc-download",
                                ButtonKind::Primary,
                                "Download .lua",
                                can_generate && !checking,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.download_dlc();
                                cx.notify();
                            })),
                        )
                        .child(
                            div()
                                .id("add-dlc-depots")
                                .max_h(px(200.))
                                .overflow_y_scroll()
                                .child(deps),
                        ),
                );
            }
        } else {
            // Featured games when no details are open
            let featured_top = self.controller.add.featured_top.clone();
            let featured_new = self.controller.add.featured_new.clone();
            let featured_loaded = self.controller.add.featured_loaded;
            let mut featured = div().flex().flex_col().gap(px(14.));
            if !featured_loaded {
                featured = featured.child(meta_text("Loading featured games…"));
            } else {
                for (title, items) in [
                    ("Top sellers", featured_top),
                    ("New releases", featured_new),
                ] {
                    if items.is_empty() {
                        continue;
                    }
                    let mut row = div().flex().flex_wrap().gap(px(10.));
                    for item in items.into_iter().take(8) {
                        let cover = self.cover(item.large_capsule_image.as_deref());
                        let chosen = item.clone();
                        row = row.child(
                            card()
                                .id(SharedString::from(format!("add-featured-{}", item.id)))
                                .w(px(210.))
                                .flex_none()
                                .overflow_hidden()
                                .cursor_pointer()
                                .hover(|s| s.border_color(theme::accent_tint_border()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.controller.select_featured(&chosen);
                                    cx.notify();
                                }))
                                .child(div().h(px(98.)).w_full().bg(theme::accent_wash()).children(
                                    cover.map(|img_src| {
                                        img(ImageSource::Render(img_src))
                                            .size_full()
                                            .object_fit(ObjectFit::Cover)
                                    }),
                                ))
                                .child(
                                    div()
                                        .p(px(10.))
                                        .text_size(px(12.5))
                                        .font_weight(theme::W_BOLD)
                                        .text_color(theme::text_primary())
                                        .truncate()
                                        .child(item.name),
                                ),
                        );
                    }
                    featured = featured.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .font_family(theme::font_heading())
                                    .text_size(px(17.))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(theme::text_primary())
                                    .child(title),
                            )
                            .child(row),
                    );
                }
            }
            content = content.child(featured);
        }

        if checking {
            content = content.child(meta_text("Checking sources…"));
        }
        if sources_loaded {
            let mut list = div().flex().flex_col().gap(px(8.));
            list = list.child(caption("Available sources"));
            for row in &sources_rows {
                let row_click_dl = row.clone();
                let (status_color, status_bg) = match row.status.as_str() {
                    "available" => (theme::success(), theme::accent_tint()),
                    "unavailable" => (theme::danger_text(), theme::danger_fill()),
                    _ => (theme::text_muted(), theme::ink_a(0.08)),
                };
                let hint = if let Some(stats) = &row.stats {
                    Some(format!("Usage today: {stats}"))
                } else if row.needs_key && row.locked {
                    Some(match &row.kind {
                        sources::SourceKind::Hubcap => {
                            "Connect your Hubcap API key in Sources to unlock this provider"
                                .to_string()
                        }
                        sources::SourceKind::HttpTemplate { .. } => {
                            "Add this provider's API key under Sources → Extra providers"
                                .to_string()
                        }
                        sources::SourceKind::LuaToolsApi => {
                            "Connect LuaTools to use this provider".to_string()
                        }
                    })
                } else {
                    None
                };
                let row_name = row.name.clone();
                let needs_key = row.needs_key;
                let discord_url = row.discord_url.clone();
                let can_dl = row.can_download();
                list = list.child(
                    card_box().child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .text_size(px(14.5))
                                                    .font_weight(theme::W_BOLD)
                                                    .text_color(theme::text_primary())
                                                    .child(row.display_name.clone()),
                                            )
                                            .child(pill(
                                                row.status.to_uppercase(),
                                                status_color,
                                                status_bg,
                                            ))
                                            .when(row.needs_key, |d| {
                                                d.child(status_pill("NEEDS KEY", theme::accent()))
                                            }),
                                    )
                                    .when_some(hint, |d, h| {
                                        d.child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(theme::text_dim())
                                                .child(h),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .when(discord_url.is_some(), |d| {
                                        let url = discord_url.clone().unwrap_or_default();
                                        d.child(
                                            button_sm("src-discord", ButtonKind::Glass, "Discord")
                                                .on_click(cx.listener(move |this, _, _, _| {
                                                    this.controller.open_url(&url);
                                                })),
                                        )
                                    })
                                    .child(
                                        button_sm_enabled(
                                            "src-download",
                                            ButtonKind::Primary,
                                            "Download",
                                            can_dl,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.controller.start_manifest_download(
                                                    &row_name, needs_key, false,
                                                );
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            ),
                    ),
                );
                let _ = row_click_dl;
            }
            content = content.child(list);
        }

        page_scroll("add-scroll", content).into_any_element()
    }
}
