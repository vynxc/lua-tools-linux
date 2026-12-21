use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::widgets::*;
use super::super::{theme, AppView};
use crate::controller::{format_size_mb, pretty_os, Page};
use crate::vault::LuaVault;

impl AppView {
    pub fn page_builds(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let search = self.controller.builds.search.clone();
        let search_input = self.bound_search(
            "builds_search",
            &search,
            "Search installed games…",
            window,
            cx,
        );
        let selected = self.controller.builds.selected;
        let selected_game = selected.and_then(|id| {
            self.controller
                .builds
                .games
                .iter()
                .find(|g| g.app_id == id)
                .cloned()
        });
        let games: Vec<_> = self
            .controller
            .builds
            .games
            .iter()
            .filter(|g| {
                let q = search.trim().to_lowercase();
                q.is_empty()
                    || g.name.to_lowercase().contains(&q)
                    || g.app_id.to_string().contains(&q)
            })
            .cloned()
            .collect();

        let mut content = div().flex().flex_col().gap(px(12.)).child(page_header(
            "Depots",
            "Inspect depots, lock manifest versions, edit lua files and switch saved presets",
        ));

        let mut split = div().flex().gap(px(12.)).items_start();

        // Left list
        let mut left = div().flex().flex_col().gap(px(6.)).w(px(270.)).flex_none();
        left = left.child(div().w_full().child(search_input));
        if games.is_empty() {
            left = left.child(empty_card("No luas installed yet."));
        } else {
            let mut list = div()
                .id("builds-games")
                .flex()
                .flex_col()
                .gap(px(4.))
                .max_h(px(600.))
                .overflow_y_scroll();
            for g in &games {
                let active = selected == Some(g.app_id);
                let id = g.app_id;
                list = list.child(
                    card()
                        .id(SharedString::from(format!("build-game-{}", g.app_id)))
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
                            this.controller.builds_choose_game(id);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(theme::W_BOLD)
                                .text_color(theme::text_primary())
                                .truncate()
                                .child(g.name.clone()),
                        )
                        .child(meta_text(format!("App {}", g.app_id))),
                );
            }
            left = left.child(list);
        }
        split = split.child(left);

        let mut right = div().flex().flex_col().gap(px(10.)).flex_1().min_w_0();
        if let Some(game) = selected_game {
            let app_id = game.app_id;
            let counts = self.controller.builds.contents.as_ref().map(|c| {
                (
                    c.depot_count(),
                    c.dlc_count(),
                    c.active_pins.len(),
                    c.commented_pins.len(),
                )
            });
            let error = self.controller.builds.error.clone();
            let status = self.controller.builds.status.clone();
            let live_path = self.controller.core.vault().live_path(app_id);
            let variants = self.controller.builds.variants.clone();
            let active_hash = self.controller.builds.active_hash.clone();
            let selected_variant = self.controller.builds.selected_variant.clone();
            let preset_label = self.controller.builds.preset_label.clone();
            let editor_text = self.controller.builds.editor_text.clone();
            let editor_dirty = self.controller.builds.editor_dirty;

            let mut header = card_box().gap(px(8.)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .font_family(theme::font_heading())
                                    .text_size(px(20.))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(theme::text_primary())
                                    .child(game.name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(meta_text(format!("App ID: {app_id}")))
                                    .when_some(counts, |d, (deps, dlcs, pins, cpins)| {
                                        d.child(meta_text(format!(
                                            "· {deps} depots · {dlcs} DLC · {pins} pinned · {cpins} commented pins"
                                        )))
                                    }),
                            ),
                    )
                    .when_some(live_path, |d, live| {
                        d.child(
                            button_sm("builds-show-lua", ButtonKind::Glass, "Show .lua").on_click(
                                cx.listener(move |this, _, _, _| {
                                    this.controller.reveal_path(&live);
                                }),
                            ),
                        )
                    }),
            );

            // Variants row
            if !variants.is_empty() {
                let mut vr = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(3.))
                    .p(px(4.))
                    .rounded(px(18.))
                    .bg(theme::seg_track());
                for v in &variants {
                    let chosen = selected_variant.as_deref() == Some(v.hash.as_str());
                    let label = if active_hash.as_deref() == Some(v.hash.as_str()) {
                        format!("{} (active)", v.display_label())
                    } else {
                        v.display_label()
                    };
                    let hash = v.hash.clone();
                    vr = vr.child(
                        div()
                            .id(SharedString::from(format!("build-variant-{}", v.hash)))
                            .px(px(12.))
                            .py(px(6.))
                            .rounded_full()
                            .text_size(px(12.5))
                            .cursor_pointer()
                            .text_color(if chosen {
                                theme::text_bright()
                            } else {
                                theme::seg_text().into()
                            })
                            .when(chosen, |d| d.bg(theme::seg_active()))
                            .hover(|s| s.text_color(theme::text_bright()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.controller.builds_select_variant(Some(hash.clone()));
                                cx.notify();
                            }))
                            .child(label),
                    );
                }
                header = header.child(vr);
            }
            header = header.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        button_enabled(
                            "builds-apply",
                            ButtonKind::Primary,
                            "Apply",
                            selected_variant.is_some(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.controller.builds_apply_selected();
                            cx.notify();
                        })),
                    )
                    .child(
                        button_enabled(
                            "builds-delete",
                            ButtonKind::Glass,
                            "Delete",
                            selected_variant.is_some(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.controller.builds_delete_selected();
                            cx.notify();
                        })),
                    )
                    .child(div().w(px(180.)).child(self.bound_input(
                        "builds_preset",
                        &preset_label,
                        "Preset name…",
                        window,
                        cx,
                    )))
                    .child(
                        button_enabled(
                            "builds-rename",
                            ButtonKind::Glass,
                            "Rename",
                            selected_variant.is_some(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.controller.builds_rename_selected();
                            cx.notify();
                        })),
                    )
                    .child(
                        button("builds-save-preset", ButtonKind::Glass, "Save as preset").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.save_builds_editor(true);
                                cx.notify();
                            }),
                        ),
                    ),
            );
            if let Some(err) = error.clone() {
                header = header.child(error_banner(err));
            }
            if let Some(st) = status.clone() {
                header = header.child(success_banner(st));
            }
            right = right.child(header);

            // Lua editor
            let mut editor = card_box().gap(px(8.)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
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
                                    .child("Lua editor"),
                            )
                            .when(editor_dirty, |d| {
                                d.child(status_pill("UNSAVED", theme::warning()))
                            }),
                    )
                    .child(
                        button_sm("builds-save-live", ButtonKind::Primary, "Save live lua")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.save_builds_editor(false);
                                cx.notify();
                            })),
                    ),
            );
            editor = editor.child(help_text(
                "Edits are parsed as OpenSteamTool/LuaLoader dialect. Saving with Auto Update Apps on only comments setManifestid pins when installing downloads; raw saves keep your text exactly as written.",
            ));
            editor =
                editor.child(self.bound_textarea("builds_editor", &editor_text, 12, window, cx));
            right = right.child(editor);

            // Parsed entries
            if let Some(contents) = self.controller.builds.contents.clone() {
                let mut entries_card = card_box().gap(px(6.)).child(
                    div()
                        .text_size(px(14.5))
                        .font_weight(theme::W_BOLD)
                        .text_color(theme::text_primary())
                        .child("Depots & DLC in this lua"),
                );
                let mut table = div()
                    .id("builds-entries")
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .max_h(px(240.))
                    .overflow_y_scroll();
                for e in &contents.entries {
                    let kind = if e.has_key() {
                        ("DEPOT", theme::success())
                    } else if e.id == contents.base_app_id {
                        ("BASE", theme::accent())
                    } else {
                        ("DLC", theme::accent())
                    };
                    let pin_label = if e.manifest_id.is_some() {
                        format!("Pinned {}", e.manifest_id.clone().unwrap_or_default())
                    } else if e.commented_manifest_id.is_some() {
                        format!(
                            "Auto ({})",
                            e.commented_manifest_id.clone().unwrap_or_default()
                        )
                    } else {
                        "Latest".to_string()
                    };
                    let can_toggle_pin =
                        e.manifest_id.is_some() || e.commented_manifest_id.is_some();
                    let depot_id = e.id;
                    let depot_id2 = e.id;
                    table = table.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .py(px(3.))
                            .child(
                                div()
                                    .w(px(74.))
                                    .font_family(theme::font_mono())
                                    .text_size(px(11.5))
                                    .text_color(theme::text_primary())
                                    .child(e.id.to_string()),
                            )
                            .child(div().w(px(58.)).child(status_pill(kind.0, kind.1)))
                            .child(
                                button_sm_enabled(
                                    "builds-pin",
                                    ButtonKind::Glass,
                                    pin_label,
                                    can_toggle_pin,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.controller.builds_toggle_manifest_pin(depot_id);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                button_sm("builds-disable", ButtonKind::Ghost, "Disable").on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.controller.builds_toggle_addappid(depot_id2);
                                        cx.notify();
                                    }),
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
                for e in &contents.disabled_entries {
                    let depot_id = e.id;
                    table = table.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .py(px(3.))
                            .child(
                                div()
                                    .w(px(74.))
                                    .font_family(theme::font_mono())
                                    .text_size(px(11.5))
                                    .text_color(theme::text_dim())
                                    .child(e.id.to_string()),
                            )
                            .child(
                                div()
                                    .w(px(58.))
                                    .child(status_pill("DISABLED", theme::text_muted())),
                            )
                            .child(
                                button_sm("builds-enable", ButtonKind::Glass, "Enable").on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.controller.builds_toggle_addappid(depot_id);
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .text_color(theme::text_dim())
                                    .child(e.comment.clone().unwrap_or_default()),
                            ),
                    );
                }
                entries_card = entries_card.child(table);
                right = right.child(entries_card);
            }

            // Depot metadata
            let depot_info = self.controller.builds.depot_info.clone();
            let depot_loading = self.controller.builds.depot_loading;
            let selected_depots = self.controller.builds.selected_depots.clone();
            let fetching = self.controller.builds.fetching_manifests;
            let manifest_status = self.controller.builds.manifest_status.clone();
            let out_dir = self.controller.builds.depot_out_dir.clone();
            let lua_ids: std::collections::HashSet<i64> = self
                .controller
                .builds
                .contents
                .as_ref()
                .map(|c| c.entries.iter().map(|e| e.id).collect())
                .unwrap_or_default();
            let mut meta_card = card_box().gap(px(8.)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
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
                                    .child("Steam depot metadata"),
                            )
                            .when_some(
                                depot_info.as_ref().and_then(|i| i.public_build_id.clone()),
                                |d, build| {
                                    d.child(status_pill(
                                        format!("Public build {build}"),
                                        theme::accent(),
                                    ))
                                },
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .when(fetching, |d| d.child(meta_text("Fetching…")))
                            .child(
                                button_sm_enabled(
                                    "builds-fetch",
                                    ButtonKind::Glass,
                                    "Fetch selected manifests",
                                    !selected_depots.is_empty() && !fetching,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.controller.fetch_selected_depot_manifests();
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                button_sm_enabled(
                                    "builds-download",
                                    ButtonKind::Primary,
                                    "Download selected depots",
                                    !selected_depots.is_empty(),
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.controller.builds_download_selected_depots();
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            );
            meta_card = meta_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .w(px(54.))
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child("Save to"),
                    )
                    .child(div().flex_1().child(self.bound_input(
                        "builds_out_dir",
                        &out_dir,
                        "Output folder",
                        window,
                        cx,
                    )))
                    .child(
                        button_sm("builds-open-out", ButtonKind::Ghost, "Show folder").on_click(
                            cx.listener(|this, _, _, _| {
                                this.controller.builds_open_out_dir();
                            }),
                        ),
                    ),
            );
            if let Some(status) = manifest_status {
                meta_card = meta_card.child(meta_text(status));
            }
            if depot_loading {
                meta_card = meta_card.child(meta_text("Loading depot info…"));
            } else if let Some(info) = depot_info {
                meta_card = meta_card.child(help_text(
                    "Select depots and download their content with DepotDownloaderMod into the Save to folder. Manifests are fetched automatically if missing.",
                ));
                if !info.launch_exes.is_empty() {
                    meta_card = meta_card.child(meta_text(format!(
                        "Launch executables: {}",
                        info.launch_exes.join(", ")
                    )));
                }
                let mut table = div()
                    .id("builds-depots")
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .max_h(px(280.))
                    .overflow_y_scroll();
                table = table.child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .px(px(4.))
                        .py(px(4.))
                        .text_size(px(11.))
                        .text_color(theme::text_muted())
                        .child(div().w(px(22.)).child(""))
                        .child(div().w(px(150.)).child("DEPOT"))
                        .child(div().w(px(68.)).child("SIZE"))
                        .child(div().w(px(120.)).child("OS / LANG"))
                        .child(div().w(px(140.)).child("PUBLIC MANIFEST"))
                        .child(div().w(px(70.)).child("IN LUA")),
                );
                for d in &info.depots {
                    let selected_d = selected_depots.contains(&d.id);
                    let mut label = d.id.to_string();
                    if let Some(dlc) = d.dlc_app_id {
                        label.push_str(&format!(" (DLC {dlc})"));
                    }
                    if d.is_shared {
                        label.push_str(" (shared)");
                    }
                    let depot_id = d.id;
                    let os_lang = format!(
                        "{}{}",
                        d.os.as_deref().map(pretty_os).unwrap_or_default(),
                        d.language
                            .as_ref()
                            .map(|l| if d.os.is_some() {
                                format!(" · {l}")
                            } else {
                                l.clone()
                            })
                            .unwrap_or_default()
                    );
                    table = table.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .px(px(4.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .hover(|s| s.bg(theme::ink_a(0.03)))
                            .child(div().w(px(22.)).child(checkbox_small(
                                SharedString::from(format!("build-depot-{}", d.id)),
                                selected_d,
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    this.controller.builds_toggle_depot_selection(depot_id);
                                    cx.notify();
                                }),
                            )))
                            .child(
                                div()
                                    .w(px(150.))
                                    .font_family(theme::font_mono())
                                    .text_size(px(11.5))
                                    .text_color(theme::text_primary())
                                    .child(label),
                            )
                            .child(
                                div()
                                    .w(px(68.))
                                    .text_size(px(11.5))
                                    .text_color(theme::text_muted())
                                    .child(format_size_mb(d.size)),
                            )
                            .child(
                                div()
                                    .w(px(120.))
                                    .text_size(px(11.5))
                                    .text_color(theme::text_muted())
                                    .child(os_lang),
                            )
                            .child(
                                div()
                                    .w(px(140.))
                                    .font_family(theme::font_mono())
                                    .text_size(px(11.))
                                    .text_color(theme::text_dim())
                                    .truncate()
                                    .child(
                                        d.public_manifest_id.clone().unwrap_or_else(|| "-".into()),
                                    ),
                            )
                            .child(if lua_ids.contains(&d.id) {
                                status_pill("YES", theme::success()).into_any_element()
                            } else {
                                status_pill("MISSING", theme::text_muted()).into_any_element()
                            }),
                    );
                }
                meta_card = meta_card.child(table);
            } else {
                meta_card = meta_card.child(meta_text(
                    "Couldn't load depot info (offline or unknown app).",
                ));
            }
            right = right.child(meta_card);
        } else {
            right = right.child(
                card_box()
                    .gap(px(8.))
                    .child(help_text("Select an installed game on the left."))
                    .child(
                        button("builds-goto-manage", ButtonKind::Primary, "Go to Installed")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.set_page(Page::Manage);
                                cx.notify();
                            })),
                    ),
            );
        }
        split = split.child(right);
        content = content.child(split);
        let _ = LuaVault::new;
        page_scroll("builds-scroll", content).into_any_element()
    }
}
