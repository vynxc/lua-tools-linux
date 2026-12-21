use std::path::Path;

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::widgets::*;
use super::super::{theme, AppView};
use crate::controller::format_bytes;
use crate::models::DownloadStatus;

fn status_style(status: DownloadStatus) -> (&'static str, Rgba) {
    match status {
        DownloadStatus::Queued => ("QUEUED", theme::text_muted()),
        DownloadStatus::Downloading => ("DOWNLOADING", theme::accent()),
        DownloadStatus::AwaitingConfirmation => ("WAITING FOR YOU", theme::warning()),
        DownloadStatus::Installing => ("INSTALLING", theme::accent()),
        DownloadStatus::Paused => ("PAUSED", theme::warning()),
        DownloadStatus::Verifying => ("VERIFYING", theme::accent()),
        DownloadStatus::Completed => ("DONE", theme::success()),
        DownloadStatus::Failed => ("FAILED", theme::danger_text()),
        DownloadStatus::Cancelled => ("CANCELLED", theme::text_muted()),
    }
}

impl AppView {
    pub fn page_downloads(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let items = self.controller.manager.items();
        let history = self.controller.manager.history();

        let mut content = div().flex().flex_col().gap(px(12.)).child(page_header(
            "Downloads",
            "Active queue, retries and recent download history",
        ));

        content = content.child(caption("Queue"));
        if items.is_empty() {
            content = content.child(empty_card("Nothing downloading right now."));
        } else {
            let mut list = div().flex().flex_col().gap(px(8.));
            for item in &items {
                let id = item.id.clone();
                let (label, color) = status_style(item.status);
                let id_cancel = id.clone();
                let id_pause = id.clone();
                let id_resume = id.clone();
                let id_retry = id.clone();
                let id_remove = id.clone();
                let reveal = item.reveal_path().map(str::to_string);
                let mut controls = div().flex().items_center().gap(px(6.));
                if item.status.is_active() {
                    controls = controls.child(
                        button_sm("dl-cancel", ButtonKind::Glass, "Cancel").on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.controller.download_cancel(&id_cancel);
                                cx.notify();
                            },
                        )),
                    );
                    if item.status == DownloadStatus::Paused {
                        controls = controls.child(
                            button_sm("dl-resume", ButtonKind::Primary, "Resume").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.controller.download_resume(&id_resume);
                                    cx.notify();
                                }),
                            ),
                        );
                    } else if item.kind == "Depot" && item.status == DownloadStatus::Downloading {
                        controls = controls.child(
                            button_sm("dl-pause", ButtonKind::Glass, "Pause").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.controller.download_pause(&id_pause);
                                    cx.notify();
                                }),
                            ),
                        );
                    }
                } else {
                    controls = controls.child(
                        button_sm("dl-remove", ButtonKind::Danger, "Remove").on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.controller.download_remove(&id_remove);
                                cx.notify();
                            },
                        )),
                    );
                    if matches!(
                        item.status,
                        DownloadStatus::Failed | DownloadStatus::Cancelled
                    ) {
                        controls = controls.child(
                            button_sm("dl-retry", ButtonKind::Glass, "Retry").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.controller.download_retry(&id_retry);
                                    cx.notify();
                                }),
                            ),
                        );
                    }
                }
                if let Some(path) = reveal.clone() {
                    controls = controls.child(
                        button_sm("dl-show", ButtonKind::Ghost, "Show in folder").on_click(
                            cx.listener(move |this, _, _, _| {
                                this.controller.reveal_path(Path::new(&path));
                            }),
                        ),
                    );
                }

                let mut card_body = div()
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
                                            .text_size(px(15.))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::text_primary())
                                            .child(item.title.clone()),
                                    )
                                    .child(status_pill(label, color)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::text_muted())
                                    .child(item.subtitle.clone()),
                            ),
                    )
                    .child(controls);
                if item.status.is_active() {
                    if item.total_bytes.unwrap_or(0) > 0 {
                        card_body = card_body.child(progress_bar(
                            item.percent() / 100.0,
                            Some(
                                format!(
                                    "{} / {}",
                                    format_bytes(item.bytes_read),
                                    format_bytes(item.total_bytes.unwrap_or(0))
                                )
                                .into(),
                            ),
                        ));
                    } else {
                        card_body = card_body.child(meta_text(
                            item.detail.clone().unwrap_or_else(|| "Working…".into()),
                        ));
                    }
                }
                if let Some(msg) = &item.message {
                    card_body = card_body.child(
                        div()
                            .text_size(px(12.))
                            .text_color(if item.status == DownloadStatus::Failed {
                                theme::danger_text()
                            } else {
                                theme::text_muted()
                            })
                            .child(msg.clone()),
                    );
                }
                list = list.child(card_box().child(card_body));
            }
            content = content.child(list);
        }

        let mut history_head = div()
            .flex()
            .items_center()
            .justify_between()
            .mt(px(8.))
            .child(caption("History"));
        if !history.is_empty() {
            history_head = history_head.child(
                button_sm("dl-clear-history", ButtonKind::Glass, "Clear history").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.controller.confirm_clear_history();
                        cx.notify();
                    }),
                ),
            );
        }
        content = content.child(history_head);
        if history.is_empty() {
            content = content.child(empty_card("No downloads yet."));
        } else {
            let mut list = div().flex().flex_col().gap(px(6.));
            for rec in &history {
                let color = if rec.status == "Completed" {
                    theme::success()
                } else if rec.status == "Failed" {
                    theme::danger_text()
                } else {
                    theme::text_muted()
                };
                let path = rec.reveal_path.clone();
                let row = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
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
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(theme::W_BOLD)
                                            .text_color(theme::text_primary())
                                            .child(rec.title.clone()),
                                    )
                                    .child(status_pill(rec.status.to_uppercase(), color)),
                            )
                            .child(meta_text(format!("{} · {}", rec.subtitle, rec.kind)))
                            .when_some(rec.message.clone(), |d, msg| {
                                d.child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme::text_primary())
                                        .child(msg),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(rec.bytes > 0, |d| {
                                d.child(meta_text(format_bytes(rec.bytes)))
                            })
                            .when_some(path.clone(), |d, p| {
                                d.child(button_sm("hist-show", ButtonKind::Glass, "Show").on_click(
                                    cx.listener(move |this, _, _, _| {
                                        this.controller.reveal_path(Path::new(&p));
                                    }),
                                ))
                            }),
                    );
                list = list.child(card_box().child(row));
            }
            content = content.child(list);
        }

        page_scroll("downloads-scroll", content).into_any_element()
    }
}
