//! Modal and toast overlays.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::widgets::*;
use super::{theme, AppView};

impl AppView {
    pub fn render_overlays(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let weak = cx.entity().downgrade();

        if let Some(t) = self.controller.toast.clone() {
            out.push(
                div()
                    .absolute()
                    .bottom(px(18.))
                    .right(px(18.))
                    .child(
                        glass_menu(14.)
                            .w(px(360.))
                            .px(px(16.))
                            .py(px(12.))
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .border_color(if t.error {
                                theme::danger_fill_hover()
                            } else {
                                theme::surface_border()
                            })
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(theme::text_primary())
                                    .child(t.title),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .line_height(px(17.))
                                    .text_color(if t.error {
                                        theme::danger_text()
                                    } else {
                                        theme::text_muted()
                                    })
                                    .child(t.body),
                            ),
                    )
                    .into_any_element(),
            );
        }

        if self.controller.onboarding_open {
            let weak_a = weak.clone();
            let weak_b = weak.clone();
            let weak_c = weak.clone();
            let weak_go = weak.clone();
            let rec = self.controller.onboarding_apply_recommended;
            let signed_in = self.controller.auth.is_signed_in;
            let body = div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(help_text(
                    "Connect the sources you want to use and Steam will be ready for your library.",
                ))
                .child(
                    card_box()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .text_color(theme::text_primary())
                                        .child("LuaTools source"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme::text_dim())
                                        .child(if signed_in {
                                            "Connected"
                                        } else {
                                            "Connect to download manifests and DLC unlocks"
                                        }),
                                ),
                        )
                        .when(!signed_in, |d| {
                            d.child(
                                button("onb-signin", ButtonKind::Primary, "Sign in").on_click(
                                    move |_, _, cx| {
                                        weak_a
                                            .update(cx, |this, cx| {
                                                this.controller.open_sign_in(None);
                                                cx.notify();
                                            })
                                            .ok();
                                    },
                                ),
                            )
                        }),
                )
                .child(caption("Recommended setup"))
                .child(
                    card_box()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(theme::text_primary())
                                .child("Use steam-freebooter · FastFetch on"),
                        )
                        .child(tabs(
                            "onb-rec",
                            &[(true, "Yes please"), (false, "No thanks")],
                            rec,
                            move |value, _, cx| {
                                weak_b
                                    .update(cx, |this, cx| {
                                        this.controller.set_onboarding_recommended(value);
                                        cx.notify();
                                    })
                                    .ok();
                            },
                        )),
                );
            let footer = div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    button("onb-skip", ButtonKind::Ghost, "Skip for now").on_click(
                        move |_, _, cx| {
                            weak_c
                                .update(cx, |this, cx| {
                                    this.controller.skip_onboarding();
                                    cx.notify();
                                })
                                .ok();
                        },
                    ),
                )
                .child(button("onb-go", ButtonKind::Primary, "Let's go!").on_click(
                    move |_, _, cx| {
                        weak_go
                            .update(cx, |this, cx| {
                                this.controller.finish_onboarding();
                                cx.notify();
                            })
                            .ok();
                    },
                ));
            let weak_close = weak.clone();
            out.push(dialog(
                "onboarding".into(),
                "Welcome to your Steam Library",
                500.,
                body.into_any_element(),
                Some(footer.into_any_element()),
                move |_, cx| {
                    weak_close
                        .update(cx, |this, cx| {
                            this.controller.skip_onboarding();
                            cx.notify();
                        })
                        .ok();
                },
            ));
        }

        if self.controller.sign_in_open {
            let code = self.controller.sign_in_code.clone();
            let waiting = self.controller.sign_in_waiting;
            let error = self.controller.sign_in_error.clone();
            self.sync_input("sign_in_code", &code, window, cx);
            let code_input = self.input("sign_in_code", &code, "A3X9K2", window, cx);
            let weak_discord = weak.clone();
            let weak_redeem = weak.clone();
            let weak_close = weak.clone();
            let body = div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(help_text(
                    "Connect your LuaTools account using Discord. Your browser opens and returns to localhost:53789.",
                ))
                .when(waiting, |d| {
                    d.child(info_banner("Waiting for browser… complete the Discord login in your browser."))
                })
                .when(!waiting, |d| {
                    d.child(
                        button("signin-discord", ButtonKind::Primary, "Continue with Discord")
                            .on_click(move |_, _, cx| {
                                weak_discord
                                    .update(cx, |this, cx| {
                                        this.controller.start_discord_sign_in();
                                        cx.notify();
                                    })
                                    .ok();
                            }),
                    )
                })
                .child(divider())
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(theme::W_BOLD)
                        .text_color(theme::text_primary())
                        .child("Have a code?"),
                )
                .child(help_text("Run /login in the LuaTools Discord bot, then enter the code here."))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().flex_1().child(input_box(&code_input, false)))
                        .child(
                            button("signin-redeem", ButtonKind::Primary, "Redeem").on_click(
                                move |_, _, cx| {
                                    weak_redeem
                                        .update(cx, |this, cx| {
                                            this.controller.submit_code();
                                            cx.notify();
                                        })
                                        .ok();
                                },
                            ),
                        ),
                )
                .when_some(error, |d, err| d.child(error_banner(err)));
            let footer = div().child(button("signin-close", ButtonKind::Glass, "Close").on_click(
                move |_, _, cx| {
                    weak_close
                        .update(cx, |this, cx| {
                            this.controller.close_sign_in();
                            cx.notify();
                        })
                        .ok();
                },
            ));
            let weak_close2 = weak.clone();
            out.push(dialog(
                "sign-in".into(),
                "Connect LuaTools",
                480.,
                body.into_any_element(),
                Some(footer.into_any_element()),
                move |_, cx| {
                    weak_close2
                        .update(cx, |this, cx| {
                            this.controller.close_sign_in();
                            cx.notify();
                        })
                        .ok();
                },
            ));
        }

        if let Some(item) = self.controller.pending_overwrite() {
            let weak_ok = weak.clone();
            let weak_skip = weak.clone();
            let weak_close = weak.clone();
            let diff = item.diff.clone().unwrap_or_default();
            let mut body = div().flex().flex_col().gap(px(10.)).child(help_text(
                "A lua file already exists for this app. Review what changes.",
            ));
            if !diff.has_changes() {
                body = body.child(info_banner("No depot/DLC changes. Same content."));
            } else {
                let mut list = div().flex().flex_col().gap(px(4.));
                if !diff.added.is_empty() {
                    list = list.child(
                        div()
                            .text_size(px(12.))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::success())
                            .child(format!("Added ({})", diff.added.len())),
                    );
                    for e in &diff.added {
                        list = list.child(
                            div()
                                .text_size(px(12.5))
                                .text_color(theme::text_primary())
                                .child(format!(
                                    "+ {}  {}{}",
                                    e.id,
                                    if e.has_key() { "depot/key" } else { "DLC" },
                                    e.manifest_id
                                        .as_ref()
                                        .map(|m| format!(" · manifest {m}"))
                                        .unwrap_or_default()
                                )),
                        );
                    }
                }
                if !diff.removed.is_empty() {
                    list = list.child(
                        div()
                            .text_size(px(12.))
                            .font_weight(theme::W_BOLD)
                            .text_color(theme::danger_text())
                            .child(format!("Removed ({})", diff.removed.len())),
                    );
                    for e in &diff.removed {
                        list = list.child(
                            div()
                                .text_size(px(12.5))
                                .text_color(theme::text_primary())
                                .child(format!(
                                    "- {}  {}{}",
                                    e.id,
                                    if e.has_key() { "depot/key" } else { "DLC" },
                                    e.comment
                                        .as_ref()
                                        .map(|c| format!(" · {c}"))
                                        .unwrap_or_default()
                                )),
                        );
                    }
                }
                body = body.child(list);
            }
            let item_id = item.id.clone();
            let item_id2 = item.id.clone();
            let item_id3 = item.id.clone();
            let footer = div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    button("overwrite-skip", ButtonKind::Glass, "Skip").on_click(
                        move |_, _, cx| {
                            let id = item_id2.clone();
                            weak_skip
                                .update(cx, |this, cx| {
                                    this.controller.confirm_overwrite(&id, false);
                                    cx.notify();
                                })
                                .ok();
                        },
                    ),
                )
                .child(
                    button("overwrite-ok", ButtonKind::Primary, "Replace").on_click(
                        move |_, _, cx| {
                            let id = item_id.clone();
                            weak_ok
                                .update(cx, |this, cx| {
                                    this.controller.confirm_overwrite(&id, true);
                                    cx.notify();
                                })
                                .ok();
                        },
                    ),
                );
            let title = format!("Replace '{}'?", item.title);
            out.push(dialog(
                "overwrite".into(),
                title,
                560.,
                body.into_any_element(),
                Some(footer.into_any_element()),
                move |_, cx| {
                    let id = item_id3.clone();
                    weak_close
                        .update(cx, |this, cx| {
                            this.controller.confirm_overwrite(&id, false);
                            cx.notify();
                        })
                        .ok();
                },
            ));
        }

        if let Some(dialog_state) = self.controller.confirm.clone() {
            let weak_cancel = weak.clone();
            let weak_ok = weak.clone();
            let weak_close = weak.clone();
            let action = dialog_state.action.clone();
            let body = div().flex().flex_col().gap(px(8.)).child(
                div()
                    .text_size(px(13.5))
                    .line_height(px(20.))
                    .text_color(theme::text_primary())
                    .child(dialog_state.body.clone()),
            );
            let footer = div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    button("confirm-cancel", ButtonKind::Glass, "Cancel").on_click(
                        move |_, _, cx| {
                            weak_cancel
                                .update(cx, |this, cx| {
                                    this.controller.confirm = None;
                                    cx.notify();
                                })
                                .ok();
                        },
                    ),
                )
                .child(
                    button(
                        "confirm-ok",
                        ButtonKind::Danger,
                        dialog_state.confirm_label.clone(),
                    )
                    .on_click(move |_, _, cx| {
                        let action = action.clone();
                        weak_ok
                            .update(cx, |this, cx| {
                                this.controller.confirm = None;
                                this.controller.execute_confirm(action);
                                cx.notify();
                            })
                            .ok();
                    }),
                );
            out.push(dialog(
                "confirm".into(),
                dialog_state.title.clone(),
                480.,
                body.into_any_element(),
                Some(footer.into_any_element()),
                move |_, cx| {
                    weak_close
                        .update(cx, |this, cx| {
                            this.controller.confirm = None;
                            cx.notify();
                        })
                        .ok();
                },
            ));
        }

        out
    }
}
