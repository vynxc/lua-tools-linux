use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::widgets::*;
use super::super::{theme, AppView};
use crate::freebooter;
use crate::steam::{self, LoaderHint};

impl AppView {
    pub fn page_mode(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.controller.core.settings.selected_mode();
        let loader = self.controller.mode.loader;
        let sf = self.controller.mode.sf_status.clone();
        let busy = self.controller.mode.busy;
        let error = self.controller.mode.error.clone();
        let entries = freebooter::read_entries();
        let config_path = freebooter::config_path();
        let log_path = freebooter::log_path();
        let data_dir = freebooter::data_dir();
        let lua_dir = freebooter::lua_dir();
        let cloud = freebooter::cloud_endpoint();

        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(page_header(
                "Steam",
                "steam-freebooter is the native Linux loader and DRM backend",
            ))
            .child(info_banner(
                "Lua files and manifests work with any supported loader. With steam-freebooter active, luas live in ~/.config/steam-freebooter/lua, games are mirrored into config.yaml and changes hot-reload live.",
            ));

        // steam-freebooter card
        let mut sf_status_line = if busy {
            "Working…".to_string()
        } else if sf.managed {
            format!(
                "Installed {} · SteamRT3 steamrt64/steam injection enabled",
                sf.version
                    .clone()
                    .unwrap_or_else(|| "bundled 64-bit runtime".into())
            )
        } else if sf.dev_layout {
            let base = if sf.has_injector_64 {
                "Dev build installed (managed from its source tree)"
            } else {
                "Dev build lacks the 64-bit injector required by current SteamRT3 — update freebooter-core and reinstall"
            };
            format!(
                "{base}{}",
                sf.latest
                    .as_ref()
                    .map(|l| format!(" · latest public: {l}"))
                    .unwrap_or_default()
            )
        } else if sf.offline {
            "Installed · update check offline".to_string()
        } else if sf.update_available {
            format!(
                "Installed {} · update available: {}",
                sf.version.clone().unwrap_or_else(|| "?".into()),
                sf.latest.clone().unwrap_or_default()
            )
        } else if sf.installed {
            format!(
                "Legacy public fallback installed {}{} · install the bundled runtime to upgrade for SteamRT3",
                sf.version
                    .clone()
                    .unwrap_or_else(|| "(no version marker)".into()),
                sf.latest
                    .as_ref()
                    .map(|l| format!(" · latest {l}"))
                    .unwrap_or_default()
            )
        } else {
            sf.latest
                .as_ref()
                .map(|l| format!("Available: {l}"))
                .unwrap_or_else(|| "Not installed".into())
        };
        if sf_status_line.is_empty() {
            sf_status_line = "Not installed".into();
        }

        let mut sf_head = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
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
                                    .font_family(theme::font_heading())
                                    .text_size(px(18.))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(theme::text_primary())
                                    .child("steam-freebooter"),
                            )
                            .when(selected.as_deref() == Some("SteamFreebooter"), |d| {
                                d.child(status_pill("ACTIVE", theme::success()))
                            })
                            .when(sf.dev_layout, |d| {
                                d.child(status_pill("DEV BUILD", theme::accent()))
                            })
                            .when(!sf.dev_layout && sf.managed, |d| {
                                d.child(status_pill("BUNDLED RUNTIME", theme::accent()))
                            })
                            .when(!sf.dev_layout && !sf.managed && sf.installed, |d| {
                                d.child(status_pill("DETECTED", theme::accent()))
                            })
                            .when(!sf.installed, |d| {
                                d.child(status_pill("NOT INSTALLED", theme::text_muted()))
                            })
                            .when(sf.installed && sf.has_injector_64, |d| {
                                d.child(status_pill("64-BIT READY", theme::success()))
                            })
                            .when(sf.installed && !sf.has_injector_64, |d| {
                                d.child(status_pill("64-BIT MISSING", theme::danger_text()))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(18.))
                            .text_color(theme::text_muted())
                            .child("Native Linux Rust backend: Lua hot-reload, manifest and key injection, SteamStub DRM removal, tickets, offline achievements cache, cloud RPC and EOS proxy."),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(if sf.update_available {
                                theme::warning()
                            } else {
                                theme::text_primary()
                            })
                            .child(sf_status_line),
                    )
                    .when_some(error, |d, e| d.child(error_banner(e))),
            );

        let weak_choose = cx.entity().downgrade();
        let weak_refresh = cx.entity().downgrade();
        let weak_install = cx.entity().downgrade();
        let weak_uninstall = cx.entity().downgrade();
        let mut controls = div().flex().flex_wrap().items_center().gap(px(6.));
        if selected.as_deref() != Some("SteamFreebooter") {
            controls = controls.child(
                button_enabled(
                    "mode-switch-sf",
                    ButtonKind::Glass,
                    "Switch to this",
                    sf.installed || loader == LoaderHint::SteamFreebooter,
                )
                .on_click(move |_, _, cx| {
                    weak_choose
                        .update(cx, |this, cx| {
                            this.controller.choose_mode("SteamFreebooter".into());
                            cx.notify();
                        })
                        .ok();
                }),
            );
        }
        if busy {
            controls = controls.child(meta_text("Working…"));
        } else {
            controls = controls.child(
                button_sm("mode-check", ButtonKind::Glass, "Check for updates").on_click(
                    move |_, _, cx| {
                        weak_refresh
                            .update(cx, |this, cx| {
                                this.controller.mode.busy = false;
                                this.controller.refresh_mode_status();
                                cx.notify();
                            })
                            .ok();
                    },
                ),
            );
            if sf.dev_layout {
                controls = controls.child(meta_text("Bundled install disabled (dev build)"));
            } else if sf.installed {
                controls = controls.child(
                    button_sm("mode-uninstall", ButtonKind::Danger, "Uninstall").on_click(
                        move |_, _, cx| {
                            weak_uninstall
                                .update(cx, |this, cx| {
                                    this.controller.uninstall_steam_freebooter();
                                    cx.notify();
                                })
                                .ok();
                        },
                    ),
                );
                let label = if sf.update_available {
                    "Update"
                } else if sf.managed {
                    "Reinstall"
                } else if freebooter::public_layout_present() {
                    "Install bundled runtime"
                } else {
                    "Reinstall"
                };
                controls = controls.child(
                    button_sm("mode-install", ButtonKind::Primary, label).on_click(
                        move |_, _, cx| {
                            weak_install
                                .update(cx, |this, cx| {
                                    this.controller.start_steam_freebooter_install();
                                    cx.notify();
                                })
                                .ok();
                        },
                    ),
                );
            } else {
                controls = controls.child(
                    button_sm("mode-install", ButtonKind::Primary, "Install").on_click(
                        move |_, _, cx| {
                            weak_install
                                .update(cx, |this, cx| {
                                    this.controller.start_steam_freebooter_install();
                                    cx.notify();
                                })
                                .ok();
                        },
                    ),
                );
            }
        }
        sf_head = sf_head.child(controls);

        // Paths
        let paths: Vec<(&str, std::path::PathBuf)> = {
            let mut v = Vec::new();
            if let Some(launcher) = &sf.launcher {
                v.push(("Launcher", launcher.clone()));
            } else {
                v.push(("Data dir", data_dir.clone()));
            }
            if sf.has_injector_64 {
                v.push(("64-bit injector", freebooter::lib64_injector_path()));
            }
            if sf.has_injector_32 {
                v.push(("32-bit injector", freebooter::lib32_injector_path()));
            }
            v.push(("Lua folder", lua_dir.clone()));
            v.push(("Config", config_path.clone()));
            v.push(("Log", log_path.clone()));
            v
        };
        let mut path_grid = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .pt(px(8.))
            .border_t_1()
            .border_color(theme::row_separator());
        for (label, path) in paths {
            let p = path.clone();
            path_grid = path_grid.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .py(px(2.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme::text_muted())
                            .child(label),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .font_family(theme::font_mono())
                                    .text_size(px(11.))
                                    .text_color(theme::text_primary())
                                    .truncate()
                                    .child(path.display().to_string()),
                            )
                            .child(
                                button_sm("mode-path-open", ButtonKind::Ghost, "Open").on_click(
                                    cx.listener(move |this, _, _, _| {
                                        this.controller.reveal_path(&p);
                                    }),
                                ),
                            ),
                    ),
            );
        }
        content = content.child(card_box().gap(px(8.)).child(sf_head).child(path_grid));

        // Config card
        if sf.installed || config_path.exists() {
            let cfg = sf.config.clone();
            let mut cfg_card = card_box()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(theme::W_BOLD)
                        .text_color(theme::text_primary())
                        .child("steam-freebooter config.yaml"),
                )
                .child(help_text(
                    "Changes are written atomically; steam-freebooter hot-reloads config.yaml within a second. Existing entries and flags are preserved.",
                ))
                .child(switch_row(
                    "mode-family",
                    "Disable family share lock",
                    None,
                    cfg.disable_family_share_lock,
                    cx.listener(move |this, _, _, cx| {
                        this.controller
                            .set_mode_setting_bool("disable_family_share_lock", !cfg.disable_family_share_lock);
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "mode-not-owned",
                    "Play not-owned games",
                    None,
                    cfg.play_not_owned_games,
                    cx.listener(move |this, _, _, cx| {
                        this.controller
                            .set_mode_setting_bool("play_not_owned_games", !cfg.play_not_owned_games);
                        cx.notify();
                    }),
                ))
                .child(switch_row(
                    "mode-extended",
                    "Extended logging",
                    None,
                    cfg.extended_logging,
                    cx.listener(move |this, _, _, cx| {
                        this.controller
                            .set_mode_setting_bool("extended_logging", !cfg.extended_logging);
                        cx.notify();
                    }),
                ));
            let weak_log = cx.entity().downgrade();
            let levels: Vec<(u8, String)> = (1u8..=4).map(|l| (l, l.to_string())).collect();
            cfg_card = cfg_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .py(px(8.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme::text_primary())
                            .child("Log level"),
                    )
                    .child(tabs(
                        "mode-log-level",
                        &levels,
                        cfg.log_level,
                        move |level, _, cx| {
                            weak_log
                                .update(cx, |this, cx| {
                                    this.controller.set_mode_log_level(level);
                                    cx.notify();
                                })
                                .ok();
                        },
                    )),
            );
            cfg_card = cfg_card.child(meta_text(format!(
                "Hubcap key in config: {} · Ryuu key: {}",
                if cfg.has_hubcap_key {
                    "synced"
                } else {
                    "not set"
                },
                if cfg.has_ryuu_key { "set" } else { "not set" }
            )));
            cfg_card = cfg_card.child(meta_text(format!("Cloud RPC endpoint: {cloud}")));
            cfg_card = cfg_card.child(divider());
            cfg_card = cfg_card.child(
                div()
                    .text_size(px(13.))
                    .font_weight(theme::W_BOLD)
                    .text_color(theme::text_primary())
                    .child(format!(
                        "Entries ({} steam, {} non-steam)",
                        cfg.steam_entries, cfg.non_steam_entries
                    )),
            );
            if entries.is_empty() {
                cfg_card = cfg_card.child(meta_text(
                    "No entries yet. Adding a game writes its entry here automatically.",
                ));
            } else {
                let mut list = div()
                    .id("mode-entries")
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .max_h(px(240.))
                    .overflow_y_scroll();
                for entry in &entries {
                    let e = entry.clone();
                    let mut row = div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .py(px(4.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::text_primary())
                                .child(format!(
                                    "{} · {}",
                                    entry
                                        .name
                                        .clone()
                                        .unwrap_or_else(|| format!("App {}", entry.id)),
                                    entry.id
                                )),
                        );
                    if entry.is_steam {
                        let e1 = e.clone();
                        let e2 = e.clone();
                        let e3 = e.clone();
                        row = row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(flag_toggle(
                                    "mode-sw",
                                    "spacewar",
                                    e.spacewar_fix,
                                    cx,
                                    move |c, v| {
                                        c.set_mode_entry_flag(e1.id, "spacewar_fix", v);
                                    },
                                ))
                                .child(flag_toggle(
                                    "mode-sw",
                                    "epic",
                                    e.epic_fix,
                                    cx,
                                    move |c, v| {
                                        c.set_mode_entry_flag(e2.id, "epic_fix", v);
                                    },
                                ))
                                .child(flag_toggle(
                                    "mode-sw",
                                    "offline",
                                    e.force_offline,
                                    cx,
                                    move |c, v| {
                                        c.set_mode_entry_flag(e3.id, "force_offline", v);
                                    },
                                )),
                        );
                    } else {
                        row = row.child(status_pill("NON-STEAM", theme::text_muted()));
                    }
                    list = list.child(row);
                }
                cfg_card = cfg_card.child(list);
            }
            content = content.child(cfg_card);
        }

        // Capabilities
        let mut caps = card_box().gap(px(6.)).child(
            div()
                .text_size(px(14.))
                .font_weight(theme::W_BOLD)
                .text_color(theme::text_primary())
                .child("What steam-freebooter handles for you"),
        );
        for line in [
            "DRM removal: SteamStub v3 unpacker runs automatically on startup and launch; manual run available under Tools → SteamStub.",
            "Ownership / DLC / manifests: Lua files are scanned live and manifest pins + keys are injected into Steam's appinfo and depot requests.",
            "Cloud saves: built-in cloud RPC interception with local storage instead of the Windows CloudRedirect/LuaCloud DLL.",
            "Tickets, offline achievements cache, EOS/Epic proxy and provider keys are read from config.yaml.",
        ] {
            caps = caps.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .child(div().text_color(theme::accent()).child("•"))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(theme::text_muted())
                            .child(line),
                    ),
            );
        }
        content = content.child(caps);

        // SLSsteam
        let weak_sls = cx.entity().downgrade();
        let sls_detected = loader == LoaderHint::SlsSteam;
        content = content.child(
            card_box().gap(px(6.)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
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
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .font_family(theme::font_heading())
                                            .text_size(px(17.))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::text_primary())
                                            .child("SLSsteam"),
                                    )
                                    .when(selected.as_deref() == Some("SlsSteam"), |d| {
                                        d.child(status_pill("ACTIVE", theme::success()))
                                    })
                                    .when(sls_detected, |d| {
                                        d.child(status_pill("DETECTED", theme::accent()))
                                    })
                                    .when(!sls_detected, |d| {
                                        d.child(status_pill("NOT FOUND", theme::text_muted()))
                                    }),
                            )
                            .child(help_text(
                                "Native Linux Steam client hook detected automatically when installed in the Steam folder or ~/.local/share/SLSsteam. Lua files are installed to Steam/config/stplug-in.",
                            )),
                    )
                    .child(if selected.as_deref() == Some("SlsSteam") {
                        status_pill("CURRENT", theme::success()).into_any_element()
                    } else {
                        button("mode-switch-sls", ButtonKind::Glass, "Switch to this")
                            .on_click(move |_, _, cx| {
                                weak_sls
                                    .update(cx, |this, cx| {
                                        this.controller.choose_mode("SlsSteam".into());
                                        cx.notify();
                                    })
                                    .ok();
                            })
                            .into_any_element()
                    }),
            ),
        );

        // Custom
        let weak_custom = cx.entity().downgrade();
        content = content.child(
            card_box().gap(px(6.)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .font_family(theme::font_heading())
                                            .text_size(px(17.))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::text_primary())
                                            .child("Custom Unlocker"),
                                    )
                                    .when(selected.as_deref() == Some("Custom"), |d| {
                                        d.child(status_pill("ACTIVE", theme::success()))
                                    }),
                            )
                            .child(help_text(
                                "Use your own unlocking solution; Lua files go to Steam/config/stplug-in and manifests to Steam/depotcache.",
                            )),
                    )
                    .child(if selected.as_deref() == Some("Custom") {
                        status_pill("CURRENT", theme::success()).into_any_element()
                    } else {
                        button("mode-switch-custom", ButtonKind::Glass, "Switch to this")
                            .on_click(move |_, _, cx| {
                                weak_custom
                                    .update(cx, |this, cx| {
                                        this.controller.choose_mode("Custom".into());
                                        cx.notify();
                                    })
                                    .ok();
                            })
                            .into_any_element()
                    }),
            ),
        );

        let _ = steam::is_steam_running;
        page_scroll("mode-scroll", content).into_any_element()
    }
}

fn flag_toggle(
    _prefix: &'static str,
    name: &'static str,
    value: bool,
    cx: &mut Context<AppView>,
    setter: impl Fn(&mut crate::controller::Controller, bool) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(10.5))
                .text_color(theme::text_dim())
                .child(name),
        )
        .child(
            toggle(
                SharedString::from(format!("mode-flag-{name}")),
                value,
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                setter(&mut this.controller, !value);
                cx.notify();
            })),
        )
}
