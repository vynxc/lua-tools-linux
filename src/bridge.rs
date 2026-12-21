//! Local HTTP bridge for the Steam store-page plugin (`127.0.0.1:6767`).
//! Functional port of `LuaToolsGui.Services.HttpServerService`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::config;
use crate::core::AppCore;
use crate::downloads::{DownloadManager, JobSpec};
use crate::freebooter;
use crate::paths;
use crate::sources;
use crate::steam;

#[derive(Debug, Clone)]
struct SourceRow {
    name: String,
    display_name: String,
    status: String,
    needs_key: bool,
    locked: bool,
    stats: Option<String>,
    downloading: bool,
    progress: f64,
    indeterminate: bool,
}

impl SourceRow {
    fn available(&self) -> bool {
        self.status == "available"
    }
    fn can_download(&self) -> bool {
        self.available() && !self.locked
    }
}

#[derive(Debug, Clone)]
struct AddState {
    app_id: i64,
    game_name: Option<String>,
    checking: bool,
    fast_fetch: bool,
    sources_loaded: bool,
    sources: Vec<SourceRow>,
    install_status: Option<String>,
    install_failed: bool,
    error: Option<String>,
    busy: bool,
}

pub async fn serve(core: AppCore) -> Result<(), String> {
    let manager = DownloadManager::new(core.clone());
    let bridge = Bridge::new(core, manager);
    serve_bridge(bridge).await
}

pub async fn serve_bridge(bridge: Bridge) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", config::BRIDGE_PORT))
        .await
        .map_err(|e| format!("could not bind 127.0.0.1:{}: {e}", config::BRIDGE_PORT))?;
    println!(
        "LuaTools bridge listening on http://127.0.0.1:{}",
        config::BRIDGE_PORT
    );
    loop {
        let (stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let bridge = bridge.clone();
        tokio::spawn(async move {
            let _ = bridge.handle_connection(stream).await;
        });
    }
}

#[derive(Clone)]
pub struct Bridge {
    core: AppCore,
    manager: DownloadManager,
    states: Arc<Mutex<HashMap<i64, AddState>>>,
}

impl Bridge {
    pub fn new(core: AppCore, manager: DownloadManager) -> Self {
        Self {
            core,
            manager,
            states: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// In-process dispatch used by the CEF injector so plugin requests work
    /// even when 127.0.0.1:6767 is occupied by another local service.
    pub async fn handle_backend(&self, method: &str, path: &str, body: &str) -> (u16, String) {
        self.dispatch(method, path, body).await
    }
    async fn handle_connection(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let header_end;
        loop {
            let n = stream.read(&mut tmp).await?;
            if n == 0 {
                return Ok(());
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
                header_end = pos + 4;
                break;
            }
            if buf.len() > 64 * 1024 {
                return Ok(());
            }
        }
        let header_text = String::from_utf8_lossy(&buf[..header_end]).to_string();
        let mut lines = header_text.lines();
        let request_line = lines.next().unwrap_or("");
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("GET").to_string();
        let target = parts.next().unwrap_or("/").to_string();
        let mut content_length = 0usize;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("content-length") {
                    content_length = v.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut body = buf[header_end..].to_vec();
        while body.len() < content_length {
            let n = stream.read(&mut tmp).await?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body.truncate(content_length);
        let body_text = String::from_utf8_lossy(&body).to_string();
        let (path, _query) = target.split_once('?').unwrap_or((&target, ""));
        let path = path.trim_end_matches('/').to_string();
        let (status, payload) = self.dispatch(&method, &path, &body_text).await;
        let body_bytes = payload.into_bytes();
        let content_type = "application/json; charset=utf-8";
        let reason = match status {
            200 => "OK",
            204 => "No Content",
            400 => "Bad Request",
            404 => "Not Found",
            409 => "Conflict",
            500 => "Internal Server Error",
            _ => "OK",
        };
        let response = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n",
            body_bytes.len()
        );
        stream.write_all(response.as_bytes()).await?;
        stream.write_all(&body_bytes).await?;
        stream.shutdown().await?;
        Ok(())
    }

    async fn dispatch(&self, method: &str, path: &str, body: &str) -> (u16, String) {
        if method == "OPTIONS" {
            return (204, String::new());
        }
        let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        match (method, segs.as_slice()) {
            ("GET", ["has", id]) => {
                let Some(app_id) = parse_id(id) else {
                    return (400, err("invalid appid"));
                };
                let ok = self.installed_lua(app_id).is_some();
                (200, json!({"success": true, "exists": ok}).to_string())
            }
            ("POST", ["add", id]) => {
                if let Some(app_id) = parse_id(id) {
                    let name = serde_json::from_str::<Value>(body).ok().and_then(|v| {
                        v.get("name")
                            .and_then(|n| n.as_str())
                            .map(|s| s.to_string())
                    });
                    self.start_add(app_id, name);
                    (200, json!({"success": true}).to_string())
                } else {
                    (400, err("invalid appid"))
                }
            }
            ("GET", ["add-status", id]) => {
                let Some(app_id) = parse_id(id) else {
                    return (400, err("invalid appid"));
                };
                self.add_status(app_id)
            }
            ("POST", ["add-source", id]) => {
                let Some(app_id) = parse_id(id) else {
                    return (400, err("invalid appid"));
                };
                let source = serde_json::from_str::<Value>(body)
                    .ok()
                    .and_then(|v| {
                        v.get("source")
                            .and_then(|s| s.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_default();
                if source.trim().is_empty() {
                    return (400, err("source is required"));
                }
                self.pick(app_id, &source);
                (200, json!({"success": true}).to_string())
            }
            ("POST", ["check-sources", id]) => {
                let Some(app_id) = parse_id(id) else {
                    return (400, err("invalid appid"));
                };
                match self.core.api.check_sources(&app_id.to_string()).await {
                    Ok(map) => {
                        let results: Vec<Value> = map
                            .iter()
                            .map(|(name, status)| {
                                json!({"name": name, "available": status == "available", "url": Value::Null})
                            })
                            .collect();
                        (
                            200,
                            json!({"success": true, "results": results}).to_string(),
                        )
                    }
                    Err(e) => (
                        200,
                        json!({"success": false, "error": e.message(), "results": []}).to_string(),
                    ),
                }
            }
            ("POST", ["download", id]) => {
                let Some(app_id) = parse_id(id) else {
                    return (400, err("invalid appid"));
                };
                let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
                let source = v
                    .get("source")
                    .or_else(|| v.get("apiName"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string();
                if source.trim().is_empty() {
                    return (400, err("source is required"));
                }
                if self
                    .manager
                    .items()
                    .iter()
                    .any(|i| i.status.is_active() && i.dedupe_key == format!("manifest:{app_id}"))
                {
                    return (409, err("Download already in progress for this app"));
                }
                let source_for_state = source.clone();
                let id = self.manager.enqueue(JobSpec::Manifest {
                    app_id,
                    game_name: None,
                    source,
                    needs_key: false,
                    confirm_overwrite: false,
                });
                {
                    let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
                    let state = states.entry(app_id).or_insert_with(|| AddState {
                        app_id,
                        game_name: None,
                        checking: false,
                        fast_fetch: false,
                        sources_loaded: true,
                        sources: Vec::new(),
                        install_status: None,
                        install_failed: false,
                        error: None,
                        busy: true,
                    });
                    state.busy = true;
                    state.install_status = None;
                    state.install_failed = false;
                    state.error = None;
                    let _ = source_for_state;
                }
                // Track download completion and mirror status into AddState.
                let bridge = self.clone();
                let download_id = id.clone();
                tokio::spawn(async move {
                    let record = bridge.manager.wait_for(&download_id).await;
                    {
                        let mut states = bridge.states.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(state) = states.get_mut(&app_id) {
                            state.busy = false;
                            match record {
                                Some(r) if r.status == "Completed" => {
                                    state.install_status = r.message.or(Some("Added.".into()));
                                    state.install_failed = false;
                                }
                                Some(r) => {
                                    state.error = r.message.or(Some("Download failed.".into()));
                                    state.install_failed = true;
                                }
                                None => {
                                    state.error = Some("Download cancelled.".into());
                                    state.install_failed = true;
                                }
                            }
                        }
                    }
                });
                (200, json!({"success": true}).to_string())
            }
            ("GET", ["download-status", id]) => {
                let Some(app_id) = parse_id(id) else {
                    return (400, err("invalid appid"));
                };
                let item = self
                    .manager
                    .items()
                    .into_iter()
                    .find(|i| i.dedupe_key == format!("manifest:{app_id}"));
                match item {
                    Some(item) => {
                        let status = match item.status {
                            crate::models::DownloadStatus::Queued => "queued",
                            crate::models::DownloadStatus::Downloading => "downloading",
                            crate::models::DownloadStatus::AwaitingConfirmation
                            | crate::models::DownloadStatus::Installing
                            | crate::models::DownloadStatus::Verifying => "processing",
                            crate::models::DownloadStatus::Completed => "done",
                            crate::models::DownloadStatus::Cancelled => "cancelled",
                            _ => "failed",
                        };
                        let (bytes, total) = match item.total_bytes {
                            Some(t) if t > 0 => (item.bytes_read, t),
                            _ => (0, 100),
                        };
                        let failed = matches!(
                            item.status,
                            crate::models::DownloadStatus::Failed
                                | crate::models::DownloadStatus::Cancelled
                        );
                        let done = item.status == crate::models::DownloadStatus::Completed;
                        (
                            200,
                            json!({
                                "success": true,
                                "state": {
                                    "status": status,
                                    "bytesRead": bytes,
                                    "totalBytes": total,
                                    "currentApi": item.subtitle,
                                    "apiErrors": Value::Null,
                                    "error": if failed { item.message.clone() } else { None },
                                    "installedPath": Value::Null,
                                    "success": done,
                                    "api": if done { Some(item.subtitle.clone()) } else { None }
                                }
                            })
                            .to_string(),
                        )
                    }
                    None => (200, json!({"success": true, "state": null}).to_string()),
                }
            }
            ("POST", ["cancel", id]) => {
                if let Some(app_id) = parse_id(id) {
                    if let Some(item) = self.manager.items().into_iter().find(|i| {
                        i.dedupe_key == format!("manifest:{app_id}") && i.status.is_active()
                    }) {
                        self.manager.cancel(&item.id);
                        return (200, json!({"success": true}).to_string());
                    }
                }
                (
                    200,
                    json!({"success": true, "message": "Nothing to cancel"}).to_string(),
                )
            }
            ("POST", ["remove", id]) => {
                let Some(app_id) = parse_id(id) else {
                    return (400, err("invalid appid"));
                };
                self.core.cache.remove_loaded_app_id(app_id);
                if self.core.uses_freebooter() {
                    freebooter::remove_entry(app_id);
                }
                if let Some(path) = self.installed_lua(app_id) {
                    let deleted = path.to_string_lossy().to_string();
                    let _ = std::fs::remove_file(&path);
                    let disabled = path.with_extension("lua.disabled");
                    let _ = std::fs::remove_file(disabled);
                    return (
                        200,
                        json!({"success": true, "deleted": [deleted], "count": 1}).to_string(),
                    );
                }
                (
                    200,
                    json!({"success": true, "deleted": [], "count": 0}).to_string(),
                )
            }
            ("POST", ["restart-steam"]) => match self.core.valid_steam_root() {
                Some(root) => {
                    let ok = steam::restart_steam(&root);
                    (
                        200,
                        json!({"success": ok, "error": if ok { None } else { Some("Failed to restart Steam") }}).to_string(),
                    )
                }
                None => (
                    200,
                    json!({"success": false, "error": "Steam not found"}).to_string(),
                ),
            },
            ("POST", ["open-url"]) => {
                let url = serde_json::from_str::<Value>(body)
                    .ok()
                    .and_then(|v| v.get("url").and_then(|s| s.as_str()).map(|s| s.to_string()))
                    .unwrap_or_default();
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    return (400, err("Invalid URL"));
                }
                let ok = steam::open_url(&url);
                (
                    200,
                    if ok {
                        json!({"success": true}).to_string()
                    } else {
                        err("Could not open URL")
                    },
                )
            }
            ("GET", ["loaded-apps"]) => {
                self.core.app_list.ensure_loaded().await;
                let apps: Vec<Value> = self
                    .core
                    .cache
                    .loaded_app_ids()
                    .into_iter()
                    .map(|id| json!({"appid": id, "name": self.core.app_list.get_name(id)}))
                    .collect();
                (200, json!({"success": true, "apps": apps}).to_string())
            }
            ("POST", ["loaded-apps"]) => {
                self.core.cache.clear_loaded_app_ids();
                (200, json!({"success": true}).to_string())
            }
            ("GET", ["api-list"]) => {
                let mut apis = vec![
                    json!({"name": "Ryuu", "index": 0}),
                    json!({"name": "Sushi", "index": 1}),
                ];
                for (i, extra) in self
                    .core
                    .settings
                    .snapshot()
                    .extra_sources
                    .iter()
                    .enumerate()
                {
                    let name = if extra.name.trim().is_empty() {
                        extra.id.clone()
                    } else {
                        extra.name.clone()
                    };
                    apis.push(json!({"name": name, "index": i + 2}));
                }
                (200, json!({"success": true, "apis": apis}).to_string())
            }
            ("GET", ["icon"]) => {
                let candidates = [
                    paths::config_dir().join("plugin/public/luatools-icon.png"),
                    paths::config_dir().join("plugin/luatools-icon.png"),
                ];
                for path in candidates {
                    if let Ok(bytes) = std::fs::read(&path) {
                        use base64::Engine;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                        return (
                            200,
                            json!({"success": true, "dataUrl": format!("data:image/png;base64,{b64}")}).to_string(),
                        );
                    }
                }
                (200, json!({"success": true, "dataUrl": ""}).to_string())
            }
            ("POST", ["open", "settings"]) | ("POST", ["open", "fix", _]) => {
                (200, json!({"success": true}).to_string())
            }
            ("POST", ["check-updates"]) => (200, json!({"success": true}).to_string()),
            ("POST", ["log"]) => (200, json!({"success": true}).to_string()),
            _ => (404, err("Not found")),
        }
    }

    fn installed_lua(&self, app_id: i64) -> Option<std::path::PathBuf> {
        self.core.valid_steam_root()?;
        let dir = self.core.lua_dir()?;
        let path = dir.join(format!("{app_id}.lua"));
        path.exists().then_some(path)
    }

    fn start_add(&self, app_id: i64, game_name: Option<String>) {
        let fast = self.core.settings.fast_fetch();
        {
            let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
            states.insert(
                app_id,
                AddState {
                    app_id,
                    game_name: game_name.clone().filter(|s| !s.trim().is_empty()),
                    checking: true,
                    fast_fetch: fast,
                    sources_loaded: false,
                    sources: Vec::new(),
                    install_status: None,
                    install_failed: false,
                    error: None,
                    busy: false,
                },
            );
        }
        let bridge = self.clone();
        tokio::spawn(async move {
            bridge.check_add(app_id, game_name).await;
        });
    }

    async fn check_add(&self, app_id: i64, provided_name: Option<String>) {
        let mut game_name = provided_name.filter(|s| !s.trim().is_empty());
        if game_name.is_none() {
            game_name = self
                .core
                .api
                .get_details(&app_id.to_string())
                .await
                .map(|d| d.name);
        }
        let rows = match sources::check_sources(
            &self.core.api,
            &self.core.hubcap,
            &self.core.auth,
            &self.core.settings,
            &app_id.to_string(),
        )
        .await
        {
            Ok(rows) => rows,
            Err(e) => {
                let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(st) = states.get_mut(&app_id) {
                    st.checking = false;
                    st.error = Some(e.message());
                }
                return;
            }
        };
        let source_rows: Vec<SourceRow> = rows
            .into_iter()
            .map(|r| SourceRow {
                name: r.id,
                display_name: r.display_name,
                status: r.status,
                needs_key: r.requires_key,
                locked: r.locked,
                stats: r.stats,
                downloading: false,
                progress: 0.0,
                indeterminate: false,
            })
            .collect();
        let fast = {
            let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = states.get_mut(&app_id) {
                st.game_name = game_name;
                st.sources = source_rows.clone();
                st.sources_loaded = true;
                st.checking = false;
                st.fast_fetch
            } else {
                false
            }
        };
        if fast {
            let chosen = source_rows.iter().find(|r| r.can_download()).cloned();
            match chosen {
                Some(row) => self.download_add(app_id, &row.name),
                None => {
                    let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(st) = states.get_mut(&app_id) {
                        st.error = Some("No downloadable source available.".into());
                    }
                }
            }
        }
    }

    fn pick(&self, app_id: i64, source_name: &str) {
        let row = {
            let states = self.states.lock().unwrap_or_else(|e| e.into_inner());
            let Some(st) = states.get(&app_id) else {
                return;
            };
            if st.busy {
                return;
            }
            st.sources
                .iter()
                .find(|r| {
                    r.name.eq_ignore_ascii_case(source_name)
                        || r.display_name.eq_ignore_ascii_case(source_name)
                })
                .cloned()
        };
        if let Some(row) = row {
            if row.can_download() {
                self.download_add(app_id, &row.name);
            }
        }
    }

    fn download_add(&self, app_id: i64, source_name: &str) {
        let (game_name, needs_key, fast_fetch) = {
            let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
            let Some(st) = states.get_mut(&app_id) else {
                return;
            };
            if st.busy {
                return;
            }
            st.busy = true;
            st.error = None;
            st.install_status = None;
            st.install_failed = false;
            let mut needs_key = crate::downloads::source_needs_key(source_name);
            if let Some(row) = st.sources.iter_mut().find(|r| r.name == source_name) {
                row.downloading = true;
                row.indeterminate = true;
                needs_key = row.needs_key;
            }
            (st.game_name.clone(), needs_key, st.fast_fetch)
        };
        let _ = fast_fetch;
        let is_extra = sources::extra_source_rows(&self.core.settings)
            .iter()
            .any(|e| {
                e.id.eq_ignore_ascii_case(source_name)
                    || e.display_name.eq_ignore_ascii_case(source_name)
            });
        if !needs_key && !is_extra && self.core.auth.is_guest() {
            let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = states.get_mut(&app_id) {
                st.busy = false;
                st.error = Some("Sign in with Discord in LuaTools to download.".into());
                st.install_failed = true;
                if let Some(row) = st.sources.iter_mut().find(|r| r.name == source_name) {
                    row.downloading = false;
                    row.indeterminate = false;
                }
            }
            return;
        }
        let source = source_name.to_string();
        let source_display = crate::downloads::source_display_name(source_name);
        let item_id = self.manager.enqueue(JobSpec::Manifest {
            app_id,
            game_name: game_name.clone(),
            source: source.clone(),
            needs_key,
            confirm_overwrite: false,
        });
        let bridge = self.clone();
        tokio::spawn(async move {
            let record = bridge.manager.wait_for(&item_id).await;
            let mut states = bridge.states.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = states.get_mut(&app_id) {
                st.busy = false;
                if let Some(row) = st.sources.iter_mut().find(|r| r.name == source) {
                    row.downloading = false;
                    row.indeterminate = false;
                }
                match record {
                    Some(r) if r.status == "Completed" => {
                        st.install_status = Some(format!(
                            "{} (via {})",
                            r.message.unwrap_or_default(),
                            source_display
                        ));
                        st.install_failed = false;
                    }
                    Some(r) => {
                        st.error = r.message.or(Some("Download failed.".into()));
                        st.install_failed = true;
                    }
                    None => {
                        st.error = Some("Download cancelled.".into());
                        st.install_failed = true;
                    }
                }
            }
        });
    }

    fn add_status(&self, app_id: i64) -> (u16, String) {
        let installed = self.installed_lua(app_id).is_some();
        let states = self.states.lock().unwrap_or_else(|e| e.into_inner());
        let Some(st) = states.get(&app_id) else {
            return (
                200,
                json!({
                    "success": true,
                    "checking": false,
                    "sourcesLoaded": false,
                    "sources": [],
                    "installed": installed
                })
                .to_string(),
            );
        };
        let sources: Vec<Value> = st
            .sources
            .iter()
            .map(|s| {
                json!({
                    "name": s.name,
                    "displayName": s.display_name,
                    "status": s.status,
                    "available": s.available(),
                    "canDownload": s.can_download(),
                    "locked": s.locked,
                    "needsKey": s.needs_key,
                    "stats": s.stats,
                    "downloading": s.downloading,
                    "progress": s.progress,
                    "indeterminate": s.indeterminate
                })
            })
            .collect();
        (
            200,
            json!({
                "success": true,
                "appid": st.app_id,
                "checking": st.checking,
                "fastFetch": st.fast_fetch,
                "sourcesLoaded": st.sources_loaded,
                "sources": sources,
                "installStatus": st.install_status,
                "installFailed": st.install_failed,
                "error": st.error,
                "installed": installed
            })
            .to_string(),
        )
    }
}

fn parse_id(s: &str) -> Option<i64> {
    s.parse::<i64>().ok().filter(|id| *id > 0)
}

fn err(msg: &str) -> String {
    json!({"success": false, "error": msg}).to_string()
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::AppCore;
    use crate::downloads::DownloadManager;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct TestEnv {
        root: PathBuf,
        bridge: Bridge,
        old_cfg: Option<String>,
        old_steam: Option<String>,
    }

    impl TestEnv {
        async fn new() -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "luatools-bridge-test-{}-{nanos}",
                std::process::id()
            ));
            let steam = root.join("steam");
            let cfg = root.join("cfg");
            std::fs::create_dir_all(steam.join("config/stplug-in")).unwrap();
            std::fs::create_dir_all(cfg.join("plugin/public")).unwrap();
            std::fs::write(steam.join("steam.sh"), "#!/bin/sh\n").unwrap();
            std::fs::write(
                steam.join("config/stplug-in/730.lua"),
                "addappid(730)\nsetManifestid(730, \"42\")\n",
            )
            .unwrap();
            std::fs::write(
                cfg.join("steam-applist.json"),
                "{\"730\":\"Counter-Strike 2\"}",
            )
            .unwrap();
            std::fs::write(
                cfg.join("plugin/public/luatools-icon.png"),
                b"fake-icon-bytes",
            )
            .unwrap();
            std::fs::write(cfg.join("settings.json"), "{\"SelectedMode\":\"Custom\"}").unwrap();
            let old_cfg = std::env::var("LUATOOLS_CONFIG_DIR").ok();
            let old_steam = std::env::var("STEAM_DIR").ok();
            std::env::set_var("LUATOOLS_CONFIG_DIR", &cfg);
            std::env::set_var("STEAM_DIR", &steam);

            let core = AppCore::new();
            let manager = DownloadManager::new(core.clone());
            let bridge = Bridge::new(core, manager);
            Self {
                root,
                bridge,
                old_cfg,
                old_steam,
            }
        }

        async fn call(&self, method: &str, path: &str, body: &str) -> (u16, String) {
            self.bridge.handle_backend(method, path, body).await
        }

        async fn raw_http(&self, method: &str, path: &str, body: &str) -> String {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let addr = listener.local_addr().unwrap();
            let handler_bridge = self.bridge.clone();
            let server = tokio::spawn(async move {
                if let Ok((stream, _)) = listener.accept().await {
                    let _ = handler_bridge.handle_connection(stream).await;
                }
            });
            let mut client = TcpStream::connect(addr).await.unwrap();
            let request = format!(
                "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            client.write_all(request.as_bytes()).await.unwrap();
            let mut buf = Vec::new();
            client.read_to_end(&mut buf).await.unwrap();
            let raw = String::from_utf8_lossy(&buf).to_string();
            let _ = server.await;
            raw
        }
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            match &self.old_cfg {
                Some(v) => std::env::set_var("LUATOOLS_CONFIG_DIR", v),
                None => std::env::remove_var("LUATOOLS_CONFIG_DIR"),
            }
            match &self.old_steam {
                Some(v) => std::env::set_var("STEAM_DIR", v),
                None => std::env::remove_var("STEAM_DIR"),
            }
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn json(body: &str) -> Value {
        serde_json::from_str(body).unwrap()
    }

    #[tokio::test]
    async fn dispatch_routes_match_plugin_contract_and_http() {
        let env = TestEnv::new().await;

        let (status, body) = env.call("GET", "/has/730", "").await;
        assert_eq!(status, 200);
        assert_eq!(json(&body)["exists"], true);

        // Raw HTTP path through handle_connection + status line/CORS/body.
        let raw = env.raw_http("GET", "/has/730", "").await;
        assert!(raw.starts_with("HTTP/1.1 200 OK\r\n"), "{raw}");
        assert!(raw.contains("\"exists\":true"), "{raw}");
        let raw = env.raw_http("POST", "/loaded-apps", "{}").await;
        assert!(raw.starts_with("HTTP/1.1 200 OK\r\n"), "{raw}");
        assert!(raw.contains("\"success\":true"), "{raw}");
        let raw = env.raw_http("GET", "/nope", "").await;
        assert!(raw.starts_with("HTTP/1.1 404 Not Found\r\n"), "{raw}");
        assert!(raw.contains("Not found"), "{raw}");

        let (status, body) = env.call("GET", "/has/999", "").await;
        assert_eq!(status, 200);
        assert_eq!(json(&body)["exists"], false);

        let (status, body) = env.call("GET", "/has/not-an-id", "").await;
        assert_eq!(status, 400);
        assert_eq!(json(&body)["success"], false);

        let (status, body) = env.call("GET", "/add-status/730", "").await;
        assert_eq!(status, 200);
        let v = json(&body);
        assert_eq!(v["success"], true);
        assert_eq!(v["checking"], false);
        assert_eq!(v["sourcesLoaded"], false);
        assert_eq!(v["installed"], true);

        let (status, body) = env.call("GET", "/download-status/730", "").await;
        assert_eq!(status, 200);
        assert!(json(&body)["state"].is_null());

        let (status, body) = env.call("GET", "/api-list", "").await;
        assert_eq!(status, 200);
        let v = json(&body);
        assert!(v["apis"].as_array().map(|a| !a.is_empty()).unwrap_or(false));

        let (status, body) = env.call("GET", "/icon", "").await;
        assert_eq!(status, 200);
        let v = json(&body);
        assert_eq!(v["success"], true);
        assert!(v["dataUrl"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));

        let (status, body) = env.call("POST", "/loaded-apps", "{}").await;
        assert_eq!(status, 200);
        assert_eq!(json(&body)["success"], true);

        let (status, body) = env.call("GET", "/loaded-apps", "").await;
        assert_eq!(status, 200);
        let v = json(&body);
        assert_eq!(v["success"], true);
        assert!(v["apps"].is_array());

        let (status, body) = env
            .call("POST", "/add-source/730", "{\"source\":\"Luie\"}")
            .await;
        assert_eq!(status, 200);
        assert_eq!(json(&body)["success"], true);

        let (status, body) = env.call("POST", "/add-source/730", "{}").await;
        assert_eq!(status, 400);
        assert_eq!(json(&body)["error"], "source is required");

        let (status, body) = env.call("POST", "/download/730", "{}").await;
        assert_eq!(status, 400);
        assert_eq!(json(&body)["error"], "source is required");

        let (status, body) = env.call("POST", "/cancel/730", "{}").await;
        assert_eq!(status, 200);
        assert_eq!(json(&body)["message"], "Nothing to cancel");

        let (status, body) = env.call("POST", "/remove/730", "{}").await;
        assert_eq!(status, 200);
        let v = json(&body);
        assert_eq!(v["count"], 1);
        assert_eq!(v["deleted"].as_array().unwrap().len(), 1);

        let (status, body) = env.call("GET", "/has/730", "").await;
        assert_eq!(status, 200);
        assert_eq!(json(&body)["exists"], false);

        let (status, body) = env.call("POST", "/remove/730", "{}").await;
        assert_eq!(status, 200);
        assert_eq!(json(&body)["count"], 0);

        for (method, path, body) in [
            ("POST", "/open/settings", "{}"),
            ("POST", "/open/fix/730", "{}"),
            ("POST", "/check-updates", "{}"),
            ("POST", "/log", "{\"message\":\"hi\"}"),
        ] {
            let (status, payload) = env.call(method, path, body).await;
            assert_eq!(status, 200, "{path} -> {payload}");
            assert_eq!(json(&payload)["success"], true, "{path}");
        }

        let (status, body) = env
            .call("POST", "/open-url", "{\"url\":\"file:///etc/passwd\"}")
            .await;
        assert_eq!(status, 400);
        assert_eq!(json(&body)["error"], "Invalid URL");

        let (status, body) = env.call("GET", "/nope", "").await;
        assert_eq!(status, 404);
        assert_eq!(json(&body)["error"], "Not found");

        let (status, body) = env.call("POST", "/add/not-an-id", "{}").await;
        assert_eq!(status, 400);
        assert_eq!(json(&body)["error"], "invalid appid");
    }
}
