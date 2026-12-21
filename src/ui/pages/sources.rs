use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::icons::Icon;
use super::super::widgets::*;
use super::super::{theme, AppView};
use crate::controller::Page;

impl AppView {
    pub fn page_sources(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let signed_in = self.controller.auth.is_signed_in;
        let display = self
            .controller
            .auth
            .display_name
            .clone()
            .or_else(|| self.controller.auth.email.clone())
            .unwrap_or_else(|| "Connected".into());
        let email = self.controller.auth.email.clone();
        let bot = self.controller.auth.is_bot_provisioned;
        let usage = self.controller.usage;
        let supporter = self.controller.supporter;
        let code = self.controller.sign_in_code.clone();
        let sign_err = self.controller.sign_in_error.clone();
        let hubcap_input = self.controller.settings.hubcap_key_input.clone();
        let hubcap_status = self.controller.settings.hubcap_status.clone();
        let hubcap_error = self.controller.settings.hubcap_error.clone();
        let hubcap_saved = self.controller.core.settings.hubcap_api_key().is_some();
        let extra = self.controller.core.settings.extra_sources();
        let extra_id = self.controller.settings.extra_id.clone();
        let extra_name = self.controller.settings.extra_name.clone();
        let extra_url = self.controller.settings.extra_url.clone();
        let extra_key = self.controller.settings.extra_key.clone();
        let extra_discord = self.controller.settings.extra_discord.clone();
        let extra_requires_key = self.controller.settings.extra_requires_key;
        let extra_error = self.controller.settings.extra_error.clone();
        let steam_found = self.controller.steam_found;
        let steam_path = self.controller.steam_path.clone().unwrap_or_default();

        self.sync_input("sign_in_code", &code, window, cx);
        self.sync_input("settings_hubcap", &hubcap_input, window, cx);
        self.sync_input("settings_extra_id", &extra_id, window, cx);
        self.sync_input("settings_extra_name", &extra_name, window, cx);
        self.sync_input("settings_extra_url", &extra_url, window, cx);
        self.sync_input("settings_extra_key", &extra_key, window, cx);
        self.sync_input("settings_extra_discord", &extra_discord, window, cx);

        let code_input = self.input("sign_in_code", &code, "A3X9K2", window, cx);
        let hubcap_input_el = self.input(
            "settings_hubcap",
            &hubcap_input,
            "Paste your API key (smm_…)",
            window,
            cx,
        );
        let extra_id_el = self.input("settings_extra_id", &extra_id, "manifesthub", window, cx);
        let extra_name_el = self.input(
            "settings_extra_name",
            &extra_name,
            "ManifestHub",
            window,
            cx,
        );
        let extra_url_el = self.input(
            "settings_extra_url",
            &extra_url,
            "https://host/manifest?apikey={key}&appid={appid}",
            window,
            cx,
        );
        let extra_key_el = self.input(
            "settings_extra_key",
            &extra_key,
            "Paste the provider's API key",
            window,
            cx,
        );
        let extra_discord_el = self.input(
            "settings_extra_discord",
            &extra_discord,
            "https://discord.gg/…",
            window,
            cx,
        );

        let mut content = div().flex().flex_col().gap(px(12.)).child(page_header(
            "Sources",
            "Connect the accounts and providers that supply manifests and metadata",
        ));

        // LuaTools source
        let mut lua_body = div().flex().flex_col().gap(px(8.)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(36.))
                                .rounded(px(11.))
                                .bg(theme::accent_tint())
                                .child(icon(Icon::CloudSync, px(19.), theme::accent())),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(15.))
                                        .font_weight(theme::W_BOLD)
                                        .text_color(theme::text_primary())
                                        .child("LuaTools"),
                                )
                                .child(meta_text("Manifest source, DLC unlocks and usage limits")),
                        ),
                )
                .child(if signed_in {
                    status_pill("CONNECTED", theme::success()).into_any_element()
                } else {
                    status_pill("NOT CONNECTED", theme::text_muted()).into_any_element()
                }),
        );
        if signed_in {
            let row = div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(theme::W_BOLD)
                                .text_color(theme::success())
                                .child(display),
                        )
                        .when_some(email, |d, e| d.child(meta_text(e)))
                        .when_some(usage, |d, u| {
                            d.child(meta_text(format!(
                                "Standard source usage today: {}{}",
                                u.used,
                                if supporter {
                                    " / Unlimited".to_string()
                                } else {
                                    format!("/{}", u.limit)
                                }
                            )))
                        }),
                )
                .child(
                    button("src-signout", ButtonKind::Danger, "Disconnect").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.controller.sign_out();
                            cx.notify();
                        },
                    )),
                );
            lua_body = lua_body.child(row);
            if bot {
                lua_body = lua_body.child(info_banner(
                    "You're connected with a temporary Discord account. Sign in at lua.tools, then run /login again and enter the code to link your full account.",
                ));
            }
        } else {
            lua_body = lua_body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button("src-signin", ButtonKind::Primary, "Connect with Discord").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.open_sign_in(None);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(meta_text("Or redeem a /login code below")),
            );
            lua_body = lua_body.child(caption("Have a code?")).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().w(px(190.)).child(input_box(&code_input, false)))
                    .child(
                        button("src-redeem", ButtonKind::Primary, "Redeem").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.controller.submit_code();
                                cx.notify();
                            },
                        )),
                    ),
            );
            if let Some(err) = sign_err.clone() {
                lua_body = lua_body.child(error_banner(err));
            }
        }
        content = content.child(card_box().gap(px(8.)).child(lua_body));

        // Hubcap source
        let hub_body = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .size(px(36.))
                                    .rounded(px(11.))
                                    .bg(theme::ink_a(0.08))
                                    .child(icon(
                                        Icon::TravelExplore,
                                        px(19.),
                                        theme::text_primary(),
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::text_primary())
                                            .child("Hubcap"),
                                    )
                                    .child(meta_text("Personal API key for Hubcap manifests")),
                            ),
                    )
                    .child(if hubcap_saved {
                        status_pill("CONNECTED", theme::success()).into_any_element()
                    } else {
                        status_pill("NOT CONFIGURED", theme::text_muted()).into_any_element()
                    }),
            )
            .child(input_box(&hubcap_input_el, false))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        button("hubcap-save", ButtonKind::Primary, "Validate & Save").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.validate_hubcap_key();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button("hubcap-refresh", ButtonKind::Glass, "Refresh").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.refresh_hubcap_stats();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(button("hubcap-clear", ButtonKind::Glass, "Clear").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.controller.clear_hubcap_key();
                            cx.notify();
                        }),
                    ))
                    .child(
                        button("hubcap-get", ButtonKind::Ghost, "Get a key").on_click(cx.listener(
                            |this, _, _, _| {
                                this.controller.open_url("https://hubcapmanifest.com");
                            },
                        )),
                    ),
            )
            .when_some(hubcap_status, |d, s| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::success())
                        .child(s),
                )
            })
            .when_some(hubcap_error, |d, e| d.child(error_banner(e)));
        content = content.child(card_box().gap(px(8.)).child(hub_body));

        // Extra providers
        let mut extra_body = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::text_primary())
                            .child("Extra manifest sources"),
                    )
                    .child(help_text(
                        "Optional URL templates for additional manifest providers. Use {appid} and {key} as placeholders; responses should be a .lua file or a .zip archive.",
                    )),
            );
        if extra.is_empty() {
            extra_body = extra_body.child(meta_text("No extra sources configured."));
        } else {
            for (i, src) in extra.iter().enumerate() {
                extra_body = extra_body.child(
                    card_box()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(theme::W_BOLD)
                                        .text_color(theme::text_primary())
                                        .child(format!(
                                            "{} ({}){}",
                                            src.name,
                                            src.id,
                                            if src.requires_key && src.key.is_none() {
                                                " · needs key"
                                            } else {
                                                ""
                                            }
                                        )),
                                )
                                .child(
                                    div()
                                        .font_family(theme::font_mono())
                                        .text_size(px(11.))
                                        .text_color(theme::text_dim())
                                        .truncate()
                                        .child(src.url_template.clone()),
                                ),
                        )
                        .child(
                            button_sm("extra-remove", ButtonKind::Glass, "Remove").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.controller.remove_extra_source(i);
                                    cx.notify();
                                }),
                            ),
                        ),
                );
            }
        }
        extra_body = extra_body
            .child(divider())
            .child(caption("Add provider"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        div()
                            .w(px(210.))
                            .child(labeled("ID", input_box(&extra_id_el, false))),
                    )
                    .child(
                        div()
                            .w(px(210.))
                            .child(labeled("Display name", input_box(&extra_name_el, false))),
                    )
                    .child(div().w(px(210.)).child(labeled(
                        "API key (optional)",
                        input_box(&extra_key_el, false),
                    )))
                    .child(div().w(px(210.)).child(labeled(
                        "Discord URL (optional)",
                        input_box(&extra_discord_el, false),
                    ))),
            )
            .child(labeled("URL template", input_box(&extra_url_el, false)))
            .child(switch_row(
                "extra-requires-key",
                "Requires key",
                Some("Keep this provider locked until a key is set"),
                extra_requires_key,
                cx.listener(|this, _, _, cx| {
                    this.controller.settings.extra_requires_key =
                        !this.controller.settings.extra_requires_key;
                    cx.notify();
                }),
            ))
            .when_some(extra_error, |d, e| d.child(error_banner(e)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button("extra-add", ButtonKind::Primary, "Add source").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.add_extra_source();
                                cx.notify();
                            }),
                        ),
                    )
                    .when(
                        !self.controller.core.settings.extra_sources().is_empty(),
                        |d| {
                            d.child(
                                button("extra-clear", ButtonKind::Glass, "Clear all").on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.controller.clear_extra_sources();
                                        cx.notify();
                                    }),
                                ),
                            )
                        },
                    ),
            );
        content = content.child(card_box().gap(px(8.)).child(extra_body));

        // Steam connection summary
        content = content.child(
            card_box().gap(px(8.)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .size(px(36.))
                                    .rounded(px(11.))
                                    .bg(theme::ink_a(0.08))
                                    .child(icon(
                                        Icon::SportsEsports,
                                        px(19.),
                                        theme::text_primary(),
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::text_primary())
                                            .child("Steam"),
                                    )
                                    .child(meta_text(if steam_found {
                                        format!("Connected · {steam_path}")
                                    } else {
                                        "Steam not found".to_string()
                                    })),
                            ),
                    )
                    .child(
                        button("src-open-settings", ButtonKind::Glass, "Steam settings").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.set_page(Page::Settings);
                                cx.notify();
                            }),
                        ),
                    ),
            ),
        );

        page_scroll("sources-scroll", content).into_any_element()
    }
}
