//! Additional controller actions used by the desktop UI.
//!
//! Everything here mutates state or starts background work; the UI only calls
//! these methods and renders the resulting state.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use crate::appinfo;
use crate::config;
use crate::downloads::DownloadItemView;
use crate::freebooter;
use crate::installer::LuaInstaller;
use crate::models::*;
use crate::steam::{self};

use super::*;

impl Controller {
    // -----------------------------------------------------------------------
    // Auth / onboarding / modal helpers
    // -----------------------------------------------------------------------

    pub fn open_sign_in(&mut self, error: Option<&str>) {
        self.sign_in_open = true;
        self.sign_in_error = error.map(str::to_string);
    }

    pub fn close_sign_in(&mut self) {
        self.sign_in_open = false;
        self.sign_in_waiting = false;
    }

    pub fn start_discord_sign_in(&mut self) {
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
            Box::new(move |app: &mut Controller| {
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

    pub fn sign_out(&mut self) {
        self.core.auth.sign_out();
        self.update_auth_summary();
        self.usage = None;
        self.supporter = false;
        self.toast("Account", "Signed out.", false);
    }

    /// Best known header image for an app: cached Steam details first, then CDN fallback.
    pub fn game_header_url(&self, appid: i64) -> String {
        self.core
            .app_info
            .get_cached(appid)
            .and_then(|info| info.header_image)
            .filter(|url| !url.trim().is_empty())
            .unwrap_or_else(|| steam_header_url(&appid))
    }

    pub fn copy_notice(&mut self, value: &str) {
        self.toast("Copied", format!("App ID {value}"), false);
    }

    pub fn open_url(&self, url: &str) {
        let _ = steam::open_url(url);
    }

    pub fn reveal_path(&self, path: &std::path::Path) {
        let _ = steam::reveal_in_file_manager(path);
    }

    pub fn set_onboarding_recommended(&mut self, value: bool) {
        self.onboarding_apply_recommended = value;
    }

    pub fn skip_onboarding(&mut self) {
        self.onboarding_apply_recommended = false;
        self.finish_onboarding();
    }

    pub fn confirm_overwrite(&self, item_id: &str, ok: bool) {
        self.manager.confirm_overwrite(item_id, ok);
    }

    pub fn pending_overwrite(&self) -> Option<DownloadItemView> {
        self.manager
            .items()
            .into_iter()
            .find(|i| i.status == DownloadStatus::AwaitingConfirmation)
    }

    // -----------------------------------------------------------------------
    // Add page
    // -----------------------------------------------------------------------

    pub fn add_search_changed(&mut self, value: String) {
        self.add.search_text = value;
        if self.add.suppress_change {
            return;
        }
        let value = self.add.search_text.clone();
        self.on_add_search_changed(&value);
    }

    pub fn submit_add_search(&mut self) {
        let value = self.add.search_text.trim().to_string();
        if value.is_empty() {
            return;
        }
        if let Some(id) = extract_app_id_any(&value) {
            self.add.search_text = id.to_string();
            self.load_details_debounced(id.to_string(), 0);
        } else {
            self.add.results_open = false;
            self.start_search_now(value);
        }
    }

    pub fn start_search_now(&mut self, query: String) {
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
            Box::new(move |app: &mut Controller| {
                if app.add.search_gen != gen {
                    return;
                }
                app.add.searching = false;
                app.add.results_open = !filtered.is_empty();
                app.add.results = filtered;
            })
        });
    }

    pub fn set_add_fast_fetch(&mut self, fast: bool) {
        self.add.fast_fetch = fast;
        self.core.settings.set_fast_fetch(fast);
    }

    // -----------------------------------------------------------------------
    // Manage page
    // -----------------------------------------------------------------------

    pub fn ensure_manage_backfill(&mut self) {
        if self.manage.backfill_started || self.manage.games.is_empty() {
            return;
        }
        let missing: Vec<i64> = self
            .manage
            .games
            .iter()
            .filter(|g| self.core.app_info.get_filter_data(g.app_id).is_none())
            .map(|g| g.app_id)
            .collect();
        self.manage.backfill_started = true;
        if missing.is_empty() {
            return;
        }
        let core = self.core.clone();
        self.spawn(async move {
            core.app_info.backfill_full_details(missing, None).await;
            Box::new(|_app: &mut Controller| {}) as UiTask
        });
    }

    pub fn manage_refresh(&mut self) {
        self.manage.loading = true;
        self.manage.search.clear();
        self.refresh_manage();
    }

    pub fn manage_clear_filters(&mut self) {
        self.manage.clear_filters();
    }

    pub fn manage_set_page_size(&mut self, size: i32) {
        self.manage.page_size = size;
        self.core.settings.set_manage_page_size(size);
        self.manage.page = 0;
    }

    pub fn manage_select(&mut self, app_id: i64) {
        self.manage.selected = Some(app_id);
    }

    pub fn manage_prev_page(&mut self) {
        self.manage.page = self.manage.page.saturating_sub(1);
    }

    pub fn manage_next_page(&mut self) {
        self.manage.page += 1;
    }

    pub fn manage_update_game(&mut self, app_id: i64) {
        self.manage.selected = Some(app_id);
        self.navigate_add_with_appid(app_id, true);
    }

    pub fn manage_open_builds(&mut self, app_id: i64) {
        self.manage.selected = Some(app_id);
        self.builds.games = self.manage.games.clone();
        self.set_page(Page::Builds);
        self.select_builds_app(app_id);
    }

    pub fn manage_open_tools(&mut self, app_id: i64) {
        self.manage.selected = Some(app_id);
        self.tools.games = self.manage.games.clone();
        self.tools.selected = Some(app_id);
        self.set_page(Page::Tools);
        self.select_tool_game(app_id);
    }

    pub fn confirm_delete_lua(&mut self, app_id: i64, name: String) {
        self.confirm = Some(ConfirmDialog {
            title: "Remove lua file".into(),
            body: format!(
                "Remove '{name}' (App ID {app_id})?\n\nThis deletes its .lua file from the active lua folder. Depots and manifests already in Steam are not touched."
            ),
            confirm_label: "Delete".into(),
            action: ConfirmAction::DeleteLua(app_id, name),
        });
    }

    pub fn manage_filter_options(&self) -> (Vec<String>, Vec<String>, Vec<String>) {
        let mut types: BTreeSet<String> = BTreeSet::new();
        let mut genres: BTreeSet<String> = BTreeSet::new();
        let mut years: BTreeSet<i32> = BTreeSet::new();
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
            }
        }
        (
            types.into_iter().collect(),
            genres.into_iter().collect(),
            years.into_iter().rev().map(|y| y.to_string()).collect(),
        )
    }

    /// Filtered, sorted and paginated Manage games: `(page_games, total_results, total_pages)`.
    pub fn manage_visible_games(&mut self) -> (Vec<LuaTile>, usize, usize) {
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

        let total = filtered.len();
        let page_size = if self.manage.page_size <= 0 {
            total.max(1)
        } else {
            self.manage.page_size as usize
        };
        let total_pages = ((total + page_size - 1) / page_size).max(1);
        if self.manage.page >= total_pages {
            self.manage.page = total_pages - 1;
        }
        let page_games: Vec<LuaTile> = filtered
            .iter()
            .skip(self.manage.page * page_size)
            .take(page_size)
            .cloned()
            .collect();
        if self.manage.selected.is_none() {
            self.manage.selected = page_games.first().map(|g| g.app_id);
        }
        (page_games, total, total_pages)
    }

    // -----------------------------------------------------------------------
    // Downloads page
    // -----------------------------------------------------------------------

    pub fn download_cancel(&self, id: &str) {
        self.manager.cancel(id);
    }

    pub fn download_pause(&self, id: &str) {
        self.manager.pause(id);
    }

    pub fn download_resume(&self, id: &str) {
        self.manager.resume(id);
    }

    pub fn download_retry(&mut self, id: &str) {
        if let Some(new_id) = self.manager.retry(id) {
            self.watch_download(new_id);
        }
    }

    pub fn download_remove(&self, id: &str) {
        self.manager.remove(id);
    }

    pub fn confirm_clear_history(&mut self) {
        self.confirm = Some(ConfirmDialog {
            title: "Clear history?".into(),
            body:
                "Remove all entries from the download history? Downloaded files are not affected."
                    .into(),
            confirm_label: "Clear".into(),
            action: ConfirmAction::ClearHistory,
        });
    }

    // -----------------------------------------------------------------------
    // Settings page
    // -----------------------------------------------------------------------

    pub fn save_steam_override(&mut self) {
        let val = self.settings.steam_override_input.trim().to_string();
        self.core
            .settings
            .set_steam_path_override(if val.is_empty() { None } else { Some(val) });
        self.refresh_steam_info();
        self.rearm_file_watcher();
        self.refresh_home();
        self.refresh_manage();
    }

    pub fn reset_steam_override(&mut self) {
        self.settings.steam_override_input.clear();
        self.core.settings.set_steam_path_override(None);
        self.refresh_steam_info();
        self.rearm_file_watcher();
        self.refresh_home();
        self.refresh_manage();
    }

    pub fn open_stplug_dir(&self) {
        if let Some(root) = &self.steam_path {
            let _ = steam::reveal_in_file_manager(&PathBuf::from(root).join("config/stplug-in"));
        }
    }

    pub fn validate_hubcap_key(&mut self) {
        let key = self.settings.hubcap_key_input.trim().to_string();
        self.settings.hubcap_status = None;
        self.settings.hubcap_error = None;
        if !crate::api::HubcapService::is_valid_key_format(Some(&key)) {
            self.settings.hubcap_error = Some("That doesn't look like a valid key (smm_…).".into());
            return;
        }
        let core = self.core.clone();
        self.spawn(async move {
            let stats = core.hubcap.get_stats(&key).await;
            let key_for_save = key.clone();
            Box::new(move |app: &mut Controller| match stats {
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

    pub fn refresh_hubcap_stats(&mut self) {
        let Some(key) = self.core.settings.hubcap_api_key() else {
            return;
        };
        self.settings.hubcap_status = None;
        self.settings.hubcap_error = None;
        let core = self.core.clone();
        self.spawn(async move {
            let stats = core.hubcap.get_stats(&key).await;
            Box::new(move |app: &mut Controller| match stats {
                Some(stats) => {
                    app.settings.hubcap_status = Some(format!(
                        "{}/{} requests today",
                        stats.daily_usage, stats.daily_limit
                    ));
                }
                None => {
                    app.settings.hubcap_error = Some("Hubcap is unreachable.".into());
                }
            })
        });
    }

    pub fn clear_hubcap_key(&mut self) {
        self.settings.hubcap_key_input.clear();
        self.core.settings.set_hubcap_api_key(None);
        freebooter::clear_hubcap_key();
        self.settings.hubcap_status = None;
        self.settings.hubcap_error = None;
    }

    pub fn add_extra_source(&mut self) {
        let id = self.settings.extra_id.trim().to_string();
        let name = self.settings.extra_name.trim().to_string();
        let url = self.settings.extra_url.trim().to_string();
        if id.is_empty() && name.is_empty() {
            self.settings.extra_error = Some("Give the source an ID or display name.".into());
            return;
        }
        if url.is_empty() || !url.starts_with("http") {
            self.settings.extra_error =
                Some("URL template must start with http:// or https://".into());
            return;
        }
        let mut list = self.core.settings.extra_sources();
        let effective_id = if id.is_empty() { name.clone() } else { id };
        list.retain(|s| !s.id.eq_ignore_ascii_case(&effective_id));
        list.push(ExtraSourceConfig {
            id: effective_id,
            name: if name.is_empty() {
                self.settings.extra_id.trim().to_string()
            } else {
                name
            },
            url_template: url,
            requires_key: self.settings.extra_requires_key,
            key: Some(self.settings.extra_key.trim().to_string()).filter(|k| !k.is_empty()),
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

    pub fn clear_extra_sources(&mut self) {
        self.core.settings.set_extra_sources(Vec::new());
        self.toast("Extra sources", "Extra sources cleared.", false);
    }

    pub fn remove_extra_source(&mut self, idx: usize) {
        let mut list = self.core.settings.extra_sources();
        if idx < list.len() {
            let removed = list.remove(idx);
            self.core.settings.set_extra_sources(list);
            self.toast("Extra sources", format!("Removed {}.", removed.name), false);
        }
    }

    pub fn set_auto_update_apps(&mut self, value: bool) {
        self.core.settings.set_auto_update_apps(value);
    }

    pub fn set_fast_fetch(&mut self, value: bool) {
        self.core.settings.set_fast_fetch(value);
        self.add.fast_fetch = value;
    }

    pub fn set_donate_keys(&mut self, value: bool) {
        self.core.settings.set_donate_keys(value);
    }

    pub fn set_dns_mode(&mut self, mode: &str) {
        self.core.settings.set_dns_mode(mode);
    }

    pub fn check_for_updates(&mut self) {
        self.settings.update_status = Some("Checking for updates…".into());
        let core = self.core.clone();
        self.spawn(async move {
            let mut latest = None;
            for repo in config::GITHUB_RELEASES_REPOS {
                if let Some((owner, name)) = repo
                    .trim_start_matches("https://github.com/")
                    .split_once('/')
                {
                    if let Some(rel) =
                        crate::api::fetch_latest_release(&core.github, owner, name).await
                    {
                        if !rel.tag_name.is_empty() {
                            latest = Some(rel.tag_name);
                            break;
                        }
                    }
                }
            }
            Box::new(move |app: &mut Controller| {
                app.settings.about_latest = latest.clone();
                app.settings.update_status = Some(match latest {
                    Some(tag) => format!("Latest GitHub release: {tag}"),
                    None => "Couldn't reach GitHub. Check your connection and try again.".into(),
                });
            })
        });
    }

    // -----------------------------------------------------------------------
    // Mode page
    // -----------------------------------------------------------------------

    pub fn set_mode_setting_bool(&mut self, key: &'static str, value: bool) {
        freebooter::set_setting_bool(key, value);
        self.refresh_mode_status();
    }

    pub fn set_mode_log_level(&mut self, level: u8) {
        freebooter::set_setting_int("log_level", level as i64);
        self.refresh_mode_status();
    }

    pub fn set_mode_entry_flag(&mut self, app_id: i64, key: &'static str, enabled: bool) {
        freebooter::set_entry_flag(app_id, key, enabled);
        self.refresh_mode_status();
    }

    pub fn choose_mode(&mut self, mode: String) {
        self.core.settings.set_selected_mode(Some(mode.clone()));
        self.mode.loader =
            steam::detect_loader_hint(self.steam_path.as_deref().map(PathBuf::from).as_deref());
        let switch_to_freebooter = mode == "SteamFreebooter";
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
        if switch_to_freebooter {
            self.sync_freebooter_entries();
        }
    }

    pub fn uninstall_steam_freebooter(&mut self) {
        match freebooter::uninstall_public() {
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

    // -----------------------------------------------------------------------
    // Fixes page
    // -----------------------------------------------------------------------

    pub fn installed_lua_tiles(&self) -> Vec<LuaTile> {
        let Some(root) = self.core.valid_steam_root() else {
            return Vec::new();
        };
        let dir = self
            .core
            .lua_dir()
            .unwrap_or_else(|| steam::st_plug_in_dir(&root));
        LuaInstaller::enumerate_installed(&dir)
            .into_iter()
            .map(|(id, path)| LuaTile {
                app_id: id,
                name: self
                    .core
                    .app_list
                    .get_name(id)
                    .or_else(|| self.core.app_info.get_cached(id).map(|i| i.name))
                    .unwrap_or_else(|| format!("App {id}")),
                modified: std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
                badge: None,
                path,
            })
            .collect()
    }

    pub fn confirm_revert_fix(&mut self, app_id: i64, name: String, fix_id: String, title: String) {
        self.confirm = Some(ConfirmDialog {
            title: format!("Revert fix for {name}?"),
            body: format!(
                "Revert '{title}'? Modified files will be restored from backup and files added by the fix will be deleted."
            ),
            confirm_label: "Revert".into(),
            action: ConfirmAction::RevertFix {
                app_id,
                fix_id,
                game_name: name,
            },
        });
    }

    // -----------------------------------------------------------------------
    // Tools page
    // -----------------------------------------------------------------------

    pub fn tools_set_tab(&mut self, tab: ToolsTab) {
        self.tools.tab = tab;
    }

    pub fn tools_set_playtime_hours_input(&mut self, value: String) {
        self.tools.edit_hours = value;
    }

    pub fn tools_toggle_achievement(&mut self, api_name: &str, original: bool, value: bool) {
        if value == original {
            self.tools.achievement_edits.remove(api_name);
        } else {
            self.tools
                .achievement_edits
                .insert(api_name.to_string(), value);
        }
    }

    pub fn tools_bulk_achievements(&mut self, unlock: bool) {
        let Some(snapshot) = self.tools.snapshot.clone() else {
            return;
        };
        let search = self.tools.achievement_search.trim().to_lowercase();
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
            if unlock {
                if a.unlocked {
                    self.tools.achievement_edits.remove(&a.api_name);
                } else {
                    self.tools
                        .achievement_edits
                        .insert(a.api_name.clone(), true);
                }
            } else if !a.unlocked {
                self.tools.achievement_edits.remove(&a.api_name);
            } else {
                self.tools
                    .achievement_edits
                    .insert(a.api_name.clone(), false);
            }
        }
    }

    pub fn tools_has_stat_changes(&self) -> bool {
        self.build_stats_edit()
            .map(|e| !e.is_empty())
            .unwrap_or(false)
            || !self.tools.achievement_edits.is_empty()
    }

    pub fn tools_request_save_stats(&mut self) {
        let Some(app_id) = self.tools.selected else {
            return;
        };
        if !self.tools_has_stat_changes() {
            return;
        }
        match self.build_stats_edit() {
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

    pub fn tools_add_launch_option(&mut self) {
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

    pub fn tools_move_launch_option(&mut self, index: usize, up: bool) {
        if up {
            if index > 0 {
                self.tools.launch_edit.swap(index, index - 1);
            }
        } else if index + 1 < self.tools.launch_edit.len() {
            self.tools.launch_edit.swap(index, index + 1);
        }
    }

    pub fn tools_delete_launch_option(&mut self, index: usize) {
        if index < self.tools.launch_edit.len() && self.tools.launch_edit.len() > 1 {
            self.tools.launch_edit.remove(index);
        }
    }

    pub fn tools_save_launch_options(&mut self) {
        let Some(app_id) = self.tools.selected else {
            return;
        };
        let Some(state) = self.tools.launch_state.clone() else {
            return;
        };
        if self
            .tools
            .launch_edit
            .iter()
            .any(|o| o.executable.trim().is_empty())
        {
            self.tools.error = Some("Every launch option needs an executable.".into());
            return;
        }
        appinfo::LaunchOption::renumber(&mut self.tools.launch_edit);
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

    pub fn tools_restore_launch_confirm(&mut self) {
        let Some(app_id) = self.tools.selected else {
            return;
        };
        let store = appinfo::LaunchModStore::load();
        if let Some(original) = store.get(app_id as i32).map(|m| m.original.clone()) {
            self.confirm = Some(ConfirmDialog {
                title: "Restore original launch options?".into(),
                body: "This puts back the launch options as Steam had them and forgets your changes. Steam will be closed and reopened if it is running. Continue?".into(),
                confirm_label: "Restore original".into(),
                action: ConfirmAction::RestoreLaunch { app_id, original },
            });
        }
    }

    pub fn tools_restore_all_launch_confirm(&mut self) {
        self.confirm = Some(ConfirmDialog {
            title: "Restore all launch options?".into(),
            body: "This puts back Steam's original launch options for all games and forgets every change you made. Steam will be closed and reopened if it is running. Continue?".into(),
            confirm_label: "Restore all".into(),
            action: ConfirmAction::RestoreAllLaunch,
        });
    }

    pub fn tools_remove_steamstub_confirm(&mut self, app_id: i64, game_name: String) {
        self.confirm = Some(ConfirmDialog {
            title: "Remove SteamStub DRM?".into(),
            body: "LuaTools will scan every .exe under the game folder and unwrap SteamStub v3 protected binaries. Originals are backed up as *.steamstub-backup. Close the game before continuing.".into(),
            confirm_label: "Remove DRM".into(),
            action: ConfirmAction::RemoveSteamStub { app_id, game_name },
        });
    }

    // -----------------------------------------------------------------------
    // Depots / Builds page
    // -----------------------------------------------------------------------

    pub fn builds_choose_game(&mut self, app_id: i64) {
        self.builds.selected_variant = None;
        self.builds.selected_depots.clear();
        self.builds.manifest_status = None;
        self.select_builds_app(app_id);
    }

    pub fn builds_set_search(&mut self, value: String) {
        self.builds.search = value;
    }

    pub fn builds_update_editor_text(&mut self, text: String) {
        if self.builds.editor_text != text {
            self.builds.editor_text = text;
            self.builds.editor_dirty = true;
        }
    }

    pub fn builds_select_variant(&mut self, hash: Option<String>) {
        self.builds.selected_variant = hash;
    }

    pub fn builds_apply_selected(&mut self) {
        if let (Some(app_id), Some(hash)) =
            (self.builds.selected, self.builds.selected_variant.clone())
        {
            self.apply_variant(app_id, &hash);
        }
    }

    pub fn builds_rename_selected(&mut self) {
        let Some(app_id) = self.builds.selected else {
            return;
        };
        let Some(hash) = self.builds.selected_variant.clone() else {
            return;
        };
        let label = self.builds.preset_label.trim().to_string();
        let vault = self.core.vault();
        vault.rename(app_id, &hash, Some(&label));
        self.builds.status = Some("Preset renamed.".into());
        self.builds.preset_label.clear();
        self.reload_builds_app();
    }

    pub fn builds_delete_selected(&mut self) {
        let Some(app_id) = self.builds.selected else {
            return;
        };
        let Some(hash) = self.builds.selected_variant.clone() else {
            return;
        };
        let vault = self.core.vault();
        if vault.delete(app_id, &hash) {
            self.builds.status = Some("Preset deleted.".into());
            self.builds.selected_variant = None;
            self.reload_builds_app();
        } else {
            self.builds.error = Some("Can't delete the preset that's currently in use.".into());
        }
    }

    pub fn builds_toggle_manifest_pin(&mut self, depot_id: i64) {
        if self.builds.selected.is_none() {
            return;
        }
        self.builds.editor_text = toggle_manifest_pin_text(&self.builds.editor_text, depot_id);
        self.save_builds_editor(false);
    }

    pub fn builds_toggle_addappid(&mut self, depot_id: i64) {
        if self.builds.selected.is_none() {
            return;
        }
        self.builds.editor_text = toggle_addappid_text(&self.builds.editor_text, depot_id);
        self.save_builds_editor(false);
    }

    pub fn builds_toggle_depot_selection(&mut self, depot_id: i64) {
        if !self.builds.selected_depots.remove(&depot_id) {
            self.builds.selected_depots.insert(depot_id);
        }
    }

    pub fn builds_open_out_dir(&self) {
        let p = PathBuf::from(&self.builds.depot_out_dir);
        let _ = std::fs::create_dir_all(&p);
        let _ = steam::reveal_in_file_manager(&p);
    }

    pub fn builds_download_selected_depots(&mut self) {
        let (Some(app_id), Some(info)) = (self.builds.selected, self.builds.depot_info.clone())
        else {
            return;
        };
        if self.core.auth.is_guest() {
            self.open_sign_in(Some("Sign in to download depots."));
            return;
        }
        let selections: Vec<DepotSelection> = info
            .depots
            .iter()
            .filter(|d| self.builds.selected_depots.contains(&d.id))
            .filter_map(|d| {
                d.public_manifest_id.clone().map(|gid| DepotSelection {
                    depot_id: d.id,
                    manifest_id: Some(gid),
                    manifest_path: None,
                    size: d.size,
                    from_app_id: d.from_app_id,
                })
            })
            .collect();
        if selections.is_empty() {
            self.builds.error = Some("Select at least one depot with a public manifest.".into());
            return;
        }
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
