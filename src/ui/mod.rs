//! GPUI desktop frontend for the source-agnostic Steam library / depot manager.

mod assets;
mod icons;
mod inputs;
mod overlays;
mod pages;
mod theme;
mod widgets;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::controller::{mode_display_name, Controller, Page};
use icons::Icon;
use widgets::*;

pub struct AppView {
    pub controller: Controller,
    pub inputs: HashMap<String, Entity<InputState>>,
    pub textareas: HashMap<String, Entity<TextareaState>>,
    pub images: HashMap<String, Option<Arc<RenderImage>>>,
    pub focus_handle: FocusHandle,
    bounds_logged: bool,
}

impl AppView {
    pub fn new(controller: Controller, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            if this
                .update(cx, |this, cx| {
                    if this.controller.poll() {
                        cx.notify();
                    }
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
        Self {
            controller,
            inputs: HashMap::new(),
            textareas: HashMap::new(),
            images: HashMap::new(),
            focus_handle: cx.focus_handle(),
            bounds_logged: false,
        }
    }

    pub fn cover(&mut self, url: Option<&str>) -> Option<Arc<RenderImage>> {
        let url = url?.trim();
        if url.is_empty() {
            return None;
        }
        if let Some(existing) = self.images.get(url) {
            return existing.clone();
        }
        let bytes = self.controller.request_image(Some(url))?;
        let decoded = match image::load_from_memory(&bytes) {
            Ok(img) => img.to_rgba8(),
            Err(_) => {
                self.images.insert(url.to_string(), None);
                return None;
            }
        };
        let frame = image::Frame::new(decoded);
        let render = Arc::new(RenderImage::new(smallvec::smallvec![frame]));
        self.images.insert(url.to_string(), Some(render.clone()));
        Some(render)
    }

    fn backdrop_url(&self) -> Option<String> {
        let c = &self.controller;
        match c.page {
            Page::Home => c.home.recent.first().map(|g| c.game_header_url(g.app_id)),
            Page::Add => c.add.details.as_ref().map(|d| {
                d.header_image
                    .clone()
                    .unwrap_or_else(|| c.game_header_url(d.appid))
            }),
            Page::Manage => c.manage.selected.map(|id| c.game_header_url(id)),
            Page::Builds => c.builds.selected.map(|id| c.game_header_url(id)),
            Page::Tools => c.tools.selected.map(|id| c.game_header_url(id)),
            Page::Fixes => c.fixes.selected_app.map(|id| c.game_header_url(id)),
            _ => None,
        }
    }

    fn sidebar(&mut self, cx: &mut Context<Self>) -> Div {
        let current = self.controller.page;
        let account = if self.controller.auth.is_signed_in {
            self.controller
                .auth
                .display_name
                .clone()
                .or_else(|| self.controller.auth.email.clone())
                .unwrap_or_else(|| "Connected".into())
        } else {
            "Not connected".into()
        };
        let steam_found = self.controller.steam_found;
        let mode = mode_display_name(
            &self
                .controller
                .core
                .settings
                .selected_mode()
                .unwrap_or_else(|| {
                    if self.controller.steam_found {
                        "SteamFreebooter".into()
                    } else {
                        "None".into()
                    }
                }),
        );
        let active_downloads = self.controller.manager.active_count();
        let game_count = self.controller.home.game_count;

        let groups: [(&str, &[(Page, Icon, &str, &str)]); 4] = [
            (
                "Library",
                &[
                    (Page::Home, Icon::Home, "Home", "Overview"),
                    (Page::Add, Icon::Add, "Discover", "Add games"),
                    (Page::Manage, Icon::Collections, "Installed", "Your luas"),
                    (Page::Builds, Icon::Build, "Depots", "Manifests & presets"),
                ],
            ),
            (
                "Workspace",
                &[
                    (Page::Tools, Icon::Tune, "Tools", "Stats & launch"),
                    (Page::Fixes, Icon::Warning, "Fixes", "Game repairs"),
                    (
                        Page::Downloads,
                        Icon::Download,
                        "Downloads",
                        "Queue & history",
                    ),
                ],
            ),
            (
                "Connections",
                &[
                    (Page::Sources, Icon::CloudSync, "Sources", "Accounts & keys"),
                    (Page::Mode, Icon::SportsEsports, "Steam", "Loader backend"),
                ],
            ),
            (
                "App",
                &[(Page::Settings, Icon::Settings, "Settings", "Behavior")],
            ),
        ];

        let mut nav = div()
            .id("nav-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(4.));
        for (group, items) in groups {
            nav = nav.child(
                div()
                    .px(px(10.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .text_size(px(11.))
                    .text_color(theme::text_dim())
                    .child(group),
            );
            for (page, icon_kind, title, line) in items {
                let active = current == *page;
                let mut item = div()
                    .id(SharedString::from(format!(
                        "nav-{}-{}",
                        page.title(),
                        title
                    )))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(9.))
                    .py(px(6.))
                    .mb(px(1.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .when(active, |d| d.bg(theme::accent_tint()))
                    .when(!active, |d| d.hover(|s| s.bg(theme::ink_a(0.05))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.controller.set_page(*page);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(28.))
                            .rounded(px(8.))
                            .bg(theme::ink_a(0.08))
                            .child(icon(
                                *icon_kind,
                                px(15.),
                                if active {
                                    Hsla::from(theme::accent())
                                } else {
                                    Hsla::from(theme::nav_text())
                                },
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .truncate()
                                    .text_color(if active {
                                        theme::text_bright()
                                    } else {
                                        theme::nav_text().into()
                                    })
                                    .child(*title),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .truncate()
                                    .text_color(theme::text_muted())
                                    .child(*line),
                            ),
                    );
                if *page == Page::Downloads && active_downloads > 0 {
                    item = item.child(status_pill(active_downloads.to_string(), theme::accent()));
                } else if active {
                    item = item.child(
                        div()
                            .flex_none()
                            .size(px(6.))
                            .rounded_full()
                            .bg(theme::accent()),
                    );
                }
                nav = nav.child(item);
            }
        }

        let footer = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pt(px(10.))
            .border_t_1()
            .border_color(theme::row_separator())
            .child(
                glass_menu(14.)
                    .p(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().flex_none().size(px(7.)).rounded_full().bg(
                                if self.controller.steam_found {
                                    theme::success()
                                } else {
                                    theme::danger_text()
                                },
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.))
                                    .truncate()
                                    .text_color(theme::text_primary())
                                    .child(if steam_found {
                                        "Steam connected"
                                    } else {
                                        "Steam not found"
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme::text_dim())
                                    .child(format!("{game_count} games")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .text_size(px(11.5))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(theme::text_muted())
                                    .child(mode),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(theme::text_dim())
                                    .child(account),
                            ),
                    ),
            )
            .child(
                div()
                    .px(px(4.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.))
                    .text_color(theme::text_dim())
                    .child("Steam Library")
                    .child(format!("v{}", crate::config::APP_VERSION)),
            );

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(248.))
            .h_full()
            .px(px(12.))
            .pt(px(14.))
            .pb(px(10.))
            .bg(theme::sidebar_fill())
            .border_r_1()
            .border_color(theme::row_separator())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(8.))
                    .pb(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(34.))
                            .rounded(px(11.))
                            .bg(theme::accent_tint())
                            .border_1()
                            .border_color(theme::accent_tint_border())
                            .child(icon(Icon::Collections, px(19.), theme::accent())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .font_family(theme::font_heading())
                                    .text_size(px(18.))
                                    .font_weight(theme::W_BOLD)
                                    .text_color(theme::text_primary())
                                    .child("Steam Library"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(theme::text_muted())
                                    .child("Sources, depots & tools"),
                            ),
                    ),
            )
            .child(nav)
            .child(footer)
    }

    fn shell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let content = self.render_page(window, cx);
        let overlays = self.render_overlays(window, cx);
        let cover = self.backdrop_url().and_then(|url| self.cover(Some(&url)));
        let mut root = div()
            .id("app-root")
            .track_focus(&self.focus_handle)
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                window.focus(&this.focus_handle, cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.controller.handle_dropped_paths(paths.paths().to_vec());
                cx.notify();
            }))
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::page_bg())
            .font_family(theme::font_body())
            .text_size(px(14.))
            .text_color(theme::text_bright())
            .child(div().absolute().inset_0().bg(linear_gradient(
                145.,
                linear_color_stop(Hsla::from(theme::rgb_a(19, 28, 38, 1.0)), 0.),
                linear_color_stop(Hsla::from(theme::page_bg()), 0.62),
            )));
        if let Some(cover) = cover {
            root = root
                .child(
                    img(ImageSource::Render(cover))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(0.24),
                )
                .child(div().absolute().inset_0().bg(linear_gradient(
                    180.,
                    linear_color_stop(theme::stage_ink_a(0.28), 0.),
                    linear_color_stop(theme::stage_ink_a(0.90), 1.),
                )));
        }
        root.child(
            div()
                .relative()
                .size_full()
                .flex()
                .child(self.sidebar(cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(content),
                ),
        )
        .children(overlays)
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.bounds_logged && std::env::var_os("LUATOOLS_DEBUG_BOUNDS").is_some() {
            let b = window.bounds();
            eprintln!(
                "LUATOOLS_BOUNDS {} {} {} {}",
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height)
            );
            self.bounds_logged = true;
        }
        self.shell(window, cx)
    }
}

pub fn run(startup_url: Option<String>) -> Result<(), String> {
    let mut controller = Controller::new(startup_url);
    if let Ok(page) = std::env::var("LUATOOLS_START_PAGE") {
        let page = match page.trim().to_ascii_lowercase().as_str() {
            "home" => Some(Page::Home),
            "add" | "discover" => Some(Page::Add),
            "manage" | "installed" => Some(Page::Manage),
            "builds" | "depots" => Some(Page::Builds),
            "tools" => Some(Page::Tools),
            "mode" | "steam" => Some(Page::Mode),
            "fixes" => Some(Page::Fixes),
            "downloads" => Some(Page::Downloads),
            "settings" => Some(Page::Settings),
            "sources" => Some(Page::Sources),
            _ => None,
        };
        if let Some(page) = page {
            controller.set_page(page);
        }
    }
    if let Ok(tool_tab) = std::env::var("LUATOOLS_START_TOOL_TAB") {
        use crate::controller::ToolsTab;
        let tab = match tool_tab.trim().to_ascii_lowercase().as_str() {
            "achievements" => Some(ToolsTab::Achievements),
            "stats" => Some(ToolsTab::Stats),
            "launch" => Some(ToolsTab::Launch),
            "drm" | "steamstub" => Some(ToolsTab::Drm),
            "playtime" => Some(ToolsTab::Playtime),
            _ => None,
        };
        if let Some(tab) = tab {
            controller.tools_set_tab(tab);
        }
    }
    if let Ok(modal) = std::env::var("LUATOOLS_DEBUG_MODAL") {
        match modal.trim().to_ascii_lowercase().as_str() {
            "onboarding" => controller.onboarding_open = true,
            "signin" | "sign-in" => controller.open_sign_in(None),
            _ => {}
        }
    }
    gpui_kit::application()
        .with_assets(assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            assets::load_fonts(cx);
            theme::apply_component_theme(cx);
            let bounds = if std::env::var_os("LUATOOLS_FIXED_BOUNDS").is_some() {
                Bounds {
                    origin: point(px(40.), px(40.)),
                    size: size(px(1280.), px(850.)),
                }
            } else {
                Bounds::centered(None, size(px(1280.), px(850.)), cx)
            };
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                focus: true,
                show: true,
                titlebar: Some(TitlebarOptions {
                    title: Some("Steam Library".into()),
                    ..Default::default()
                }),
                app_id: Some("luatools".into()),
                window_min_size: Some(size(px(980.), px(660.))),
                window_background: WindowBackgroundAppearance::Opaque,
                ..Default::default()
            };
            let opened = gpui_kit::open_window(options, cx, |window, cx| {
                window.set_window_title("Steam Library");
                cx.new(|cx| AppView::new(controller, cx))
            });
            if opened.is_err() {
                eprintln!("luatools: failed to open the window");
            } else {
                cx.activate(true);
            }
        });
    Ok(())
}
