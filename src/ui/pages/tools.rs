use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::widgets::*;
use super::super::{theme, AppView};
use crate::appinfo;
use crate::controller::{Page, ToolsTab};
use crate::freebooter;
use crate::playtime;
use crate::steam;

impl AppView {
    pub fn page_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let games = self.controller.tools.games.clone();
        let selected = self.controller.tools.selected;
        let tab = self.controller.tools.tab;
        let selected_name = selected.and_then(|id| {
            games
                .iter()
                .find(|g| g.app_id == id)
                .map(|g| g.name.clone())
        });
        let status = self.controller.tools.status.clone();
        let error = self.controller.tools.error.clone();
        let account_id = self.controller.tools.account_id;

        let mut content = div().flex().flex_col().gap(px(12.)).child(page_header(
            "Tools",
            "Playtime, achievements, stats, launch options and SteamStub DRM removal",
        ));

        let mut split = div().flex().gap(px(12.)).items_start();

        // Left game list
        let mut left = div().flex().flex_col().gap(px(4.)).w(px(260.)).flex_none();
        if games.is_empty() {
            left = left.child(empty_card("No luas installed yet."));
        } else {
            let mut list = div()
                .id("tools-games-list")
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
                        .id(SharedString::from(format!("tool-game-{}", g.app_id)))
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
                            this.controller.select_tool_game(id);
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
        if let (Some(app_id), Some(name)) = (selected, selected_name) {
            let weak_tab = cx.entity().downgrade();
            let tab_items = vec![
                (ToolsTab::Playtime, "Playtime"),
                (ToolsTab::Achievements, "Achievements"),
                (ToolsTab::Stats, "Stats"),
                (ToolsTab::Launch, "Launch options"),
                (ToolsTab::Drm, "SteamStub"),
            ];
            let mut head = card_box().gap(px(8.)).child(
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
                                    .child(name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(meta_text(format!("App ID: {app_id}")))
                                    .when_some(account_id, |d, acct| {
                                        d.child(meta_text(format!("· Steam account: {acct}")))
                                    }),
                            ),
                    )
                    .child(
                        button_sm("tools-back", ButtonKind::Ghost, "Installed").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.set_page(Page::Manage);
                                cx.notify();
                            }),
                        ),
                    ),
            );
            head = head.child(tabs("tools-tabs", &tab_items, tab, move |value, _, cx| {
                weak_tab
                    .update(cx, |this, cx| {
                        this.controller.tools_set_tab(value);
                        cx.notify();
                    })
                    .ok();
            }));
            right = right.child(head);
            if let Some(err) = error.clone() {
                right = right.child(error_banner(err));
            }
            if let Some(st) = status.clone() {
                right = right.child(success_banner(st));
            }

            match tab {
                ToolsTab::Playtime => {
                    let hours = self.controller.tools.edit_hours.clone();
                    let playtime = self.controller.tools.playtime;
                    let mut body = card_box().gap(px(8.)).child(
                        div()
                            .text_size(px(15.))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::text_primary())
                            .child("Playtime"),
                    );
                    match playtime {
                        Some(mins) => {
                            body = body.child(help_text(format!(
                                "Current playtime: {} h {} min",
                                mins / 60,
                                mins % 60
                            )));
                        }
                        None => {
                            body =
                                body.child(help_text("No playtime recorded yet for this account."));
                        }
                    }
                    body = body.child(labeled(
                        "Hours played",
                        input_box(
                            &self.input("tools_hours", &hours, "0.00", window, cx),
                            false,
                        ),
                    ));
                    self.sync_input("tools_hours", &hours, window, cx);
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                button("tools-hours-save", ButtonKind::Primary, "Save").on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.controller.save_playtime_hours();
                                        cx.notify();
                                    }),
                                ),
                            )
                            .when_some(
                                self.controller
                                    .core
                                    .valid_steam_root()
                                    .and_then(|root| playtime::localconfig_path(&root)),
                                |d, path| {
                                    let parent = path
                                        .parent()
                                        .map(|p| p.to_path_buf())
                                        .unwrap_or(path.clone());
                                    d.child(
                                        button("tools-hours-open", ButtonKind::Ghost, "Show file")
                                            .on_click(cx.listener(move |this, _, _, _| {
                                                this.controller.reveal_path(&parent);
                                            })),
                                    )
                                },
                            ),
                    );
                    right = right.child(body);
                }
                ToolsTab::Achievements => {
                    let snapshot = self.controller.tools.snapshot.clone();
                    let stats_loading = self.controller.tools.stats_loading;
                    let search = self.controller.tools.achievement_search.clone();
                    let has_changes = self.controller.tools_has_stat_changes();
                    let mut body = card_box().gap(px(8.));
                    if stats_loading {
                        body = body.child(meta_text("Loading achievement schema…"));
                    } else if let Some(snapshot) = snapshot {
                        if snapshot.achievements.is_empty() {
                            body = body.child(meta_text("This game has no achievements."));
                        } else {
                            body = body.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::text_primary())
                                            .child(format!(
                                                "Achievements ({})",
                                                snapshot.achievements.len()
                                            )),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(div().w(px(200.)).child(self.bound_input(
                                                "tools_ach_search",
                                                &search,
                                                "Search achievements",
                                                window,
                                                cx,
                                            )))
                                            .child(
                                                button_sm(
                                                    "tools-unlock-all",
                                                    ButtonKind::Glass,
                                                    "Unlock all",
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.controller.tools_bulk_achievements(true);
                                                    cx.notify();
                                                })),
                                            )
                                            .child(
                                                button_sm(
                                                    "tools-lock-all",
                                                    ButtonKind::Glass,
                                                    "Lock all",
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.controller.tools_bulk_achievements(false);
                                                    cx.notify();
                                                })),
                                            )
                                            .child(
                                                button_sm_enabled(
                                                    "tools-ach-save",
                                                    ButtonKind::Primary,
                                                    "Save changes",
                                                    has_changes,
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.controller.tools_request_save_stats();
                                                    cx.notify();
                                                })),
                                            )
                                            .child(
                                                button_sm(
                                                    "tools-ach-revert",
                                                    ButtonKind::Glass,
                                                    "Revert",
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.controller.reload_tool_snapshot(app_id);
                                                    cx.notify();
                                                })),
                                            ),
                                    ),
                            );
                            let query = search.trim().to_lowercase();
                            let mut list = div()
                                .id("tools-achievements")
                                .flex()
                                .flex_col()
                                .gap(px(5.))
                                .max_h(px(420.))
                                .overflow_y_scroll();
                            let mut visible = 0usize;
                            for a in &snapshot.achievements {
                                if !query.is_empty()
                                    && !a.name.to_lowercase().contains(&query)
                                    && !a.description.to_lowercase().contains(&query)
                                    && !a.api_name.to_lowercase().contains(&query)
                                {
                                    continue;
                                }
                                visible += 1;
                                let effective = self
                                    .controller
                                    .tools
                                    .achievement_edits
                                    .get(&a.api_name)
                                    .copied()
                                    .unwrap_or(a.unlocked);
                                let api_name = a.api_name.clone();
                                let original = a.unlocked;
                                let row = div()
                                    .flex()
                                    .items_start()
                                    .gap(px(10.))
                                    .p(px(10.))
                                    .rounded(px(10.))
                                    .bg(theme::ink_a(0.025))
                                    .border_1()
                                    .border_color(theme::row_separator())
                                    .child(checkbox_small(
                                        SharedString::from(format!("ach-{}", a.api_name)),
                                        effective,
                                        a.protected,
                                        cx.listener(move |this, _, _, cx| {
                                            this.controller.tools_toggle_achievement(
                                                &api_name, original, !effective,
                                            );
                                            cx.notify();
                                        }),
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.))
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_wrap()
                                                    .items_center()
                                                    .gap(px(6.))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.))
                                                            .font_weight(theme::W_BOLD)
                                                            .text_color(if effective {
                                                                theme::success()
                                                            } else {
                                                                theme::text_primary()
                                                            })
                                                            .child(a.name.clone()),
                                                    )
                                                    .when(a.hidden, |d| {
                                                        d.child(status_pill(
                                                            "HIDDEN",
                                                            theme::text_muted(),
                                                        ))
                                                    })
                                                    .when(a.protected, |d| {
                                                        d.child(status_pill(
                                                            "PROTECTED",
                                                            theme::warning(),
                                                        ))
                                                    }),
                                            )
                                            .when(
                                                !(a.hidden && !effective)
                                                    && !a.description.is_empty(),
                                                |d| {
                                                    d.child(
                                                        div()
                                                            .text_size(px(11.5))
                                                            .text_color(theme::text_muted())
                                                            .child(a.description.clone()),
                                                    )
                                                },
                                            )
                                            .when_some(a.progress.clone(), |d, p| {
                                                let span = (p.max_val - p.min_val).max(1.0);
                                                let frac = ((p.value - p.min_val) / span)
                                                    .clamp(0.0, 1.0)
                                                    as f32;
                                                d.child(
                                                    div().w(px(220.)).child(progress_bar(
                                                        frac,
                                                        Some(
                                                            format!(
                                                                "{:.0} / {:.0}",
                                                                p.value, p.max_val
                                                            )
                                                            .into(),
                                                        ),
                                                    )),
                                                )
                                            })
                                            .when_some(a.unlocked_at, |d, ts| {
                                                if let Some(dt) =
                                                    chrono::DateTime::from_timestamp(ts, 0)
                                                {
                                                    d.child(meta_text(format!(
                                                        "Unlocked {}",
                                                        dt.format("%Y-%m-%d %H:%M")
                                                    )))
                                                } else {
                                                    d
                                                }
                                            }),
                                    );
                                list = list.child(row);
                            }
                            if visible == 0 {
                                body = body.child(meta_text("No achievements match your search."));
                            } else {
                                body = body.child(list);
                            }
                        }
                    } else {
                        body = body.child(meta_text("Select a game on the left."));
                    }
                    right = right.child(body);
                }
                ToolsTab::Stats => {
                    let snapshot = self.controller.tools.snapshot.clone();
                    let stats_loading = self.controller.tools.stats_loading;
                    let has_changes = self.controller.tools_has_stat_changes();
                    let mut body = card_box().gap(px(8.));
                    if stats_loading {
                        body = body.child(meta_text("Loading stats…"));
                    } else if let Some(snapshot) = snapshot {
                        if !snapshot.has_schema {
                            body = body.child(help_text(
                                "Steam hasn't downloaded this game's stats schema yet. Launch the game once in Steam and come back.",
                            ));
                        } else if snapshot.stats.is_empty() {
                            body = body.child(meta_text("This game has no stats to edit."));
                        } else {
                            body = body.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::text_primary())
                                            .child(format!("Stats ({})", snapshot.stats.len())),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                button_sm_enabled(
                                                    "tools-stats-save",
                                                    ButtonKind::Primary,
                                                    "Save changes",
                                                    has_changes,
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.controller.tools_request_save_stats();
                                                    cx.notify();
                                                })),
                                            )
                                            .child(
                                                button_sm(
                                                    "tools-stats-revert",
                                                    ButtonKind::Glass,
                                                    "Revert",
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.controller.reload_tool_snapshot(app_id);
                                                    cx.notify();
                                                })),
                                            ),
                                    ),
                            );
                            let mut list = div()
                                .id("tools-stats")
                                .flex()
                                .flex_col()
                                .gap(px(5.))
                                .max_h(px(420.))
                                .overflow_y_scroll();
                            for stat in &snapshot.stats {
                                let desired = self
                                    .controller
                                    .tools
                                    .stat_inputs
                                    .get(&stat.stat_id)
                                    .cloned()
                                    .unwrap_or_else(|| {
                                        if stat.is_float {
                                            format!("{}", stat.value)
                                        } else {
                                            format!("{}", stat.value.round() as i64)
                                        }
                                    });
                                let key = format!("tools_stat:{}", stat.stat_id);
                                let field = self.bound_input(&key, &desired, "", window, cx);
                                list = list.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.))
                                        .py(px(4.))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .flex_1()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .text_color(theme::text_primary())
                                                        .child(stat.display_name.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .font_family(theme::font_mono())
                                                        .text_size(px(10.5))
                                                        .text_color(theme::text_dim())
                                                        .child(stat.api_name.clone()),
                                                ),
                                        )
                                        .child(div().w(px(170.)).child(field)),
                                );
                            }
                            body = body.child(list);
                        }
                    } else {
                        body = body.child(meta_text("Select a game on the left."));
                    }
                    right = right.child(body);
                }
                ToolsTab::Launch => {
                    let launch_loading = self.controller.tools.launch_loading;
                    let launch_state = self.controller.tools.launch_state.clone();
                    let launch_edit = self.controller.tools.launch_edit.clone();
                    let mut body = card_box().gap(px(8.));
                    if launch_loading {
                        body = body.child(meta_text("Reading Steam's app cache…"));
                    } else if let Some(state) = launch_state {
                        body = body.child(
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
                                                .text_size(px(15.))
                                                .font_weight(theme::W_BOLD)
                                                .text_color(theme::text_primary())
                                                .child("Launch options"),
                                        )
                                        .when(state.is_modded, |d| {
                                            d.child(status_pill("MODIFIED", theme::warning()))
                                        }),
                                )
                                .child(
                                    button_sm(
                                        "tools-restore-all",
                                        ButtonKind::Ghost,
                                        "Restore all games",
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.controller.tools_restore_all_launch_confirm();
                                            cx.notify();
                                        },
                                    )),
                                ),
                        );
                        body = body.child(help_text(
                            "Steam only reads launch options when it starts. Apply will offer to restart Steam if it is running.",
                        ));
                        if let Some(dir) = &state.install_dir {
                            body = body.child(meta_text(format!("Install path: {dir}")));
                        }
                        body = body.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    button_sm("launch-add", ButtonKind::Glass, "Add option")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.controller.tools_add_launch_option();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    button_sm("launch-save", ButtonKind::Primary, "Save & apply")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.controller.tools_save_launch_options();
                                            cx.notify();
                                        })),
                                )
                                .when(state.is_modded, |d| {
                                    d.child(
                                        button_sm(
                                            "launch-restore",
                                            ButtonKind::Glass,
                                            "Restore original",
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.controller.tools_restore_launch_confirm();
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                }),
                        );
                        if launch_edit.is_empty() {
                            body = body.child(meta_text("No launch options for this game."));
                        }
                        let count = launch_edit.len();
                        let mut list = div()
                            .id("tools-launch")
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .max_h(px(460.))
                            .overflow_y_scroll();
                        for (i, opt) in launch_edit.iter().enumerate() {
                            let idx = i;
                            let mut opt_card = card_box().gap(px(6.)).child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::accent())
                                            .child(format!("Option {}", opt.index)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.))
                                            .child(
                                                button_sm_enabled(
                                                    "launch-up",
                                                    ButtonKind::Glass,
                                                    "Up",
                                                    i > 0,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.controller
                                                        .tools_move_launch_option(idx, true);
                                                    cx.notify();
                                                })),
                                            )
                                            .child(
                                                button_sm_enabled(
                                                    "launch-down",
                                                    ButtonKind::Glass,
                                                    "Down",
                                                    i + 1 < count,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.controller
                                                        .tools_move_launch_option(idx, false);
                                                    cx.notify();
                                                })),
                                            )
                                            .child(
                                                button_sm_enabled(
                                                    "launch-del",
                                                    ButtonKind::Danger,
                                                    "Delete",
                                                    count > 1,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.controller.tools_delete_launch_option(idx);
                                                    cx.notify();
                                                })),
                                            ),
                                    ),
                            );
                            let fields: [(&str, &str, &str); 9] = [
                                ("executable", "Executable", "game.exe"),
                                ("arguments", "Arguments", "-windowed"),
                                ("working_dir", "Working directory", "(game folder)"),
                                ("description", "Label", "Shown in Steam's play menu"),
                                ("kind", "Type", "default / option1"),
                                ("os_list", "OS", "windows, macos, linux"),
                                ("os_arch", "Arch", "32 / 64"),
                                ("beta_key", "Only on branch", "beta"),
                                ("owns_dlc", "Only if DLC owned", "App ID"),
                            ];
                            for (field, label, placeholder) in fields {
                                let value = match field {
                                    "executable" => opt.executable.clone(),
                                    "arguments" => opt.arguments.clone(),
                                    "working_dir" => opt.working_dir.clone(),
                                    "description" => opt.description.clone(),
                                    "kind" => opt.kind.clone(),
                                    "os_list" => opt.os_list.clone(),
                                    "os_arch" => opt.os_arch.clone(),
                                    "beta_key" => opt.beta_key.clone(),
                                    "owns_dlc" => opt.owns_dlc.clone(),
                                    _ => String::new(),
                                };
                                let key = format!("launch:{}:{}", i, field);
                                let input = self.bound_input(&key, &value, placeholder, window, cx);
                                opt_card = opt_card.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .w(px(130.))
                                                .text_size(px(11.5))
                                                .text_color(theme::text_muted())
                                                .child(label),
                                        )
                                        .child(div().flex_1().min_w_0().child(input)),
                                );
                            }
                            list = list.child(opt_card);
                        }
                        body = body.child(list);
                    } else {
                        body = body.child(help_text(
                            "Steam has no cached info for this game yet. Launch Steam once, then try again.",
                        ))
                        .child(
                            button_sm("launch-refresh", ButtonKind::Glass, "Refresh").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.controller.reload_tool_launch(app_id);
                                    cx.notify();
                                }),
                            ),
                        );
                    }
                    right = right.child(body);
                }
                ToolsTab::Drm => {
                    let installed = freebooter::installed();
                    let install_dir = self
                        .controller
                        .core
                        .valid_steam_root()
                        .and_then(|root| steam::get_install_dir(&root, app_id));
                    let mut body = card_box().gap(px(8.)).child(
                        div()
                            .text_size(px(15.))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::text_primary())
                            .child("SteamStub DRM removal"),
                    );
                    body = body.child(help_text(
                        "steam-freebooter strips SteamStub v3 wrappers from SteamStore-protected .exe files automatically at startup and before launch. You can also run the same Rust unpacker right now; the first pass keeps a .steamstub-backup copy next to each modified executable.",
                    ));
                    body = body.child(
                        div()
                            .text_size(px(12.))
                            .text_color(if installed {
                                theme::success()
                            } else {
                                theme::warning()
                            })
                            .child(format!(
                                "Backend: {}",
                                if installed {
                                    "steam-freebooter detected (automatic on launch + manual below)"
                                } else {
                                    "manual only (steam-freebooter not installed)"
                                }
                            )),
                    );
                    match install_dir {
                        Some(dir) => {
                            body =
                                body.child(meta_text(format!("Install folder: {}", dir.display())));
                            let backups = freebooter::count_steamstub_backups(&dir);
                            if backups > 0 {
                                body = body.child(meta_text(format!(
                                    "{backups} .steamstub-backup file(s) from earlier passes"
                                )));
                            }
                            let game_name = name.clone();
                            body = body.child(
                                button(
                                    "tools-drm-run",
                                    ButtonKind::Primary,
                                    "Remove SteamStub DRM now",
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.controller.tools_remove_steamstub_confirm(
                                            app_id,
                                            game_name.clone(),
                                        );
                                        cx.notify();
                                    },
                                )),
                            );
                        }
                        None => {
                            body = body.child(
                                div().text_size(px(12.)).text_color(theme::warning()).child(
                                    "Game folder not found. Install the game through Steam first.",
                                ),
                            );
                        }
                    }
                    right = right.child(body);
                }
            }
        } else {
            right = right.child(
                card_box().gap(px(8.)).child(help_text(
                    "Pick a game on the left to manage its depots, achievements, stats, launch options and playtime.",
                )).child(
                    button("tools-goto-manage", ButtonKind::Primary, "Go to Installed").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.controller.set_page(Page::Manage);
                            cx.notify();
                        }),
                    ),
                ),
            );
        }
        split = split.child(right);
        content = content.child(split);
        let _ = appinfo::read_state;
        page_scroll("tools-scroll", content).into_any_element()
    }
}
