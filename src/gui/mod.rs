use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText,
    ScrollArea, Stroke, TextureHandle, Theme, Ui, Vec2,
};
use regex::Regex;

use crate::appinfo;
use crate::auth::AuthSnapshot;
use crate::config;
use crate::core::AppCore;
use crate::downloads::{DownloadItemView, DownloadManager, JobSpec};
use crate::fixes;
use crate::freebooter::{self, FreebooterStatus};
use crate::gamestats;
use crate::installer::{InstallResult, LuaInstaller};
use crate::lua::{self, LuaContents};
use crate::models::*;
use crate::paths;
use crate::playtime;
use crate::plugin::{PluginService, PluginStatus};
use crate::sources::{self, SourceCheckRow};
use crate::steam::{self, LoaderHint};
use crate::vault::LuaVault;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

const BG: Color32 = Color32::from_rgb(11, 11, 18);
const PANEL: Color32 = Color32::from_rgb(16, 16, 26);
const CARD: Color32 = Color32::from_rgb(21, 21, 34);
const CARD_HOVER: Color32 = Color32::from_rgb(28, 28, 46);
const INPUT_BG: Color32 = Color32::from_rgb(14, 14, 24);
const BORDER: Color32 = Color32::from_rgb(38, 38, 58);
const ACCENT: Color32 = Color32::from_rgb(167, 139, 250);
const ACCENT_DIM: Color32 = Color32::from_rgb(48, 40, 82);
const GREEN: Color32 = Color32::from_rgb(74, 222, 128);
const RED: Color32 = Color32::from_rgb(248, 113, 113);
const BLUE: Color32 = Color32::from_rgb(96, 165, 250);
const YELLOW: Color32 = Color32::from_rgb(250, 204, 21);
const TEXT: Color32 = Color32::from_rgb(229, 231, 235);
const MUTED: Color32 = Color32::from_rgb(156, 163, 175);
const DIM: Color32 = Color32::from_rgb(107, 114, 128);

type UiTask = Box<dyn FnOnce(&mut LuaToolsApp) + Send>;

// ---------------------------------------------------------------------------
// State types
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Add,
    Manage,
    Builds,
    Tools,
    Mode,
    Fixes,
    Plugin,
    Downloads,
    Settings,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::Add => "Add",
            Page::Manage => "Manage",
            Page::Builds => "Depots",
            Page::Tools => "Tools",
            Page::Mode => "Mode",
            Page::Fixes => "Fixes",
            Page::Plugin => "Plugin",
            Page::Downloads => "Downloads",
            Page::Settings => "Settings",
        }
    }
}

#[derive(Clone)]
struct Toast {
    title: String,
    body: String,
    error: bool,
    until: Instant,
}

#[derive(Clone)]
struct LuaTile {
    app_id: i64,
    name: String,
    path: PathBuf,
    badge: Option<String>,
    modified: Option<SystemTime>,
}

#[derive(Clone)]
struct SourceRowView {
    name: String,
    display_name: String,
    status: String,
    needs_key: bool,
    locked: bool,
    stats: Option<String>,
    discord_url: Option<String>,
    kind: sources::SourceKind,
}

impl SourceRowView {
    fn available(&self) -> bool {
        self.status == "available"
    }
    fn can_download(&self) -> bool {
        self.available() && !self.locked
    }
    fn requires_luatools_auth(&self) -> bool {
        matches!(self.kind, sources::SourceKind::LuaToolsApi)
    }
    fn from_check(row: SourceCheckRow) -> Self {
        Self {
            name: row.id,
            display_name: row.display_name,
            status: row.status,
            needs_key: row.requires_key,
            locked: row.locked,
            stats: row.stats,
            discord_url: row.discord_url,
            kind: row.kind,
        }
    }
}

#[derive(Default)]
struct HomeState {
    recent: Vec<LuaTile>,
    game_count: usize,
}

struct AddState {
    search_text: String,
    results: Vec<SteamSearchResult>,
    results_open: bool,
    searching: bool,
    details: Option<GameDetails>,
    checking: bool,
    sources_loaded: bool,
    sources: Vec<SourceRowView>,
    dlc_info: Option<DlcInfo>,
    dlc_loading: bool,
    error: Option<String>,
    install_status: Option<String>,
    install_failed: bool,
    fast_fetch: bool,
    usage: Option<StandardUsage>,
    supporter: bool,
    hubcap_stats: Option<HubcapStats>,
    featured_top: Vec<SteamFeaturedItem>,
    featured_new: Vec<SteamFeaturedItem>,
    featured_loaded: bool,
    search_gen: u64,
    details_gen: u64,
    suppress_change: bool,
    auto_fetch_after_details: bool,
    silent_install: bool,
}

impl AddState {
    fn new(fast_fetch: bool) -> Self {
        Self {
            search_text: String::new(),
            results: Vec::new(),
            results_open: false,
            searching: false,
            details: None,
            checking: false,
            sources_loaded: false,
            sources: Vec::new(),
            dlc_info: None,
            dlc_loading: false,
            error: None,
            install_status: None,
            install_failed: false,
            fast_fetch,
            usage: None,
            supporter: false,
            hubcap_stats: None,
            featured_top: Vec::new(),
            featured_new: Vec::new(),
            featured_loaded: false,
            search_gen: 0,
            details_gen: 0,
            suppress_change: false,
            auto_fetch_after_details: false,
            silent_install: false,
        }
    }
}

struct ManageState {
    games: Vec<LuaTile>,
    selected: Option<i64>,
    search: String,
    loading: bool,
    filter_open: bool,
    selected_type: String,
    selected_genre: String,
    selected_year: String,
    selected_price: String,
    selected_content: String,
    selected_sort: String,
    page: usize,
    page_size: i32,
    backfill_started: bool,
}

impl Default for ManageState {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            selected: None,
            search: String::new(),
            loading: false,
            filter_open: false,
            selected_type: "Any".into(),
            selected_genre: "Any".into(),
            selected_year: "Any".into(),
            selected_price: "Any".into(),
            selected_content: "Any".into(),
            selected_sort: "Recently added".into(),
            page: 0,
            page_size: 24,
            backfill_started: false,
        }
    }
}

impl ManageState {
    fn has_active_filters(&self) -> bool {
        self.selected_type != "Any"
            || self.selected_genre != "Any"
            || self.selected_year != "Any"
            || self.selected_price != "Any"
            || self.selected_content != "Any"
    }
    fn clear_filters(&mut self) {
        self.selected_type = "Any".into();
        self.selected_genre = "Any".into();
        self.selected_year = "Any".into();
        self.selected_price = "Any".into();
        self.selected_content = "Any".into();
        self.page = 0;
    }
}

struct BuildsState {
    games: Vec<LuaTile>,
    selected: Option<i64>,
    contents: Option<LuaContents>,
    live_text: String,
    editor_text: String,
    editor_dirty: bool,
    variants: Vec<LuaVariant>,
    active_hash: Option<String>,
    selected_variant: Option<String>,
    depot_info: Option<AppDepotInfo>,
    depot_loading: bool,
    error: Option<String>,
    status: Option<String>,
    preset_label: String,
    search: String,
    selected_depots: HashSet<i64>,
    fetching_manifests: bool,
    manifest_status: Option<String>,
    depot_out_dir: String,
}

impl Default for BuildsState {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            selected: None,
            contents: None,
            live_text: String::new(),
            editor_text: String::new(),
            editor_dirty: false,
            variants: Vec::new(),
            active_hash: None,
            selected_variant: None,
            depot_info: None,
            depot_loading: false,
            error: None,
            status: None,
            preset_label: String::new(),
            search: String::new(),
            selected_depots: HashSet::new(),
            fetching_manifests: false,
            manifest_status: None,
            depot_out_dir: dirs::download_dir()
                .unwrap_or_else(|| {
                    dirs::home_dir()
                        .unwrap_or_else(|| PathBuf::from("."))
                        .join("Downloads")
                })
                .join("LuaTools")
                .to_string_lossy()
                .to_string(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolsTab {
    Playtime,
    Achievements,
    Stats,
    Launch,
    Drm,
}

struct ToolsState {
    games: Vec<LuaTile>,
    selected: Option<i64>,
    tab: ToolsTab,
    playtime: Option<i32>,
    edit_hours: String,
    account_id: Option<u32>,
    status: Option<String>,
    error: Option<String>,
    snapshot: Option<gamestats::GameStatsSnapshot>,
    stats_loading: bool,
    achievement_edits: HashMap<String, bool>,
    stat_inputs: HashMap<i32, String>,
    achievement_search: String,
    launch_state: Option<appinfo::LaunchState>,
    launch_edit: Vec<appinfo::LaunchOption>,
    launch_loading: bool,
}

impl Default for ToolsState {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            selected: None,
            tab: ToolsTab::Playtime,
            playtime: None,
            edit_hours: String::new(),
            account_id: None,
            status: None,
            error: None,
            snapshot: None,
            stats_loading: false,
            achievement_edits: HashMap::new(),
            stat_inputs: HashMap::new(),
            achievement_search: String::new(),
            launch_state: None,
            launch_edit: Vec::new(),
            launch_loading: false,
        }
    }
}

#[derive(Default)]
struct FixesState {
    listings: Option<DenuvoListingsResponse>,
    loading: bool,
    error: Option<String>,
    selected_app: Option<i64>,
    selected_name: Option<String>,
    fixes: Option<DenuvoFixesResponse>,
    fixes_loading: bool,
    applied: Vec<AppliedFixIndexEntry>,
    search: String,
}

struct PluginState {
    status: PluginStatus,
    busy: bool,
    error: Option<String>,
    last_checked: Option<Instant>,
}

impl Default for PluginState {
    fn default() -> Self {
        Self {
            status: PluginStatus::default(),
            busy: false,
            error: None,
            last_checked: None,
        }
    }
}

struct SettingsState {
    steam_override_input: String,
    hubcap_key_input: String,
    hubcap_status: Option<String>,
    hubcap_error: Option<String>,
    update_status: Option<String>,
    about_latest: Option<String>,
    extra_id: String,
    extra_name: String,
    extra_url: String,
    extra_key: String,
    extra_requires_key: bool,
    extra_discord: String,
    extra_error: Option<String>,
}

struct ModeState {
    loader: LoaderHint,
    sf_status: FreebooterStatus,
    busy: bool,
    error: Option<String>,
}

impl Default for ModeState {
    fn default() -> Self {
        Self {
            loader: LoaderHint::default(),
            sf_status: FreebooterStatus::default(),
            busy: false,
            error: None,
        }
    }
}

#[derive(Clone)]
enum ConfirmAction {
    DeleteLua(i64, String),
    RevertFix {
        app_id: i64,
        fix_id: String,
        game_name: String,
    },
    UninstallPlugin,
    ClearHistory,
    SaveStats {
        app_id: i64,
        edit: gamestats::GameStatsEdit,
    },
    RestoreAllLaunch,
    RestoreLaunch {
        app_id: i64,
        original: Vec<appinfo::LaunchOption>,
    },
    RemoveSteamStub {
        app_id: i64,
        game_name: String,
    },
}

#[derive(Clone)]
struct ConfirmDialog {
    title: String,
    body: String,
    confirm_label: String,
    action: ConfirmAction,
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

pub struct LuaToolsApp {
    core: AppCore,
    manager: DownloadManager,
    bridge: crate::bridge::Bridge,
    rt: tokio::runtime::Runtime,
    ctx: egui::Context,
    tx: Sender<UiTask>,
    rx: Receiver<UiTask>,
    page: Page,
    toast: Option<Toast>,
    images: HashMap<String, Option<TextureHandle>>,
    pending_images: HashSet<String>,
    auth: AuthSnapshot,
    usage: Option<StandardUsage>,
    supporter: bool,
    steam_found: bool,
    steam_path: Option<String>,
    steam_status: String,
    plugin_status: PluginStatus,
    mode: ModeState,
    home: HomeState,
    add: AddState,
    manage: ManageState,
    builds: BuildsState,
    tools: ToolsState,
    fixes: FixesState,
    plugin: PluginState,
    settings: SettingsState,
    sign_in_open: bool,
    sign_in_waiting: bool,
    sign_in_code: String,
    sign_in_error: Option<String>,
    confirm: Option<ConfirmDialog>,
    startup_url: Option<String>,
    watcher_active: bool,
    watched_lua_dir: Option<PathBuf>,
    watcher: Option<notify::RecommendedWatcher>,
    lua_fingerprint: u64,
    onboarding_open: bool,
    onboarding_apply_recommended: bool,
    onboarding_install_plugin: bool,
}

impl LuaToolsApp {
    fn new(cc: &eframe::CreationContext<'_>, startup_url: Option<String>) -> Self {
        let core = AppCore::new();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let manager = DownloadManager::new(core.clone());
        manager.bind_runtime(rt.handle().clone());
        let bridge = crate::bridge::Bridge::new(core.clone(), manager.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        configure_style(&ctx);
        let steam_root = core.steam_root();
        let loader = steam::detect_loader_hint(steam_root.as_deref());
        let initial_lua_fp = core.lua_dir().map(|d| lua_dir_fingerprint(&d)).unwrap_or(0);
        let snapshot = core.settings.snapshot();
        let snapshot_completed = core.cache.onboarding_complete();
        let app = Self {
            core: core.clone(),
            manager,
            bridge: bridge.clone(),
            rt,
            ctx,
            tx,
            rx,
            page: Page::Home,
            toast: None,
            images: HashMap::new(),
            pending_images: HashSet::new(),
            auth: AuthSnapshot::default(),
            usage: None,
            supporter: false,
            steam_found: false,
            steam_path: steam_root.as_ref().map(|p| p.to_string_lossy().to_string()),
            steam_status: "Checking Steam…".into(),
            plugin_status: PluginStatus::default(),
            mode: ModeState {
                loader,
                ..Default::default()
            },
            home: HomeState::default(),
            add: AddState::new(snapshot.fast_fetch.unwrap_or(false)),
            manage: ManageState::default(),
            builds: BuildsState::default(),
            tools: ToolsState::default(),
            fixes: FixesState::default(),
            plugin: PluginState::default(),
            settings: SettingsState {
                steam_override_input: snapshot.steam_path_override.clone().unwrap_or_default(),
                hubcap_key_input: snapshot.hubcap_api_key.clone().unwrap_or_default(),
                hubcap_status: None,
                hubcap_error: None,
                update_status: None,
                about_latest: None,
                extra_id: String::new(),
                extra_name: String::new(),
                extra_url: String::new(),
                extra_key: String::new(),
                extra_requires_key: false,
                extra_discord: String::new(),
                extra_error: None,
            },
            sign_in_open: false,
            sign_in_waiting: false,
            sign_in_code: String::new(),
            sign_in_error: None,
            confirm: None,
            startup_url,
            watcher_active: false,
            watched_lua_dir: None,
            watcher: None,
            lua_fingerprint: initial_lua_fp,
            onboarding_open: !snapshot_completed,
            onboarding_apply_recommended: true,
            onboarding_install_plugin: true,
        };
        let mut app = app;
        app.startup_tasks();
        app.rearm_file_watcher();
        app
    }

    fn spawn<F, O>(&self, fut: F)
    where
        F: Future<Output = O> + Send + 'static,
        O: FnOnce(&mut LuaToolsApp) + Send + 'static,
    {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let task = fut.await;
            let boxed: UiTask = Box::new(task);
            let _ = tx.send(boxed);
            ctx.request_repaint();
        });
    }

    fn toast(&mut self, title: &str, body: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            title: title.to_string(),
            body: body.into(),
            error,
            until: Instant::now() + Duration::from_secs(if error { 6 } else { 4 }),
        });
    }

    fn startup_tasks(&self) {
        let core = self.core.clone();
        self.spawn(async move {
            let ok = core.auth.initialize().await;
            let snapshot = core.auth.snapshot();
            let usage = if ok {
                core.api.get_standard_usage().await
            } else {
                None
            };
            let supporter = if ok {
                core.api
                    .get_supporter_status()
                    .await
                    .map(|s| s.is_supporter)
                    .unwrap_or(false)
            } else {
                false
            };
            Box::new(move |app: &mut LuaToolsApp| {
                app.auth = snapshot;
                app.usage = usage;
                app.supporter = supporter;
            })
        });

        // Steam status + app list -> home + plugin + mode + background jobs.
        let core = self.core.clone();
        self.spawn(async move {
            let root = core.steam_root();
            let valid = root
                .as_ref()
                .map(|p| steam::is_valid_steam(p))
                .unwrap_or(false);
            if valid {
                let _ = core.app_list.ensure_loaded().await;
            }
            let recent = if let Some(root) = root.as_ref().filter(|_| valid) {
                let dir = core
                    .lua_dir()
                    .unwrap_or_else(|| steam::st_plug_in_dir(root));
                let vault = LuaVault::new(Some(dir.clone()));
                let mut items: Vec<LuaTile> = LuaInstaller::enumerate_installed(&dir)
                    .into_iter()
                    .map(|(id, path)| {
                        let name = core
                            .app_list
                            .get_name(id)
                            .or_else(|| core.app_info.get_cached(id).map(|i| i.name))
                            .unwrap_or_else(|| format!("App {id}"));
                        let badge = vault
                            .get_active_hash(id)
                            .and_then(|h| vault.get_variants(id).into_iter().find(|v| v.hash == h))
                            .map(|v| v.display_label());
                        LuaTile {
                            app_id: id,
                            name,
                            modified: std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
                            path,
                            badge,
                        }
                    })
                    .collect();
                items.sort_by(|a, b| b.modified.cmp(&a.modified));
                if core.uses_freebooter() {
                    let pairs: Vec<(i64, Option<String>)> = items
                        .iter()
                        .map(|t| (t.app_id, Some(t.name.clone())))
                        .collect();
                    freebooter::sync_entries_from_luas(&pairs);
                }
                items
            } else {
                Vec::new()
            };
            let count = recent.len();
            let root_str = root.as_ref().map(|p| p.to_string_lossy().to_string());
            let state = if valid {
                format!("Steam detected · {}", root_str.clone().unwrap_or_default())
            } else {
                "Steam not found. Set its location in Settings.".to_string()
            };
            let loader =
                steam::detect_loader_hint(root_str.as_deref().map(PathBuf::from).as_deref());
            Box::new(move |app: &mut LuaToolsApp| {
                app.steam_found = valid;
                app.steam_path = root_str;
                app.steam_status = state;
                app.home.recent = recent.into_iter().take(8).collect();
                app.home.game_count = count;
                app.mode.loader = loader;
            })
        });

        // Plugin status.
        let core = self.core.clone();
        self.spawn(async move {
            let service = PluginService::new(core.steam_root(), core.github.clone());
            let status = service.get_status(true).await;
            Box::new(move |app: &mut LuaToolsApp| {
                app.plugin_status = status.clone();
                app.plugin.status = status;
            })
        });

        // Background maintenance: analytics, hardware blacklist, donate keys,
        // staging sweep. These mirror the Windows startup side effects.
        let core = self.core.clone();
        self.rt.spawn(async move {
            let _ = tokio::task::spawn_blocking(paths::sweep_staging);
            let donate = core.donate.clone();
            let hardware = core.hardware.clone();
            freebooter::sync_hubcap_key(core.settings.hubcap_api_key().as_deref());
            tokio::join!(
                donate.send_pending_if_enabled(),
                hardware.ensure_fresh(),
                crate::api::track_app_launch()
            );
        });

        // Local plugin bridge + CEF injector. The CEF injector calls the
        // bridge in-process, so the store-page plugin still works when another
        // local service occupies port 6767. The HTTP listener remains for
        // compatibility when the port is free.
        let bridge_for_http = self.bridge.clone();
        self.rt.spawn(async move {
            let _ = crate::bridge::serve_bridge(bridge_for_http).await;
        });
        let bridge_for_cef = self.bridge.clone();
        self.rt.spawn(async move {
            crate::cef::CefInjector::with_bridge(bridge_for_cef).spawn_loop();
        });

        // Automatic SteamStub removal watcher. The injector also scans
        // installs/launches, but watching from LuaTools guarantees a game
        // downloaded while Steam is already running gets its DRM stripped
        // without restarting Steam or reopening LuaTools.
        let core = self.core.clone();
        self.rt.spawn(async move {
            let mut seen: HashMap<i64, steam::AppInstallFingerprint> = HashMap::new();
            loop {
                if core.uses_freebooter() {
                    if let Some(root) = core.valid_steam_root() {
                        let mut managed = Vec::new();
                        if let Ok(entries) = std::fs::read_dir(freebooter::lua_dir()) {
                            for entry in entries.flatten() {
                                let path = entry.path();
                                if !path
                                    .extension()
                                    .and_then(|s| s.to_str())
                                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lua"))
                                {
                                    continue;
                                }
                                if let Some(id) = path
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .and_then(|s| s.parse::<i64>().ok())
                                {
                                    managed.push(id);
                                }
                            }
                        }
                        let managed_set: HashSet<i64> = managed.iter().copied().collect();
                        for app_id in managed {
                            let Some(state) = steam::app_install_state(&root, app_id) else {
                                seen.remove(&app_id);
                                continue;
                            };
                            if !state.fully_installed {
                                seen.remove(&app_id);
                                continue;
                            }
                            if seen.get(&app_id) == Some(&state) {
                                continue;
                            }
                            if let Some(dir) = steam::get_install_dir(&root, app_id) {
                                let _ = tokio::task::spawn_blocking(move || {
                                    freebooter::remove_steamstub_in_dir(&dir)
                                })
                                .await;
                                seen.insert(app_id, state);
                            }
                        }
                        seen.retain(|id, _| managed_set.contains(id));
                    }
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
    }

    fn update_auth_summary(&mut self) {
        self.auth = self.core.auth.snapshot();
    }

    fn rearm_file_watcher(&mut self) {
        let lua_dir = self.core.lua_dir();
        if self.watcher_active && self.watched_lua_dir == lua_dir {
            return;
        }
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let (event_tx, event_rx) = std::sync::mpsc::channel::<()>();
        let mut watcher =
            match notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if res.is_ok() {
                    let _ = event_tx.send(());
                }
            }) {
                Ok(w) => w,
                Err(_) => return,
            };
        use notify::Watcher;
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(d) = &lua_dir {
            dirs.push(d.clone());
        }
        dirs.push(paths::plugin_dir());
        dirs.push(paths::vault_dir());
        for dir in &dirs {
            if dir.is_dir() {
                let _ = watcher.watch(dir, notify::RecursiveMode::Recursive);
            } else if let Some(parent) = dir.parent() {
                if parent.is_dir() {
                    let _ = watcher.watch(parent, notify::RecursiveMode::NonRecursive);
                }
            }
        }
        let fb_config = freebooter::config_dir();
        if fb_config.is_dir() {
            let _ = watcher.watch(&fb_config, notify::RecursiveMode::NonRecursive);
        }
        self.watcher = Some(watcher);
        std::thread::spawn(move || {
            while event_rx.recv().is_ok() {
                std::thread::sleep(Duration::from_millis(220));
                while event_rx.try_recv().is_ok() {}
                let tx2 = tx.clone();
                let ctx2 = ctx.clone();
                let task: UiTask = Box::new(move |app: &mut LuaToolsApp| {
                    let fp = app
                        .core
                        .lua_dir()
                        .map(|d| lua_dir_fingerprint(&d))
                        .unwrap_or(0);
                    if fp != app.lua_fingerprint {
                        app.lua_fingerprint = fp;
                    }
                    app.refresh_home();
                    app.sync_freebooter_entries();
                    match app.page {
                        Page::Manage => app.refresh_manage(),
                        Page::Builds => {
                            app.refresh_manage();
                            if !app.builds.editor_dirty {
                                app.reload_builds_app();
                            }
                        }
                        Page::Mode => app.refresh_mode_status(),
                        Page::Fixes => app.refresh_applied_fixes(),
                        Page::Plugin => app.refresh_plugin_status(),
                        _ => {}
                    }
                    app.rearm_file_watcher();
                });
                if tx2.send(task).is_ok() {
                    ctx2.request_repaint();
                }
            }
        });
        // Keep the watcher alive inside the app; when the app drops it the
        // event channel closes and the forwarding thread exits. If the lua
        // folder does not exist yet, leave watched_lua_dir as None so the
        // next event re-arms with a recursive watch once it is created.
        self.watcher_active = true;
        self.watched_lua_dir = lua_dir.filter(|d| d.is_dir());
    }

    fn sync_freebooter_entries(&self) {
        if !self.core.uses_freebooter() {
            return;
        }
        let Some(dir) = self.core.lua_dir() else {
            return;
        };
        let items: Vec<(i64, Option<String>)> = LuaInstaller::enumerate_installed(&dir)
            .into_iter()
            .map(|(id, _)| {
                let name = self
                    .core
                    .app_info
                    .get_cached(id)
                    .map(|i| i.name)
                    .or_else(|| self.core.app_list.get_name(id));
                (id, name)
            })
            .collect();
        // Sync in a blocking helper: this only edits config.yaml when a
        // missing entry is found, so repeated watcher events are cheap.
        freebooter::sync_entries_from_luas(&items);
    }

    fn refresh_home(&self) {
        let core = self.core.clone();
        self.spawn(async move {
            let Some(root) = core.valid_steam_root() else {
                return Box::new(|app: &mut LuaToolsApp| {
                    app.home.recent.clear();
                    app.home.game_count = 0;
                }) as UiTask;
            };
            let _ = core.app_list.ensure_loaded().await;
            let dir = core
                .lua_dir()
                .unwrap_or_else(|| steam::st_plug_in_dir(&root));
            let vault = LuaVault::new(Some(dir.clone()));
            let mut items: Vec<LuaTile> = LuaInstaller::enumerate_installed(&dir)
                .into_iter()
                .map(|(id, path)| LuaTile {
                    app_id: id,
                    name: core
                        .app_list
                        .get_name(id)
                        .or_else(|| core.app_info.get_cached(id).map(|i| i.name))
                        .unwrap_or_else(|| format!("App {id}")),
                    modified: std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
                    badge: vault
                        .get_active_hash(id)
                        .and_then(|h| vault.get_variants(id).into_iter().find(|v| v.hash == h))
                        .map(|v| v.display_label()),
                    path,
                })
                .collect();
            items.sort_by(|a, b| b.modified.cmp(&a.modified));
            let count = items.len();
            let recent: Vec<LuaTile> = items.into_iter().take(8).collect();
            Box::new(move |app: &mut LuaToolsApp| {
                app.home.recent = recent;
                app.home.game_count = count;
            })
        });
    }

    fn refresh_manage(&self) {
        let core = self.core.clone();
        self.spawn(async move {
            let Some(root) = core.valid_steam_root() else {
                return Box::new(|app: &mut LuaToolsApp| {
                    app.manage.games.clear();
                    app.manage.loading = false;
                }) as UiTask;
            };
            let _ = core.app_list.ensure_loaded().await;
            let dir = core
                .lua_dir()
                .unwrap_or_else(|| steam::st_plug_in_dir(&root));
            let vault = LuaVault::new(Some(dir.clone()));
            let mut games: Vec<LuaTile> = LuaInstaller::enumerate_installed(&dir)
                .into_iter()
                .map(|(id, path)| LuaTile {
                    app_id: id,
                    name: core
                        .app_list
                        .get_name(id)
                        .or_else(|| core.app_info.get_cached(id).map(|i| i.name))
                        .unwrap_or_else(|| format!("App {id}")),
                    modified: std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
                    badge: vault
                        .get_active_hash(id)
                        .and_then(|h| vault.get_variants(id).into_iter().find(|v| v.hash == h))
                        .map(|v| v.display_label()),
                    path,
                })
                .collect();
            games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            let builds_games = games.clone();
            let tools_games = games.clone();
            Box::new(move |app: &mut LuaToolsApp| {
                app.manage.games = games;
                app.manage.loading = false;
                app.manage.backfill_started = false;
                if app.page == Page::Builds {
                    app.builds.games = builds_games;
                    if app.builds.selected.is_none() {
                        if let Some(first) = app.builds.games.first().map(|g| g.app_id) {
                            app.select_builds_app(first);
                        }
                    }
                }
                if app.page == Page::Tools {
                    app.tools.games = tools_games;
                    if app.tools.selected.is_none() {
                        if let Some(first) = app.tools.games.first().map(|g| g.app_id) {
                            app.select_tool_game(first);
                        }
                    }
                }
            })
        });
    }

    fn refresh_plugin_status(&self) {
        let core = self.core.clone();
        self.spawn(async move {
            let service = PluginService::new(core.steam_root(), core.github.clone());
            let status = service.get_status(true).await;
            Box::new(move |app: &mut LuaToolsApp| {
                app.plugin_status = status.clone();
                app.plugin.status = status;
                app.plugin.last_checked = Some(Instant::now());
            })
        });
    }

    fn refresh_applied_fixes(&self) {
        let core = self.core.clone();
        let applied = fixes::list_applied_fixes(&core);
        self.spawn(
            async move { Box::new(move |app: &mut LuaToolsApp| app.fixes.applied = applied) },
        );
    }

    fn refresh_fix_listings(&self) {
        let core = self.core.clone();
        self.spawn(async move {
            let res = core.api.get_denuvo_listings().await;
            Box::new(move |app: &mut LuaToolsApp| {
                app.fixes.loading = false;
                match res {
                    Some(r) => {
                        app.fixes.listings = Some(r);
                        app.fixes.error = None;
                    }
                    None => {
                        app.fixes.error =
                            Some("Couldn't load fixes. Check your connection.".into());
                    }
                }
            })
        });
    }

    fn select_fix_game(&mut self, app_id: i64, name: String) {
        self.fixes.selected_app = Some(app_id);
        self.fixes.selected_name = Some(name);
        self.fixes.fixes = None;
        self.fixes.fixes_loading = true;
        let core = self.core.clone();
        self.spawn(async move {
            let res = core.api.get_denuvo_fixes(&app_id.to_string()).await;
            Box::new(move |app: &mut LuaToolsApp| {
                app.fixes.fixes_loading = false;
                app.fixes.fixes = res;
            })
        });
    }

    fn refresh_mode_status(&self) {
        let core = self.core.clone();
        self.spawn(async move {
            let sf = freebooter::get_status(&core.github).await;
            Box::new(move |app: &mut LuaToolsApp| {
                app.mode.sf_status = sf;
                app.mode.loader = steam::detect_loader_hint(
                    app.steam_path.as_deref().map(PathBuf::from).as_deref(),
                );
            })
        });
    }

    fn start_steam_freebooter_install(&mut self) {
        self.mode.busy = true;
        self.mode.error = None;
        let core = self.core.clone();
        self.spawn(async move {
            let res = freebooter::install_public(&core).await;
            Box::new(move |app: &mut LuaToolsApp| {
                app.mode.busy = false;
                match res {
                    Ok(status) => {
                        app.mode.sf_status = status;
                        app.mode.loader = LoaderHint::SteamFreebooter;
                        app.core.settings.set_selected_mode(Some("SteamFreebooter".into()));
                        app.core.settings.set_fast_fetch(true);
                        app.add.fast_fetch = true;
                        app.sync_freebooter_entries();
                        app.toast(
                            "steam-freebooter",
                            "Installed. Restart Steam to load it; luas now go to ~/.config/steam-freebooter/lua.",
                            false,
                        );
                        app.rearm_file_watcher();
                        app.refresh_home();
                        app.refresh_manage();
                    }
                    Err(e) => {
                        app.mode.error = Some(e.clone());
                        app.toast("steam-freebooter", e, true);
                    }
                }
            })
        });
    }

    fn select_tool_game(&mut self, app_id: i64) {
        self.tools.selected = Some(app_id);
        self.tools.status = None;
        self.tools.error = None;
        self.tools.achievement_edits.clear();
        self.tools.stat_inputs.clear();
        self.tools.achievement_search.clear();
        self.tools.launch_state = None;
        self.tools.launch_edit.clear();
        let Some(root) = self.core.valid_steam_root() else {
            self.tools.error = Some("Steam not found.".into());
            return;
        };
        let acct = playtime::current_account_id(&root);
        self.tools.account_id = acct;
        match playtime::get_minutes(&root, app_id) {
            Some(mins) => {
                self.tools.playtime = Some(mins);
                self.tools.edit_hours = format!("{:.2}", mins as f64 / 60.0);
            }
            None => {
                self.tools.playtime = None;
                self.tools.edit_hours = String::new();
            }
        }
        self.tools.stats_loading = true;
        self.tools.launch_loading = true;
        let core = self.core.clone();
        self.spawn(async move {
            let handle = tokio::task::spawn_blocking(move || {
                let snapshot = gamestats::load_snapshot(&core, app_id);
                let launch = appinfo::read_state(&core, app_id);
                (snapshot, launch)
            });
            let (snapshot, launch) = handle.await.unwrap_or_default();
            Box::new(move |app: &mut LuaToolsApp| {
                if app.tools.selected != Some(app_id) {
                    return;
                }
                app.tools.stats_loading = false;
                app.tools.launch_loading = false;
                app.tools.stat_inputs.clear();
                for stat in &snapshot.stats {
                    let text = if stat.is_float {
                        format!("{}", stat.value)
                    } else {
                        format!("{}", stat.value.round() as i64)
                    };
                    app.tools.stat_inputs.insert(stat.stat_id, text);
                }
                app.tools.snapshot = Some(snapshot);
                match launch {
                    Some(state) => {
                        app.tools.launch_edit = state.current.clone();
                        app.tools.launch_state = Some(state);
                    }
                    None => {
                        app.tools.launch_state = None;
                        app.tools.launch_edit.clear();
                    }
                }
            })
        });
    }

    fn reload_tool_snapshot(&mut self, app_id: i64) {
        self.tools.stats_loading = true;
        let core = self.core.clone();
        self.spawn(async move {
            let snapshot =
                tokio::task::spawn_blocking(move || gamestats::load_snapshot(&core, app_id))
                    .await
                    .unwrap_or_default();
            Box::new(move |app: &mut LuaToolsApp| {
                if app.tools.selected != Some(app_id) {
                    return;
                }
                app.tools.stats_loading = false;
                app.tools.achievement_edits.clear();
                app.tools.stat_inputs.clear();
                for stat in &snapshot.stats {
                    let text = if stat.is_float {
                        format!("{}", stat.value)
                    } else {
                        format!("{}", stat.value.round() as i64)
                    };
                    app.tools.stat_inputs.insert(stat.stat_id, text);
                }
                app.tools.snapshot = Some(snapshot);
            })
        });
    }

    fn reload_tool_launch(&mut self, app_id: i64) {
        self.tools.launch_loading = true;
        let core = self.core.clone();
        self.spawn(async move {
            let launch = tokio::task::spawn_blocking(move || appinfo::read_state(&core, app_id))
                .await
                .unwrap_or(None);
            Box::new(move |app: &mut LuaToolsApp| {
                if app.tools.selected != Some(app_id) {
                    return;
                }
                app.tools.launch_loading = false;
                match launch {
                    Some(state) => {
                        app.tools.launch_edit = state.current.clone();
                        app.tools.launch_state = Some(state);
                    }
                    None => {
                        app.tools.launch_state = None;
                        app.tools.launch_edit.clear();
                    }
                }
            })
        });
    }

    fn build_stats_edit(&self) -> Result<gamestats::GameStatsEdit, String> {
        let mut edit = gamestats::GameStatsEdit::default();
        for (api, unlocked) in &self.tools.achievement_edits {
            edit.achievements.insert(api.clone(), *unlocked);
        }
        if let Some(snapshot) = &self.tools.snapshot {
            for stat in &snapshot.stats {
                let Some(text) = self.tools.stat_inputs.get(&stat.stat_id) else {
                    continue;
                };
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let value = trimmed
                    .parse::<f64>()
                    .map_err(|_| format!("Invalid value for stat {}", stat.display_name))?;
                if (value - stat.value).abs() > 1e-9 {
                    edit.stats.insert(stat.api_name.clone(), value);
                }
            }
        }
        Ok(edit)
    }

    fn save_stats_with_edit(&mut self, app_id: i64, edit: gamestats::GameStatsEdit) {
        let was_running = steam::is_steam_running();
        if was_running {
            steam::stop_steam();
        }
        let res = gamestats::save_to_file(&self.core, app_id, &edit);
        if was_running {
            if let Some(root) = self.core.valid_steam_root() {
                steam::start_steam(&root);
            }
        }
        match res {
            Ok(msg) => {
                self.toast("Tools", msg, false);
                self.tools.status = Some("Saved to Steam's files.".into());
                self.tools.error = None;
                self.reload_tool_snapshot(app_id);
            }
            Err(e) => {
                self.toast("Tools", format!("Couldn't save: {e}"), true);
                self.tools.error = Some(format!("Couldn't save: {e}"));
            }
        }
    }

    fn save_playtime_hours(&mut self) {
        let Some(app_id) = self.tools.selected else {
            return;
        };
        let parsed = self
            .tools
            .edit_hours
            .trim()
            .replace(',', ".")
            .parse::<f64>();
        let Ok(hours) = parsed else {
            self.tools.error = Some("Enter a non-negative number of hours.".into());
            return;
        };
        if hours < 0.0 || !hours.is_finite() {
            self.tools.error = Some("Enter a non-negative number of hours.".into());
            return;
        }
        let minutes = (hours * 60.0).round() as i32;
        let Some(root) = self.core.valid_steam_root() else {
            return;
        };
        let was_running = steam::is_steam_running();
        if was_running {
            steam::stop_steam();
        }
        let res = playtime::set_minutes(&root, app_id, minutes);
        if was_running {
            steam::start_steam(&root);
        }
        match res {
            Ok(()) => {
                self.tools.playtime = Some(minutes);
                self.tools.edit_hours = format!("{:.2}", minutes as f64 / 60.0);
                self.tools.status = Some("Saved to Steam's files.".into());
                self.tools.error = None;
                self.toast(
                    "Playtime",
                    format!("Playtime set to {:.2} hours.", minutes as f64 / 60.0),
                    false,
                );
            }
            Err(e) => {
                self.tools.error = Some(format!("Couldn't save: {e}"));
                self.tools.status = None;
            }
        }
    }

    fn select_builds_app(&mut self, app_id: i64) {
        if self.builds.selected != Some(app_id) {
            self.builds.selected_variant = None;
            self.builds.selected_depots.clear();
            self.builds.manifest_status = None;
            self.builds.editor_dirty = false;
        }
        self.builds.selected = Some(app_id);
        self.builds.error = None;
        self.builds.status = None;
        self.builds.preset_label.clear();
        self.builds.depot_info = None;
        self.builds.depot_loading = true;
        self.reload_builds_app();
        let core = self.core.clone();
        self.spawn(async move {
            let info = core.depot_info.get(app_id).await;
            Box::new(move |app: &mut LuaToolsApp| {
                if app.builds.selected == Some(app_id) {
                    app.builds.depot_loading = false;
                    app.builds.depot_info = info;
                }
            })
        });
    }

    fn reload_builds_app(&mut self) {
        let Some(app_id) = self.builds.selected else {
            return;
        };
        let vault = self.core.vault();
        let text = vault.read_live_text(app_id);
        if !text.is_empty() {
            vault.sync_default_from_live(app_id);
        }
        let contents = lua::parse_text(&text, app_id);
        let variants = vault.get_variants(app_id);
        let active_hash = vault.get_active_hash(app_id);
        self.builds.variants = variants;
        self.builds.active_hash = active_hash.clone();
        self.builds.contents = Some(contents);
        self.builds.live_text = text.clone();
        self.builds.editor_text = text;
        self.builds.editor_dirty = false;
        if self.builds.selected_variant.is_none() {
            self.builds.selected_variant = active_hash;
        }
    }

    fn save_builds_editor(&mut self, as_preset: bool) {
        let Some(app_id) = self.builds.selected else {
            return;
        };
        let vault = self.core.vault();
        if as_preset {
            let label = self.builds.preset_label.trim();
            let label = if label.is_empty() { None } else { Some(label) };
            match vault.save_text(app_id, &self.builds.editor_text, label) {
                Some(_) => {
                    self.builds.status = Some("Saved as a preset.".into());
                    self.builds.preset_label.clear();
                }
                None => self.builds.error = Some("Couldn't save the preset.".into()),
            }
        } else if vault.write_live(app_id, &self.builds.editor_text) {
            vault.sync_default_from_live(app_id);
            self.builds.status = Some("Written to the live lua file.".into());
        } else {
            self.builds.error = Some("Couldn't save. The lua file may be in use.".into());
        }
        self.reload_builds_app();
        self.refresh_home();
        self.refresh_manage();
    }

    fn apply_variant(&mut self, app_id: i64, hash: &str) {
        let vault = self.core.vault();
        let found = vault
            .get_variants(app_id)
            .into_iter()
            .find(|v| v.hash == hash);
        if let Some(variant) = found {
            if vault.apply(app_id, &variant) {
                self.builds.selected_variant = Some(hash.to_string());
                self.builds.status = Some(format!("Now using '{}'.", variant.display_label()));
                self.reload_builds_app();
                self.refresh_home();
                self.refresh_manage();
            } else {
                self.builds.error = Some("Couldn't apply this variant.".into());
            }
        }
    }

    fn image_for(&mut self, url: Option<&str>, size: Vec2) -> Option<TextureHandle> {
        let url = url?.trim();
        if url.is_empty() {
            return None;
        }
        if let Some(existing) = self.images.get(url) {
            return existing.clone();
        }
        if self.pending_images.insert(url.to_string()) {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .ok();
            let url_owned = url.to_string();
            let ctx = self.ctx.clone();
            self.spawn(async move {
                let mut texture = None;
                if let Some(client) = client {
                    if let Ok(res) = client.get(&url_owned).send().await {
                        if let Ok(bytes) = res.bytes().await {
                            if let Ok(img) = image::load_from_memory(&bytes) {
                                let rgba = img.to_rgba8();
                                let color = egui::ColorImage::from_rgba_unmultiplied(
                                    [rgba.width() as usize, rgba.height() as usize],
                                    rgba.as_raw(),
                                );
                                texture = Some(ctx.load_texture(
                                    format!("cover-{url_owned}"),
                                    color,
                                    egui::TextureOptions::LINEAR,
                                ));
                            }
                        }
                    }
                }
                let url_key = url_owned.clone();
                let _ = size;
                Box::new(move |app: &mut LuaToolsApp| {
                    app.pending_images.remove(&url_key);
                    app.images.insert(url_key, texture);
                }) as UiTask
            });
        }
        None
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        let links: Vec<String> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.as_ref().map(|p| p.to_string_lossy().to_string()))
                .collect()
        });
        if dropped.is_empty() && links.is_empty() {
            return;
        }
        if !dropped.is_empty() {
            let paths: Vec<PathBuf> = dropped
                .into_iter()
                .filter(|p| lua::is_installable(p))
                .collect();
            if paths.is_empty() {
                self.toast(
                    "Nothing to install",
                    "Drop .lua, .manifest, or .zip files.",
                    true,
                );
            } else if let Some(root) = self.core.valid_steam_root() {
                let installer = LuaInstaller::new(
                    Some(root),
                    self.core.lua_dir(),
                    self.core.settings.auto_update_apps(),
                    self.core.vault(),
                    self.core.cache.clone(),
                );
                let mut installed = 0usize;
                let mut manifests = 0usize;
                let mut failed = 0usize;
                let mut first_err: Option<String> = None;
                for path in paths {
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.to_ascii_lowercase())
                        .unwrap_or_default();
                    let app_id_hint = match ext.as_str() {
                        "lua" => lua::app_id_from_name(&path),
                        "zip" => lua::app_id_for_zip(&path),
                        _ => None,
                    };
                    let r: Option<InstallResult> = match ext.as_str() {
                        "manifest" => Some(installer.install_manifest_file(&path)),
                        "lua" => {
                            app_id_hint.map(|id| installer.install_lua_file(&path, id, false, None))
                        }
                        "zip" => {
                            app_id_hint.map(|id| installer.install_zip(&path, id, false, None))
                        }
                        _ => None,
                    };
                    if let (Some(r), Some(id)) = (&r, app_id_hint) {
                        if r.lua_installed && self.core.uses_freebooter() {
                            let name = self
                                .core
                                .app_info
                                .get_cached(id)
                                .map(|i| i.name)
                                .or_else(|| self.core.app_list.get_name(id));
                            freebooter::add_entry(id, name.as_deref());
                        }
                    }
                    match r {
                        Some(r) => {
                            if r.lua_installed {
                                installed += 1;
                            }
                            if r.manifest_count > 0 {
                                manifests += 1;
                            }
                            if let Some(e) = r.error {
                                first_err = Some(e);
                            }
                            failed += r.failed.len();
                        }
                        None => {
                            first_err = Some(format!("{}: unrecognised file name", path.display()));
                        }
                    }
                }
                let mut msg = Vec::new();
                if installed > 0 {
                    msg.push(format!("{installed} lua(s)"));
                }
                if manifests > 0 {
                    msg.push(format!("{manifests} manifest(s)"));
                }
                let body = if !msg.is_empty() {
                    format!("Installed {} to Steam.", msg.join(" + "))
                } else {
                    first_err.unwrap_or_else(|| "Nothing installed.".into())
                };
                self.toast(
                    "Install",
                    body,
                    failed > 0 || (installed == 0 && manifests == 0),
                );
                self.refresh_home();
                self.refresh_manage();
            } else {
                self.toast(
                    "Steam not found",
                    "Set the Steam folder in Settings first.",
                    true,
                );
            }
        }
        // Links dropped as text (SteamDB / store links) are handled via the
        // Add page search box; dropped plain text is not available in egui.
        let _ = links;
    }

    fn handle_startup_url(&mut self) {
        let Some(url) = self.startup_url.take() else {
            return;
        };
        if let Some(rest) = url.strip_prefix("luatools://") {
            let parts: Vec<&str> = rest.split('/').collect();
            let action = parts.first().copied().unwrap_or("");
            let mut target = parts.get(1).copied().unwrap_or("");
            if action == "install" && target.eq_ignore_ascii_case("silent") {
                target = parts.get(2).copied().unwrap_or("");
            }
            if let Ok(id) = target.parse::<i64>() {
                match action {
                    "game" => self.navigate_add_with_appid(id, false),
                    "install" => {
                        let silent = url.to_ascii_lowercase().contains("/install/silent/");
                        self.add.fast_fetch = true;
                        self.add.silent_install = silent;
                        self.navigate_add_with_appid(id, true);
                    }
                    "manage" => {
                        self.set_page(Page::Manage);
                        self.manage.selected = Some(id);
                    }
                    "fix" => {
                        self.set_page(Page::Fixes);
                        self.select_fix_game(id, format!("App {id}"));
                    }
                    _ => {}
                }
            }
        }
    }

    fn set_page(&mut self, page: Page) {
        self.page = page;
        self.rearm_file_watcher();
        match page {
            Page::Home => {
                self.home.recent.clear();
                self.refresh_home();
            }
            Page::Add => {
                self.add.fast_fetch = self.core.settings.fast_fetch();
                if !self.add.featured_loaded {
                    let core = self.core.clone();
                    self.spawn(async move {
                        let (top, new) = core.api.get_featured().await.unwrap_or_default();
                        let _ = core.hardware.ensure_fresh().await;
                        let top: Vec<_> = top
                            .into_iter()
                            .filter(|i| !core.hardware.is_blacklisted(i.id))
                            .collect();
                        let new: Vec<_> = new
                            .into_iter()
                            .filter(|i| !core.hardware.is_blacklisted(i.id))
                            .collect();
                        Box::new(move |app: &mut LuaToolsApp| {
                            app.add.featured_top = top;
                            app.add.featured_new = new;
                            app.add.featured_loaded = true;
                        })
                    });
                }
            }
            Page::Manage => {
                self.manage.loading = true;
                self.manage.page_size = self.core.settings.manage_page_size();
                self.refresh_manage();
            }
            Page::Builds | Page::Tools => {
                self.refresh_manage();
            }
            Page::Mode => {
                self.mode.loader = steam::detect_loader_hint(
                    self.steam_path.as_deref().map(PathBuf::from).as_deref(),
                );
                self.refresh_mode_status();
            }
            Page::Fixes => {
                self.refresh_applied_fixes();
                if self.fixes.listings.is_none() && !self.fixes.loading {
                    self.fixes.loading = true;
                    self.refresh_fix_listings();
                }
            }
            Page::Plugin => {
                self.refresh_plugin_status();
            }
            Page::Downloads | Page::Settings => {}
        }
    }

    fn navigate_add_with_appid(&mut self, app_id: i64, auto_fetch: bool) {
        self.set_page(Page::Add);
        self.add.search_text = app_id.to_string();
        self.add.results_open = false;
        self.add.details = None;
        self.add.sources.clear();
        self.add.sources_loaded = false;
        self.add.dlc_info = None;
        self.add.error = None;
        self.add.install_status = None;
        self.add.auto_fetch_after_details = auto_fetch;
        self.load_details_debounced(app_id.to_string(), 10);
    }

    fn load_details_debounced(&mut self, raw: impl Into<String>, delay_ms: u64) {
        let raw = raw.into();
        self.add.details_gen += 1;
        let gen = self.add.details_gen;
        self.add.details = None;
        self.add.sources.clear();
        self.add.sources_loaded = false;
        self.add.dlc_info = None;
        self.add.error = None;
        let core = self.core.clone();
        self.spawn(async move {
            if delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            let details = core.api.get_details(&raw).await;
            Box::new(move |app: &mut LuaToolsApp| {
                if app.add.details_gen != gen {
                    return;
                }
                app.add.details = details;
                let auto_fetch = app.add.auto_fetch_after_details;
                if app.add.details.is_some() && auto_fetch {
                    app.add.auto_fetch_after_details = false;
                    app.fetch_sources();
                }
            })
        });
    }

    fn on_add_search_changed(&mut self, value: &str) {
        self.add.results.clear();
        self.add.results_open = false;
        self.add.details = None;
        self.add.sources.clear();
        self.add.sources_loaded = false;
        self.add.dlc_info = None;
        self.add.error = None;
        self.add.install_status = None;
        if value.trim().is_empty() {
            return;
        }
        if let Some(app_id) = extract_app_id(value) {
            self.load_details_debounced(app_id.to_string(), 350);
        } else {
            self.start_search_debounced(value.trim().to_string());
        }
    }

    fn start_search_debounced(&mut self, query: String) {
        self.add.search_gen += 1;
        let gen = self.add.search_gen;
        self.add.searching = true;
        let core = self.core.clone();
        self.spawn(async move {
            tokio::time::sleep(Duration::from_millis(350)).await;
            let results = core.api.search(&query).await.unwrap_or_default();
            let filtered: Vec<_> = results
                .into_iter()
                .filter(|r| !core.hardware.is_blacklisted(r.app_id))
                .collect();
            Box::new(move |app: &mut LuaToolsApp| {
                if app.add.search_gen != gen {
                    return;
                }
                app.add.searching = false;
                app.add.results_open = !filtered.is_empty();
                app.add.results = filtered;
            })
        });
    }

    fn select_search_result(&mut self, result: &SteamSearchResult) {
        self.add.suppress_change = true;
        self.add.search_text = result.name.clone();
        self.add.suppress_change = false;
        self.add.results_open = false;
        self.add.results.clear();
        self.load_details_debounced(result.app_id.to_string(), 0);
    }

    fn select_featured(&mut self, item: &SteamFeaturedItem) {
        self.add.suppress_change = true;
        self.add.search_text = item.name.clone();
        self.add.suppress_change = false;
        self.load_details_debounced(item.id.to_string(), 0);
    }

    fn fetch_sources(&mut self) {
        let Some(details) = self.add.details.clone() else {
            return;
        };
        if details.is_dlc() {
            if self.core.auth.is_guest() {
                self.sign_in_open = true;
                self.sign_in_error = Some("Sign in with Discord to view DLC unlocks.".into());
                return;
            }
            let Some(base) = details.base_app_id.clone() else {
                self.add.error = Some("Could not resolve the base game for this DLC".into());
                return;
            };
            self.add.dlc_loading = true;
            self.add.error = None;
            self.add.dlc_info = None;
            let core = self.core.clone();
            let appid = details.appid.to_string();
            self.spawn(async move {
                let info = core.api.get_dlc_info(&appid, &base).await.ok();
                Box::new(move |app: &mut LuaToolsApp| {
                    app.add.dlc_loading = false;
                    app.add.dlc_info = info;
                })
            });
            return;
        }
        self.add.checking = true;
        self.add.error = None;
        self.add.install_status = None;
        self.add.sources.clear();
        self.add.sources_loaded = false;
        self.add.dlc_info = None;
        let core = self.core.clone();
        let appid = details.appid.to_string();
        let fast_fetch = self.add.fast_fetch;
        self.spawn(async move {
            let rows = match sources::check_sources(
                &core.api,
                &core.hubcap,
                &core.auth,
                &core.settings,
                &appid,
            )
            .await
            {
                Ok(rows) => rows,
                Err(e) => {
                    return Box::new(move |app: &mut LuaToolsApp| {
                        app.add.checking = false;
                        app.add.error = Some(e.message());
                    }) as UiTask;
                }
            };
            let usage = if core.auth.is_signed_in() {
                core.api.get_standard_usage().await
            } else {
                None
            };
            let supporter = if core.auth.is_signed_in() {
                core.api
                    .get_supporter_status()
                    .await
                    .map(|s| s.is_supporter)
                    .unwrap_or(false)
            } else {
                false
            };
            let hubcap_stats = core.settings.hubcap_api_key().and_then(|key| {
                // Reuse the badge already computed by the registry; only fetch
                // stats directly when needed for the hubcap counter display.
                Some(key)
            });
            let _ = hubcap_stats;
            let source_rows: Vec<SourceRowView> =
                rows.into_iter().map(SourceRowView::from_check).collect();
            let hubcap_stats = if let Some(key) = core.settings.hubcap_api_key() {
                core.hubcap.get_stats(&key).await
            } else {
                None
            };
            Box::new(move |app: &mut LuaToolsApp| {
                app.add.checking = false;
                app.add.usage = usage;
                app.add.supporter = supporter;
                app.add.hubcap_stats = hubcap_stats;
                app.add.sources = source_rows;
                if fast_fetch {
                    let chosen = app.add.sources.iter().find(|r| r.can_download()).cloned();
                    match chosen {
                        Some(row) => {
                            let silent = app.add.silent_install;
                            app.add.silent_install = false;
                            app.start_manifest_download(&row.name, row.needs_key, silent);
                        }
                        None => {
                            app.add.error = Some("No available sources found for this game".into());
                            app.add.sources_loaded = true;
                        }
                    }
                } else {
                    app.add.sources_loaded = true;
                }
            })
        });
    }

    fn watch_download(&self, item_id: String) {
        let manager = self.manager.clone();
        self.spawn(async move {
            let result = loop {
                let items = manager.items();
                let still_active = items
                    .iter()
                    .find(|i| i.id == item_id)
                    .map(|i| i.status.is_active())
                    .unwrap_or(false);
                if still_active {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
                break manager.get(&item_id);
            };
            Box::new(move |app: &mut LuaToolsApp| {
                if let Some(item) = &result {
                    apply_download_outcome_to_add(app, item);
                }
                app.rearm_file_watcher();
                app.refresh_home();
                app.refresh_manage();
                if app.page == Page::Fixes {
                    app.refresh_applied_fixes();
                }
            })
        });
    }

    fn start_manifest_download(&mut self, source: &str, needs_key: bool, silent: bool) {
        let Some(details) = self.add.details.clone() else {
            return;
        };
        let source_row = self.add.sources.iter().find(|r| r.name == source).cloned();
        let needs_auth = source_row
            .as_ref()
            .map(|r| r.requires_luatools_auth())
            .unwrap_or(!needs_key);
        if needs_auth && self.core.auth.is_guest() {
            self.add.error = Some("Sign in with Discord to download.".into());
            self.sign_in_open = true;
            self.sign_in_error = Some("Sign in with Discord to download.".into());
            return;
        }
        if source.eq_ignore_ascii_case("Sadie (Morrenus)")
            && self.core.settings.hubcap_api_key().is_none()
        {
            self.add.error =
                Some("Set your Hubcap API key in Settings to unlock this source".into());
            return;
        }
        self.add.error = None;
        self.add.install_status = None;
        let job = JobSpec::Manifest {
            app_id: details.appid,
            game_name: Some(details.name.clone()),
            source: source.to_string(),
            needs_key,
            confirm_overwrite: !silent,
        };
        let id = self.manager.enqueue(job);
        self.watch_download(id);
    }

    fn download_dlc(&mut self) {
        let Some(details) = self.add.details.clone() else {
            return;
        };
        let Some(base) = details.base_app_id.clone() else {
            self.add.error = Some("Could not resolve the base game for this DLC".into());
            return;
        };
        if self.core.auth.is_guest() {
            self.sign_in_open = true;
            self.sign_in_error = Some("Sign in with Discord to download.".into());
            return;
        }
        self.add.error = None;
        self.add.install_status = None;
        let id = self.manager.enqueue(JobSpec::Dlc {
            app_id: details.appid,
            base_app_id: base,
            game_name: Some(details.name.clone()),
        });
        self.watch_download(id);
    }

    fn start_fix_job(&mut self, fix: &DenuvoFix, slot: &str) {
        let (Some(app_id), Some(name)) =
            (self.fixes.selected_app, self.fixes.selected_name.clone())
        else {
            return;
        };
        if self.core.auth.is_guest() {
            self.sign_in_open = true;
            self.sign_in_error = Some("Sign in with Discord to download fixes.".into());
            return;
        }
        let fallback = if slot == "manifest" {
            fix.manifest_filename
                .clone()
                .unwrap_or_else(|| format!("{}_{}.manifest", app_id, fix.id))
        } else {
            fix.fix_filename
                .clone()
                .unwrap_or_else(|| format!("{}_{}.zip", app_id, fix.id))
        };
        let job = if slot == "manifest" {
            JobSpec::DenuvoManifest {
                app_id,
                fix_id: fix.id.clone(),
                game_name: name,
                fallback_name: fallback,
            }
        } else {
            JobSpec::DenuvoFix {
                app_id,
                fix_id: fix.id.clone(),
                game_name: name,
                fallback_name: fallback,
            }
        };
        let id = self.manager.enqueue(job);
        self.watch_download(id);
    }

    fn execute_confirm(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::DeleteLua(app_id, name) => {
                if self.core.valid_steam_root().is_none() {
                    return;
                }
                let Some(dir) = self.core.lua_dir() else {
                    return;
                };
                let path = dir.join(format!("{app_id}.lua"));
                match std::fs::remove_file(&path) {
                    Ok(()) => {
                        let _ = std::fs::remove_file(path.with_extension("lua.disabled"));
                        self.core.cache.remove_loaded_app_id(app_id);
                        freebooter::remove_entry(app_id);
                        if self.manage.selected == Some(app_id) {
                            self.manage.selected = None;
                        }
                        self.toast("Removed", format!("Removed {name} ({app_id})."), false);
                    }
                    Err(e) => self.toast(
                        "Remove failed",
                        format!("Couldn't delete the file: {e}"),
                        true,
                    ),
                }
                self.refresh_manage();
                self.refresh_home();
            }
            ConfirmAction::RevertFix {
                app_id,
                fix_id,
                game_name,
            } => {
                let core = self.core.clone();
                let res = fixes::revert_denuvo_fix(&core, app_id, &fix_id, &game_name);
                match res {
                    Ok((msg, _)) => self.toast("Fix reverted", msg, false),
                    Err(e) => self.toast("Couldn't revert fix", e, true),
                }
                self.refresh_applied_fixes();
            }
            ConfirmAction::UninstallPlugin => {
                let service = PluginService::new(self.core.steam_root(), self.core.github.clone());
                match service.uninstall() {
                    Ok(()) => {
                        self.toast("Plugin", "Plugin removed. Restart Steam to apply.", false);
                        self.refresh_plugin_status();
                    }
                    Err(e) => self.toast("Uninstall failed", e, true),
                }
            }
            ConfirmAction::ClearHistory => {
                self.manager.clear_history();
            }
            ConfirmAction::SaveStats { app_id, edit } => {
                self.save_stats_with_edit(app_id, edit);
            }
            ConfirmAction::RestoreAllLaunch => {
                let res = appinfo::restore_all(&self.core, true);
                if res.ok {
                    self.toast(
                        "Launch options",
                        if res.steam_was_running {
                            "Launch options applied. Steam was restarted."
                        } else {
                            "Launch options applied."
                        },
                        false,
                    );
                } else {
                    self.toast(
                        "Launch options",
                        format!(
                            "Couldn't apply the launch options. {}",
                            res.error.unwrap_or_default()
                        ),
                        true,
                    );
                }
                if let Some(app_id) = self.tools.selected {
                    self.reload_tool_launch(app_id);
                }
            }
            ConfirmAction::RestoreLaunch { app_id, original } => {
                let mut edits = HashMap::new();
                edits.insert(app_id as i32, original);
                let res = appinfo::apply(&self.core, &edits, true);
                if res.ok {
                    let mut store = appinfo::LaunchModStore::load();
                    store.remove(app_id as i32);
                    self.toast(
                        "Launch options",
                        if res.steam_was_running {
                            "Launch options restored. Steam was restarted."
                        } else {
                            "Launch options restored."
                        },
                        false,
                    );
                } else {
                    self.toast(
                        "Launch options",
                        format!(
                            "Couldn't apply the launch options. {}",
                            res.error.unwrap_or_default()
                        ),
                        true,
                    );
                }
                self.reload_tool_launch(app_id);
            }
            ConfirmAction::RemoveSteamStub { app_id, game_name } => {
                let install_dir = self
                    .core
                    .valid_steam_root()
                    .and_then(|root| steam::get_install_dir(&root, app_id));
                match install_dir {
                    None => self.toast(
                        "Remove Steam DRM",
                        "Game folder not found. Is it installed?",
                        true,
                    ),
                    Some(dir) => {
                        self.spawn(async move {
                            let res = tokio::task::spawn_blocking(move || {
                                freebooter::remove_steamstub_in_dir(&dir)
                            })
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()));
                            Box::new(move |app: &mut LuaToolsApp| match res {
                                Ok(report) => {
                                    let msg = format!(
                                        "{}: {} .exe scanned, {} SteamStub payload(s) removed.",
                                        game_name, report.seen, report.unpacked
                                    );
                                    app.toast("Remove Steam DRM", msg, false);
                                }
                                Err(e) => {
                                    app.toast("Remove Steam DRM", e, true);
                                }
                            })
                        });
                    }
                }
            }
        }
    }
}

fn apply_download_outcome_to_add(app: &mut LuaToolsApp, item: &DownloadItemView) {
    if item.app_id == 0 || item.kind == "Depot" {
        if item.kind == "Depot" {
            app.builds.manifest_status = item.message.clone();
        }
        return;
    }
    match item.status {
        DownloadStatus::Completed => {
            app.add.error = None;
            app.add.install_status = item.message.clone();
            app.add.install_failed = false;
        }
        DownloadStatus::Failed => {
            app.add.error = item
                .message
                .clone()
                .or_else(|| Some("Download failed.".into()));
        }
        DownloadStatus::Cancelled => {
            app.add.install_status = item
                .message
                .clone()
                .or_else(|| Some("Install cancelled. Existing files left unchanged.".into()));
            app.add.install_failed = false;
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// eframe glue
// ---------------------------------------------------------------------------

pub fn run(startup_url: Option<String>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LuaTools")
            .with_inner_size([1220.0, 800.0])
            .with_min_inner_size([980.0, 660.0])
            .with_app_id("luatools"),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "LuaTools",
        options,
        Box::new(move |cc| Ok(Box::new(LuaToolsApp::new(cc, startup_url)))),
    )
    .map_err(|e| e.to_string())
}

impl eframe::App for LuaToolsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ctx = ctx.clone();
        self.handle_startup_url();
        self.handle_dropped_files(ctx);
        while let Ok(task) = self.rx.try_recv() {
            task(self);
        }
        // Expire toasts.
        if let Some(t) = &self.toast {
            if Instant::now() >= t.until {
                self.toast = None;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(200));

        self.top_bar(ctx);
        self.sidebar(ctx);
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(Margin::symmetric(22, 18)))
            .show(ctx, |ui| match self.page {
                Page::Home => self.view_home(ui),
                Page::Add => self.view_add(ui),
                Page::Manage => self.view_manage(ui),
                Page::Builds => self.view_builds(ui),
                Page::Tools => self.view_tools(ui),
                Page::Mode => self.view_mode(ui),
                Page::Fixes => self.view_fixes(ui),
                Page::Plugin => self.view_plugin(ui),
                Page::Downloads => self.view_downloads(ui),
                Page::Settings => self.view_settings(ui),
            });
        self.onboarding_modal(ctx);
        self.overwrite_modal(ctx);
        self.sign_in_modal(ctx);
        self.confirm_modal(ctx);
        self.toast_overlay(ctx);
    }
}

fn lua_dir_fingerprint(dir: &std::path::Path) -> u64 {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|x| x.to_str())
                        .map(|x| x.eq_ignore_ascii_case("lua"))
                        .unwrap_or(false)
                })
                .filter_map(|e| {
                    let meta = e.metadata().ok()?;
                    let modified = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    Some((e.file_name(), meta.len(), modified))
                })
                .collect()
        })
        .unwrap_or_default();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    entries.hash(&mut hasher);
    hasher.finish()
}

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.extreme_bg_color = INPUT_BG;
    visuals.faint_bg_color = Color32::from_rgb(18, 18, 30);
    visuals.code_bg_color = INPUT_BG;
    visuals.selection.bg_fill = ACCENT_DIM;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(24, 24, 39);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(24, 24, 39);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.hovered.bg_fill = CARD_HOVER;
    visuals.widgets.hovered.weak_bg_fill = CARD_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.bg_fill = ACCENT_DIM;
    visuals.widgets.active.weak_bg_fill = ACCENT_DIM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    ctx.set_visuals(visuals);
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.interact_size.y = 32.0;
    style.spacing.scroll.bar_width = 8.0;
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(11.5));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, FontId::proportional(24.0));
    ctx.set_style(style);
    ctx.set_theme(Theme::Dark);
}

// ---------------------------------------------------------------------------
// Shared widgets
// ---------------------------------------------------------------------------

fn card() -> Frame {
    Frame::NONE
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(14)
        .inner_margin(Margin::symmetric(16, 14))
}

fn pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::NONE
        .fill(bg)
        .corner_radius(20)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(fg));
        });
}

fn primary_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .color(Color32::from_rgb(12, 10, 20))
                .strong(),
        )
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(8)
        .min_size(Vec2::new(0.0, 32.0)),
    )
}

fn secondary_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(TEXT))
            .fill(Color32::from_rgb(26, 26, 43))
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 32.0)),
    )
}

fn danger_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(RED))
            .fill(Color32::from_rgb(40, 20, 26))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(90, 40, 48)))
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 32.0)),
    )
}

fn link_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(ACCENT))
            .frame(false)
            .min_size(Vec2::new(0.0, 24.0)),
    )
}

fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(26.0).strong().color(TEXT));
    ui.label(RichText::new(subtitle).size(13.0).color(MUTED));
    ui.add_space(8.0);
}

fn error_banner(ui: &mut Ui, text: &str) {
    Frame::NONE
        .fill(Color32::from_rgb(44, 20, 28))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(96, 42, 54)))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(RED));
        });
}

fn success_banner(ui: &mut Ui, text: &str) {
    Frame::NONE
        .fill(Color32::from_rgb(18, 40, 30))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(34, 82, 58)))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(GREEN));
        });
}

fn info_banner(ui: &mut Ui, text: &str) {
    Frame::NONE
        .fill(Color32::from_rgb(20, 28, 46))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 58, 96)))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(BLUE));
        });
}

fn format_bytes(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B".into();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut idx = 0;
    while value >= 1024.0 && idx < units.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{}{}", value as i64, units[idx])
    } else {
        format!("{:.1} {}", value, units[idx])
    }
}

fn format_size_mb(bytes: i64) -> String {
    if bytes <= 0 {
        return String::new();
    }
    let gb = bytes as f64 / 1024.0 / 1024.0 / 1024.0;
    if gb >= 1.0 {
        format!("{gb:.2} GB")
    } else {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
    }
}

fn pretty_os(os: &str) -> String {
    match os.to_ascii_lowercase().as_str() {
        "windows" => "Windows".into(),
        "macos" | "macosx" => "macOS".into(),
        "linux" => "Linux".into(),
        _ => os.to_string(),
    }
}

fn extract_app_id(input: &str) -> Option<i64> {
    let t = input.trim();
    if t.len() >= 5 && t.bytes().all(|b| b.is_ascii_digit()) {
        return t.parse::<i64>().ok();
    }
    let re = Regex::new(r"(?i)/app/(\d+)").ok()?;
    re.captures(t).and_then(|c| c[1].parse::<i64>().ok())
}

fn extract_app_id_any(input: &str) -> Option<i64> {
    if let Some(id) = extract_app_id(input) {
        return Some(id);
    }
    let t = input.trim();
    if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) {
        return t.parse::<i64>().ok();
    }
    let re = Regex::new(r"(?i)(?:steamdb\.info/app/|steamcommunity\.com/app/|steam://(?:store|install|run|rungameid)/)(\d+)").ok()?;
    re.captures(t).and_then(|c| c[1].parse::<i64>().ok())
}

// ---------------------------------------------------------------------------
// Chrome: top bar, sidebar, overlays
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("topbar")
            .exact_height(56.0)
            .frame(
                Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("LuaTools").size(18.0).strong().color(TEXT));
                    ui.add_space(4.0);
                    pill(
                        ui,
                        &format!("LINUX NATIVE · v{}", config::APP_VERSION),
                        ACCENT,
                        Color32::from_rgb(36, 30, 62),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.auth.is_signed_in {
                            let name = self
                                .auth
                                .display_name
                                .clone()
                                .or_else(|| self.auth.email.clone())
                                .unwrap_or_else(|| "Account".into());
                            if secondary_button(ui, "Sign out").clicked() {
                                self.core.auth.sign_out();
                                self.auth = self.core.auth.snapshot();
                                self.usage = None;
                                self.supporter = false;
                                self.toast("Account", "Signed out.", false);
                            }
                            Frame::NONE
                                .fill(CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(20)
                                .inner_margin(Margin::symmetric(10, 4))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("").color(GREEN).size(11.0));
                                        ui.label(RichText::new(name).size(12.5).color(TEXT));
                                    });
                                });
                        } else if primary_button(ui, "Sign in with Discord").clicked() {
                            self.sign_in_open = true;
                            self.sign_in_error = None;
                        }
                        ui.add_space(6.0);
                        let restart_clicked = secondary_button(ui, "Restart Steam").clicked();
                        if restart_clicked {
                            let core = self.core.clone();
                            self.spawn(async move {
                                let ok = core
                                    .valid_steam_root()
                                    .map(|root| steam::restart_steam(&root))
                                    .unwrap_or(false);
                                Box::new(move |app: &mut LuaToolsApp| {
                                    if ok {
                                        app.toast("Restart Steam", "Steam is restarting.", false);
                                    } else {
                                        app.toast(
                                            "Restart Steam",
                                            "Couldn't find or launch Steam. Set its location in Settings.",
                                            true,
                                        );
                                    }
                                })
                            });
                        }
                        ui.add_space(4.0);
                        let (dot, text, color) = if self.steam_found {
                            ("", "Steam detected", GREEN)
                        } else {
                            ("", "Steam not found", RED)
                        };
                        Frame::NONE
                            .fill(CARD)
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .corner_radius(20)
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(dot).color(color).size(11.0));
                                    ui.label(RichText::new(text).size(12.0).color(MUTED));
                                });
                            });
                    });
                });
            });
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let mut next_page: Option<Page> = None;
        egui::SidePanel::left("sidebar")
            .exact_width(206.0)
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin::symmetric(12, 12)),
            )
            .show(ctx, |ui| {
                let pages = [
                    Page::Home,
                    Page::Add,
                    Page::Manage,
                    Page::Builds,
                    Page::Tools,
                    Page::Mode,
                    Page::Fixes,
                    Page::Plugin,
                    Page::Downloads,
                    Page::Settings,
                ];
                ScrollArea::vertical().id_salt("nav-scroll").show(ui, |ui| {
                    for page in pages {
                        let selected = self.page == page;
                        let label = if page == Page::Downloads {
                            let active = self.manager.active_count();
                            if active > 0 {
                                format!("{}  ({active})", page.title())
                            } else {
                                page.title().to_string()
                            }
                        } else {
                            page.title().to_string()
                        };
                        let fill = if selected {
                            ACCENT_DIM
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke = if selected {
                            Stroke::new(1.0_f32, Color32::from_rgb(92, 74, 152))
                        } else {
                            Stroke::NONE
                        };
                        let text_color = if selected { Color32::WHITE } else { MUTED };
                        let btn =
                            egui::Button::new(RichText::new(label).color(text_color).size(14.0))
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(9)
                                .min_size(Vec2::new(ui.available_width(), 36.0));
                        if ui.add(btn).clicked() {
                            next_page = Some(page);
                        }
                    }
                });
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    ui.vertical(|ui| {
                        Frame::NONE
                            .fill(CARD)
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .corner_radius(12)
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                if self.auth.is_signed_in {
                                    ui.label(
                                        RichText::new("Logged In").strong().color(GREEN).size(12.0),
                                    );
                                    ui.label(
                                        RichText::new(
                                            self.auth
                                                .display_name
                                                .clone()
                                                .or_else(|| self.auth.email.clone())
                                                .unwrap_or_default(),
                                        )
                                        .color(TEXT)
                                        .size(13.0),
                                    );
                                    if self.auth.is_bot_provisioned {
                                        ui.label(
                                            RichText::new("Temporary account · link at lua.tools")
                                                .color(YELLOW)
                                                .size(10.5),
                                        );
                                    }
                                } else {
                                    ui.label(
                                        RichText::new("Browsing as Guest")
                                            .strong()
                                            .color(MUTED)
                                            .size(12.0),
                                    );
                                    ui.label(
                                        RichText::new(
                                            "Sign in to download manifests and DLC unlocks",
                                        )
                                        .color(DIM)
                                        .size(11.0),
                                    );
                                    ui.add_space(4.0);
                                    if primary_button(ui, "Sign in with Discord").clicked() {
                                        self.sign_in_open = true;
                                        self.sign_in_error = None;
                                    }
                                }
                            });
                    });
                });
            });
        if let Some(page) = next_page {
            self.set_page(page);
        }
    }

    fn finish_onboarding(&mut self) {
        self.onboarding_open = false;
        self.core.cache.set_onboarding_complete(true);
        let apply_recommended = self.onboarding_apply_recommended;
        let install_plugin = self.onboarding_install_plugin;
        if !apply_recommended && !install_plugin {
            return;
        }
        let core = self.core.clone();
        self.spawn(async move {
            let mut errors: Vec<String> = Vec::new();
            if apply_recommended {
                core.settings.set_fast_fetch(true);
                if steam::has_steam_freebooter() {
                    // Existing native or dev install: select it without overwriting.
                    core.settings.set_selected_mode(Some("SteamFreebooter".into()));
                } else {
                    match freebooter::install_public(&core).await {
                        Ok(_) => {
                            core.settings.set_selected_mode(Some("SteamFreebooter".into()));
                        }
                        Err(e) => errors.push(e),
                    }
                }
            }
            if install_plugin {
                let service = PluginService::new(core.valid_steam_root(), core.github.clone());
                if let Err(e) = service.install(None::<fn(Option<f64>)>).await {
                    errors.push(e);
                }
            }
            let sf_status = freebooter::get_status(&core.github).await;
            let plugin_status = PluginService::new(core.valid_steam_root(), core.github.clone())
                .get_status(false)
                .await;
            Box::new(move |app: &mut LuaToolsApp| {
                app.add.fast_fetch = app.core.settings.fast_fetch();
                app.sync_freebooter_entries();
                app.mode.sf_status = sf_status.clone();
                app.plugin_status = plugin_status.clone();
                app.plugin.status = plugin_status;
                if errors.is_empty() {
                    app.toast(
                        "Onboarding",
                        "Recommended settings applied. Restart Steam to load steam-freebooter/plugin if they were just installed.",
                        false,
                    );
                } else {
                    app.toast("Onboarding", errors.join(" · "), true);
                }
                app.rearm_file_watcher();
                app.refresh_home();
                app.refresh_manage();
                app.refresh_mode_status();
            })
        });
    }

    fn onboarding_modal(&mut self, ctx: &egui::Context) {
        if !self.onboarding_open {
            return;
        }
        let mut finish = false;
        let mut open_sign_in = false;
        egui::Window::new("Welcome")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(480.0)
            .max_width(480.0)
            .frame(
                Frame::NONE
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(14)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Welcome to the LuaTools App!")
                        .size(22.0)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    RichText::new("Sign in to unlock adding games and fixes.")
                        .color(MUTED)
                        .size(13.0),
                );
                ui.add_space(8.0);
                if self.auth.is_signed_in {
                    ui.label(RichText::new("Signed in").strong().color(GREEN).size(13.5));
                } else if primary_button(ui, "Sign in with Discord").clicked() {
                    open_sign_in = true;
                    self.sign_in_open = true;
                    self.sign_in_error = None;
                }
                ui.add_space(10.0);
                ui.separator();
                ui.label(
                    RichText::new("Apply recommended settings")
                        .size(14.0)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    RichText::new("Mode: steam-freebooter · FastFetch on")
                        .color(MUTED)
                        .size(12.0),
                );
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.onboarding_apply_recommended, "Yes please")
                        .clicked()
                    {
                        self.onboarding_apply_recommended = true;
                    }
                    if ui
                        .selectable_label(!self.onboarding_apply_recommended, "No thanks")
                        .clicked()
                    {
                        self.onboarding_apply_recommended = false;
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Install our famous plugin")
                        .size(14.0)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    RichText::new("Adds the \"Add via LuaTools\" button to Steam store pages.")
                        .color(MUTED)
                        .size(12.0),
                );
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.onboarding_install_plugin, "Yes please")
                        .clicked()
                    {
                        self.onboarding_install_plugin = true;
                    }
                    if ui
                        .selectable_label(!self.onboarding_install_plugin, "No thanks")
                        .clicked()
                    {
                        self.onboarding_install_plugin = false;
                    }
                });
                ui.add_space(14.0);
                let go = ui.add_sized(
                    Vec2::new(ui.available_width(), 40.0),
                    egui::Button::new(
                        RichText::new("Let's go!")
                            .strong()
                            .color(Color32::from_rgb(12, 10, 20)),
                    )
                    .fill(ACCENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(9),
                );
                if go.clicked() {
                    finish = true;
                }
                if link_button(ui, "Skip for now").clicked() {
                    self.onboarding_apply_recommended = false;
                    self.onboarding_install_plugin = false;
                    finish = true;
                }
            });
        if open_sign_in {
            // sign-in modal renders on top this frame
        }
        if finish {
            self.finish_onboarding();
        }
    }

    fn overwrite_modal(&mut self, ctx: &egui::Context) {
        let pending = self
            .manager
            .items()
            .into_iter()
            .find(|i| i.status == DownloadStatus::AwaitingConfirmation);
        let Some(item) = pending else {
            return;
        };
        let diff = item.diff.clone().unwrap_or_default();
        let mut decision: Option<bool> = None;
        egui::Window::new("Review changes")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(540.0)
            .max_width(540.0)
            .frame(
                Frame::NONE
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(14)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("Replace '{}'?", item.title))
                        .size(19.0)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    RichText::new("A lua file already exists for this app. Review what changes.")
                        .color(MUTED)
                        .size(12.5),
                );
                ui.add_space(6.0);
                if !diff.has_changes() {
                    info_banner(ui, "No depot/DLC changes. Same content.");
                } else {
                    ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        if !diff.added.is_empty() {
                            ui.label(
                                RichText::new(format!("Added ({})", diff.added.len()))
                                    .strong()
                                    .color(GREEN),
                            );
                            for e in &diff.added {
                                ui.label(
                                    RichText::new(format!(
                                        "  + {}  {}{}",
                                        e.id,
                                        if e.has_key() { "depot/key" } else { "DLC" },
                                        e.manifest_id
                                            .as_ref()
                                            .map(|m| format!(" · manifest {m}"))
                                            .unwrap_or_default()
                                    ))
                                    .color(TEXT)
                                    .size(12.5),
                                );
                            }
                        }
                        if !diff.removed.is_empty() {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!("Removed ({})", diff.removed.len()))
                                    .strong()
                                    .color(RED),
                            );
                            for e in &diff.removed {
                                ui.label(
                                    RichText::new(format!(
                                        "  - {}  {}{}",
                                        e.id,
                                        if e.has_key() { "depot/key" } else { "DLC" },
                                        e.comment
                                            .as_ref()
                                            .map(|c| format!(" · {c}"))
                                            .unwrap_or_default()
                                    ))
                                    .color(TEXT)
                                    .size(12.5),
                                );
                            }
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Replace").clicked() {
                        decision = Some(true);
                    }
                    if secondary_button(ui, "Skip").clicked() {
                        decision = Some(false);
                    }
                });
            });
        if let Some(ok) = decision {
            self.manager.confirm_overwrite(&item.id, ok);
        }
    }

    fn sign_in_modal(&mut self, ctx: &egui::Context) {
        if !self.sign_in_open {
            return;
        }
        let mut close = false;
        let mut start_discord = false;
        let mut start_code = false;
        let code = self.sign_in_code.clone();
        egui::Window::new("Sign in to LuaTools")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(460.0).max_width(460.0)
            .frame(
                Frame::NONE
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(14)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new("Sign in with Discord").size(19.0).strong().color(TEXT));
                ui.label(
                    RichText::new(
                        "Uses the same LuaTools Supabase PKCE login as the Windows app. Your browser opens and returns to localhost:53789.",
                    )
                    .color(MUTED)
                    .size(12.5),
                );
                ui.add_space(8.0);
                if self.sign_in_waiting {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Waiting for browser…").color(ACCENT));
                    });
                    ui.label(RichText::new("Complete the Discord login in your browser. This window updates automatically.").color(DIM).size(12.0));
                } else if primary_button(ui, "Continue with Discord").clicked() {
                    start_discord = true;
                }
                ui.add_space(6.0);
                ui.separator();
                ui.label(RichText::new("Have a code?").strong().color(TEXT).size(13.5));
                ui.label(
                    RichText::new("Run /login in the LuaTools Discord bot, then enter the code here.")
                        .color(MUTED)
                        .size(12.0),
                );
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.sign_in_code)
                            .hint_text("A3X9K2")
                            .desired_width(160.0),
                    );
                    if (primary_button(ui, "Redeem").clicked()
                        || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                        && !self.sign_in_code.trim().is_empty()
                    {
                        start_code = true;
                    }
                });
                if let Some(err) = &self.sign_in_error {
                    ui.add_space(4.0);
                    error_banner(ui, err);
                }
                ui.add_space(6.0);
                if secondary_button(ui, "Close").clicked() {
                    close = true;
                }
            });
        let _ = code;
        if start_discord {
            self.sign_in_waiting = true;
            self.sign_in_error = None;
            let core = self.core.clone();
            self.spawn(async move {
                let res = core.auth.sign_in().await;
                let snapshot = core.auth.snapshot();
                let usage = if res.is_ok() {
                    core.api.get_standard_usage().await
                } else {
                    None
                };
                Box::new(move |app: &mut LuaToolsApp| {
                    app.sign_in_waiting = false;
                    app.auth = snapshot;
                    app.usage = usage;
                    match res {
                        Ok(()) => {
                            app.sign_in_open = false;
                            app.sign_in_code.clear();
                            app.sign_in_error = None;
                            let name = app
                                .auth
                                .display_name
                                .clone()
                                .or_else(|| app.auth.email.clone())
                                .unwrap_or_else(|| "your account".into());
                            app.toast("Signed in", format!("Signed in as {name}."), false);
                            app.refresh_home();
                        }
                        Err(e) => {
                            app.sign_in_error = Some(e.0);
                        }
                    }
                })
            });
        }
        if start_code {
            let code = self.sign_in_code.clone();
            self.sign_in_error = None;
            let core = self.core.clone();
            self.spawn(async move {
                let res = core.auth.sign_in_with_code(&code).await;
                let snapshot = core.auth.snapshot();
                let usage = if res.is_ok() {
                    core.api.get_standard_usage().await
                } else {
                    None
                };
                Box::new(move |app: &mut LuaToolsApp| {
                    app.auth = snapshot;
                    app.usage = usage;
                    match res {
                        Ok(()) => {
                            app.sign_in_open = false;
                            app.sign_in_code.clear();
                            app.sign_in_error = None;
                            app.toast("Signed in", "Signed in with code.", false);
                            app.refresh_home();
                        }
                        Err(e) => {
                            app.sign_in_error = Some(e.0);
                        }
                    }
                })
            });
        }
        if close {
            self.sign_in_open = false;
            self.sign_in_waiting = false;
        }
    }

    fn confirm_modal(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.confirm.clone() else {
            return;
        };
        let mut result: Option<bool> = None;
        egui::Window::new(&dialog.title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(450.0)
            .max_width(450.0)
            .frame(
                Frame::NONE
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(14)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new(&dialog.body).color(TEXT).size(13.0));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if danger_button(ui, &dialog.confirm_label).clicked() {
                        result = Some(true);
                    }
                    if secondary_button(ui, "Cancel").clicked() {
                        result = Some(false);
                    }
                });
            });
        match result {
            Some(true) => {
                self.confirm = None;
                self.execute_confirm(dialog.action);
            }
            Some(false) => {
                self.confirm = None;
            }
            None => {}
        }
    }

    fn toast_overlay(&mut self, ctx: &egui::Context) {
        let Some(t) = self.toast.clone() else {
            return;
        };
        egui::Area::new(egui::Id::new("toast"))
            .anchor(Align2::RIGHT_BOTTOM, [-18.0, -18.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(if t.error {
                        Color32::from_rgb(46, 22, 30)
                    } else {
                        Color32::from_rgb(22, 32, 46)
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if t.error {
                            Color32::from_rgb(110, 48, 60)
                        } else {
                            Color32::from_rgb(52, 84, 130)
                        },
                    ))
                    .corner_radius(12)
                    .inner_margin(Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        ui.set_max_width(360.0);
                        ui.label(RichText::new(&t.title).strong().color(TEXT).size(13.0));
                        ui.label(
                            RichText::new(&t.body)
                                .color(if t.error { RED } else { TEXT })
                                .size(12.5),
                        );
                    });
            });
    }
}

// ---------------------------------------------------------------------------
// Home
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn view_home(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("home-scroll").show(ui, |ui| {
            page_header(ui, "Home", "Your Steam library at a glance");

            // Hero card
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Welcome to LuaTools").size(25.0).strong().color(TEXT));
                        ui.label(
                            RichText::new(
                                "Linux-native port with the same LuaTools account, sources and daily limits as the Windows app.",
                            )
                            .color(MUTED)
                            .size(13.0),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if primary_button(ui, "Add a game").clicked() {
                                self.set_page(Page::Add);
                            }
                            if secondary_button(ui, "Manage library").clicked() {
                                self.set_page(Page::Manage);
                            }
                            if secondary_button(ui, "Depots").clicked() {
                                self.set_page(Page::Builds);
                            }
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(self.home.game_count.to_string()).size(40.0).strong().color(ACCENT));
                            ui.label(RichText::new("luas on board").color(MUTED).size(12.0));
                        });
                    });
                });
            });

            ui.add_space(10.0);

            // Status cards
            let avail = ui.available_width();
            let card_w = ((avail - 36.0) / 4.0).max(160.0);
            ui.horizontal_wrapped(|ui| {
                // Account
                ui.vertical(|ui| {
                    Frame::NONE
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(12)
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_min_width(card_w - 30.0);
                            ui.set_max_width(card_w - 30.0);
                            ui.label(RichText::new("ACCOUNT").size(10.5).strong().color(DIM));
                            if self.auth.is_signed_in {
                                ui.label(
                                    RichText::new(
                                        self.auth
                                            .display_name
                                            .clone()
                                            .or_else(|| self.auth.email.clone())
                                            .unwrap_or_else(|| "Signed in".into()),
                                    )
                                    .size(15.0)
                                    .strong()
                                    .color(GREEN),
                                );
                                if let Some(usage) = self.usage {
                                    ui.label(
                                        RichText::new(if self.supporter {
                                            format!("{} / Unlimited today", usage.used)
                                        } else {
                                            format!("{}/{} downloads today", usage.used, usage.limit)
                                        })
                                        .color(MUTED)
                                        .size(11.5),
                                    );
                                } else {
                                    ui.label(RichText::new("Logged in").color(MUTED).size(11.5));
                                }
                            } else {
                                ui.label(RichText::new("Browsing as guest").size(15.0).strong().color(MUTED));
                                if link_button(ui, "Sign in with Discord ->").clicked() {
                                    self.sign_in_open = true;
                                    self.sign_in_error = None;
                                }
                            }
                        });
                });
                // Steam
                ui.vertical(|ui| {
                    Frame::NONE
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(12)
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_min_width(card_w - 30.0);
                            ui.set_max_width(card_w - 30.0);
                            ui.label(RichText::new("STEAM").size(10.5).strong().color(DIM));
                            ui.label(
                                RichText::new(if self.steam_found { "Steam detected" } else { "Not found" })
                                    .size(15.0)
                                    .strong()
                                    .color(if self.steam_found { GREEN } else { RED }),
                            );
                            ui.label(
                                RichText::new(self.steam_status.clone())
                                    .color(MUTED)
                                    .size(11.0),
                            );
                        });
                });
                // Mode
                let mode_text = self
                    .core
                    .settings
                    .selected_mode()
                    .map(|m| mode_display_name(&m))
                    .unwrap_or_else(|| {
                        if self.mode.loader != LoaderHint::None {
                            format!("Detected: {}", loader_name(self.mode.loader))
                        } else {
                            "No mode selected".into()
                        }
                    });
                ui.vertical(|ui| {
                    Frame::NONE
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(12)
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_min_width(card_w - 30.0);
                            ui.set_max_width(card_w - 30.0);
                            ui.label(RichText::new("MODE").size(10.5).strong().color(BLUE));
                            ui.label(RichText::new(mode_text).size(15.0).strong().color(TEXT));
                            if link_button(ui, "Change mode ->").clicked() {
                                self.set_page(Page::Mode);
                            }
                        });
                });
                // Plugin
                ui.vertical(|ui| {
                    Frame::NONE
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(12)
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_min_width(card_w - 30.0);
                            ui.set_max_width(card_w - 30.0);
                            ui.label(RichText::new("PLUGIN").size(10.5).strong().color(DIM));
                            let (text, color) = if self.plugin_status.offline {
                                ("Offline".to_string(), MUTED)
                            } else if self.plugin_status.update_available {
                                ("Update available".to_string(), YELLOW)
                            } else if self.plugin_status.frontend {
                                ("Installed / Up to date".to_string(), GREEN)
                            } else {
                                ("Not installed".to_string(), MUTED)
                            };
                            ui.label(RichText::new(text).size(15.0).strong().color(color));
                            if link_button(ui, "Open plugin page ->").clicked() {
                                self.set_page(Page::Plugin);
                            }
                        });
                });
            });

            ui.add_space(14.0);

            // Recently added
            ui.horizontal(|ui| {
                ui.label(RichText::new("Recently added").size(17.0).strong().color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if link_button(ui, "View all ->").clicked() {
                        self.set_page(Page::Manage);
                    }
                });
            });
            let recent = self.home.recent.clone();
            if recent.is_empty() {
                card().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new("No luas added yet. Add a game from the Add tab, or drop .lua / .manifest / .zip files anywhere in this window.")
                            .color(MUTED),
                    );
                });
            } else {
                ui.columns(3, |cols| {
                    for (i, tile) in recent.iter().enumerate() {
                        let col = &mut cols[i % 3];
                        let url = format!(
                            "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
                            tile.app_id
                        );
                        let tex = self.image_for(Some(&url), Vec2::new(180.0, 70.0));
                        let resp = Frame::NONE
                            .fill(CARD)
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .corner_radius(12)
                            .inner_margin(Margin::symmetric(10, 10))
                            .show(col, |ui| {
                                ui.horizontal(|ui| {
                                    if let Some(tex) = &tex {
                                        ui.add(
                                            egui::Image::new(tex)
                                                .fit_to_exact_size(Vec2::new(76.0, 44.0))
                                                .corner_radius(6),
                                        );
                                    } else {
                                        Frame::NONE
                                            .fill(Color32::from_rgb(40, 34, 68))
                                            .corner_radius(6)
                                            .show(ui, |ui| {
                                                ui.add_sized(
                                                    Vec2::new(76.0, 44.0),
                                                    egui::Label::new(
                                                        RichText::new(
                                                            tile.name.chars().next().unwrap_or('?').to_string(),
                                                        )
                                                        .size(20.0)
                                                        .strong()
                                                        .color(ACCENT),
                                                    ),
                                                );
                                            });
                                    }
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&tile.name)
                                                .strong()
                                                .color(TEXT)
                                                .size(13.0),
                                        );
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("App {}", tile.app_id))
                                                    .color(MUTED)
                                                    .size(11.0),
                                            );
                                            if let Some(badge) = &tile.badge {
                                                pill(ui, badge, ACCENT, ACCENT_DIM);
                                            }
                                        });
                                    });
                                });
                            })
                            .response
                            .interact(egui::Sense::click());
                        if resp.clicked() {
                            self.manage.selected = Some(tile.app_id);
                            self.set_page(Page::Manage);
                        }
                        col.add_space(6.0);
                    }
                });
            }

            ui.add_space(14.0);
            // Quick actions / drop hint
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Drop files anywhere").strong().color(TEXT).size(14.0));
                ui.label(
                    RichText::new("Drag .lua, .manifest or .zip files into this window to install them into Steam. Paste a Steam store / SteamDB link into the Add search box to add that game.")
                        .color(MUTED)
                        .size(12.5),
                );
            });
            ui.add_space(20.0);
        });
    }
}

fn loader_name(loader: LoaderHint) -> &'static str {
    match loader {
        LoaderHint::SteamFreebooter => "steam-freebooter",
        LoaderHint::SlsSteam => "SLSsteam",
        LoaderHint::None => "None",
    }
}

fn mode_display_name(mode: &str) -> String {
    match mode {
        "Bst" => "BetterSteamTools".into(),
        "SteamFreebooter" => "steam-freebooter".into(),
        "SlsSteam" => "SLSsteam".into(),
        "Custom" => "Custom Unlocker".into(),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Add
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn view_add(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("add-scroll").show(ui, |ui| {
            page_header(
                ui,
                "Let's get Luing!",
                "Enter an App ID, paste a Steam link, or search by game name",
            );

            // Search bar
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.add.search_text)
                            .hint_text("Enter App ID or search games...")
                            .desired_width(ui.available_width() - 120.0)
                            .margin(Margin::symmetric(10, 9)),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let changed = resp.changed();
                    if changed && !self.add.suppress_change {
                        let value = self.add.search_text.clone();
                        self.on_add_search_changed(&value);
                    }
                    if enter && !self.add.search_text.trim().is_empty() {
                        let value = self.add.search_text.trim().to_string();
                        if let Some(id) = extract_app_id_any(&value) {
                            self.add.search_text = id.to_string();
                            self.load_details_debounced(id.to_string(), 0);
                        } else {
                            self.add.results_open = false;
                            self.start_search_now(value);
                        }
                    }
                    if ui
                        .add_enabled(
                            !self.add.searching,
                            egui::Button::new(RichText::new("Search").color(TEXT))
                                .fill(Color32::from_rgb(26, 26, 43))
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(8)
                                .min_size(Vec2::new(86.0, 36.0)),
                        )
                        .clicked()
                    {
                        let value = self.add.search_text.trim().to_string();
                        if !value.is_empty() {
                            if let Some(id) = extract_app_id_any(&value) {
                                self.add.search_text = id.to_string();
                                self.load_details_debounced(id.to_string(), 0);
                            } else {
                                self.start_search_now(value);
                            }
                        }
                    }
                });
                if self.add.searching {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Searching…").color(MUTED).size(12.0));
                    });
                }
            });

            // Search results
            if self.add.results_open && !self.add.results.is_empty() {
                let results = self.add.results.clone();
                card().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new("Search results").strong().color(MUTED).size(12.0));
                    let mut chosen: Option<SteamSearchResult> = None;
                    for r in &results {
                        let resp = Frame::NONE
                            .fill(Color32::from_rgb(18, 18, 31))
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&r.name).color(TEXT).size(13.5));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(r.app_id.to_string()).color(MUTED).size(12.0));
                                    });
                                });
                            })
                            .response
                            .interact(egui::Sense::click());
                        if resp.clicked() {
                            chosen = Some(r.clone());
                        }
                        ui.add_space(2.0);
                    }
                    if let Some(r) = chosen {
                        self.select_search_result(&r);
                    }
                });
            }

            ui.add_space(8.0);

            if self.add.details.is_none() {
                self.add_featured_section(ui);
                return;
            }
            let details = self.add.details.clone().unwrap();
            let header_url = details.header_image.clone().or_else(|| {
                details
                    .header_image
                    .is_none()
                    .then(|| steam_header_url(&details.appid))
            });
            let tex = self.image_for(header_url.as_deref(), Vec2::new(210.0, 98.0));
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let tex = tex.clone();
                    if let Some(tex) = &tex {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::new(210.0, 98.0))
                                .corner_radius(8),
                        );
                    } else {
                        Frame::NONE
                            .fill(Color32::from_rgb(40, 34, 68))
                            .corner_radius(8)
                            .show(ui, |ui| {
                                ui.add_sized(
                                    Vec2::new(210.0, 98.0),
                                    egui::Label::new(
                                        RichText::new(details.name.chars().next().unwrap_or('?').to_string())
                                            .size(42.0)
                                            .strong()
                                            .color(ACCENT),
                                    ),
                                );
                            });
                    }
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&details.name).size(21.0).strong().color(TEXT));
                            if details.is_dlc() {
                                pill(ui, "DLC", BLUE, Color32::from_rgb(24, 38, 68));
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("App ID: {}", details.appid))
                                    .color(MUTED)
                                    .size(12.5),
                            );
                            if ui.small_button("Copy").clicked() {
                                ui.ctx().copy_text(details.appid.to_string());
                                self.toast("Copied", format!("App ID {}", details.appid), false);
                            }
                            if !details.genres.is_empty() {
                                ui.label(
                                    RichText::new(format!("· {}", details.genres.join(", ")))
                                        .color(MUTED)
                                        .size(12.5),
                                );
                            }
                        });
                        if let Some(rel) = &details.release_date {
                            ui.label(RichText::new(format!("Released {rel}")).color(DIM).size(12.0));
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let fetch_enabled = !self.add.checking && !self.add.dlc_loading;
                            let fetch_clicked = ui
                                .add_enabled(
                                    fetch_enabled && !details.is_dlc(),
                                    egui::Button::new(RichText::new("Fetch").strong().color(Color32::from_rgb(12, 10, 20)))
                                        .fill(ACCENT)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(8)
                                        .min_size(Vec2::new(96.0, 32.0)),
                                )
                                .clicked();
                            if fetch_clicked {
                                self.fetch_sources();
                            }
                            if details.is_dlc() {
                                let clicked = ui
                                    .add_enabled(
                                        fetch_enabled,
                                        egui::Button::new(RichText::new("Check DLC").strong().color(Color32::from_rgb(12, 10, 20)))
                                            .fill(ACCENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(8)
                                            .min_size(Vec2::new(110.0, 32.0)),
                                    )
                                    .clicked();
                                if clicked {
                                    self.fetch_sources();
                                }
                            }
                            if !details.is_dlc() {
                                let mut fast = self.add.fast_fetch;
                                if ui.checkbox(&mut fast, "FastFetch").changed() {
                                    self.add.fast_fetch = fast;
                                    self.core.settings.set_fast_fetch(fast);
                                }
                                ui.label(
                                    RichText::new("Auto-download from the first available source")
                                        .color(DIM)
                                        .size(11.0),
                                );
                            }
                        });
                    });
                });
            });

            if let Some(err) = &self.add.error {
                ui.add_space(6.0);
                error_banner(ui, err);
            }
            if let Some(status) = &self.add.install_status {
                ui.add_space(6.0);
                if self.add.install_failed {
                    error_banner(ui, status);
                } else {
                    success_banner(ui, status);
                }
            }

            if self.add.dlc_loading {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Checking DLC depots…").color(MUTED));
                });
            }

            if let Some(info) = self.add.dlc_info.clone() {
                ui.add_space(8.0);
                card().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} · DLC depots", info.name)).size(16.0).strong().color(TEXT));
                        pill(
                            ui,
                            &format!("{} have / {} missing", info.have_count, info.missing_count),
                            if info.missing_count == 0 { GREEN } else { YELLOW },
                            Color32::from_rgb(24, 30, 44),
                        );
                    });
                    ui.label(
                        RichText::new(format!(
                            "Put the .lua into steam/config/stplug-in, and make sure the base game is added too. Counts toward your daily limit ({}/day).",
                            config::DAILY_DOWNLOAD_LIMIT
                        ))
                        .color(MUTED)
                        .size(12.0),
                    );
                    ui.add_space(4.0);
                    let can_generate = info.have_count > 0 || info.missing_count == 0;
                    if ui
                        .add_enabled(
                            can_generate && !self.add.checking,
                            egui::Button::new(RichText::new("Download .lua").strong().color(Color32::from_rgb(12, 10, 20)))
                                .fill(ACCENT)
                                .stroke(Stroke::NONE)
                                .corner_radius(8),
                        )
                        .clicked()
                    {
                        self.download_dlc();
                    }
                    ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for d in info.depots.iter().filter(|d| d.included).chain(info.depots.iter().filter(|d| !d.included)) {
                            ui.horizontal(|ui| {
                                pill(
                                    ui,
                                    if d.included { "HAVE" } else { "MISSING" },
                                    if d.included { GREEN } else { YELLOW },
                                    Color32::from_rgb(24, 30, 44),
                                );
                                ui.label(RichText::new(&d.depot_id).color(TEXT).size(12.5).monospace());
                                ui.label(RichText::new(d.meta()).color(MUTED).size(12.0));
                            });
                        }
                    });
                });
            }

            if self.add.checking {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Checking sources…").color(MUTED));
                });
            }

            if self.add.sources_loaded {
                ui.add_space(10.0);
                ui.label(RichText::new("SOURCES").size(11.0).strong().color(DIM));
                let sources = self.add.sources.clone();
                let mut download_clicked: Option<(String, bool)> = None;
                let mut discord_clicked: Option<String> = None;
                for row in &sources {
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&row.display_name).size(15.0).strong().color(TEXT));
                                    let (fg, bg) = match row.status.as_str() {
                                        "available" => (GREEN, Color32::from_rgb(20, 44, 32)),
                                        "unavailable" => (RED, Color32::from_rgb(46, 22, 28)),
                                        _ => (MUTED, Color32::from_rgb(30, 30, 46)),
                                    };
                                    pill(ui, &row.status.to_uppercase(), fg, bg);
                                    if row.needs_key {
                                        pill(ui, "REQUIRES YOUR OWN API KEY", BLUE, Color32::from_rgb(24, 38, 68));
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if let Some(stats) = &row.stats {
                                        ui.label(RichText::new(format!("Usage today: {stats}")).color(MUTED).size(12.0));
                                    } else if row.needs_key && row.locked {
                                        let hint = match &row.kind {
                                            sources::SourceKind::Hubcap => {
                                                "Set your Hubcap API key in Settings to unlock this source"
                                            }
                                            sources::SourceKind::HttpTemplate { .. } => {
                                                "Add this source's API key under Settings -> Extra manifest sources"
                                            }
                                            sources::SourceKind::LuaToolsApi => {
                                                "This source is currently locked"
                                            }
                                        };
                                        ui.label(RichText::new(hint).color(DIM).size(12.0));
                                    }
                                });
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if row.can_download() {
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new("Download").strong().color(Color32::from_rgb(12, 10, 20)))
                                                .fill(ACCENT)
                                                .stroke(Stroke::NONE)
                                                .corner_radius(8)
                                                .min_size(Vec2::new(100.0, 32.0)),
                                        )
                                        .clicked()
                                    {
                                        download_clicked = Some((row.name.clone(), row.needs_key));
                                    }
                                } else {
                                    ui.add_enabled(false, egui::Button::new("Download"));
                                }
                                if ui.add_enabled(row.discord_url.is_some(), egui::Button::new("Discord")).clicked() {
                                    if let Some(url) = &row.discord_url {
                                        discord_clicked = Some(url.clone());
                                    }
                                }
                            });
                        });
                    });
                    ui.add_space(2.0);
                }
                if let Some((name, needs_key)) = download_clicked {
                    self.start_manifest_download(&name, needs_key, false);
                }
                if let Some(url) = discord_clicked {
                    steam::open_url(&url);
                }
            }
            ui.add_space(20.0);
        });
    }

    fn start_search_now(&mut self, query: String) {
        self.add.search_gen += 1;
        let gen = self.add.search_gen;
        self.add.searching = true;
        self.add.results_open = false;
        let core = self.core.clone();
        self.spawn(async move {
            let results = core.api.search(&query).await.unwrap_or_default();
            let filtered: Vec<_> = results
                .into_iter()
                .filter(|r| !core.hardware.is_blacklisted(r.app_id))
                .collect();
            Box::new(move |app: &mut LuaToolsApp| {
                if app.add.search_gen != gen {
                    return;
                }
                app.add.searching = false;
                app.add.results_open = !filtered.is_empty();
                app.add.results = filtered;
            })
        });
    }

    fn add_featured_section(&mut self, ui: &mut Ui) {
        if !self.add.featured_loaded {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Loading featured games…").color(MUTED));
            });
            return;
        }
        let top = self.add.featured_top.clone();
        let new = self.add.featured_new.clone();
        let mut clicked: Option<SteamFeaturedItem> = None;
        ui.columns(2, |cols| {
            for (idx, (title, items)) in [("Top Sellers", &top), ("New Releases", &new)]
                .into_iter()
                .enumerate()
            {
                let col = &mut cols[idx];
                col.label(RichText::new(title).size(17.0).strong().color(TEXT));
                col.add_space(4.0);
                for item in items.iter().take(10) {
                    let url = item.large_capsule_image.clone();
                    let tex = self.image_for(url.as_deref(), Vec2::new(92.0, 34.0));
                    let resp = Frame::NONE
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(10)
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(col, |ui| {
                            ui.horizontal(|ui| {
                                if let Some(tex) = &tex {
                                    ui.add(
                                        egui::Image::new(tex)
                                            .fit_to_exact_size(Vec2::new(92.0, 34.0))
                                            .corner_radius(5),
                                    );
                                } else {
                                    Frame::NONE
                                        .fill(Color32::from_rgb(34, 30, 56))
                                        .corner_radius(5)
                                        .show(ui, |ui| {
                                            ui.add_sized(
                                                Vec2::new(92.0, 34.0),
                                                egui::Label::new(
                                                    RichText::new(
                                                        item.name
                                                            .chars()
                                                            .next()
                                                            .unwrap_or('?')
                                                            .to_string(),
                                                    )
                                                    .color(ACCENT)
                                                    .strong(),
                                                ),
                                            );
                                        });
                                }
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(&item.name).color(TEXT).size(12.5).strong(),
                                    );
                                    ui.label(
                                        RichText::new(item.id.to_string()).color(MUTED).size(11.0),
                                    );
                                });
                            });
                        })
                        .response
                        .interact(egui::Sense::click());
                    if resp.clicked() {
                        clicked = Some(item.clone());
                    }
                    col.add_space(4.0);
                }
            }
        });
        if let Some(item) = clicked {
            self.select_featured(&item);
        }
    }
}

fn steam_header_url(appid: &i64) -> String {
    format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/header.jpg")
}

// ---------------------------------------------------------------------------
// Manage
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn view_manage(&mut self, ui: &mut Ui) {
        page_header(
            ui,
            "Manage",
            "Your installed .lua files · filters, sorting and game details",
        );

        // Kick off a background details backfill for filters/sort.
        if !self.manage.backfill_started && !self.manage.games.is_empty() {
            let missing: Vec<i64> = self
                .manage
                .games
                .iter()
                .filter(|g| self.core.app_info.get_filter_data(g.app_id).is_none())
                .map(|g| g.app_id)
                .collect();
            self.manage.backfill_started = true;
            if !missing.is_empty() {
                let core = self.core.clone();
                let ctx = self.ctx.clone();
                self.rt.spawn(async move {
                    let cb: std::sync::Arc<dyn Fn() + Send + Sync> =
                        std::sync::Arc::new(move || {
                            ctx.request_repaint();
                        });
                    core.app_info.backfill_full_details(missing, Some(cb)).await;
                });
            }
        }

        // Precompute filter options from cached details.
        let mut types: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut genres: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut years: std::collections::BTreeSet<i32> = std::collections::BTreeSet::new();
        let mut pending_details = 0usize;
        for g in &self.manage.games {
            if let Some(d) = self.core.app_info.get_filter_data(g.app_id) {
                if let Some(t) = d.kind.filter(|t| !t.trim().is_empty()) {
                    types.insert(t);
                }
                for genre in d.genres {
                    if !genre.trim().is_empty() {
                        genres.insert(genre);
                    }
                }
                if let Some(y) = d.release_year {
                    years.insert(y);
                }
            } else {
                pending_details += 1;
            }
        }

        let mut search_changed = false;
        let mut filter_changed = false;
        ui.horizontal(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.manage.search)
                    .hint_text("Search by name or App ID...")
                    .desired_width(240.0)
                    .margin(Margin::symmetric(10, 7)),
            );
            if resp.changed() {
                search_changed = true;
            }
            let filter_label = if self.manage.has_active_filters() {
                "Filters •"
            } else {
                "Filters"
            };
            if secondary_button(ui, filter_label).clicked() {
                self.manage.filter_open = !self.manage.filter_open;
            }
            if secondary_button(ui, "Refresh").clicked() {
                self.manage.loading = true;
                self.manage.search.clear();
                self.refresh_manage();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} games on board", self.manage.games.len()))
                        .color(MUTED)
                        .size(12.0),
                );
                if pending_details > 0 {
                    ui.label(
                        RichText::new(format!("Fetching details for {pending_details} apps…"))
                            .color(DIM)
                            .size(11.5),
                    );
                }
            });
        });
        if search_changed {
            self.manage.page = 0;
        }

        if self.manage.filter_open {
            ui.add_space(4.0);
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let any = "Any".to_string();
                let type_opts: Vec<String> = std::iter::once(any.clone())
                    .chain(types.iter().cloned())
                    .collect();
                let genre_opts: Vec<String> = std::iter::once(any.clone())
                    .chain(genres.iter().cloned())
                    .collect();
                let year_opts: Vec<String> = std::iter::once(any.clone())
                    .chain(years.iter().rev().map(|y| y.to_string()))
                    .collect();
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
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("TYPE").size(10.0).strong().color(DIM));
                        if combo_select(ui, "m-type", &mut self.manage.selected_type, &type_opts) {
                            filter_changed = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("GENRE").size(10.0).strong().color(DIM));
                        if combo_select(ui, "m-genre", &mut self.manage.selected_genre, &genre_opts)
                        {
                            filter_changed = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("YEAR").size(10.0).strong().color(DIM));
                        if combo_select(ui, "m-year", &mut self.manage.selected_year, &year_opts) {
                            filter_changed = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("PRICE").size(10.0).strong().color(DIM));
                        if combo_select(ui, "m-price", &mut self.manage.selected_price, &price_opts)
                        {
                            filter_changed = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("CONTENT").size(10.0).strong().color(DIM));
                        if combo_select(
                            ui,
                            "m-content",
                            &mut self.manage.selected_content,
                            &content_opts,
                        ) {
                            filter_changed = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("SORT BY").size(10.0).strong().color(DIM));
                        if combo_select(ui, "m-sort", &mut self.manage.selected_sort, &sort_opts) {
                            filter_changed = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("RESULTS PER PAGE")
                                .size(10.0)
                                .strong()
                                .color(DIM),
                        );
                        let sizes = ["12", "24", "48", "All"];
                        let current = if self.manage.page_size == 0 {
                            "All".to_string()
                        } else {
                            self.manage.page_size.to_string()
                        };
                        egui::ComboBox::from_id_salt("m-pagesize")
                            .selected_text(current)
                            .width(80.0)
                            .show_ui(ui, |ui| {
                                for s in sizes {
                                    let val = if s == "All" {
                                        0
                                    } else {
                                        s.parse::<i32>().unwrap_or(24)
                                    };
                                    if ui
                                        .selectable_label(self.manage.page_size == val, s)
                                        .clicked()
                                    {
                                        self.manage.page_size = val;
                                        self.core.settings.set_manage_page_size(val);
                                        filter_changed = true;
                                    }
                                }
                            });
                    });
                });
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            self.manage.has_active_filters(),
                            egui::Button::new(RichText::new("Clear filters").color(TEXT))
                                .fill(Color32::from_rgb(26, 26, 43))
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(8),
                        )
                        .clicked()
                    {
                        self.manage.clear_filters();
                        filter_changed = true;
                    }
                    if self.manage.selected_content == "Hide adult" {
                        ui.label(
                            RichText::new("Adult (18+) titles hidden")
                                .color(DIM)
                                .size(11.5),
                        );
                    }
                });
            });
        }
        if filter_changed {
            self.manage.page = 0;
        }
        ui.add_space(4.0);

        if self.manage.games.is_empty() && !self.manage.loading {
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("No lua files found yet. Add a game from the Add tab.")
                        .color(MUTED),
                );
                if primary_button(ui, "Add a game").clicked() {
                    self.set_page(Page::Add);
                }
            });
            return;
        }

        let search = self.manage.search.trim().to_lowercase();
        let filters_active = self.manage.has_active_filters();
        let mut filtered: Vec<LuaTile> = self
            .manage
            .games
            .iter()
            .filter(|g| {
                search.is_empty()
                    || g.name.to_lowercase().contains(&search)
                    || g.app_id.to_string().contains(&search)
            })
            .filter(|g| {
                if !filters_active {
                    return true;
                }
                let Some(d) = self.core.app_info.get_filter_data(g.app_id) else {
                    return false;
                };
                if self.manage.selected_type != "Any"
                    && d.kind
                        .as_deref()
                        .map(|t| !t.eq_ignore_ascii_case(&self.manage.selected_type))
                        .unwrap_or(true)
                {
                    return false;
                }
                if self.manage.selected_genre != "Any"
                    && !d
                        .genres
                        .iter()
                        .any(|genre| genre.eq_ignore_ascii_case(&self.manage.selected_genre))
                {
                    return false;
                }
                if self.manage.selected_year != "Any"
                    && d.release_year.map(|y| y.to_string()).as_deref()
                        != Some(self.manage.selected_year.as_str())
                {
                    return false;
                }
                if self.manage.selected_price == "Free" && !d.is_free {
                    return false;
                }
                if self.manage.selected_price == "Paid" && d.is_free {
                    return false;
                }
                if self.manage.selected_content == "Hide adult" && d.is_adult {
                    return false;
                }
                if self.manage.selected_content == "Adult only" && !d.is_adult {
                    return false;
                }
                true
            })
            .cloned()
            .collect();

        match self.manage.selected_sort.as_str() {
            "Name (A-Z)" => {
                filtered.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }
            "Release date (newest)" => filtered.sort_by(|a, b| {
                let da = self
                    .core
                    .app_info
                    .get_filter_data(a.app_id)
                    .and_then(|d| d.release_date);
                let db = self
                    .core
                    .app_info
                    .get_filter_data(b.app_id)
                    .and_then(|d| d.release_date);
                db.cmp(&da)
            }),
            "Metacritic" => filtered.sort_by(|a, b| {
                let ma = self
                    .core
                    .app_info
                    .get_filter_data(a.app_id)
                    .and_then(|d| d.metacritic);
                let mb = self
                    .core
                    .app_info
                    .get_filter_data(b.app_id)
                    .and_then(|d| d.metacritic);
                mb.cmp(&ma)
            }),
            "Most reviewed" => filtered.sort_by(|a, b| {
                let ra = self
                    .core
                    .app_info
                    .get_filter_data(a.app_id)
                    .and_then(|d| d.reviews);
                let rb = self
                    .core
                    .app_info
                    .get_filter_data(b.app_id)
                    .and_then(|d| d.reviews);
                rb.cmp(&ra)
            }),
            _ => filtered.sort_by(|a, b| b.modified.cmp(&a.modified)),
        }

        let page_size = if self.manage.page_size <= 0 {
            filtered.len().max(1)
        } else {
            self.manage.page_size as usize
        };
        let total_pages = ((filtered.len() + page_size - 1) / page_size).max(1);
        if self.manage.page >= total_pages {
            self.manage.page = total_pages - 1;
        }
        let page_games: Vec<LuaTile> = filtered
            .iter()
            .skip(self.manage.page * page_size)
            .take(page_size)
            .cloned()
            .collect();

        let selected_id = self.manage.selected;
        let selected = selected_id
            .and_then(|id| self.manage.games.iter().find(|g| g.app_id == id).cloned())
            .or_else(|| page_games.first().cloned());
        if self.manage.selected.is_none() {
            self.manage.selected = selected.as_ref().map(|g| g.app_id);
        }

        let avail_h = ui.available_height();
        let mut choose: Option<i64> = None;
        let mut goto_add: Option<i64> = None;
        let mut goto_builds: Option<i64> = None;
        let mut goto_tools: Option<i64> = None;
        let mut delete_req: Option<(i64, String)> = None;
        let mut reveal_path: Option<PathBuf> = None;
        let mut open_url_final: Option<String> = None;

        ui.horizontal_top(|ui| {
            // Left list
            ui.allocate_ui_with_layout(
                Vec2::new(300.0, avail_h - 38.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    if page_games.is_empty() {
                        card().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new(if self.manage.games.is_empty() {
                                    "No lua files found yet. Add a game from the Add tab."
                                } else {
                                    "No games match your filters."
                                })
                                .color(MUTED)
                                .size(12.5),
                            );
                        });
                    }
                    ScrollArea::vertical().id_salt("manage-list").show(ui, |ui| {
                        for g in &page_games {
                            let is_sel = selected.as_ref().map(|s| s.app_id) == Some(g.app_id);
                            let fill = if is_sel { ACCENT_DIM } else { CARD };
                            let stroke = if is_sel {
                                Stroke::new(1.0_f32, ACCENT)
                            } else {
                                Stroke::new(1.0_f32, BORDER)
                            };
                            let resp = Frame::NONE
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(12, 9))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&g.name).strong().color(TEXT).size(13.5));
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("App {}", g.app_id))
                                                        .color(MUTED)
                                                        .size(11.5),
                                                );
                                                if let Some(b) = &g.badge {
                                                    pill(ui, b, ACCENT, Color32::from_rgb(34, 30, 58));
                                                }
                                            });
                                            if let Some(d) = self.core.app_info.get_filter_data(g.app_id) {
                                                let mut bits: Vec<String> = Vec::new();
                                                if let Some(y) = d.release_year {
                                                    bits.push(y.to_string());
                                                }
                                                if let Some(m) = d.metacritic {
                                                    bits.push(format!("Metacritic {m}"));
                                                }
                                                if d.is_adult {
                                                    bits.push("18+".into());
                                                }
                                                if !bits.is_empty() {
                                                    ui.label(RichText::new(bits.join(" · ")).color(DIM).size(10.5));
                                                }
                                            }
                                        });
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.clicked() {
                                choose = Some(g.app_id);
                            }
                            ui.add_space(4.0);
                        }
                    });
                },
            );
            ui.add_space(8.0);

            // Right detail
            ui.vertical(|ui| {
                if let Some(game) = &selected {
                    let parsed = lua::parse_file(&game.path, game.app_id);
                    let vault = LuaVault::new(self.core.lua_dir());
                    let active_variant = vault.get_active_variant(game.app_id);
                    let overview = self.core.app_info.get_overview(game.app_id);
                    let full_details = self.core.app_info.get_full_details(game.app_id);
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&game.name).size(22.0).strong().color(TEXT));
                                    if let Some(active) = &active_variant {
                                        pill(ui, &active.display_label(), ACCENT, ACCENT_DIM);
                                        if active.is_pinned() {
                                            pill(ui, "PINNED", YELLOW, Color32::from_rgb(48, 40, 18));
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("App ID: {}", game.app_id)).color(MUTED).size(12.5));
                                    if ui.small_button("Copy").clicked() {
                                        ui.ctx().copy_text(game.app_id.to_string());
                                        self.toast("Copied", format!("App ID {}", game.app_id), false);
                                    }
                                });
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if danger_button(ui, "Delete .lua").clicked() {
                                    delete_req = Some((game.app_id, game.name.clone()));
                                }
                            });
                        });
                        if let Some(c) = &parsed {
                            ui.label(
                                RichText::new(format!(
                                    "{} depots · {} DLC entries · {} active pins · {} commented pins · {} disabled",
                                    c.depot_count(),
                                    c.dlc_count(),
                                    c.active_pins.len(),
                                    c.commented_pins.len(),
                                    c.disabled_entries.len()
                                ))
                                .color(MUTED)
                                .size(12.5),
                            );
                        }
                        if let Some(o) = &overview {
                            ui.add_space(4.0);
                            if let Some(desc) = &o.short_description {
                                ui.label(RichText::new(desc).color(TEXT).size(12.5));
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
                                ui.label(RichText::new(meta.join("  ·  ")).color(MUTED).size(11.5));
                            }
                        } else if full_details.is_none() {
                            ui.label(RichText::new("Fetching details…").color(DIM).size(11.5));
                        }
                        ui.label(
                            RichText::new(game.path.to_string_lossy().to_string())
                                .color(DIM)
                                .size(11.5)
                                .monospace(),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            if primary_button(ui, "Update / re-download").clicked() {
                                goto_add = Some(game.app_id);
                            }
                            if secondary_button(ui, "Depots").clicked() {
                                goto_builds = Some(game.app_id);
                            }
                            if secondary_button(ui, "Tools").clicked() {
                                goto_tools = Some(game.app_id);
                            }
                            if secondary_button(ui, "Open in Steam").clicked() {
                                open_url_final = Some(format!("steam://rungameid/{}", game.app_id));
                            }
                            if secondary_button(ui, "Store page").clicked() {
                                open_url_final = Some(format!(
                                    "https://store.steampowered.com/app/{}/",
                                    game.app_id
                                ));
                            }
                            if secondary_button(ui, "Show .lua").clicked() {
                                reveal_path = Some(game.path.clone());
                            }
                        });
                    });
                    ui.add_space(8.0);
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new("Depots & DLC in this lua").strong().color(TEXT).size(14.0));
                        match &parsed {
                            Some(c) => {
                                ScrollArea::vertical()
                                    .id_salt("manage-entries")
                                    .max_height((avail_h - 300.0).max(120.0))
                                    .show(ui, |ui| {
                                        egui::Grid::new("manage-table")
                                            .num_columns(5)
                                            .spacing([14.0, 5.0])
                                            .striped(true)
                                            .show(ui, |ui| {
                                                ui.label(RichText::new("ID").strong().color(MUTED).size(11.5));
                                                ui.label(RichText::new("TYPE").strong().color(MUTED).size(11.5));
                                                ui.label(RichText::new("MANIFEST").strong().color(MUTED).size(11.5));
                                                ui.label(RichText::new("COMMENTED").strong().color(MUTED).size(11.5));
                                                ui.label(RichText::new("COMMENT").strong().color(MUTED).size(11.5));
                                                ui.end_row();
                                                for e in &c.entries {
                                                    ui.label(RichText::new(e.id.to_string()).monospace().color(TEXT).size(12.0));
                                                    if e.has_key() {
                                                        pill(ui, "DEPOT", GREEN, Color32::from_rgb(20, 44, 32));
                                                    } else if e.id == c.base_app_id {
                                                        pill(ui, "BASE", ACCENT, ACCENT_DIM);
                                                    } else {
                                                        pill(ui, "DLC", BLUE, Color32::from_rgb(24, 38, 68));
                                                    }
                                                    ui.label(RichText::new(e.manifest_id.clone().unwrap_or_else(|| "-".into())).color(if e.manifest_id.is_some() { YELLOW } else { DIM }).size(12.0).monospace());
                                                    ui.label(RichText::new(e.commented_manifest_id.clone().unwrap_or_else(|| "-".into())).color(DIM).size(12.0).monospace());
                                                    ui.label(RichText::new(e.comment.clone().unwrap_or_default()).color(MUTED).size(12.0));
                                                    ui.end_row();
                                                }
                                            });
                                    });
                            }
                            None => {
                                ui.label(RichText::new("This lua file could not be parsed.").color(RED));
                            }
                        }
                    });
                } else {
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new("Select a game on the left.").color(MUTED));
                    });
                }
            });
        });

        // Pagination footer
        if filtered.len() > page_size || self.manage.page > 0 {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.manage.page > 0,
                        egui::Button::new("< Prev").corner_radius(8),
                    )
                    .clicked()
                {
                    self.manage.page = self.manage.page.saturating_sub(1);
                }
                ui.label(
                    RichText::new(format!(
                        "Page {} of {} · {} result(s)",
                        self.manage.page + 1,
                        total_pages,
                        filtered.len()
                    ))
                    .color(MUTED)
                    .size(12.0),
                );
                if ui
                    .add_enabled(
                        self.manage.page + 1 < total_pages,
                        egui::Button::new("Next >").corner_radius(8),
                    )
                    .clicked()
                {
                    self.manage.page += 1;
                }
            });
        }

        if let Some(id) = choose {
            self.manage.selected = Some(id);
        }
        if let Some(id) = goto_add {
            self.manage.selected = Some(id);
            self.navigate_add_with_appid(id, true);
        }
        if let Some(id) = goto_builds {
            self.manage.selected = Some(id);
            self.builds.games = self.manage.games.clone();
            self.set_page(Page::Builds);
            self.select_builds_app(id);
        }
        if let Some(id) = goto_tools {
            self.manage.selected = Some(id);
            self.tools.games = self.manage.games.clone();
            self.tools.selected = Some(id);
            self.set_page(Page::Tools);
            self.select_tool_game(id);
        }
        if let Some((id, name)) = delete_req {
            self.confirm = Some(ConfirmDialog {
                title: "Remove lua file".into(),
                body: format!(
                    "Remove '{name}' (App ID {id})?\n\nThis deletes its .lua file from the active lua folder. Depots and manifests already in Steam are not touched."
                ),
                confirm_label: "Delete".into(),
                action: ConfirmAction::DeleteLua(id, name),
            });
        }
        if let Some(url) = open_url_final {
            steam::open_url(&url);
        }
        if let Some(path) = reveal_path {
            steam::reveal_in_file_manager(&path);
        }
    }
}

fn combo_select(ui: &mut Ui, id: &str, value: &mut String, options: &[String]) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(value.clone())
        .width(130.0)
        .show_ui(ui, |ui| {
            for opt in options {
                if ui.selectable_label(value == opt, opt).clicked() && value != opt {
                    *value = opt.clone();
                    changed = true;
                }
            }
        });
    changed
}

// ---------------------------------------------------------------------------
// Downloads
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn view_downloads(&mut self, ui: &mut Ui) {
        page_header(
            ui,
            "Downloads",
            "Queue, retries and recent download history",
        );
        let items = self.manager.items();
        let history = self.manager.history();
        let mut action: Option<DownAction> = None;

        ui.label(RichText::new("QUEUE").size(11.0).strong().color(DIM));
        ui.add_space(4.0);
        if items.is_empty() {
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("Nothing downloading right now. Start downloading some shit!")
                        .color(MUTED),
                );
            });
        } else {
            for item in &items {
                card().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&item.title).size(15.0).strong().color(TEXT),
                                );
                                let (label, color) = status_label(item.status);
                                pill(ui, label, color, Color32::from_rgb(24, 24, 40));
                            });
                            ui.label(RichText::new(&item.subtitle).color(MUTED).size(12.0));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if item.status.is_active() {
                                if secondary_button(ui, "Cancel").clicked() {
                                    action = Some(DownAction::Cancel(item.id.clone()));
                                }
                                if item.status == DownloadStatus::Paused {
                                    if primary_button(ui, "Resume").clicked() {
                                        action = Some(DownAction::Resume(item.id.clone()));
                                    }
                                } else if item.kind == "Depot"
                                    && item.status == DownloadStatus::Downloading
                                    && secondary_button(ui, "Pause").clicked()
                                {
                                    action = Some(DownAction::Pause(item.id.clone()));
                                }
                            } else {
                                if danger_button(ui, "Remove").clicked() {
                                    action = Some(DownAction::Remove(item.id.clone()));
                                }
                                if matches!(
                                    item.status,
                                    DownloadStatus::Failed | DownloadStatus::Cancelled
                                ) && secondary_button(ui, "Retry").clicked()
                                {
                                    action = Some(DownAction::Retry(item.id.clone()));
                                }
                            }
                            if let Some(path) = item.reveal_path() {
                                if secondary_button(ui, "Show in folder").clicked() {
                                    action = Some(DownAction::Reveal(PathBuf::from(path)));
                                }
                            }
                        });
                    });
                    if item.status.is_active() {
                        ui.add_space(4.0);
                        if item.total_bytes.unwrap_or(0) > 0 {
                            ui.add(
                                egui::ProgressBar::new(item.percent() / 100.0)
                                    .text(format!(
                                        "{} / {}",
                                        format_bytes(item.bytes_read),
                                        format_bytes(item.total_bytes.unwrap_or(0))
                                    ))
                                    .animate(true),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new(
                                        item.detail.clone().unwrap_or_else(|| "Working…".into()),
                                    )
                                    .color(MUTED)
                                    .size(12.0),
                                );
                            });
                        }
                    }
                    if let Some(msg) = &item.message {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(msg)
                                .color(if item.status == DownloadStatus::Failed {
                                    RED
                                } else {
                                    MUTED
                                })
                                .size(12.0),
                        );
                    }
                });
                ui.add_space(4.0);
            }
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("HISTORY").size(11.0).strong().color(DIM));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !history.is_empty() && secondary_button(ui, "Clear history").clicked() {
                    action = Some(DownAction::ClearHistory);
                }
            });
        });
        ui.add_space(4.0);
        if history.is_empty() {
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("No downloads yet.").color(MUTED));
            });
        }
        for rec in &history {
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&rec.title).strong().color(TEXT).size(13.5));
                            let color = if rec.status == "Completed" {
                                GREEN
                            } else if rec.status == "Failed" {
                                RED
                            } else {
                                MUTED
                            };
                            pill(
                                ui,
                                &rec.status.to_uppercase(),
                                color,
                                Color32::from_rgb(24, 24, 40),
                            );
                        });
                        ui.label(
                            RichText::new(format!("{} · {}", rec.subtitle, rec.kind))
                                .color(MUTED)
                                .size(11.5),
                        );
                        if let Some(msg) = &rec.message {
                            ui.label(RichText::new(msg).color(TEXT).size(12.0));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(path) = &rec.reveal_path {
                            if secondary_button(ui, "Show").clicked() {
                                action = Some(DownAction::Reveal(PathBuf::from(path)));
                            }
                        }
                        if rec.bytes > 0 {
                            ui.label(RichText::new(format_bytes(rec.bytes)).color(DIM).size(11.5));
                        }
                    });
                });
            });
            ui.add_space(3.0);
        }

        if let Some(a) = action {
            match a {
                DownAction::Cancel(id) => self.manager.cancel(&id),
                DownAction::Pause(id) => self.manager.pause(&id),
                DownAction::Resume(id) => {
                    self.manager.resume(&id);
                }
                DownAction::Retry(id) => {
                    if let Some(new_id) = self.manager.retry(&id) {
                        self.watch_download(new_id);
                    }
                }
                DownAction::Remove(id) => self.manager.remove(&id),
                DownAction::Reveal(path) => {
                    steam::reveal_in_file_manager(&path);
                }
                DownAction::ClearHistory => {
                    self.confirm = Some(ConfirmDialog {
                        title: "Clear history?".into(),
                        body: "Remove all entries from the download history? Downloaded files are not affected.".into(),
                        confirm_label: "Clear".into(),
                        action: ConfirmAction::ClearHistory,
                    });
                }
            }
        }
    }
}

enum DownAction {
    Cancel(String),
    Pause(String),
    Resume(String),
    Retry(String),
    Remove(String),
    Reveal(PathBuf),
    ClearHistory,
}

fn status_label(status: DownloadStatus) -> (&'static str, Color32) {
    match status {
        DownloadStatus::Queued => ("QUEUED", MUTED),
        DownloadStatus::Downloading => ("DOWNLOADING", ACCENT),
        DownloadStatus::AwaitingConfirmation => ("WAITING FOR YOU", YELLOW),
        DownloadStatus::Installing => ("INSTALLING", BLUE),
        DownloadStatus::Paused => ("PAUSED", YELLOW),
        DownloadStatus::Verifying => ("VERIFYING", BLUE),
        DownloadStatus::Completed => ("DONE", GREEN),
        DownloadStatus::Failed => ("FAILED", RED),
        DownloadStatus::Cancelled => ("CANCELLED", MUTED),
    }
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn submit_code(&mut self) {
        let code = self.sign_in_code.trim().to_string();
        if code.is_empty() {
            self.sign_in_error = Some("Enter the code from /login.".into());
            return;
        }
        self.sign_in_error = None;
        let core = self.core.clone();
        self.spawn(async move {
            let res = core.auth.sign_in_with_code(&code).await;
            let snapshot = core.auth.snapshot();
            let usage = if res.is_ok() {
                core.api.get_standard_usage().await
            } else {
                None
            };
            Box::new(move |app: &mut LuaToolsApp| {
                app.auth = snapshot;
                app.usage = usage;
                match res {
                    Ok(()) => {
                        app.sign_in_code.clear();
                        app.sign_in_error = None;
                        app.sign_in_open = false;
                        app.toast("Signed in", "Signed in with code.", false);
                        app.refresh_home();
                    }
                    Err(e) => {
                        app.sign_in_error = Some(e.0.clone());
                        app.toast("Sign in failed", e.0, true);
                    }
                }
            })
        });
    }

    fn refresh_steam_info(&self) {
        let core = self.core.clone();
        self.spawn(async move {
            let root = core.steam_root();
            let valid = root
                .as_ref()
                .map(|p| steam::is_valid_steam(p))
                .unwrap_or(false);
            let path = root.map(|p| p.to_string_lossy().to_string());
            let state = if valid {
                format!("Steam detected · {}", path.clone().unwrap_or_default())
            } else {
                "Steam not found. Set its location in Settings.".to_string()
            };
            let loader = steam::detect_loader_hint(path.as_deref().map(PathBuf::from).as_deref());
            Box::new(move |app: &mut LuaToolsApp| {
                app.steam_found = valid;
                app.steam_path = path;
                app.steam_status = state;
                app.mode.loader = loader;
                app.rearm_file_watcher();
                app.home.game_count = if valid { app.home.game_count } else { 0 };
            })
        });
    }

    fn view_settings(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("settings-scroll").show(ui, |ui| {
            page_header(ui, "Settings", "Account, Steam folder, sources and app behavior");
            let card_w = (ui.available_width() - 16.0).max(360.0);
            let _ = card_w;

            // Account
            ui.label(RichText::new("ACCOUNT").size(11.0).strong().color(DIM));
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if self.auth.is_signed_in {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(
                                    self.auth
                                        .display_name
                                        .clone()
                                        .unwrap_or_else(|| "Signed in".into()),
                                )
                                .size(16.0)
                                .strong()
                                .color(GREEN),
                            );
                            if let Some(email) = &self.auth.email {
                                ui.label(RichText::new(email).color(MUTED).size(12.5));
                            }
                            if let Some(usage) = self.usage {
                                ui.label(
                                    RichText::new(format!(
                                        "Standard source usage today: {}{}",
                                        usage.used,
                                        if self.supporter {
                                            " / Unlimited".to_string()
                                        } else {
                                            format!("/{}", usage.limit)
                                        }
                                    ))
                                    .color(MUTED)
                                    .size(12.0),
                                );
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if danger_button(ui, "Sign out").clicked() {
                                self.core.auth.sign_out();
                                self.update_auth_summary();
                                self.usage = None;
                                self.supporter = false;
                                self.toast("Account", "Signed out.", false);
                            }
                        });
                    });
                    if self.auth.is_bot_provisioned {
                        ui.add_space(6.0);
                        info_banner(ui, "You're signed in with a temporary Discord account. Sign in at lua.tools, then run /login again and enter the code to link your full account.");
                    }
                } else {
                    ui.label(RichText::new("Browsing as guest").size(16.0).strong().color(MUTED));
                    ui.label(RichText::new("Sign in to download manifests and DLC unlocks.").color(MUTED).size(12.5));
                    if primary_button(ui, "Sign in with Discord").clicked() {
                        self.sign_in_open = true;
                        self.sign_in_error = None;
                    }
                }
                ui.add_space(8.0);
                ui.separator();
                ui.label(RichText::new("Have a code? Run /login in Discord and enter it here.").color(MUTED).size(12.0));
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.sign_in_code)
                            .hint_text("A3X9K2")
                            .desired_width(170.0),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if primary_button(ui, "Redeem").clicked() || enter {
                        self.submit_code();
                    }
                });
                if let Some(err) = &self.sign_in_error {
                    error_banner(ui, err);
                }
            });
            ui.add_space(10.0);

            // Steam
            ui.label(RichText::new("STEAM").size(11.0).strong().color(DIM));
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Steam location").strong().color(TEXT).size(14.0));
                ui.label(
                    RichText::new(match (&self.steam_path, self.steam_found) {
                        (Some(p), true) => format!("Auto-detected: {p}"),
                        (Some(p), false) => format!("{p} (steam.sh not found)"),
                        (None, _) => "Steam not found".into(),
                    })
                    .color(MUTED)
                    .size(12.0),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.steam_override_input)
                            .hint_text("Custom Steam folder (leave blank for auto-detect)")
                            .desired_width(420.0),
                    );
                    if secondary_button(ui, "Save").clicked() {
                        let val = self.settings.steam_override_input.trim().to_string();
                        self.core
                            .settings
                            .set_steam_path_override(if val.is_empty() { None } else { Some(val) });
                        self.refresh_steam_info();
                        self.rearm_file_watcher();
                        self.refresh_home();
                        self.refresh_manage();
                    }
                    if secondary_button(ui, "Reset to auto").clicked() {
                        self.settings.steam_override_input.clear();
                        self.core.settings.set_steam_path_override(None);
                        self.refresh_steam_info();
                        self.rearm_file_watcher();
                        self.refresh_home();
                        self.refresh_manage();
                    }
                });
                if let Some(root) = &self.steam_path {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("config/stplug-in · {root}/config/stplug-in")).color(DIM).size(11.5));
                        if link_button(ui, "Open").clicked() {
                            steam::reveal_in_file_manager(&PathBuf::from(root).join("config/stplug-in"));
                        }
                    });
                }
            });
            ui.add_space(10.0);

            // Hubcap
            ui.label(RichText::new("HUBCAP").size(11.0).strong().color(DIM));
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Hubcap API key").strong().color(TEXT).size(14.0));
                ui.label(
                    RichText::new("Paste your personal Hubcap API key to unlock Hubcap manifests. The app connects to Hubcap directly with your key.")
                        .color(MUTED)
                        .size(12.0),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.hubcap_key_input)
                            .hint_text("Paste your API key (smm_…)")
                            .desired_width(420.0)
                            .password(true),
                    );
                    if primary_button(ui, "Validate & Save").clicked() {
                        let key = self.settings.hubcap_key_input.trim().to_string();
                        self.settings.hubcap_status = None;
                        self.settings.hubcap_error = None;
                        if !crate::api::HubcapService::is_valid_key_format(Some(&key)) {
                            self.settings.hubcap_error =
                                Some("That doesn't look like a valid key (smm_…).".into());
                        } else {
                            let core = self.core.clone();
                            self.spawn(async move {
                                let stats = core.hubcap.get_stats(&key).await;
                                let key_for_save = key.clone();
                                Box::new(move |app: &mut LuaToolsApp| match stats {
                                    Some(stats) => {
                                        app.core.settings.set_hubcap_api_key(Some(key_for_save));
                                        freebooter::sync_hubcap_key(app.core.settings.hubcap_api_key().as_deref());
                                        let status = if let Some(exp) = &stats.api_key_expires_at {
                                            format!(
                                                "{}/{} today · expires {exp}",
                                                stats.daily_usage, stats.daily_limit
                                            )
                                        } else {
                                            format!("{}/{} requests today", stats.daily_usage, stats.daily_limit)
                                        };
                                        app.settings.hubcap_status = Some(status);
                                        app.settings.hubcap_error = None;
                                        app.toast("Hubcap", "API key saved.", false);
                                    }
                                    None => {
                                        app.settings.hubcap_error = Some(
                                            "Couldn't verify the key. It may be invalid, expired, or Hubcap is unreachable."
                                                .into(),
                                        );
                                    }
                                }) as UiTask
                            });
                        }
                    }
                    if secondary_button(ui, "Refresh").clicked() {
                        let key = self.core.settings.hubcap_api_key();
                        if let Some(key) = key {
                            self.settings.hubcap_status = None;
                            self.settings.hubcap_error = None;
                            let core = self.core.clone();
                            self.spawn(async move {
                                let stats = core.hubcap.get_stats(&key).await;
                                Box::new(move |app: &mut LuaToolsApp| match stats {
                                    Some(stats) => {
                                        app.settings.hubcap_status = Some(format!(
                                            "{}/{} requests today",
                                            stats.daily_usage, stats.daily_limit
                                        ));
                                    }
                                    None => {
                                        app.settings.hubcap_error =
                                            Some("Hubcap is unreachable.".into());
                                    }
                                })
                            });
                        }
                    }
                    if secondary_button(ui, "Clear").clicked() {
                        self.settings.hubcap_key_input.clear();
                        self.core.settings.set_hubcap_api_key(None);
                        freebooter::clear_hubcap_key();
                        self.settings.hubcap_status = None;
                        self.settings.hubcap_error = None;
                    }
                });
                if let Some(status) = &self.settings.hubcap_status {
                    ui.label(RichText::new(status).color(GREEN).size(12.0));
                }
                if let Some(err) = &self.settings.hubcap_error {
                    ui.label(RichText::new(err).color(RED).size(12.0));
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Get a key at").color(MUTED).size(12.0));
                    if link_button(ui, "hubcapmanifest.com").clicked() {
                        steam::open_url("https://hubcapmanifest.com");
                    }
                });
            });
            ui.add_space(10.0);

            // Optional extra manifest sources
            ui.label(
                RichText::new("EXTRA MANIFEST SOURCES (OPTIONAL)")
                    .size(11.0)
                    .strong()
                    .color(DIM),
            );
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Extra sources").strong().color(TEXT).size(14.0));
                ui.label(
                    RichText::new("Optional URL templates for additional manifest providers. LuaTools appends them to the source list for every game and downloads them without a LuaTools auth header. Use {appid} and {key} as placeholders in the URL template; responses should be a .lua file or a .zip archive.")
                        .color(MUTED)
                        .size(12.0),
                );
                ui.add_space(6.0);
                let configured = self.core.settings.extra_sources();
                let mut remove_idx: Option<usize> = None;
                if configured.is_empty() {
                    ui.label(
                        RichText::new("No extra sources configured.")
                            .color(DIM)
                            .size(12.0),
                    );
                } else {
                    for (i, src) in configured.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} ({}){}",
                                    src.name,
                                    src.id,
                                    if src.requires_key && src.key.is_none() {
                                        " · needs key"
                                    } else {
                                        ""
                                    }
                                ))
                                .color(TEXT)
                                .size(12.0),
                            );
                            ui.label(
                                RichText::new(&src.url_template).color(DIM).size(11.0).monospace(),
                            );
                            if link_button(ui, "Remove").clicked() {
                                remove_idx = Some(i);
                            }
                        });
                    }
                }
                ui.add_space(6.0);
                egui::Grid::new("extra-source-form")
                    .num_columns(2)
                    .spacing([10.0, 5.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("ID").color(MUTED).size(12.0));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings.extra_id)
                                .hint_text("manifesthub")
                                .desired_width(380.0),
                        );
                        ui.end_row();
                        ui.label(RichText::new("Display name").color(MUTED).size(12.0));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings.extra_name)
                                .hint_text("ManifestHub")
                                .desired_width(380.0),
                        );
                        ui.end_row();
                        ui.label(RichText::new("URL template").color(MUTED).size(12.0));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings.extra_url)
                                .hint_text("https://host/manifest?apikey={key}&appid={appid}")
                                .desired_width(380.0),
                        );
                        ui.end_row();
                        ui.label(RichText::new("API key (optional)").color(MUTED).size(12.0));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings.extra_key)
                                .hint_text("Paste the provider's API key")
                                .desired_width(380.0)
                                .password(true),
                        );
                        ui.end_row();
                        ui.label(RichText::new("Discord URL (optional)").color(MUTED).size(12.0));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings.extra_discord)
                                .hint_text("https://discord.gg/…")
                                .desired_width(380.0),
                        );
                        ui.end_row();
                        ui.label(RichText::new("Requires key").color(MUTED).size(12.0));
                        ui.checkbox(&mut self.settings.extra_requires_key, "Lock until a key is set");
                        ui.end_row();
                    });
                if let Some(err) = &self.settings.extra_error {
                    ui.label(RichText::new(err).color(RED).size(12.0));
                }
                ui.horizontal(|ui| {
                    if primary_button(ui, "Add source").clicked() {
                        let id = self.settings.extra_id.trim().to_string();
                        let name = self.settings.extra_name.trim().to_string();
                        let url = self.settings.extra_url.trim().to_string();
                        if id.is_empty() && name.is_empty() {
                            self.settings.extra_error =
                                Some("Give the source an ID or display name.".into());
                        } else if url.is_empty() || !url.starts_with("http") {
                            self.settings.extra_error =
                                Some("URL template must start with http:// or https://".into());
                        } else {
                            let mut list = self.core.settings.extra_sources();
                            let effective_id = if id.is_empty() { name.clone() } else { id };
                            list.retain(|s| !s.id.eq_ignore_ascii_case(&effective_id));
                            list.push(crate::models::ExtraSourceConfig {
                                id: effective_id,
                                name: if name.is_empty() {
                                    self.settings.extra_id.trim().to_string()
                                } else {
                                    name
                                },
                                url_template: url,
                                requires_key: self.settings.extra_requires_key,
                                key: Some(self.settings.extra_key.trim().to_string())
                                    .filter(|k| !k.is_empty()),
                                discord_url: Some(self.settings.extra_discord.trim().to_string())
                                    .filter(|u| !u.is_empty()),
                            });
                            self.core.settings.set_extra_sources(list);
                            self.settings.extra_id.clear();
                            self.settings.extra_name.clear();
                            self.settings.extra_url.clear();
                            self.settings.extra_key.clear();
                            self.settings.extra_discord.clear();
                            self.settings.extra_requires_key = false;
                            self.settings.extra_error = None;
                            self.toast("Extra sources", "Source saved.", false);
                        }
                    }
                    if !configured.is_empty() && secondary_button(ui, "Clear all").clicked() {
                        self.core.settings.set_extra_sources(Vec::new());
                        self.toast("Extra sources", "Extra sources cleared.", false);
                    }
                });
                if let Some(idx) = remove_idx {
                    let mut list = self.core.settings.extra_sources();
                    if idx < list.len() {
                        let removed = list.remove(idx);
                        self.core.settings.set_extra_sources(list);
                        self.toast("Extra sources", format!("Removed {}.", removed.name), false);
                    }
                }
            });
            ui.add_space(10.0);

            // General
            ui.label(RichText::new("GENERAL").size(11.0).strong().color(DIM));
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let mut auto_update = self.core.settings.auto_update_apps();
                if ui.checkbox(&mut auto_update, "Auto Update Apps (Don't Lock Manifests)").changed() {
                    self.core.settings.set_auto_update_apps(auto_update);
                }
                ui.label(
                    RichText::new("Installs without pinning a version, so Steam keeps games updated. Turn off to lock games to the downloaded version.")
                        .color(DIM)
                        .size(11.5),
                );
                ui.add_space(6.0);
                let mut fast = self.core.settings.fast_fetch();
                if ui.checkbox(&mut fast, "FastFetch").changed() {
                    self.core.settings.set_fast_fetch(fast);
                    self.add.fast_fetch = fast;
                }
                ui.label(RichText::new("Auto-download from the first available source.").color(DIM).size(11.5));
                ui.add_space(6.0);
                let mut donate = self.core.settings.donate_keys();
                if ui.checkbox(&mut donate, "Donate Decryption Keys").changed() {
                    self.core.settings.set_donate_keys(donate);
                }
                ui.label(
                    RichText::new("Share spare Steam depot decryption keys to grow the community pool. Only validated keys are sent, never account info or personal data.")
                        .color(DIM)
                        .size(11.5),
                );
            });
            ui.add_space(10.0);

            // DNS
            ui.label(RichText::new("DNS RESOLUTION").size(11.0).strong().color(DIM));
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let mut mode = self.core.settings.dns_mode();
                let mut changed = false;
                for (value, label) in [
                    ("Auto", "Automatic"),
                    ("Always", "Always use Cloudflare"),
                    ("Never", "Use system DNS only"),
                ] {
                    if ui.radio_value(&mut mode, value.to_string(), label).changed() {
                        changed = true;
                    }
                }
                if changed {
                    self.core.settings.set_dns_mode(&mode);
                }
                ui.label(
                    RichText::new("If your provider blocks lua.tools, the app can look up addresses through Cloudflare (1.1.1.1) instead of your system resolver. Automatic only switches over after your normal DNS fails.")
                        .color(DIM)
                        .size(11.5),
                );
            });
            ui.add_space(10.0);

            // About
            ui.label(RichText::new("ABOUT").size(11.0).strong().color(DIM));
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("LuaTools {} · Linux native port", config::APP_VERSION)).strong().color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_button(ui, "Check for updates").clicked() {
                            self.settings.update_status = Some("Checking for updates…".into());
                            let core = self.core.clone();
                            self.spawn(async move {
                                let mut latest = None;
                                for repo in config::GITHUB_RELEASES_REPOS {
                                    if let Some((owner, name)) = repo
                                        .trim_start_matches("https://github.com/")
                                        .split_once('/')
                                    {
                                        if let Some(rel) = crate::api::fetch_latest_release(&core.github, owner, name).await {
                                            if !rel.tag_name.is_empty() {
                                                latest = Some(rel.tag_name);
                                                break;
                                            }
                                        }
                                    }
                                }
                                Box::new(move |app: &mut LuaToolsApp| {
                                    app.settings.about_latest = latest.clone();
                                    app.settings.update_status = Some(match latest {
                                        Some(tag) => format!("Latest GitHub release: {tag}"),
                                        None => "Couldn't reach GitHub. Check your connection and try again.".into(),
                                    });
                                })
                            });
                        }
                    });
                });
                if let Some(status) = &self.settings.update_status {
                    ui.label(RichText::new(status).color(MUTED).size(12.0));
                }
                ui.horizontal(|ui| {
                    if link_button(ui, "lua.tools").clicked() {
                        steam::open_url("https://lua.tools/");
                    }
                    if link_button(ui, "Discord").clicked() {
                        steam::open_url("https://discord.gg/luatools");
                    }
                    if link_button(ui, "Source (GitHub)").clicked() {
                        steam::open_url("https://github.com/madoiscool/LuaTools");
                    }
                });
            });
            ui.add_space(20.0);
        });
    }
}

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn start_plugin_install(&mut self) {
        let Some(root) = self.core.valid_steam_root() else {
            self.plugin.error = Some("Steam installation not found.".into());
            return;
        };
        self.plugin.busy = true;
        self.plugin.error = None;
        let service = PluginService::new(Some(root), self.core.github.clone());
        self.spawn(async move {
            let res = service.install(None::<fn(Option<f64>)>).await;
            Box::new(move |app: &mut LuaToolsApp| {
                app.plugin.busy = false;
                match res {
                    Ok(()) => {
                        app.plugin.error = None;
                        app.toast(
                            "Plugin installed",
                            "Restart Steam to load the store-page plugin.",
                            false,
                        );
                        app.rearm_file_watcher();
                        app.refresh_plugin_status();
                    }
                    Err(e) => {
                        app.plugin.error = Some(e.clone());
                        app.toast("Install failed", e, true);
                    }
                }
            })
        });
    }

    fn view_plugin(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("plugin-scroll").show(ui, |ui| {
            page_header(
                ui,
                "LuaTools Plugin",
                "Adds an \"Add via LuaTools\" button to Steam store pages, backed by this app's local bridge",
            );
            let status = self.plugin.status.clone();
            let mut install_clicked = false;
            let mut uninstall_clicked = false;
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Status").size(16.0).strong().color(TEXT));
                        let (text, color) = if self.plugin.busy {
                            ("Installing…".to_string(), ACCENT)
                        } else if status.offline {
                            ("Couldn't reach GitHub".to_string(), MUTED)
                        } else if status.update_available {
                            ("Update available".to_string(), YELLOW)
                        } else if status.frontend {
                            ("Up to date".to_string(), GREEN)
                        } else {
                            ("Not installed".to_string(), MUTED)
                        };
                        ui.label(RichText::new(text).size(14.0).strong().color(color));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if status.frontend && !self.plugin.busy {
                            if danger_button(ui, "Uninstall").clicked() {
                                uninstall_clicked = true;
                            }
                        }
                        if !self.plugin.busy {
                            let label = if !status.frontend {
                                "Install"
                            } else if status.update_available {
                                "Update"
                            } else {
                                "Reinstall"
                            };
                            if primary_button(ui, label).clicked() {
                                install_clicked = true;
                            }
                        }
                        if secondary_button(ui, "Check for updates").clicked() {
                            self.refresh_plugin_status();
                        }
                    });
                });
                if self.plugin.busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Downloading plugin.zip from GitHub…").color(MUTED));
                    });
                }
                ui.add_space(8.0);
                egui::Grid::new("plugin-status-grid")
                    .num_columns(2)
                    .spacing([24.0, 5.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Frontend").color(MUTED).size(12.5));
                        ui.label(
                            RichText::new(if status.frontend { "Installed" } else { "Not installed" })
                                .color(if status.frontend { GREEN } else { MUTED })
                                .size(12.5),
                        );
                        ui.end_row();
                        ui.label(RichText::new("Installed version").color(MUTED).size(12.5));
                        ui.label(RichText::new(status.installed_tag.clone().unwrap_or_else(|| "-".into())).color(TEXT).size(12.5));
                        ui.end_row();
                        ui.label(RichText::new("Latest version").color(MUTED).size(12.5));
                        ui.label(RichText::new(status.latest_tag.clone().unwrap_or_else(|| if status.offline { "offline".into() } else { "-".into() })).color(TEXT).size(12.5));
                        ui.end_row();
                        ui.label(RichText::new("Loader on Linux").color(MUTED).size(12.5));
                        ui.label(RichText::new("CEF injection from this app (no Windows DLLs)").color(TEXT).size(12.5));
                        ui.end_row();
                        ui.label(RichText::new("CEF debug port").color(MUTED).size(12.5));
                        ui.label(RichText::new(format!("{} (follows steam-freebooter's cef-debug-port)", freebooter::cef_debug_port())).color(TEXT).size(12.5).monospace());
                        ui.end_row();
                        ui.label(RichText::new("Backend bridge").color(MUTED).size(12.5));
                        ui.label(RichText::new(format!("http://127.0.0.1:{}", config::BRIDGE_PORT)).color(TEXT).size(12.5).monospace());
                        ui.end_row();
                    });
                if self.plugin.error.is_some() {
                    ui.add_space(6.0);
                    error_banner(ui, self.plugin.error.as_deref().unwrap_or(""));
                } else if status.port_8080_busy {
                    ui.add_space(6.0);
                    error_banner(
                        ui,
                        &format!(
                            "Another program is already using the Steam CEF debugging port ({}), so the store button cannot connect. Close whatever is using that port, or launch Steam through steam-freebooter so it picks a free port.",
                            freebooter::cef_debug_port()
                        ),
                    );
                }
            });
            ui.add_space(10.0);
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Notable Features").strong().color(TEXT).size(15.0));
                for line in [
                    "Adds an \"Add via LuaTools\" button to Steam store pages",
                    "Works with native Linux Steam through CEF remote debugging",
                    "Uses the same local bridge API as the Windows plugin",
                    "This app must stay running for the store button to work",
                ] {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("-").color(ACCENT));
                        ui.label(RichText::new(line).color(TEXT).size(13.0));
                    });
                }
                ui.add_space(6.0);
                info_banner(
                    ui,
                    "On Linux, the plugin is injected into Steam's CEF store tabs by this app. No winmm.dll is installed. Restart Steam once after installing or updating the plugin.",
                );
            });
            ui.add_space(10.0);
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new("Steam integration status").strong().color(TEXT).size(14.0));
                ui.label(
                    RichText::new(if self.steam_found {
                        format!(
                            "Steam folder: {}. The plugin marker .cef-enable-remote-debugging is managed automatically.",
                            self.steam_path.clone().unwrap_or_default()
                        )
                    } else {
                        "Steam not found. Set its location in Settings.".into()
                    })
                    .color(MUTED)
                    .size(12.5),
                );
                if link_button(ui, "Open plugin folder").clicked() {
                    steam::reveal_in_file_manager(&PluginService::frontend_dir());
                }
            });
            ui.add_space(20.0);

            if install_clicked {
                self.start_plugin_install();
            }
            if uninstall_clicked {
                self.confirm = Some(ConfirmDialog {
                    title: "Remove LuaTools Plugin?".into(),
                    body: "This removes the downloaded plugin frontend and the CEF debugging marker. Restart Steam afterwards.".into(),
                    confirm_label: "Uninstall".into(),
                    action: ConfirmAction::UninstallPlugin,
                });
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Mode
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn view_mode(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("mode-scroll").show(ui, |ui| {
            page_header(
                ui,
                "Mode",
                "steam-freebooter is the native Linux unlocker and DRM backend. SLSsteam and Custom are also supported.",
            );
            info_banner(
                ui,
                "LuaTools writes standard .lua files and manifests for your native Linux loader. With steam-freebooter active, luas land in ~/.config/steam-freebooter/lua, games are mirrored into config.yaml Entries, and changes hot-reload live.",
            );
            ui.add_space(10.0);

            let selected = self.core.settings.selected_mode();
            let loader = self.mode.loader;
            let sf = self.mode.sf_status.clone();
            let entries = freebooter::read_entries();
            let config_path = freebooter::config_path();
            let log_path = freebooter::log_path();
            let data_dir = freebooter::data_dir();
            let lua_dir = freebooter::lua_dir();
            let cloud = freebooter::cloud_endpoint();

            let mut choose_mode: Option<String> = None;
            let mut install_sf = false;
            let mut uninstall_sf = false;
            let mut check_sf = false;
            let mut bool_change: Option<(&'static str, bool)> = None;
            let mut log_level_change: Option<u8> = None;
            let mut flag_change: Option<(i64, &'static str, bool)> = None;
            let mut switch_to_freebooter = false;

            // steam-freebooter
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("steam-freebooter")
                                    .size(17.0)
                                    .strong()
                                    .color(TEXT),
                            );
                            if selected.as_deref() == Some("SteamFreebooter") {
                                pill(ui, "ACTIVE", GREEN, Color32::from_rgb(20, 44, 32));
                            }
                            if sf.dev_layout {
                                pill(ui, "DEV BUILD DETECTED", ACCENT, ACCENT_DIM);
                            } else if sf.managed {
                                pill(ui, "BUNDLED RUNTIME", BLUE, Color32::from_rgb(24, 38, 68));
                            } else if sf.installed {
                                pill(ui, "DETECTED", BLUE, Color32::from_rgb(24, 38, 68));
                            } else {
                                pill(ui, "NOT INSTALLED", MUTED, Color32::from_rgb(30, 30, 46));
                            }
                            if sf.installed {
                                if sf.has_injector_64 {
                                    pill(ui, "64-BIT INJECTOR READY", GREEN, Color32::from_rgb(20, 44, 32));
                                } else {
                                    pill(ui, "64-BIT INJECTOR MISSING", RED, Color32::from_rgb(46, 22, 28));
                                }
                            }
                        });
                        ui.label(
                            RichText::new("Native Linux Rust backend: Lua hot-reload, manifest/key injection, SteamStub DRM removal, tickets, offline achievements cache, cloud RPC and EOS proxy. LuaTools syncs games, Hubcap key and settings into ~/.config/steam-freebooter/config.yaml.")
                                .color(MUTED)
                                .size(12.5),
                        );
                        let status_line = if self.mode.busy {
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
                                "Legacy public fallback installed {}{} · click Install bundled runtime to upgrade for SteamRT3",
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
                        ui.label(
                            RichText::new(status_line)
                                .color(if sf.update_available { YELLOW } else { TEXT })
                                .size(12.5),
                        );
                        if let Some(err) = &self.mode.error {
                            ui.add_space(4.0);
                            error_banner(ui, err);
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if selected.as_deref() != Some("SteamFreebooter") {
                            if ui
                                .add_enabled(
                                    sf.installed || loader == LoaderHint::SteamFreebooter,
                                    egui::Button::new(RichText::new("Switch to this").color(TEXT))
                                        .fill(Color32::from_rgb(26, 26, 43))
                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                        .corner_radius(8)
                                        .min_size(Vec2::new(120.0, 32.0)),
                                )
                                .clicked()
                            {
                                choose_mode = Some("SteamFreebooter".into());
                            }
                        }
                        if self.mode.busy {
                            ui.spinner();
                        } else {
                            if secondary_button(ui, "Check for updates").clicked() {
                                check_sf = true;
                            }
                            if sf.dev_layout {
                                let _ = secondary_button(ui, "Bundled install disabled (dev build)");
                            } else if sf.installed {
                                if danger_button(ui, "Uninstall").clicked() {
                                    uninstall_sf = true;
                                }
                                let label = if sf.update_available {
                                    "Update"
                                } else if sf.managed {
                                    "Reinstall"
                                } else if freebooter::public_layout_present() {
                                    "Install bundled runtime"
                                } else {
                                    "Reinstall"
                                };
                                if primary_button(ui, label).clicked() {
                                    install_sf = true;
                                }
                            } else if primary_button(ui, "Install").clicked() {
                                install_sf = true;
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                egui::Grid::new("sf-paths-grid")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        let path_row = |ui: &mut Ui, label: &str, path: &std::path::Path| {
                            ui.label(RichText::new(label).color(MUTED).size(11.5));
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(path.display().to_string())
                                        .color(TEXT)
                                        .size(11.5)
                                        .monospace(),
                                );
                                if link_button(ui, "Open").clicked() {
                                    steam::reveal_in_file_manager(path);
                                }
                            });
                            ui.end_row();
                        };
                        if let Some(launcher) = &sf.launcher {
                            path_row(ui, "Launcher", launcher);
                        } else {
                            path_row(ui, "Data dir", &data_dir);
                        }
                        if sf.has_injector_64 {
                            path_row(ui, "64-bit injector", &freebooter::lib64_injector_path());
                        }
                        if sf.has_injector_32 {
                            path_row(ui, "32-bit injector", &freebooter::lib32_injector_path());
                        }
                        path_row(ui, "Lua folder", &lua_dir);
                        path_row(ui, "Config", &config_path);
                        path_row(ui, "Log", &log_path);
                    });
            });
            ui.add_space(8.0);

            // steam-freebooter config (Entries + Settings)
            if sf.installed || config_path.exists() {
                card().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new("steam-freebooter config.yaml")
                            .size(15.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.label(
                        RichText::new("Changes are written atomically; steam-freebooter hot-reloads config.yaml within a second. Existing entries and flags are preserved.")
                            .color(MUTED)
                            .size(12.0),
                    );
                    ui.add_space(6.0);
                    let mut disable_family = sf.config.disable_family_share_lock;
                    let mut play_not_owned = sf.config.play_not_owned_games;
                    let mut extended = sf.config.extended_logging;
                    if ui
                        .checkbox(&mut disable_family, "Disable family share lock")
                        .changed()
                    {
                        bool_change = Some(("disable_family_share_lock", disable_family));
                    }
                    if ui
                        .checkbox(&mut play_not_owned, "Play not-owned games")
                        .changed()
                    {
                        bool_change = Some(("play_not_owned_games", play_not_owned));
                    }
                    if ui
                        .checkbox(&mut extended, "Extended logging")
                        .changed()
                    {
                        bool_change = Some(("extended_logging", extended));
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Log level").color(MUTED).size(12.0));
                        for level in 1u8..=4 {
                            let active = sf.config.log_level == level;
                            if ui
                                .selectable_label(active, level.to_string())
                                .clicked()
                            {
                                log_level_change = Some(level);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Hubcap key in config: {}",
                                if sf.config.has_hubcap_key {
                                    "synced"
                                } else {
                                    "not set"
                                }
                            ))
                            .color(if sf.config.has_hubcap_key { GREEN } else { DIM })
                            .size(11.5),
                        );
                        ui.label(RichText::new("·").color(DIM));
                        ui.label(
                            RichText::new(format!(
                                "Ryuu key: {}",
                                if sf.config.has_ryuu_key { "set" } else { "not set" }
                            ))
                            .color(DIM)
                            .size(11.5),
                        );
                    });
                    ui.label(
                        RichText::new(format!("Cloud RPC endpoint: {cloud}"))
                            .color(DIM)
                            .size(11.5),
                    );
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Entries ({} steam, {} non-steam)",
                            sf.config.steam_entries, sf.config.non_steam_entries
                        ))
                        .strong()
                        .color(TEXT)
                        .size(13.0),
                    );
                    if entries.is_empty() {
                        ui.label(
                            RichText::new("No entries yet. Adding a game writes its entry here automatically.")
                                .color(MUTED)
                                .size(12.0),
                        );
                    }
                    ScrollArea::vertical()
                        .id_salt("sf-entries-list")
                        .max_height(220.0)
                        .show(ui, |ui| {
                            for entry in &entries {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}",
                                            entry
                                                .name
                                                .clone()
                                                .unwrap_or_else(|| format!("App {}", entry.id)),
                                            entry.id
                                        ))
                                        .color(TEXT)
                                        .size(12.0),
                                    );
                                    if entry.is_steam {
                                        let mut sw = entry.spacewar_fix;
                                        if ui.checkbox(&mut sw, "spacewar_fix").changed() {
                                            flag_change = Some((entry.id, "spacewar_fix", sw));
                                        }
                                        let mut epic = entry.epic_fix;
                                        if ui.checkbox(&mut epic, "epic_fix").changed() {
                                            flag_change = Some((entry.id, "epic_fix", epic));
                                        }
                                        let mut offline = entry.force_offline;
                                        if ui.checkbox(&mut offline, "force_offline").changed() {
                                            flag_change =
                                                Some((entry.id, "force_offline", offline));
                                        }
                                    } else {
                                        pill(ui, "NON-STEAM", MUTED, Color32::from_rgb(30, 30, 46));
                                    }
                                });
                            }
                        });
                });
                ui.add_space(8.0);
            }

            // Capabilities card
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("What steam-freebooter handles for you")
                        .strong()
                        .color(TEXT)
                        .size(14.0),
                );
                for line in [
                    "DRM removal: SteamStub v3 unpacker (sf-steamstub) runs automatically on startup and launch; manual run available under Tools -> DRM / SteamStub.",
                    "Ownership / DLC / manifests: Lua files are scanned live and manifest pins + keys are injected into Steam's appinfo and depot requests.",
                    "Cloud saves: built-in cloud RPC interception instead of the Windows CloudRedirect/LuaCloud DLL; endpoint shown above when the backend is installed.",
                    "Tickets, offline achievements cache, EOS/Epic proxy and provider keys (Hubcap, Ryuu, Real-Debrid, TorBox) are read from config.yaml.",
                ] {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("-").color(ACCENT));
                        ui.label(RichText::new(line).color(MUTED).size(12.0));
                    });
                }
            });
            ui.add_space(8.0);

            // SLSsteam
            let sls_detected = loader == LoaderHint::SlsSteam;
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("SLSsteam")
                                    .size(17.0)
                                    .strong()
                                    .color(TEXT),
                            );
                            if selected.as_deref() == Some("SlsSteam") {
                                pill(ui, "ACTIVE", GREEN, Color32::from_rgb(20, 44, 32));
                            }
                            if sls_detected {
                                pill(ui, "DETECTED", BLUE, Color32::from_rgb(24, 38, 68));
                            } else {
                                pill(ui, "NOT FOUND", MUTED, Color32::from_rgb(30, 30, 46));
                            }
                        });
                        ui.label(
                            RichText::new("Native Linux Steam client hook detected automatically when installed in the Steam folder or ~/.local/share/SLSsteam. Lua files are installed to Steam/config/stplug-in.")
                                .color(MUTED)
                                .size(12.5),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                selected.as_deref() != Some("SlsSteam"),
                                egui::Button::new(RichText::new("Switch to this").color(TEXT))
                                    .fill(Color32::from_rgb(26, 26, 43))
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(8)
                                    .min_size(Vec2::new(120.0, 32.0)),
                            )
                            .clicked()
                        {
                            choose_mode = Some("SlsSteam".into());
                        }
                    });
                });
            });
            ui.add_space(8.0);

            // Custom
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Custom Unlocker")
                                    .size(17.0)
                                    .strong()
                                    .color(TEXT),
                            );
                            if selected.as_deref() == Some("Custom") {
                                pill(ui, "ACTIVE", GREEN, Color32::from_rgb(20, 44, 32));
                            }
                        });
                        ui.label(
                            RichText::new("Use your own unlocking solution, we will not mess with it. Lua files go to Steam/config/stplug-in and manifests to Steam/depotcache.")
                                .color(MUTED)
                                .size(12.5),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                selected.as_deref() != Some("Custom"),
                                egui::Button::new(RichText::new("Switch to this").color(TEXT))
                                    .fill(Color32::from_rgb(26, 26, 43))
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(8)
                                    .min_size(Vec2::new(120.0, 32.0)),
                            )
                            .clicked()
                        {
                            choose_mode = Some("Custom".into());
                        }
                    });
                });
            });
            ui.add_space(8.0);

            if let Some((key, value)) = bool_change {
                freebooter::set_setting_bool(key, value);
                self.refresh_mode_status();
            }
            if let Some(level) = log_level_change {
                freebooter::set_setting_int("log_level", level as i64);
                self.refresh_mode_status();
            }
            if let Some((app_id, key, enabled)) = flag_change {
                freebooter::set_entry_flag(app_id, key, enabled);
                self.refresh_mode_status();
            }
            if let Some(mode) = choose_mode {
                self.core.settings.set_selected_mode(Some(mode.clone()));
                self.mode.loader = steam::detect_loader_hint(
                    self.steam_path.as_deref().map(PathBuf::from).as_deref(),
                );
                if mode == "SteamFreebooter" {
                    switch_to_freebooter = true;
                }
                self.toast(
                    "Mode",
                    format!(
                        "{} selected · luas: {}",
                        mode_display_name(&mode),
                        self.core
                            .lua_dir()
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ),
                    false,
                );
                self.rearm_file_watcher();
                self.refresh_home();
                self.refresh_manage();
            }
            if switch_to_freebooter {
                self.sync_freebooter_entries();
            }
            if check_sf {
                self.refresh_mode_status();
            }
            if install_sf {
                self.start_steam_freebooter_install();
            }
            if uninstall_sf {
                let res = freebooter::uninstall_public();
                match res {
                    Ok(()) => {
                        self.toast(
                            "steam-freebooter",
                            "Public steam-freebooter files removed. User luas/config kept.",
                            false,
                        );
                        self.refresh_mode_status();
                    }
                    Err(e) => {
                        self.mode.error = Some(e.clone());
                        self.toast("steam-freebooter", e, true);
                    }
                }
            }
            ui.add_space(20.0);
        });
    }
}

// ---------------------------------------------------------------------------
// Fixes (Denuvo)
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn view_fixes(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("fixes-scroll").show(ui, |ui| {
            page_header(ui, "Fixes", "Game fixes and manifests from lua.tools");
            let mut select: Option<(i64, String)> = None;
            let applied = self.fixes.applied.clone();

            // My games that have fixes
            if let Some(listings) = self.fixes.listings.clone() {
                let installed_names: HashMap<i64, String> = self
                    .core
                    .valid_steam_root()
                    .map(|root| {
                        let dir = self
                            .core
                            .lua_dir()
                            .unwrap_or_else(|| steam::st_plug_in_dir(&root));
                        LuaInstaller::enumerate_installed(&dir)
                            .into_iter()
                            .filter_map(|(id, _)| {
                                let name = self
                                    .core
                                    .app_list
                                    .get_name(id)
                                    .or_else(|| self.core.app_info.get_cached(id).map(|i| i.name))
                                    .unwrap_or_else(|| format!("App {id}"));
                                Some((id, name))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let my_games: Vec<DenuvoGameListing> = listings
                    .games
                    .iter()
                    .filter(|g| {
                        g.appid
                            .parse::<i64>()
                            .map(|id| installed_names.contains_key(&id))
                            .unwrap_or(false)
                    })
                    .cloned()
                    .collect();
                ui.label(RichText::new("MY GAMES").size(11.0).strong().color(DIM));
                ui.add_space(4.0);
                if my_games.is_empty() {
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new("No luas added yet - add a game (or install one) to see it here.").color(MUTED));
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for g in &my_games {
                            let app_id = g.appid.parse::<i64>().unwrap_or(0);
                            let selected = self.fixes.selected_app == Some(app_id);
                            let resp = Frame::NONE
                                .fill(if selected { ACCENT_DIM } else { CARD })
                                .stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { BORDER }))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(&g.name).strong().color(TEXT).size(12.5));
                                    ui.label(RichText::new(format!("{} fixes · App {}", g.fix_count, g.appid)).color(MUTED).size(11.0));
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.clicked() {
                                select = Some((app_id, g.name.clone()));
                            }
                        }
                    });
                }
                ui.add_space(10.0);

                // All fixable games
                ui.horizontal(|ui| {
                    ui.label(RichText::new("ALL FIXES").size(11.0).strong().color(DIM));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.fixes.search)
                                .hint_text("Search fixes…")
                                .desired_width(200.0),
                        );
                    });
                });
                ui.add_space(4.0);
                let search = self.fixes.search.trim().to_lowercase();
                let filtered: Vec<DenuvoGameListing> = listings
                    .games
                    .iter()
                    .filter(|g| {
                        search.is_empty()
                            || g.name.to_lowercase().contains(&search)
                            || g.appid.contains(&search)
                    })
                    .cloned()
                    .collect();
                ScrollArea::vertical().id_salt("fixes-list").max_height(230.0).show(ui, |ui| {
                    ui.columns(3, |cols| {
                        for (i, g) in filtered.iter().enumerate() {
                            let col = &mut cols[i % 3];
                            let app_id = g.appid.parse::<i64>().unwrap_or(0);
                            let selected = self.fixes.selected_app == Some(app_id);
                            let resp = Frame::NONE
                                .fill(if selected { ACCENT_DIM } else { CARD })
                                .stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { BORDER }))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(col, |ui| {
                                    ui.label(RichText::new(&g.name).strong().color(TEXT).size(12.5));
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(format!("{}", g.appid)).color(MUTED).size(11.0));
                                        pill(ui, &format!("{} FIX{}", g.fix_count, if g.fix_count == 1 { "" } else { "ES" }), BLUE, Color32::from_rgb(24, 38, 68));
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.clicked() {
                                select = Some((app_id, g.name.clone()));
                            }
                            col.add_space(4.0);
                        }
                    });
                });
            } else if self.fixes.loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Loading fixes…").color(MUTED));
                });
            }
            if let Some(err) = &self.fixes.error {
                error_banner(ui, err);
            }
            ui.add_space(10.0);

            // Selected game fixes
            if let Some(app_id) = self.fixes.selected_app {
                let name = self.fixes.selected_name.clone().unwrap_or_else(|| format!("App {app_id}"));
                card().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&name).size(19.0).strong().color(TEXT));
                        ui.label(RichText::new(format!("App ID: {app_id}")).color(MUTED).size(12.5));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if secondary_button(ui, "Open store page").clicked() {
                                steam::open_url(&format!("https://store.steampowered.com/app/{app_id}/"));
                            }
                        });
                    });
                    let installed = self
                        .core
                        .valid_steam_root()
                        .and_then(|root| steam::get_install_dir(&root, app_id))
                        .is_some();
                    if !installed {
                        ui.label(RichText::new("Install the game in Steam first to apply file fixes. Manifests can still be installed.").color(YELLOW).size(12.0));
                    }
                    if self.fixes.fixes_loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Loading fixes…").color(MUTED));
                        });
                    }
                    if let Some(resp) = self.fixes.fixes.clone() {
                        if resp.fixes.is_empty() {
                            ui.label(RichText::new("No fixes available yet.").color(MUTED));
                        }
                        let mut start: Option<(DenuvoFix, String)> = None;
                        let mut revert: Option<(String, String)> = None;
                        for fix in &resp.fixes {
                            let applied_fix = applied
                                .iter()
                                .find(|a| a.app_id == app_id && a.fix_id == fix.id)
                                .cloned();
                            Frame::NONE
                                .fill(Color32::from_rgb(17, 17, 29))
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(&fix.title).strong().color(TEXT).size(14.0));
                                                if applied_fix.is_some() {
                                                    pill(ui, "APPLIED", GREEN, Color32::from_rgb(20, 44, 32));
                                                }
                                                for tag in &fix.tags {
                                                    pill(ui, &tag.name, BLUE, Color32::from_rgb(24, 38, 68));
                                                }
                                            });
                                            if let Some(desc) = &fix.description {
                                                if !desc.trim().is_empty() {
                                                    ui.label(RichText::new(desc.trim()).color(MUTED).size(12.0));
                                                }
                                            }
                                            if applied_fix.is_some() {
                                                ui.label(RichText::new("This fix is already applied. Revert it if you want to install another.").color(YELLOW).size(11.5));
                                            }
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if applied_fix.is_some() {
                                                if secondary_button(ui, "Revert").clicked() {
                                                    revert = Some((fix.id.clone(), fix.title.clone()));
                                                }
                                            } else {
                                                if fix.has_fix
                                                    && ui
                                                        .add_enabled(
                                                            !self.fixes.fixes_loading,
                                                            egui::Button::new(RichText::new("Fix").strong().color(Color32::from_rgb(12, 10, 20)))
                                                                .fill(ACCENT)
                                                                .stroke(Stroke::NONE)
                                                                .corner_radius(8),
                                                        )
                                                        .clicked()
                                                {
                                                    start = Some((fix.clone(), "fix".into()));
                                                }
                                                if fix.has_manifest
                                                    && secondary_button(ui, "Manifest").clicked()
                                                {
                                                    start = Some((fix.clone(), "manifest".into()));
                                                }
                                            }
                                        });
                                    });
                                });
                            ui.add_space(4.0);
                        }
                        if let Some((fix, slot)) = start {
                            self.start_fix_job(&fix, &slot);
                        }
                        if let Some((fix_id, title)) = revert {
                            self.confirm = Some(ConfirmDialog {
                                title: format!("Revert fix for {name}?"),
                                body: format!(
                                    "Revert '{title}'? Modified files will be restored from backup and files added by the fix will be deleted."
                                ),
                                confirm_label: "Revert".into(),
                                action: ConfirmAction::RevertFix {
                                    app_id,
                                    fix_id,
                                    game_name: name.clone(),
                                },
                            });
                        }
                    }
                });
            }
            ui.add_space(20.0);

            if let Some((id, name)) = select {
                self.select_fix_game(id, name);
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn view_tools(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("tools-scroll").show(ui, |ui| {
            page_header(
                ui,
                "Tools",
                "Manage depots, achievements, stats, launch options and playtime",
            );
            info_banner(
                ui,
                "Achievements, stats, launch options and playtime are written directly to Steam's local files. If Steam is running, LuaTools asks before closing and restarting it so changes are not overwritten.",
            );
            ui.add_space(8.0);

            let games = self.tools.games.clone();
            let selected = self.tools.selected;
            let mut choose: Option<i64> = None;
            let mut goto_manage = false;
            let mut select_tab: Option<ToolsTab> = None;
            let mut restore_all_clicked = false;

            // --- left list ---
            let avail_h = ui.available_height();
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(280.0, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ScrollArea::vertical().id_salt("tools-list").show(ui, |ui| {
                            if games.is_empty() {
                                ui.label(RichText::new("No luas installed yet.").color(MUTED).size(12.0));
                            }
                            for g in &games {
                                let is_sel = selected == Some(g.app_id);
                                let resp = Frame::NONE
                                    .fill(if is_sel { ACCENT_DIM } else { CARD })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if is_sel { ACCENT } else { BORDER },
                                    ))
                                    .corner_radius(10)
                                    .inner_margin(Margin::symmetric(12, 9))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(&g.name).strong().color(TEXT).size(13.5));
                                        ui.label(RichText::new(format!("App {}", g.app_id)).color(MUTED).size(11.5));
                                    })
                                    .response
                                    .interact(egui::Sense::click());
                                if resp.clicked() {
                                    choose = Some(g.app_id);
                                }
                                ui.add_space(4.0);
                            }
                        });
                    },
                );
                ui.add_space(8.0);

                // --- right panel ---
                ui.vertical(|ui| {
                    if let Some(app_id) = selected {
                        let name = games
                            .iter()
                            .find(|g| g.app_id == app_id)
                            .map(|g| g.name.clone())
                            .unwrap_or_else(|| format!("App {app_id}"));
                        let launch_mods = appinfo::LaunchModStore::load();
                        card().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&name).size(20.0).strong().color(TEXT));
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(format!("App ID: {app_id}")).color(MUTED).size(12.5));
                                        if let Some(acct) = self.tools.account_id {
                                            ui.label(RichText::new(format!("· Steam account: {acct}")).color(DIM).size(11.5));
                                        }
                                    });
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if !launch_mods.is_empty() {
                                        if secondary_button(
                                            ui,
                                            &format!("Restore all launch options ({})", launch_mods.all().len()),
                                        )
                                        .clicked()
                                        {
                                            restore_all_clicked = true;
                                        }
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                for (tab, label) in [
                                    (ToolsTab::Playtime, "Playtime"),
                                    (ToolsTab::Achievements, "Achievements"),
                                    (ToolsTab::Stats, "Stats"),
                                    (ToolsTab::Launch, "Launch options"),
                                    (ToolsTab::Drm, "DRM / SteamStub"),
                                ] {
                                    let active = self.tools.tab == tab;
                                    let btn = egui::Button::new(
                                        RichText::new(label)
                                            .color(if active { Color32::WHITE } else { MUTED })
                                            .strong(),
                                    )
                                    .fill(if active { ACCENT_DIM } else { Color32::TRANSPARENT })
                                    .stroke(if active {
                                        Stroke::new(1.0_f32, Color32::from_rgb(92, 74, 152))
                                    } else {
                                        Stroke::NONE
                                    })
                                    .corner_radius(8);
                                    if ui.add(btn).clicked() {
                                        select_tab = Some(tab);
                                    }
                                }
                            });
                        });
                        ui.add_space(8.0);

                        if let Some(err) = &self.tools.error {
                            error_banner(ui, err);
                            ui.add_space(4.0);
                        }
                        if let Some(status) = &self.tools.status {
                            success_banner(ui, status);
                            ui.add_space(4.0);
                        }

                        match self.tools.tab {
                            ToolsTab::Playtime => {
                                card().show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(RichText::new("Playtime").strong().color(TEXT).size(15.0));
                                    match self.tools.playtime {
                                        Some(mins) => {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Currently {} minutes ({:.1} hours)",
                                                    mins,
                                                    mins as f32 / 60.0
                                                ))
                                                .color(GREEN)
                                                .size(13.0),
                                            );
                                        }
                                        None => {
                                            ui.label(
                                                RichText::new("Steam has no playtime recorded for this game yet.")
                                                    .color(MUTED)
                                                    .size(12.5),
                                            );
                                        }
                                    }
                                    ui.add_space(6.0);
                                    ui.label(RichText::new("Hours played").color(MUTED).size(12.0));
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.tools.edit_hours)
                                                .hint_text("0.00")
                                                .desired_width(140.0),
                                        );
                                        if primary_button(ui, "Save playtime").clicked() {
                                            self.save_playtime_hours();
                                        }
                                        if link_button(ui, "Open localconfig folder").clicked() {
                                            if let Some(root) = self.core.valid_steam_root() {
                                                if let Some(path) = playtime::localconfig_path(&root) {
                                                    if let Some(parent) = path.parent() {
                                                        steam::reveal_in_file_manager(parent);
                                                    }
                                                }
                                            }
                                        }
                                    });
                                    if steam::is_steam_running() {
                                        ui.label(
                                            RichText::new("Requires a Steam restart (Steam only reads playtime when it starts). Saving will offer to restart Steam.")
                                                .color(YELLOW)
                                                .size(11.5),
                                        );
                                    }
                                });
                            }
                            ToolsTab::Achievements => {
                                card().show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    if self.tools.stats_loading {
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(RichText::new("Loading achievement schema…").color(MUTED));
                                        });
                                    } else if let Some(snapshot) = self.tools.snapshot.clone() {
                                        if !snapshot.has_schema {
                                            ui.label(
                                                RichText::new("Steam hasn't downloaded this game's achievement list yet. Launch the game once in Steam and come back — LuaTools reads Steam's cached schema file.")
                                                    .color(MUTED)
                                                    .size(13.0),
                                            );
                                        } else if snapshot.achievements.is_empty() {
                                            ui.label(RichText::new("This game has no achievements.").color(MUTED));
                                        } else {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Achievements ({})",
                                                        snapshot.achievements.len()
                                                    ))
                                                    .strong()
                                                    .color(TEXT)
                                                    .size(15.0),
                                                );
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut self.tools.achievement_search)
                                                        .hint_text("Search achievements")
                                                        .desired_width(200.0),
                                                );
                                                let search = self.tools.achievement_search.trim().to_lowercase();
                                                if secondary_button(ui, "Unlock all").clicked() {
                                                    for a in &snapshot.achievements {
                                                        if a.protected {
                                                            continue;
                                                        }
                                                        if !search.is_empty()
                                                            && !a.name.to_lowercase().contains(&search)
                                                            && !a.description.to_lowercase().contains(&search)
                                                            && !a.api_name.to_lowercase().contains(&search)
                                                        {
                                                            continue;
                                                        }
                                                        if a.unlocked {
                                                            self.tools.achievement_edits.remove(&a.api_name);
                                                        } else {
                                                            self.tools.achievement_edits.insert(a.api_name.clone(), true);
                                                        }
                                                    }
                                                }
                                                if secondary_button(ui, "Lock all").clicked() {
                                                    for a in &snapshot.achievements {
                                                        if a.protected {
                                                            continue;
                                                        }
                                                        if !search.is_empty()
                                                            && !a.name.to_lowercase().contains(&search)
                                                            && !a.description.to_lowercase().contains(&search)
                                                            && !a.api_name.to_lowercase().contains(&search)
                                                        {
                                                            continue;
                                                        }
                                                        if !a.unlocked {
                                                            self.tools.achievement_edits.remove(&a.api_name);
                                                        } else {
                                                            self.tools.achievement_edits.insert(a.api_name.clone(), false);
                                                        }
                                                    }
                                                }
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    let edit = self.build_stats_edit();
                                                    let has_changes = edit.as_ref().map(|e| !e.is_empty()).unwrap_or(false)
                                                        || !self.tools.achievement_edits.is_empty();
                                                    if primary_button(ui, "Save changes").clicked() && has_changes {
                                                        if let Ok(edits) = edit {
                                                            if steam::is_steam_running() {
                                                                self.confirm = Some(ConfirmDialog {
                                                                    title: "Save achievements and stats?".into(),
                                                                    body: "Steam is running. LuaTools will close Steam, write the changes to its files, and restart Steam.".into(),
                                                                    confirm_label: "Close Steam & continue".into(),
                                                                    action: ConfirmAction::SaveStats { app_id, edit: edits },
                                                                });
                                                            } else {
                                                                self.save_stats_with_edit(app_id, edits);
                                                            }
                                                        } else if let Err(e) = edit {
                                                            self.tools.error = Some(format!("Couldn't save: {e}"));
                                                        }
                                                    }
                                                    if secondary_button(ui, "Revert").clicked() {
                                                        self.reload_tool_snapshot(app_id);
                                                    }
                                                });
                                            });
                                            let search = self.tools.achievement_search.trim().to_lowercase();
                                            let mut visible_count = 0usize;
                                            ScrollArea::vertical()
                                                .id_salt("tools-achievements")
                                                .max_height(360.0)
                                                .show(ui, |ui| {
                                                    for a in &snapshot.achievements {
                                                        if !search.is_empty()
                                                            && !a.name.to_lowercase().contains(&search)
                                                            && !a.description.to_lowercase().contains(&search)
                                                            && !a.api_name.to_lowercase().contains(&search)
                                                        {
                                                            continue;
                                                        }
                                                        visible_count += 1;
                                                        let effective = self
                                                            .tools
                                                            .achievement_edits
                                                            .get(&a.api_name)
                                                            .copied()
                                                            .unwrap_or(a.unlocked);
                                                        Frame::NONE
                                                            .fill(Color32::from_rgb(17, 17, 29))
                                                            .stroke(Stroke::new(1.0_f32, BORDER))
                                                            .corner_radius(8)
                                                            .inner_margin(Margin::symmetric(10, 8))
                                                            .show(ui, |ui| {
                                                                ui.horizontal(|ui| {
                                                                    let mut val = effective;
                                                                    if ui
                                                                        .add_enabled(!a.protected, egui::Checkbox::without_text(&mut val))
                                                                        .changed()
                                                                    {
                                                                        if val == a.unlocked {
                                                                            self.tools.achievement_edits.remove(&a.api_name);
                                                                        } else {
                                                                            self.tools.achievement_edits.insert(a.api_name.clone(), val);
                                                                        }
                                                                    }
                                                                    ui.vertical(|ui| {
                                                                        ui.horizontal(|ui| {
                                                                            ui.label(
                                                                                RichText::new(&a.name)
                                                                                    .strong()
                                                                                    .color(if effective { GREEN } else { TEXT })
                                                                                    .size(13.0),
                                                                            );
                                                                            if a.hidden {
                                                                                pill(ui, "HIDDEN", MUTED, Color32::from_rgb(30, 30, 46));
                                                                            }
                                                                            if a.protected {
                                                                                pill(ui, "PROTECTED", YELLOW, Color32::from_rgb(48, 40, 18));
                                                                            }
                                                                            if let Some(group_id) = a.group_id {
                                                                                if let Some(grp) = snapshot.groups.iter().find(|g| g.id == group_id) {
                                                                                    if !grp.name.is_empty() {
                                                                                        pill(ui, &grp.name, BLUE, Color32::from_rgb(24, 38, 68));
                                                                                    }
                                                                                }
                                                                            }
                                                                        });
                                                                        if !(a.hidden && !effective) || !a.description.is_empty() {
                                                                            let desc = if a.hidden && !effective {
                                                                                "Hidden achievement".to_string()
                                                                            } else {
                                                                                a.description.clone()
                                                                            };
                                                                            if !desc.is_empty() {
                                                                                ui.label(RichText::new(desc).color(MUTED).size(11.5));
                                                                            }
                                                                        }
                                                                        if let Some(p) = &a.progress {
                                                                            let span = (p.max_val - p.min_val).max(1.0);
                                                                            let frac = ((p.value - p.min_val) / span).clamp(0.0, 1.0) as f32;
                                                                            ui.add(
                                                                                egui::ProgressBar::new(frac)
                                                                                    .text(format!("{:.0} / {:.0}", p.value, p.max_val))
                                                                                    .desired_width(220.0),
                                                                            );
                                                                        }
                                                                        if let Some(ts) = a.unlocked_at {
                                                                            if let Some(dt) = chrono::DateTime::from_timestamp(ts, 0) {
                                                                                ui.label(
                                                                                    RichText::new(format!(
                                                                                        "Unlocked {}",
                                                                                        dt.format("%Y-%m-%d %H:%M")
                                                                                    ))
                                                                                    .color(DIM)
                                                                                    .size(10.5),
                                                                                );
                                                                            }
                                                                        }
                                                                    });
                                                                });
                                                            });
                                                    }
                                                });
                                            if visible_count == 0 {
                                                ui.label(RichText::new("No achievements match your search.").color(MUTED).size(12.0));
                                            }
                                        }
                                    } else {
                                        ui.label(RichText::new("Select a game on the left.").color(MUTED));
                                    }
                                });
                            }
                            ToolsTab::Stats => {
                                card().show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    if self.tools.stats_loading {
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(RichText::new("Loading stats…").color(MUTED));
                                        });
                                    } else if let Some(snapshot) = self.tools.snapshot.clone() {
                                        if !snapshot.has_schema {
                                            ui.label(
                                                RichText::new("Steam hasn't downloaded this game's stats schema yet. Launch the game once in Steam and come back.")
                                                    .color(MUTED)
                                                    .size(13.0),
                                            );
                                        } else if snapshot.stats.is_empty() {
                                            ui.label(RichText::new("This game has no stats to edit.").color(MUTED));
                                        } else {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("Stats ({})", snapshot.stats.len()))
                                                        .strong()
                                                        .color(TEXT)
                                                        .size(15.0),
                                                );
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    let edit = self.build_stats_edit();
                                                    let has_changes = edit.as_ref().map(|e| !e.is_empty()).unwrap_or(false)
                                                        || !self.tools.achievement_edits.is_empty();
                                                    if primary_button(ui, "Save changes").clicked() && has_changes {
                                                        match edit {
                                                            Ok(edits) => {
                                                                if steam::is_steam_running() {
                                                                    self.confirm = Some(ConfirmDialog {
                                                                        title: "Save achievements and stats?".into(),
                                                                        body: "Steam is running. LuaTools will close Steam, write the changes to its files, and restart Steam.".into(),
                                                                        confirm_label: "Close Steam & continue".into(),
                                                                        action: ConfirmAction::SaveStats { app_id, edit: edits },
                                                                    });
                                                                } else {
                                                                    self.save_stats_with_edit(app_id, edits);
                                                                }
                                                            }
                                                            Err(e) => {
                                                                self.tools.error = Some(format!("Couldn't save: {e}"));
                                                            }
                                                        }
                                                    }
                                                    if secondary_button(ui, "Revert").clicked() {
                                                        self.reload_tool_snapshot(app_id);
                                                    }
                                                });
                                            });
                                            ScrollArea::vertical()
                                                .id_salt("tools-stats")
                                                .max_height(360.0)
                                                .show(ui, |ui| {
                                                    egui::Grid::new("tools-stats-grid")
                                                        .num_columns(3)
                                                        .spacing([14.0, 6.0])
                                                        .striped(true)
                                                        .show(ui, |ui| {
                                                            ui.label(RichText::new("STAT").strong().color(MUTED).size(11.5));
                                                            ui.label(RichText::new("API NAME").strong().color(MUTED).size(11.5));
                                                            ui.label(RichText::new("VALUE").strong().color(MUTED).size(11.5));
                                                            ui.end_row();
                                                            for stat in &snapshot.stats {
                                                                ui.label(RichText::new(&stat.display_name).color(TEXT).size(12.5));
                                                                ui.label(RichText::new(&stat.api_name).color(DIM).size(11.5).monospace());
                                                                if stat.protected {
                                                                    ui.label(
                                                                        RichText::new("Only the game itself can change this.")
                                                                            .color(DIM)
                                                                            .size(11.5),
                                                                    );
                                                                } else {
                                                                    let input = self
                                                                        .tools
                                                                        .stat_inputs
                                                                        .entry(stat.stat_id)
                                                                        .or_insert_with(|| {
                                                                            if stat.is_float {
                                                                                format!("{}", stat.value)
                                                                            } else {
                                                                                format!("{}", stat.value.round() as i64)
                                                                            }
                                                                        });
                                                                    ui.add(
                                                                        egui::TextEdit::singleline(input)
                                                                            .desired_width(120.0),
                                                                    );
                                                                }
                                                                ui.end_row();
                                                            }
                                                        });
                                                });
                                        }
                                    } else {
                                        ui.label(RichText::new("Select a game on the left.").color(MUTED));
                                    }
                                });
                            }
                            ToolsTab::Launch => {
                                card().show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    if self.tools.launch_loading {
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(RichText::new("Reading Steam's app cache…").color(MUTED));
                                        });
                                    } else if let Some(state) = self.tools.launch_state.clone() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("Launch options")
                                                    .strong()
                                                    .color(TEXT)
                                                    .size(15.0),
                                            );
                                            if state.is_modded {
                                                pill(ui, "MODIFIED", YELLOW, Color32::from_rgb(48, 40, 18));
                                            }
                                            if let Some(dir) = &state.install_dir {
                                                ui.label(
                                                    RichText::new(format!("Install path: {dir}"))
                                                        .color(DIM)
                                                        .size(11.5),
                                                );
                                            }
                                        });
                                        ui.label(
                                            RichText::new("Steam only reads launch options when it starts. Apply will offer to restart Steam if it is running.")
                                                .color(DIM)
                                                .size(11.5),
                                        );
                                        ui.add_space(4.0);
                                        let mut add_clicked = false;
                                        let mut save_clicked = false;
                                        let mut restore_clicked = false;
                                        let mut move_up: Option<usize> = None;
                                        let mut move_down: Option<usize> = None;
                                        let mut delete_idx: Option<usize> = None;
                                        ui.horizontal(|ui| {
                                            if secondary_button(ui, "Add option").clicked() {
                                                add_clicked = true;
                                            }
                                            if primary_button(ui, "Save & apply").clicked() {
                                                save_clicked = true;
                                            }
                                            if state.is_modded
                                                && secondary_button(ui, "Restore original").clicked()
                                            {
                                                restore_clicked = true;
                                            }
                                        });
                                        ui.add_space(4.0);
                                        if self.tools.launch_edit.is_empty() {
                                            ui.label(
                                                RichText::new("No launch options for this game.")
                                                    .color(MUTED)
                                                    .size(12.0),
                                            );
                                        }
                                        ScrollArea::vertical()
                                            .id_salt("tools-launch")
                                            .max_height(380.0)
                                            .show(ui, |ui| {
                                                let count = self.tools.launch_edit.len();
                                                for i in 0..count {
                                                    let opt = &mut self.tools.launch_edit[i];
                                                    Frame::NONE
                                                        .fill(Color32::from_rgb(17, 17, 29))
                                                        .stroke(Stroke::new(1.0_f32, BORDER))
                                                        .corner_radius(10)
                                                        .inner_margin(Margin::symmetric(12, 10))
                                                        .show(ui, |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "Option {}",
                                                                        opt.index
                                                                    ))
                                                                    .strong()
                                                                    .color(ACCENT)
                                                                    .size(12.5),
                                                                );
                                                                ui.with_layout(
                                                                    Layout::right_to_left(Align::Center),
                                                                    |ui| {
                                                                        if ui
                                                                            .add_enabled(
                                                                                count > 1,
                                                                                egui::Button::new("Delete"),
                                                                            )
                                                                            .clicked()
                                                                        {
                                                                            delete_idx = Some(i);
                                                                        }
                                                                        if ui
                                                                            .add_enabled(
                                                                                i + 1 < count,
                                                                                egui::Button::new("Down"),
                                                                            )
                                                                            .clicked()
                                                                        {
                                                                            move_down = Some(i);
                                                                        }
                                                                        if ui
                                                                            .add_enabled(
                                                                                i > 0,
                                                                                egui::Button::new("Up"),
                                                                            )
                                                                            .clicked()
                                                                        {
                                                                            move_up = Some(i);
                                                                        }
                                                                    },
                                                                );
                                                            });
                                                            egui::Grid::new(format!("launch-opt-{i}"))
                                                                .num_columns(2)
                                                                .spacing([10.0, 4.0])
                                                                .show(ui, |ui| {
                                                                    let field = |ui: &mut Ui, label: &str, value: &mut String, hint: &str| {
                                                                        ui.label(RichText::new(label).color(MUTED).size(12.0));
                                                                        ui.add(
                                                                            egui::TextEdit::singleline(value)
                                                                                .hint_text(hint)
                                                                                .desired_width(380.0),
                                                                        );
                                                                        ui.end_row();
                                                                    };
                                                                    field(ui, "Executable", &mut opt.executable, "game.exe");
                                                                    field(ui, "Arguments", &mut opt.arguments, "-windowed");
                                                                    field(ui, "Working directory", &mut opt.working_dir, "(game folder)");
                                                                    field(ui, "Label", &mut opt.description, "Shown in Steam's play menu");
                                                                    field(ui, "Type", &mut opt.kind, "default / option1");
                                                                    field(ui, "OS", &mut opt.os_list, "windows, macos, linux");
                                                                    field(ui, "Arch", &mut opt.os_arch, "32 / 64");
                                                                    field(ui, "Only on branch", &mut opt.beta_key, "beta");
                                                                    field(ui, "Only if DLC owned", &mut opt.owns_dlc, "App ID");
                                                                });
                                                        });
                                                    ui.add_space(4.0);
                                                }
                                            });
                                        if add_clicked {
                                            let index = appinfo::LaunchOption::next_index(&self.tools.launch_edit);
                                            self.tools.launch_edit.push(appinfo::LaunchOption {
                                                index: index.clone(),
                                                kind: if self.tools.launch_edit.is_empty() {
                                                    "default".into()
                                                } else {
                                                    "option1".into()
                                                },
                                                ..Default::default()
                                            });
                                        }
                                        if let Some(i) = move_up {
                                            if i > 0 {
                                                self.tools.launch_edit.swap(i, i - 1);
                                            }
                                        }
                                        if let Some(i) = move_down {
                                            if i + 1 < self.tools.launch_edit.len() {
                                                self.tools.launch_edit.swap(i, i + 1);
                                            }
                                        }
                                        if let Some(i) = delete_idx {
                                            if i < self.tools.launch_edit.len() {
                                                self.tools.launch_edit.remove(i);
                                            }
                                        }
                                        if save_clicked {
                                            if self
                                                .tools
                                                .launch_edit
                                                .iter()
                                                .any(|o| o.executable.trim().is_empty())
                                            {
                                                self.tools.error = Some(
                                                    "Every launch option needs an executable.".into(),
                                                );
                                            } else {
                                                appinfo::LaunchOption::renumber(
                                                    &mut self.tools.launch_edit,
                                                );
                                                let mut store = appinfo::LaunchModStore::load();
                                                store.save(
                                                    state.app_id,
                                                    state.change_number,
                                                    &state.current,
                                                    &self.tools.launch_edit,
                                                );
                                                let mut edits = HashMap::new();
                                                edits.insert(state.app_id, self.tools.launch_edit.clone());
                                                let res = appinfo::apply(&self.core, &edits, true);
                                                if res.ok {
                                                    self.tools.error = None;
                                                    let msg = if res.steam_was_running {
                                                        "Launch options applied. Steam was restarted."
                                                    } else {
                                                        "Launch options applied."
                                                    };
                                                    self.tools.status = Some(msg.into());
                                                    self.toast("Launch options", msg, false);
                                                    self.reload_tool_launch(app_id);
                                                } else {
                                                    let msg = format!(
                                                        "Couldn't apply the launch options. {}",
                                                        res.error.unwrap_or_default()
                                                    );
                                                    self.tools.error = Some(msg.clone());
                                                    self.toast("Launch options", msg, true);
                                                }
                                            }
                                        }
                                        if restore_clicked {
                                            let store = appinfo::LaunchModStore::load();
                                            if let Some(original) = store
                                                .get(state.app_id)
                                                .map(|m| m.original.clone())
                                            {
                                                self.confirm = Some(ConfirmDialog {
                                                    title: "Restore original launch options?".into(),
                                                    body: "This puts back the launch options as Steam had them and forgets your changes. Steam will be closed and reopened if it is running. Continue?".into(),
                                                    confirm_label: "Restore original".into(),
                                                    action: ConfirmAction::RestoreLaunch {
                                                        app_id,
                                                        original,
                                                    },
                                                });
                                            }
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new("Steam has no cached info for this game yet. Launch Steam once, then try again.")
                                                .color(MUTED)
                                                .size(13.0),
                                        );
                                        if secondary_button(ui, "Refresh").clicked() {
                                            self.reload_tool_launch(app_id);
                                        }
                                    }
                                });
                            }
                            ToolsTab::Drm => {
                                card().show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        RichText::new("SteamStub DRM removal")
                                            .strong()
                                            .color(TEXT)
                                            .size(15.0),
                                    );
                                    ui.label(
                                        RichText::new("steam-freebooter strips SteamStub v3 wrappers from SteamStore-protected .exe files automatically at startup and before launch. LuaTools embeds the same Rust unpacker (sf-steamstub) so you can run it right now; the first pass keeps a .steamstub-backup copy next to each modified executable.")
                                            .color(MUTED)
                                            .size(12.5),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Backend: {}",
                                            if freebooter::installed() {
                                                "steam-freebooter detected (automatic on launch + manual below)"
                                            } else {
                                                "manual only (steam-freebooter not installed)"
                                            }
                                        ))
                                        .color(if freebooter::installed() { GREEN } else { YELLOW })
                                        .size(12.0),
                                    );
                                    match self
                                        .core
                                        .valid_steam_root()
                                        .and_then(|root| steam::get_install_dir(&root, app_id))
                                    {
                                        Some(dir) => {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Install folder: {}",
                                                    dir.display()
                                                ))
                                                .color(DIM)
                                                .size(11.5),
                                            );
                                            let backups =
                                                freebooter::count_steamstub_backups(&dir);
                                            if backups > 0 {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{backups} .steamstub-backup file(s) from earlier passes"
                                                    ))
                                                    .color(DIM)
                                                    .size(11.5),
                                                );
                                            }
                                            ui.add_space(6.0);
                                            if primary_button(ui, "Remove SteamStub DRM now").clicked() {
                                                self.confirm = Some(ConfirmDialog {
                                                    title: "Remove SteamStub DRM?".into(),
                                                    body: "LuaTools will scan every .exe under the game folder and unwrap SteamStub v3 protected binaries. Originals are backed up as *.steamstub-backup. Close the game before continuing.".into(),
                                                    confirm_label: "Remove DRM".into(),
                                                    action: ConfirmAction::RemoveSteamStub {
                                                        app_id,
                                                        game_name: name.clone(),
                                                    },
                                                });
                                            }
                                        }
                                        None => {
                                            ui.label(
                                                RichText::new("Game folder not found. Install the game through Steam first.")
                                                    .color(YELLOW)
                                                    .size(12.0),
                                            );
                                        }
                                    }
                                });
                            }
                        }
                    } else {
                        card().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new("Pick a game on the left to manage its depots, achievements, stats, launch options and playtime.")
                                    .color(MUTED),
                            );
                            if primary_button(ui, "Go to Manage").clicked() {
                                goto_manage = true;
                            }
                        });
                    }
                });
            });
            ui.add_space(16.0);

            if let Some(tab) = select_tab {
                self.tools.tab = tab;
            }
            if let Some(id) = choose {
                self.select_tool_game(id);
            }
            if restore_all_clicked {
                self.confirm = Some(ConfirmDialog {
                    title: "Restore all launch options?".into(),
                    body: "This puts back Steam's original launch options for all games and forgets every change you made. Steam will be closed and reopened if it is running. Continue?".into(),
                    confirm_label: "Restore all".into(),
                    action: ConfirmAction::RestoreAllLaunch,
                });
            }
            if goto_manage {
                self.set_page(Page::Manage);
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Depots / Builds
// ---------------------------------------------------------------------------

impl LuaToolsApp {
    fn fetch_selected_depot_manifests(&mut self) {
        if self.builds.selected.is_none() {
            return;
        }
        if self.core.auth.is_guest() {
            self.sign_in_open = true;
            self.sign_in_error = Some("Sign in to download depot manifests.".into());
            return;
        }
        let Some(info) = self.builds.depot_info.clone() else {
            return;
        };
        let selected: Vec<(i64, String)> = info
            .depots
            .iter()
            .filter(|d| self.builds.selected_depots.contains(&d.id))
            .filter_map(|d| d.public_manifest_id.clone().map(|gid| (d.id, gid)))
            .collect();
        if selected.is_empty() {
            self.builds.error = Some("Select at least one depot with a public manifest.".into());
            return;
        }
        self.builds.fetching_manifests = true;
        self.builds.error = None;
        self.builds.manifest_status = Some(format!("Downloading {} manifest(s)…", selected.len()));
        let core = self.core.clone();
        self.spawn(async move {
            let mut ok = 0usize;
            let mut failed = Vec::new();
            let installer = LuaInstaller::new(
                core.valid_steam_root(),
                core.lua_dir(),
                core.settings.auto_update_apps(),
                core.vault(),
                core.cache.clone(),
            );
            for (depot_id, manifest_id) in selected {
                match core
                    .api
                    .download_depot_manifest(depot_id, &manifest_id, None)
                    .await
                {
                    Ok(file) => {
                        let mut path = file.file_path.clone();
                        if crate::http_util::is_zip(&path) {
                            let tmp_dir = std::env::temp_dir().join(format!(
                                "luatools-mf-{}-{}",
                                std::process::id(),
                                rand::random::<u64>()
                            ));
                            let _ = std::fs::create_dir_all(&tmp_dir);
                            let dest = tmp_dir.join(format!("{depot_id}_{manifest_id}.manifest"));
                            if cua_extract_first_zip_entry(&path, &dest) {
                                crate::http_util::delete_staged(&path);
                                path = dest;
                            }
                        }
                        if crate::http_util::is_steam_manifest(&path)
                            && installer.install_manifest_file(&path).error.is_none()
                        {
                            ok += 1;
                        } else {
                            failed.push(depot_id);
                        }
                        crate::http_util::delete_staged(&path);
                    }
                    Err(_) => failed.push(depot_id),
                }
            }
            Box::new(move |app: &mut LuaToolsApp| {
                app.builds.fetching_manifests = false;
                app.builds.manifest_status = Some(format!(
                    "{ok} manifest(s) installed{}{}",
                    if failed.is_empty() {
                        ""
                    } else {
                        " · failed: "
                    },
                    failed
                        .iter()
                        .map(|id| id.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                if let Some(info) = &app.builds.depot_info {
                    // Keep list visible.
                    let _ = info;
                }
                app.toast(
                    "Depot manifests",
                    format!("{ok} manifest(s) installed into Steam/depotcache."),
                    !failed.is_empty(),
                );
            })
        });
    }

    fn view_builds(&mut self, ui: &mut Ui) {
        page_header(
            ui,
            "Depots",
            "Inspect depots, lock manifest versions, edit lua files and switch saved presets",
        );
        let search = self.builds.search.trim().to_lowercase();
        let games: Vec<LuaTile> = self
            .builds
            .games
            .iter()
            .filter(|g| {
                search.is_empty()
                    || g.name.to_lowercase().contains(&search)
                    || g.app_id.to_string().contains(&search)
            })
            .cloned()
            .collect();
        let selected_id = self.builds.selected;
        let avail_h = ui.available_height();
        let mut choose: Option<i64> = None;
        let mut apply_hash: Option<String> = None;
        let mut save_live = false;
        let mut save_preset = false;
        let mut rename_hash: Option<String> = None;
        let mut delete_hash: Option<String> = None;
        let mut toggle_manifest_id: Option<i64> = None;
        let mut toggle_addappid_id: Option<i64> = None;
        let mut fetch_manifests = false;
        let mut download_depots_clicked = false;

        ui.horizontal_top(|ui| {
            // Left games
            ui.allocate_ui_with_layout(
                Vec2::new(270.0, avail_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.builds.search)
                            .hint_text("Search installed games...")
                            .desired_width(ui.available_width())
                            .margin(Margin::symmetric(8, 6)),
                    );
                    ui.add_space(4.0);
                    ScrollArea::vertical().id_salt("builds-games").show(ui, |ui| {
                        if games.is_empty() {
                            ui.label(RichText::new("No luas installed yet.").color(MUTED).size(12.0));
                        }
                        for g in &games {
                            let is_sel = selected_id == Some(g.app_id);
                            let resp = Frame::NONE
                                .fill(if is_sel { ACCENT_DIM } else { CARD })
                                .stroke(Stroke::new(1.0_f32, if is_sel { ACCENT } else { BORDER }))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(&g.name).strong().color(TEXT).size(13.0));
                                    ui.label(RichText::new(format!("App {}", g.app_id)).color(MUTED).size(11.0));
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.clicked() {
                                choose = Some(g.app_id);
                            }
                            ui.add_space(4.0);
                        }
                    });
                },
            );
            ui.add_space(8.0);

            // Right detail
            ui.vertical(|ui| {
                if let Some(app_id) = selected_id {
                    let game_name = self
                        .builds
                        .games
                        .iter()
                        .find(|g| g.app_id == app_id)
                        .map(|g| g.name.clone())
                        .unwrap_or_else(|| format!("App {app_id}"));
                    let counts = self.builds.contents.as_ref().map(|c| {
                        (
                            c.depot_count(),
                            c.dlc_count(),
                            c.active_pins.len(),
                            c.commented_pins.len(),
                        )
                    });
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&game_name).size(21.0).strong().color(TEXT));
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("App ID: {app_id}")).color(MUTED).size(12.5));
                                    if let Some((d, dlc, pins, cpins)) = counts {
                                        ui.label(
                                            RichText::new(format!(
                                                "· {d} depots · {dlc} DLC · {pins} pinned · {cpins} commented pins"
                                            ))
                                            .color(MUTED)
                                            .size(12.0),
                                        );
                                    }
                                });
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(live) = self.core.vault().live_path(app_id) {
                                    if secondary_button(ui, "Show .lua").clicked() {
                                        steam::reveal_in_file_manager(&live);
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            let active = self.builds.active_hash.clone();
                            let mut chosen = self.builds.selected_variant.clone();
                            let variants = self.builds.variants.clone();
                            egui::ComboBox::from_id_salt("variant-combo")
                                .selected_text(
                                    chosen
                                        .as_deref()
                                        .and_then(|h| variants.iter().find(|v| v.hash == h))
                                        .map(|v| v.display_label())
                                        .unwrap_or_else(|| "Select preset…".into()),
                                )
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    for v in &variants {
                                        let label = if Some(&v.hash) == active.as_ref() {
                                            format!("{} (active)", v.display_label())
                                        } else {
                                            v.display_label()
                                        };
                                        ui.selectable_value(&mut chosen, Some(v.hash.clone()), label);
                                    }
                                });
                            self.builds.selected_variant = chosen.clone();
                            if primary_button(ui, "Apply").clicked() {
                                if let Some(h) = chosen.clone() {
                                    apply_hash = Some(h);
                                }
                            }
                            if secondary_button(ui, "Delete").clicked() {
                                delete_hash = chosen.clone();
                            }
                            ui.add_space(6.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.builds.preset_label)
                                    .hint_text("Preset name…")
                                    .desired_width(160.0),
                            );
                            if secondary_button(ui, "Rename").clicked() {
                                rename_hash = chosen.clone();
                            }
                            if secondary_button(ui, "Save as preset").clicked() {
                                save_preset = true;
                            }
                        });
                        if self.builds.error.is_some() {
                            ui.add_space(4.0);
                            error_banner(ui, self.builds.error.as_deref().unwrap_or(""));
                        }
                        if let Some(status) = &self.builds.status {
                            ui.add_space(4.0);
                            success_banner(ui, status);
                        }
                    });
                    ui.add_space(8.0);

                    // Lua editor
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Lua editor").strong().color(TEXT).size(14.5));
                            if self.builds.editor_dirty {
                                pill(ui, "UNSAVED", YELLOW, Color32::from_rgb(48, 40, 18));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primary_button(ui, "Save live lua").clicked() {
                                    save_live = true;
                                }
                            });
                        });
                        ui.label(
                            RichText::new("Edits are parsed as OpenSteamTool/LuaLoader dialect. Saving with Auto Update Apps on only comments setManifestid pins when installing downloads; raw saves keep your text exactly as written.")
                                .color(DIM)
                                .size(11.5),
                        );
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut self.builds.editor_text)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(12),
                        );
                        if resp.changed() {
                            self.builds.editor_dirty = true;
                        }
                    });
                    ui.add_space(8.0);

                    // Parsed entries and quick toggles
                    if let Some(contents) = self.builds.contents.clone() {
                        card().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(RichText::new("Depots & DLC in this lua").strong().color(TEXT).size(14.5));
                            ScrollArea::vertical().id_salt("builds-entries").max_height(220.0).show(ui, |ui| {
                                egui::Grid::new("builds-table")
                                    .num_columns(5)
                                    .spacing([12.0, 5.0])
                                    .striped(true)
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("ID").strong().color(MUTED).size(11.5));
                                        ui.label(RichText::new("TYPE").strong().color(MUTED).size(11.5));
                                        ui.label(RichText::new("LOCK / MANIFEST").strong().color(MUTED).size(11.5));
                                        ui.label(RichText::new("ENABLED").strong().color(MUTED).size(11.5));
                                        ui.label(RichText::new("COMMENT").strong().color(MUTED).size(11.5));
                                        ui.end_row();
                                        for e in &contents.entries {
                                            ui.label(RichText::new(e.id.to_string()).monospace().color(TEXT).size(12.0));
                                            if e.has_key() {
                                                pill(ui, "DEPOT", GREEN, Color32::from_rgb(20, 44, 32));
                                            } else if e.id == contents.base_app_id {
                                                pill(ui, "BASE", ACCENT, ACCENT_DIM);
                                            } else {
                                                pill(ui, "DLC", BLUE, Color32::from_rgb(24, 38, 68));
                                            }
                                            let pin_label = if e.manifest_id.is_some() {
                                                format!("Pinned {}", e.manifest_id.clone().unwrap_or_default())
                                            } else if e.commented_manifest_id.is_some() {
                                                format!("Auto ({})", e.commented_manifest_id.clone().unwrap_or_default())
                                            } else {
                                                "Latest".to_string()
                                            };
                                            if ui
                                                .add_enabled(
                                                    e.manifest_id.is_some() || e.commented_manifest_id.is_some(),
                                                    egui::Button::new(RichText::new(pin_label).size(11.5).color(if e.manifest_id.is_some() { YELLOW } else { MUTED }))
                                                        .corner_radius(6),
                                                )
                                                .clicked()
                                            {
                                                toggle_manifest_id = Some(e.id);
                                            }
                                            if secondary_button(ui, "Disable").clicked() {
                                                toggle_addappid_id = Some(e.id);
                                            }
                                            ui.label(RichText::new(e.comment.clone().unwrap_or_default()).color(MUTED).size(11.5));
                                            ui.end_row();
                                        }
                                        for e in &contents.disabled_entries {
                                            ui.label(RichText::new(e.id.to_string()).monospace().color(DIM).size(12.0));
                                            pill(ui, "DISABLED", MUTED, Color32::from_rgb(30, 30, 46));
                                            ui.label(RichText::new(e.commented_manifest_id.clone().unwrap_or_else(|| "-".into())).color(DIM).size(11.5));
                                            if secondary_button(ui, "Enable").clicked() {
                                                toggle_addappid_id = Some(e.id);
                                            }
                                            ui.label(RichText::new(e.comment.clone().unwrap_or_default()).color(DIM).size(11.5));
                                            ui.end_row();
                                        }
                                    });
                            });
                        });
                        ui.add_space(8.0);
                    }

                    // Steam depot metadata + manifests
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Steam depot metadata").strong().color(TEXT).size(14.5));
                            if let Some(info) = &self.builds.depot_info {
                                if let Some(build) = &info.public_build_id {
                                    pill(ui, &format!("Public build {build}"), BLUE, Color32::from_rgb(24, 38, 68));
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if self.builds.fetching_manifests {
                                    ui.spinner();
                                } else if ui
                                    .add_enabled(
                                        !self.builds.selected_depots.is_empty(),
                                        egui::Button::new(RichText::new("Fetch selected manifests").color(TEXT))
                                            .fill(Color32::from_rgb(26, 26, 43))
                                            .stroke(Stroke::new(1.0_f32, BORDER))
                                            .corner_radius(8),
                                    )
                                    .clicked()
                                {
                                    fetch_manifests = true;
                                }
                                if ui
                                    .add_enabled(
                                        !self.builds.selected_depots.is_empty(),
                                        egui::Button::new(RichText::new("Download selected depots").strong().color(Color32::from_rgb(12, 10, 20)))
                                            .fill(ACCENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(8),
                                    )
                                    .clicked()
                                {
                                    download_depots_clicked = true;
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Save to").color(MUTED).size(12.0));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.builds.depot_out_dir)
                                    .desired_width(420.0),
                            );
                            if link_button(ui, "Show folder").clicked() {
                                let p = PathBuf::from(&self.builds.depot_out_dir);
                                let _ = std::fs::create_dir_all(&p);
                                steam::reveal_in_file_manager(&p);
                            }
                        });
                        if let Some(status) = &self.builds.manifest_status {
                            ui.label(RichText::new(status).color(MUTED).size(12.0));
                        }
                        if self.builds.depot_loading {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new("Loading depot info…").color(MUTED));
                            });
                        } else if let Some(info) = self.builds.depot_info.clone() {
                            let lua_ids: HashSet<i64> = self
                                .builds
                                .contents
                                .as_ref()
                                .map(|c| c.entries.iter().map(|e| e.id).collect())
                                .unwrap_or_default();
                            ui.label(
                                RichText::new("Select depots and download their content with DepotDownloaderMod into the Save to folder. Manifests are fetched automatically if missing. Steam also downloads content normally once the lua is installed and your loader is active.")
                                    .color(DIM)
                                    .size(11.5),
                            );
                            if !info.launch_exes.is_empty() {
                                ui.label(
                                    RichText::new(format!("Launch executables: {}", info.launch_exes.join(", ")))
                                        .color(DIM)
                                        .size(11.5),
                                );
                            }
                            ScrollArea::vertical().id_salt("builds-depots").max_height(260.0).show(ui, |ui| {
                                egui::Grid::new("depots-grid")
                                    .num_columns(6)
                                    .spacing([12.0, 5.0])
                                    .striped(true)
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("").strong());
                                        ui.label(RichText::new("DEPOT").strong().color(MUTED).size(11.5));
                                        ui.label(RichText::new("SIZE").strong().color(MUTED).size(11.5));
                                        ui.label(RichText::new("OS / LANG").strong().color(MUTED).size(11.5));
                                        ui.label(RichText::new("PUBLIC MANIFEST").strong().color(MUTED).size(11.5));
                                        ui.label(RichText::new("IN LUA").strong().color(MUTED).size(11.5));
                                        ui.end_row();
                                        for d in &info.depots {
                                            let selected = self.builds.selected_depots.contains(&d.id);
                                            let mut checked = selected;
                                            if ui.checkbox(&mut checked, "").changed() {
                                                if checked {
                                                    self.builds.selected_depots.insert(d.id);
                                                } else {
                                                    self.builds.selected_depots.remove(&d.id);
                                                }
                                            }
                                            let mut label = d.id.to_string();
                                            if let Some(dlc) = d.dlc_app_id {
                                                label.push_str(&format!(" (DLC {dlc})"));
                                            }
                                            if d.is_shared {
                                                label.push_str(" (shared)");
                                            }
                                            ui.label(RichText::new(label).monospace().color(TEXT).size(12.0));
                                            ui.label(RichText::new(format_size_mb(d.size)).color(MUTED).size(12.0));
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}{}",
                                                    d.os.as_deref().map(pretty_os).unwrap_or_default(),
                                                    d.language
                                                        .as_ref()
                                                        .map(|l| if d.os.is_some() { format!(" · {l}") } else { l.clone() })
                                                        .unwrap_or_default()
                                                ))
                                                .color(MUTED)
                                                .size(11.5),
                                            );
                                            ui.label(RichText::new(d.public_manifest_id.clone().unwrap_or_else(|| "-".into())).color(DIM).size(11.5).monospace());
                                            if lua_ids.contains(&d.id) {
                                                pill(ui, "YES", GREEN, Color32::from_rgb(20, 44, 32));
                                            } else {
                                                pill(ui, "MISSING", MUTED, Color32::from_rgb(30, 30, 46));
                                            }
                                            ui.end_row();
                                        }
                                    });
                            });
                        } else {
                            ui.label(RichText::new("Couldn't load depot info (offline or unknown app).").color(MUTED).size(12.0));
                        }
                    });
                } else {
                    card().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new("Select an installed game on the left.").color(MUTED));
                    });
                }
            });
        });

        if let Some(id) = choose {
            self.builds.selected_variant = None;
            self.builds.selected_depots.clear();
            self.builds.manifest_status = None;
            self.select_builds_app(id);
        }
        if let Some(hash) = apply_hash {
            if let Some(app_id) = self.builds.selected {
                self.apply_variant(app_id, &hash);
            }
        }
        if save_live {
            self.save_builds_editor(false);
        }
        if save_preset {
            self.save_builds_editor(true);
        }
        if let Some(hash) = rename_hash {
            if let Some(app_id) = self.builds.selected {
                let label = self.builds.preset_label.trim().to_string();
                let vault = self.core.vault();
                vault.rename(app_id, &hash, Some(&label));
                self.builds.status = Some("Preset renamed.".into());
                self.builds.preset_label.clear();
                self.reload_builds_app();
            }
        }
        if let Some(hash) = delete_hash {
            if let Some(app_id) = self.builds.selected {
                let vault = self.core.vault();
                if vault.delete(app_id, &hash) {
                    self.builds.status = Some("Preset deleted.".into());
                    self.builds.selected_variant = None;
                    self.reload_builds_app();
                } else {
                    self.builds.error =
                        Some("Can't delete the preset that's currently in use.".into());
                }
            }
        }
        if let Some(depot_id) = toggle_manifest_id {
            if self.builds.selected.is_some() {
                self.builds.editor_text =
                    toggle_manifest_pin_text(&self.builds.editor_text, depot_id);
                self.save_builds_editor(false);
            }
        }
        if let Some(depot_id) = toggle_addappid_id {
            if self.builds.selected.is_some() {
                self.builds.editor_text = toggle_addappid_text(&self.builds.editor_text, depot_id);
                self.save_builds_editor(false);
            }
        }
        if fetch_manifests {
            self.fetch_selected_depot_manifests();
        }
        if download_depots_clicked {
            if let (Some(app_id), Some(info)) =
                (self.builds.selected, self.builds.depot_info.clone())
            {
                if self.core.auth.is_guest() {
                    self.sign_in_open = true;
                    self.sign_in_error = Some("Sign in to download depots.".into());
                } else {
                    let selections: Vec<crate::models::DepotSelection> = info
                        .depots
                        .iter()
                        .filter(|d| self.builds.selected_depots.contains(&d.id))
                        .filter_map(|d| {
                            d.public_manifest_id
                                .clone()
                                .map(|gid| crate::models::DepotSelection {
                                    depot_id: d.id,
                                    manifest_id: Some(gid),
                                    manifest_path: None,
                                    size: d.size,
                                    from_app_id: d.from_app_id,
                                })
                        })
                        .collect();
                    if selections.is_empty() {
                        self.builds.error =
                            Some("Select at least one depot with a public manifest.".into());
                    } else {
                        let game_name = self
                            .builds
                            .games
                            .iter()
                            .find(|g| g.app_id == app_id)
                            .map(|g| g.name.clone())
                            .unwrap_or_else(|| app_id.to_string());
                        let out_dir = self.builds.depot_out_dir.trim().to_string();
                        self.builds.error = None;
                        self.builds.manifest_status = Some("Downloading depot files…".into());
                        let item_id = self.manager.enqueue(JobSpec::Depot {
                            app_id,
                            game_name,
                            selections,
                            out_dir,
                        });
                        self.watch_download(item_id);
                    }
                }
            }
        }
    }
}

fn cua_extract_first_zip_entry(zip_path: &std::path::Path, dest: &std::path::Path) -> bool {
    let Ok(file) = std::fs::File::open(zip_path) else {
        return false;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return false;
    };
    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let Ok(mut out) = std::fs::File::create(dest) else {
            return false;
        };
        return std::io::copy(&mut entry, &mut out).is_ok();
    }
    false
}

fn toggle_manifest_pin_text(text: &str, depot_id: i64) -> String {
    let re_sig = format!(r"(?i)^setmanifestid\s*\(\s*{depot_id}\s*,");
    let Ok(re) = Regex::new(&re_sig) else {
        return text.to_string();
    };
    let mut active_exists = false;
    let mut commented_exists = false;
    for line in text.split('\n') {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("--") {
            if re.is_match(rest.trim_start()) {
                commented_exists = true;
            }
        } else if re.is_match(trimmed) {
            active_exists = true;
        }
    }
    let comment = active_exists;
    if !active_exists && !commented_exists {
        return text.to_string();
    }
    text.split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            let indent_len = line.len() - trimmed.len();
            let indent = &line[..indent_len];
            if let Some(rest) = trimmed.strip_prefix("--") {
                if re.is_match(rest.trim_start()) {
                    if comment {
                        return line.to_string();
                    }
                    let rest = rest.strip_prefix(' ').unwrap_or(rest);
                    return format!("{indent}{rest}");
                }
            } else if re.is_match(trimmed) && comment {
                return format!("{indent}-- {trimmed}");
            }
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn toggle_addappid_text(text: &str, depot_id: i64) -> String {
    let re_sig = format!(r"(?i)^addappid\s*\(\s*{depot_id}\s*[,)]");
    let Ok(re) = Regex::new(&re_sig) else {
        return text.to_string();
    };
    let mut active_exists = false;
    let mut commented_exists = false;
    for line in text.split('\n') {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("--") {
            if re.is_match(rest.trim_start()) {
                commented_exists = true;
            }
        } else if re.is_match(trimmed) {
            active_exists = true;
        }
    }
    let comment = active_exists;
    if !active_exists && !commented_exists {
        return text.to_string();
    }
    text.split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            let indent_len = line.len() - trimmed.len();
            let indent = &line[..indent_len];
            if let Some(rest) = trimmed.strip_prefix("--") {
                if re.is_match(rest.trim_start()) {
                    if comment {
                        return line.to_string();
                    }
                    let rest = rest.strip_prefix(' ').unwrap_or(rest);
                    return format!("{indent}{rest}");
                }
            } else if re.is_match(trimmed) && comment {
                return format!("{indent}-- {trimmed}");
            }
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
