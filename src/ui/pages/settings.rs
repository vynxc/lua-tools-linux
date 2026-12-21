use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::widgets::*;
use super::super::{theme, AppView};

impl AppView {
    pub fn page_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let steam_input = self.controller.settings.steam_override_input.clone();
        self.sync_input("settings_steam", &steam_input, window, cx);
        let steam_input_el = self.input(
            "settings_steam",
            &steam_input,
            "Custom Steam folder (leave blank for auto-detect)",
            window,
            cx,
        );
        let steam_found = self.controller.steam_found;
        let steam_path = self.controller.steam_path.clone().unwrap_or_default();
        let auto_update = self.controller.core.settings.auto_update_apps();
        let fast_fetch = self.controller.core.settings.fast_fetch();
        let donate = self.controller.core.settings.donate_keys();
        let dns = self.controller.core.settings.dns_mode();
        let update_status = self.controller.settings.update_status.clone();

        let mut content = div().flex().flex_col().gap(px(12.)).child(page_header(
            "Settings",
            "Steam location, app behavior, DNS resolution and updates",
        ));

        // Steam location
        let mut steam_card = card_box()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(theme::W_BOLD)
                    .text_color(theme::text_primary())
                    .child("Steam location"),
            )
            .child(help_text(match (steam_found, steam_path.is_empty()) {
                (true, false) => format!("Auto-detected: {steam_path}"),
                (false, false) => format!("{steam_path} (steam.sh not found)"),
                _ => "Steam not found".to_string(),
            }))
            .child(input_box(&steam_input_el, false))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        button("settings-steam-save", ButtonKind::Glass, "Save").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.save_steam_override();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button("settings-steam-reset", ButtonKind::Glass, "Reset to auto")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.reset_steam_override();
                                cx.notify();
                            })),
                    ),
            );
        if !steam_path.is_empty() {
            steam_card = steam_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_family(theme::font_mono())
                            .text_size(px(11.))
                            .text_color(theme::text_dim())
                            .child(format!("config/stplug-in · {steam_path}/config/stplug-in")),
                    )
                    .child(
                        button_sm("settings-stplug-open", ButtonKind::Ghost, "Open").on_click(
                            cx.listener(|this, _, _, _| {
                                this.controller.open_stplug_dir();
                            }),
                        ),
                    ),
            );
        }
        content = content.child(steam_card);

        // General
        let general_card = card_box().gap(px(2.))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(theme::W_BOLD)
                    .text_color(theme::text_primary())
                    .child("Behavior"),
            )
            .child(switch_row(
                "settings-auto-update",
                "Auto update apps",
                Some("Install without pinning a version so Steam keeps games updated; turn off to lock games to the downloaded version."),
                auto_update,
                cx.listener(move |this, _, _, cx| {
                    this.controller.set_auto_update_apps(!auto_update);
                    cx.notify();
                }),
            ))
            .child(divider())
            .child(switch_row(
                "settings-fast-fetch",
                "FastFetch",
                Some("Automatically download from the first available source."),
                fast_fetch,
                cx.listener(move |this, _, _, cx| {
                    this.controller.set_fast_fetch(!fast_fetch);
                    cx.notify();
                }),
            ))
            .child(divider())
            .child(switch_row(
                "settings-donate",
                "Donate decryption keys",
                Some("Share spare Steam depot decryption keys to grow the community pool. Only validated keys are sent, never account info or personal data."),
                donate,
                cx.listener(move |this, _, _, cx| {
                    this.controller.set_donate_keys(!donate);
                    cx.notify();
                }),
            ));
        content = content.child(general_card);

        // DNS
        let weak = cx.entity().downgrade();
        let dns_items = vec![
            ("Auto", "Automatic"),
            ("Always", "Always use Cloudflare"),
            ("Never", "Use system DNS only"),
        ];
        let dns_active = dns.as_str();
        let dns_opts: Vec<(String, String)> = dns_items
            .iter()
            .map(|(v, l)| (v.to_string(), l.to_string()))
            .collect();
        let dns_idx = dns_opts
            .iter()
            .position(|(v, _)| v == dns_active)
            .unwrap_or(0);
        let dns_tabs_items: Vec<(usize, String)> = dns_opts
            .iter()
            .enumerate()
            .map(|(i, (_, l))| (i, l.clone()))
            .collect();
        let dns_options = dns_opts.clone();
        let dns_card = card_box().gap(px(8.))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(theme::W_BOLD)
                    .text_color(theme::text_primary())
                    .child("DNS resolution"),
            )
            .child(tabs(
                "settings-dns",
                &dns_tabs_items,
                dns_idx,
                move |idx, _, cx| {
                    let Some((value, _)) = dns_options.get(idx).cloned() else {
                        return;
                    };
                    weak.update(cx, |this, cx| {
                        this.controller.set_dns_mode(&value);
                        cx.notify();
                    })
                    .ok();
                },
            ))
            .child(help_text(
                "If your provider blocks lua.tools, the app can look up addresses through Cloudflare (1.1.1.1) instead of your system resolver. Automatic only switches over after your normal DNS fails.",
            ));
        content = content.child(dns_card);

        // About
        let about = card_box().gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::text_primary())
                            .child(format!("Steam Library · {}", crate::config::APP_VERSION)),
                    )
                    .child(
                        button("settings-updates", ButtonKind::Glass, "Check for updates").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.check_for_updates();
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .when_some(update_status, |d, s| {
                d.child(div().text_size(px(12.)).text_color(theme::text_muted()).child(s))
            })
            .child(help_text("Uses the LuaTools-compatible backend as one connectable source, with steam-freebooter for the native Linux loader."))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(button_sm("about-luatools", ButtonKind::Ghost, "lua.tools").on_click(cx.listener(|this, _, _, _| {
                        this.controller.open_url("https://lua.tools/");
                    })))
                    .child(button_sm("about-discord", ButtonKind::Ghost, "Discord").on_click(cx.listener(|this, _, _, _| {
                        this.controller.open_url("https://discord.gg/luatools");
                    })))
                    .child(button_sm("about-github", ButtonKind::Ghost, "Source").on_click(cx.listener(|this, _, _, _| {
                        this.controller.open_url("https://github.com/madoiscool/LuaTools");
                    }))),
            );
        content = content.child(about);

        page_scroll("settings-scroll", content).into_any_element()
    }
}
