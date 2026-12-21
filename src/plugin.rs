//! Linux-adapted LuaTools Steam store plugin installer.
//!
//! On Windows the plugin ships `plugin.zip` (the Steam UI frontend) plus a
//! `winmm.dll` proxy loader. Native Linux Steam cannot load Windows DLLs, so
//! the native port injects the same frontend through Steam's CEF debugging
//! port (see `cef.rs`) and keeps the backend bridge on `127.0.0.1:6767`.
//! This preserves the exact store-page "Add via LuaTools" workflow while
//! remaining a normal Linux process.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;

use crate::api::{self, GithubProxy};
use crate::config;
use crate::http_util;
use crate::lua;
use crate::models::GithubRelease;
use crate::paths;

#[derive(Debug, Clone, Default)]
pub struct PluginStatus {
    pub frontend: bool,
    pub loader: bool,
    pub dll_matches: bool,
    pub installed_tag: Option<String>,
    pub latest_tag: Option<String>,
    pub update_available: bool,
    pub offline: bool,
    pub port_8080_busy: bool,
}

#[derive(Clone)]
pub struct PluginService {
    pub steam_root: Option<PathBuf>,
    pub github: GithubProxy,
}

impl PluginService {
    pub fn new(steam_root: Option<PathBuf>, github: GithubProxy) -> Self {
        Self { steam_root, github }
    }

    pub fn frontend_dir() -> PathBuf {
        paths::plugin_dir()
    }

    pub fn luatools_js_path() -> PathBuf {
        Self::frontend_dir().join("public/luatools.js")
    }

    pub fn manifest_path() -> PathBuf {
        Self::frontend_dir().join("installed.json")
    }

    fn cdp_marker_path(&self) -> Option<PathBuf> {
        self.steam_root
            .as_ref()
            .map(|r| r.join(".cef-enable-remote-debugging"))
    }

    pub fn is_installed_locally(&self) -> bool {
        Self::luatools_js_path().exists() || Self::frontend_dir().join("luatools.js").exists()
    }

    fn read_manifest_tag() -> Option<String> {
        let text = fs::read_to_string(Self::manifest_path()).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        v.get("Tag")
            .or_else(|| v.get("tag"))
            .and_then(|t| t.as_str())
            .map(|s| s.to_string())
    }

    pub async fn is_port_8080_busy() -> bool {
        let port = crate::freebooter::cef_debug_port();
        match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => {
                drop(listener);
                false
            }
            Err(_) => {
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_millis(800))
                    .build()
                    .ok();
                if let Some(client) = client {
                    if let Ok(res) = client
                        .get(format!("http://127.0.0.1:{port}/json"))
                        .send()
                        .await
                    {
                        if let Ok(text) = res.text().await {
                            if text.trim_start().starts_with('[') {
                                return false;
                            }
                        }
                    }
                }
                true
            }
        }
    }

    pub async fn fetch_latest(&self) -> Option<GithubRelease> {
        api::fetch_latest_release(
            &self.github,
            config::PLUGIN_RELEASES_OWNER,
            config::PLUGIN_RELEASES_REPO,
        )
        .await
    }

    pub async fn get_status(&self, _force: bool) -> PluginStatus {
        let frontend = self.is_installed_locally();
        let loader = frontend; // Linux: CEF injection is handled by this app.
        let manifest_tag = Self::read_manifest_tag();
        let port_busy = Self::is_port_8080_busy().await;
        let latest = self.fetch_latest().await;
        let Some(latest) = latest else {
            return PluginStatus {
                frontend,
                loader,
                dll_matches: false,
                installed_tag: manifest_tag,
                latest_tag: None,
                update_available: false,
                offline: true,
                port_8080_busy: port_busy,
            };
        };
        let matches = frontend
            && manifest_tag
                .as_deref()
                .map(|t| t == latest.tag_name)
                .unwrap_or(false);
        PluginStatus {
            frontend,
            loader,
            dll_matches: matches,
            update_available: frontend && !matches,
            installed_tag: manifest_tag,
            latest_tag: Some(latest.tag_name),
            offline: false,
            port_8080_busy: port_busy,
        }
    }

    pub async fn install<F>(&self, progress: Option<F>) -> Result<(), String>
    where
        F: Fn(Option<f64>) + Send + Sync,
    {
        let Some(root) = self.steam_root.clone() else {
            return Err("Steam installation not found.".into());
        };
        let latest = self
            .fetch_latest()
            .await
            .ok_or_else(|| "Couldn't reach GitHub to fetch the latest release.".to_string())?;
        let asset = api::find_asset(&latest, "plugin.zip")
            .ok_or_else(|| format!("Release {} is missing plugin.zip.", latest.tag_name))?
            .clone();
        let tmp = std::env::temp_dir().join(format!(
            "luatools-plugin-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let zip_path = tmp.join("plugin.zip");
        let progress_dyn = progress
            .map(|f| std::sync::Arc::new(f) as std::sync::Arc<dyn Fn(Option<f64>) + Send + Sync>);
        let res = self
            .github
            .download_to_file(
                &asset.browser_download_url,
                &zip_path,
                progress_dyn.as_deref(),
            )
            .await;
        if let Err(e) = res {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
        let zip_sha = lua::sha256_file(&zip_path).unwrap_or_default();
        if let Some(expected) = api::parse_digest(asset.digest.as_deref().unwrap_or("")) {
            if !zip_sha.eq_ignore_ascii_case(&expected) {
                let _ = fs::remove_dir_all(&tmp);
                return Err("plugin.zip failed hash verification.".into());
            }
        }
        let frontend = Self::frontend_dir();
        let _ = fs::remove_dir_all(&frontend);
        fs::create_dir_all(&frontend).map_err(|e| e.to_string())?;
        extract_zip(&zip_path, &frontend)?;
        normalize_frontend_layout(&frontend);
        if !frontend.join("public/luatools.js").exists() {
            let _ = fs::remove_dir_all(&tmp);
            return Err("plugin.zip did not contain public/luatools.js.".into());
        }
        // Enable CEF remote debugging on Linux Steam.
        let marker = root.join(".cef-enable-remote-debugging");
        if !marker.exists() {
            let _ = fs::write(&marker, b"");
        }
        let manifest = json!({
            "Tag": latest.tag_name,
            "ZipSha": zip_sha,
            "LinuxCefInjection": true
        });
        let _ = fs::create_dir_all(&frontend);
        let _ = fs::write(
            Self::manifest_path(),
            serde_json::to_string_pretty(&manifest).unwrap_or_default(),
        );
        let _ = fs::remove_dir_all(&tmp);
        Ok(())
    }

    pub fn uninstall(&self) -> Result<(), String> {
        let frontend = Self::frontend_dir();
        if frontend.exists() {
            fs::remove_dir_all(&frontend).map_err(|e| e.to_string())?;
        }
        if let Some(marker) = self.cdp_marker_path() {
            let _ = fs::remove_file(marker);
        }
        Ok(())
    }
}

fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let out_path = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create(&out_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn normalize_frontend_layout(frontend: &Path) {
    if frontend.join("public").exists() {
        return;
    }
    let Ok(entries) = fs::read_dir(frontend) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && path.join("public").exists() {
            if let Ok(children) = fs::read_dir(&path) {
                for child in children.flatten() {
                    let cp = child.path();
                    let name = child.file_name();
                    let target = frontend.join(name);
                    if cp.is_dir() {
                        let _ = fs::rename(&cp, &target);
                    } else {
                        let _ = fs::copy(&cp, &target);
                    }
                }
            }
            let _ = fs::remove_dir_all(&path);
            break;
        }
    }
}

/// Helper used by tests / CLI to verify zip bytes look like zip.
pub fn is_zip_file(path: &Path) -> bool {
    http_util::is_zip(path)
}
