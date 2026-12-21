# Steam Library — UI design brief & implementation handoff

This document is the handoff for redesigning the desktop UI. It describes the
product framing, the current GPUI implementation, every page and element, the
data each page renders, and the local metadata/media caches that keep pages
populated while offline.

Screenshots of every page live in [`docs/screenshots/`](screenshots/).
All screenshots are current GPUI builds (1280×850 client area plus window
decoration/shadow, captured at 1410×1008).

---

## 1. Product framing

- **Working title:** “Steam Library” (window title and sidebar mark). The
  binary/package is still `luatools` for compatibility.
- **Not a LuaTools-branded app anymore.** The UI is a source-agnostic Steam
  library / depot manager. **LuaTools is one connectable source** (account,
  manifests, DLC unlocks, usage limits) alongside Hubcap, extra manifest
  providers, and future launcher/store sources.
- **Local-first:** all metadata and images that can be fetched are persisted
  locally so pages still show names, cover art, descriptions, depots, fixes and
  featured items offline.
- **Cross-platform target:** Linux + Windows. The UI uses `gpui-kit = 0.7.1`
  (GPUI) with no OS-specific UI code. Steam paths/backends remain in the
  controller layer.
- **Design language:** Heronite-inspired glass desktop UI — deep slate
  background, translucent glass cards, ice-blue accent (`#a5dceb`), pill
  buttons, segmented pills, Rubik/Cabin typography, rounded 10–26px surfaces.
  A game’s header art is used as a dimmed backdrop when available, otherwise a
  subtle diagonal slate gradient is shown.

Screenshots:

| File | Page |
| --- | --- |
| `screenshots/01-home.png` | Home |
| `screenshots/02-discover.png` | Discover (featured / no selection) |
| `screenshots/03-discover-details.png` | Discover with game details |
| `screenshots/04-installed.png` | Installed (Manage) |
| `screenshots/05-depots.png` | Depots (Builds) |
| `screenshots/06-tools-playtime.png` | Tools → Playtime |
| `screenshots/07-tools-achievements.png` | Tools → Achievements |
| `screenshots/08-tools-stats.png` | Tools → Stats |
| `screenshots/09-tools-launch.png` | Tools → Launch options |
| `screenshots/10-tools-steamstub.png` | Tools → SteamStub |
| `screenshots/11-steam.png` | Steam (Mode / loader backend) |
| `screenshots/12-fixes.png` | Fixes |
| `screenshots/13-downloads.png` | Downloads |
| `screenshots/14-sources.png` | Sources (connections) |
| `screenshots/15-settings.png` | Settings |
| `screenshots/16-onboarding.png` | Onboarding modal |
| `screenshots/17-sign-in.png` | Sign-in modal |

---

## 2. Application shell

**Sidebar** (248px, fixed left, translucent dark fill, right hairline):

- Brand row: icon tile (accent-tinted rounded square with library icon),
  `Steam Library` heading, `Sources, depots & tools` subtitle.
- Navigation groups and items (icon tile 28px + title + 11px subtitle + active
  accent dot; active item uses accent tint):
  - **Library:** Home / Overview, Discover / Add games, Installed / Your luas,
    Depots / Manifests & presets.
  - **Workspace:** Tools / Stats & launch, Fixes / Game repairs, Downloads /
    Queue & history (shows active-download count pill).
  - **Connections:** Sources / Accounts & keys, Steam / Loader backend.
  - **App:** Settings / Behavior.
- Footer status card: Steam connected/not-found dot, game count, active loader
  mode name, account display name. Below it: `Steam Library` + version.
- Nav scrolls vertically when the window is short.

**Main area:** each page scrolls independently, content max width 1180px,
padding 28px horizontal / 22px top / 48px bottom. Pages start with a 28px
Rubik heading and 13px muted lead line.

**Overlays:** glass modals (radius 26, blurred-veil backdrop), toast bottom
right, onboarding/sign-in/overwrite/confirm dialogs.

---

## 3. Theme tokens & shared elements

Source: `src/ui/theme.rs`, `src/ui/widgets.rs`.

- Colors: page background `#07090c`; sidebar `rgba(13,17,23,.92)`; glass panel
  `rgba(19,24,33,.86)` / solid `rgba(20,25,34,.97)`; card fill white 4.5% /
  border white 7.5%; accent `#a5dceb`, accent hover `#cbeef8`, on-accent
  `#0c1a20`; primary text `#e8edf4`; muted `#9aa6b6`; dim `#8c97a8`; success
  `#94f1ab`; warning `#ebcb8b`; danger `#f2a5ad`.
- Fonts: body **Cabin**, headings **Rubik**, monospace **Noto Sans Mono**
  (bundled under `assets/fonts/`, OFL).
- Radii: card 16, modal 26, menu 14, item/input 10–12. Buttons are pills 36px
  (30px small). Toggles 40×24. Inputs 40px high, dark well fill with 1px
  border.
- Widgets: primary/glass/ghost/danger pill buttons, icon buttons, segmented
  pill tabs, toggle switches, small rounded checkbox, cards, captions,
  banners (error/success/info), status pills, progress bars, text inputs,
  textarea, search field.
- Icons: inline SVG subset under `assets/icons/` (Material/MUI icons subset;
  attribution in `THIRD-PARTY-NOTICES.md`).
- Text inputs use `gpui-component` `Input`/`Textarea` wrapped in the shared
  glass input surface.

---

## 4. Local metadata & media persistence

Implemented so pages remain useful offline and so the design can always show
cached art/metadata:

| Cache | Location | Written by |
| --- | --- | --- |
| Steam appdetails JSON (names, header image, genres, description, dev/pub, release date, metacritic, reviews, platforms, adult flag) | `~/.config/luatools/details/<appid>.json` | `SteamAppInfoCache::ensure_full_details` (existing cache, now also backfilled from Home) |
| Steam app-name list | `~/.config/luatools/steam-applist.json` | `SteamAppListCache` |
| Cover/header/featured images | `~/.config/luatools/cache/media/<sha256(url)>.img` | `Controller::request_image` (served from disk first, then downloaded and atomically saved) |
| Featured top sellers / new releases | `~/.config/luatools/cache/metadata/featured.json` | `Controller::set_page(Add)` |
| DLC depot info | `~/.config/luatools/cache/metadata/dlc_<appid>.json` | `Controller::fetch_sources` |
| Denuvo fixes listings | `~/.config/luatools/cache/metadata/fixes_listings.json` | `Controller::refresh_fix_listings` |
| Per-game fixes | `~/.config/luatools/cache/metadata/fixes_<appid>.json` | `Controller::select_fix_game` |
| steamcmd depot metadata (depots, OS/language tags, public manifest, build id, launch exes) | `~/.config/luatools/cache/metadata/depots_<appid>.json` | `SteamDepotInfo::get` |
| Steam-freebooter config | `~/.config/steam-freebooter/config.yaml` | `freebooter` sync + Steam page editors |
| Local cloud saves | `~/.config/steam-freebooter/cloudsave/<account>/<appid>/…` | injector local cloud backend |
| Auth / general cache / vault | `~/.config/luatools/auth.json`, `cache.json`, `luavault/` | existing services |

On Home refresh and Installed refresh, the controller prefetches all installed
games’ full details (if missing) and header images into the on-disk media
cache. When a header URL is unknown/404, `Controller::game_header_url` prefers
the cached Steam details `header_image` (shared.akamai URL), then falls back to
the standard CDN header URL. The UI shows a letter-monogram placeholder until an
image is available.

> Note: a small number of screenshots were captured after opening pages once;
> the cache now contains 33+ images and metadata files. Delete
> `~/.config/luatools/cache` to exercise a fresh first-run state.

---

## 5. Pages

### 5.1 Home (`Page::Home`, `src/ui/pages/home.rs`) — `01-home.png`

Purpose: at-a-glance library/source/Steam status and recent games.

Elements & data:
- Hero glass panel: headline “Your Steam library, organised.”, supporting copy,
  actions `Discover games` (primary), `Installed`, `Depots`; right-side counter
  = `home.game_count` (`N games in your library`).
- Four status cards (flex-wrap):
  - **Source:** LuaTools connected/not connected, today’s usage or
    `N / limit today`, supporter → `Unlimited`; click `Connections` card jumps
    to Sources.
  - **Steam:** Detected/Not found, effective Steam path.
  - **Loader:** selected mode display name (`steam-freebooter`, SLSsteam, etc.)
    and detected loader hint.
  - **Connections:** “Manage sources” shortcut card (LuaTools, Hubcap, extra
    providers).
- “Recently added” grid (up to 8 tiles): cover image (disk-cached), game name,
  `App <id>`, active variant badge; clicking opens Installed with that game
  selected. Empty state: “No games yet. Open Discover…”
- Drop hint card: “Drop files anywhere” with `.lua/.manifest/.zip` support.
  Actual drops call `Controller::handle_dropped_paths`.

Data: `home.recent: Vec<LuaTile>` (`app_id, name, path, badge, modified`),
`home.game_count`, `auth` snapshot, `usage`, `supporter`, `steam_found`,
`steam_path`, `mode.loader`, selected mode settings.

### 5.2 Discover / Add (`Page::Add`, `src/ui/pages/add.rs`) — `02`, `03`

Purpose: search Steam, inspect game/DLC, choose a source and download a `.lua`.

Elements & data:
- Search card: search input (`add.search_text`, placeholder “Enter App ID, paste
  a Steam link, or search by name…”), `Search` button; Enter submits. While
  searching: “Searching…”.
- Search results panel (if open and non-empty): clickable rows name + app id
  (`add.results: Vec<SteamSearchResult>`).
- Error banner (`add.error`), install status banner (`add.install_status`,
  `add.install_failed`).
- **No selection:** Featured sections “Top sellers” and “New releases”
  (`add.featured_top/new: Vec<SteamFeaturedItem>` with `id, name,
  large_capsule_image, kind`), 4-column wrapping cards with cached capsule art;
  clicking selects the game. Loading text while not loaded.
- **With details (`add.details: GameDetails`):**
  - Header card: 210×98 header image (cached), game name, DLC pill when
    `kind == dlc`, `App ID`, Copy button (clipboard + toast), genres, release
    date, `Fetch` / `Check DLC` button, FastFetch toggle + description
    (`add.fast_fetch`).
  - DLC state: loading text; DLC card with `dlc.name`, have/missing pills,
    help text mentioning daily limit, `Download .lua` button, scrollable depot
    rows (`DlcDepot { depot_id, language, oslist, included }` → HAVE/MISSING
    pill, depot id, `language · os` metadata).
  - Sources state: loading text; list of available sources
    (`add.sources: Vec<SourceRowView>`):
    `display_name`, `status` pill (available/unavailable/other), `needs_key`
    pill, `stats` or lock hint depending on `SourceKind` (Hubcap / HTTP
    template / LuaTools API), `Discord` button if `discord_url`, `Download`
    button when `can_download()`.
  - Featured cards and details are backed by disk metadata + image caches.

Actions: `add_search_changed`, `submit_add_search`, `select_search_result`,
`select_featured`, `fetch_sources`, `set_add_fast_fetch`,
`start_manifest_download`, `download_dlc`, `open_url`.

### 5.3 Installed / Manage (`Page::Manage`, `src/ui/pages/manage.rs`) — `04`

Purpose: browse installed Lua entries, inspect depots/DLC, jump to actions.

Elements & data:
- Toolbar card: search input (`manage.search`), `Filters` toggle button
  (shows `Filters •` when active), refresh icon button, total games count.
- Collapsible filter panel: segmented-pill groups for Type, Genre, Year, Price,
  Content, Sort by; options from cached filter data + fixed sets; page-size
  pills (12/24/48/All, persisted in settings); `Clear filters`; adult-hide note.
- Split layout:
  - Left list (300px): filtered/paged games (`LuaTile`), active accent
    background, name + variant badge + app id; Prev/Next pagination when
    `total_pages > 1`; loading/empty state with Discover CTA.
  - Right detail for selected game:
    - Header card: title, active variant label + PINNED pill, `App ID`, Copy
      button, Delete .lua button (confirm dialog), count line (`N depots · N
      DLC entries · active pins · commented pins · disabled`), cached header
      cover image, short description/developers/publishers/genres from cached
      appdetails, local lua path (mono), action row: Update / re-download,
      Depots, Tools, Open in Steam (`steam://rungameid/<id>`), Store page, Show
      .lua.
    - “Depots & DLC in this lua” card: scrollable table of
      `LuaEntry { id, key/manifest_id/commented_manifest_id, comment,
      size_on_disk }` with ID, TYPE pill (DEPOT/BASE/DLC), MANIFEST (yellow if
      pinned), COMMENTED manifest, COMMENT.
- Filtering/sorting/pagination lives in
  `Controller::manage_visible_games` and `manage_filter_options`.

### 5.4 Depots / Builds (`Page::Builds`, `src/ui/pages/builds.rs`) — `05`

Purpose: edit Lua text, manage manifest pins/variants, inspect Steam depot
metadata, fetch manifests and download depots.

Elements & data:
- Split layout:
  - Left list (270px): search input (`builds.search`) + game tiles
    (`LuaTile`), click selects game (resets variant/depot selection).
  - Right detail:
    - Header card: game name, app id, counts line, Show .lua button; variant
      pill strip (`LuaVariant { hash, kind, build_id, label, captured_at,
      source, manifest_ids, depot_count, dlc_count }`, active marked); Apply,
      Delete, preset-name input (`builds.preset_label`), Rename, Save as
      preset; error/success banners.
    - Lua editor card: title, UNSAVED pill when dirty, Save live lua button,
      help copy, 12-row textarea bound to `builds.editor_text`
      (`builds_update_editor_text` marks dirty).
    - Parsed entries card: rows from `LuaEntry` with
      Pinned/Auto/Latest button (toggles manifest pin), Disable / Enable button
      (toggles `addappid`), comment; disabled entries listed separately.
    - Steam depot metadata card: title, public build pill
      (`info.public_build_id`), Fetch selected manifests and Download selected
      depots buttons, Save-to input (`builds.depot_out_dir`) + Show folder,
      manifest status text, loading state, help text, launch executables line,
      scrollable depot table: checkbox, depot id (+ DLC/shared), size,
      OS/language (`steamcmd` `config.oslist`/language), public manifest id,
      IN LUA yes/missing pill. Data: `AppDepotInfo { app_id, depots:
      ContentDepot { id, size, dlc_app_id, is_shared, os, language,
      public_manifest_id, from_app_id }, dlc_ids, launch_exes,
      public_build_id }`.

### 5.5 Tools (`Page::Tools`, `src/ui/pages/tools.rs`) — `06`–`10`

Purpose: per-game maintenance tabs.

Shared: left game list (260px) from `tools.games`; selected game header card
with title, App ID, Steam account id, Installed shortcut; segmented tabs
Playtime / Achievements / Stats / Launch options / SteamStub; status/error
banners.

- **Playtime (`06`):** card with current playtime (`tools.playtime: Option<i32>`
  minutes → h/min), hours input (`tools.edit_hours`), Save button, Show file
  button (opens localconfig folder).
- **Achievements (`07`):** loading text; empty state; snapshot header
  (`snapshot.achievements.len()`), search input (`achievement_search`), `Unlock
  all`, `Lock all`, `Save changes` (disabled without changes), `Revert`;
  scrollable rows: small checkbox (protected disabled), name (success colour
  when effective), HIDDEN / PROTECTED pills, description, progress bar with
  value/max when `progress` exists, unlocked timestamp. Data:
  `AchievementInfo { api_name, stat_id, bit, name, description, hidden,
  protected, icon_url, icon_gray_url, unlocked, unlocked_at, group_id,
  progress }` and edit map `tools.achievement_edits`.
- **Stats (`08`):** loading/schema-missing/no-stats states; header with count,
  Save changes / Revert; scrollable rows with display name, API name and numeric
  input per `StatInfo { stat_id, api_name, display_name, is_float,
  default_value, protected, increment_only, value }`; edits in
  `tools.stat_inputs`.
- **Launch options (`09`):** loading; if Steam appinfo cache lacks the game:
  explanatory text + Refresh button. With state
  (`LaunchState { app_id, change_number, current, install_dir, is_modded }`):
  title + MODIFIED pill, Restore all games button, help copy, install path,
  `Add option`, `Save & apply`, `Restore original` (when modded); scrollable
  option cards (`LaunchOption { index, source_index, executable, arguments,
  working_dir, description, kind, os_list, os_arch, beta_key, owns_dlc }`)
  with Up/Down/Delete and bound inputs for all fields.
- **SteamStub (`10`):** card with title/description, backend detected/not
  installed line, install folder path, `.steamstub-backup` count, `Remove
  SteamStub DRM now` button (confirm dialog) or “Game folder not found”.

### 5.6 Steam / Mode (`Page::Mode`, `src/ui/pages/mode.rs`) — `11`

Purpose: loader backend selection and steam-freebooter configuration.

Elements & data:
- Info banner about the active loader/lua location.
- steam-freebooter card: title + pills (ACTIVE, DEV BUILD, BUNDLED RUNTIME,
  DETECTED, NOT INSTALLED, 64-BIT READY/MISSING), description, status line
  (`mode.sf_status: FreebooterStatus { installed, dev_layout, managed,
  has_injector_32/64, version, latest, update_available, offline, launcher,
  config }`), error banner; controls Switch to this, Check for updates,
  Install/Update/Reinstall/Uninstall (disabled note for dev build); path rows
  with Open buttons (launcher/data dir, injectors, lua folder, config, log).
- config.yaml card (when installed/config exists): switches for
  `disable_family_share_lock`, `play_not_owned_games`, `extended_logging`;
  log-level tabs 1–4; Hubcap/Ryuu key sync line; cloud RPC endpoint; Entries
  count and scrollable entries (`EntryInfo { id, name, is_steam,
  spacewar_fix, epic_fix, force_offline }`) with per-flag switches.
- Capabilities bullet card.
- SLSsteam card (detected/not found, Switch to this).
- Custom Unlocker card (Switch to this).

### 5.7 Fixes (`Page::Fixes`, `src/ui/pages/fixes.rs`) — `12`

Purpose: Denuvo fix listings and applied-fix management.

Elements & data:
- “My games” cards: fix listings filtered to installed luas; name, fix count,
  app id; click selects game.
- “All fixes” header + search input; wrapping grid of listing cards
  (`DenuvoGameListing { appid, name, header_image, fix_count, tags: DenuvoTag
  { id, name, slug, color } }`).
- Selected game card: name, App ID, Open store page; warning if not installed;
  fixes list: title, APPLIED pill (from `fixes.applied: Vec<AppliedFixIndexEntry
  { app_id, fix_id, game_name, install_dir, applied_at, file_count }>`), tag
  pills, description, Revert button or Fix / Manifest buttons. Data:
  `DenuvoFixesResponse { appid, name, header_image, fixes: DenuvoFix { id,
  title, description, tags, has_manifest, has_fix, manifest_filename,
  fix_filename, created_at } }`.
- Listings/fixes are cached on disk; offline falls back to cache.

### 5.8 Downloads (`Page::Downloads`, `src/ui/pages/downloads.rs`) — `13`

Purpose: active queue + recent history.

Elements & data:
- Queue cards (`DownloadItemView { id, kind, dedupe_key, app_id, title,
  subtitle, status, bytes_read, total_bytes, detail, message, installed_path,
  output_path, diff, job }`): title + status pill (QUEUED / DOWNLOADING /
  WAITING FOR YOU / INSTALLING / PAUSED / VERIFYING / DONE / FAILED /
  CANCELLED), subtitle, progress bar + bytes or detail text, message; actions
  Cancel / Pause / Resume / Retry / Remove / Show in folder depending on state.
- History header + Clear history button; history cards
  (`DownloadHistoryRecord { id, kind, app_id, title, subtitle, bytes, status,
  message, completed_at_ms, reveal_path }`) with status pill, subtitle/kind,
  message, bytes, Show button.
- Empty states for queue/history.

### 5.9 Sources (`Page::Sources`, `src/ui/pages/sources.rs`) — `14`

Purpose: source-agnostic connections page. **LuaTools is one card here.**

Elements & data:
- **LuaTools source card:** icon, title, description “Manifest source, DLC
  unlocks and usage limits”, CONNECTED/NOT CONNECTED pill. Signed-in view:
  display name/email, usage (supporter → Unlimited), Disconnect button,
  bot-provisioned info banner. Guest view: Connect with Discord button, code
  redemption input + Redeem button, error banner.
- **Hubcap source card:** icon, title, description, CONNECTED/NOT CONFIGURED
  pill, masked API-key input, Validate & Save / Refresh / Clear / Get a key,
  status/error text.
- **Extra manifest sources card:** list of configured sources
  (`ExtraSourceConfig { id, name, url_template, requires_key, key,
  discord_url }`) with Remove; divider; Add provider form: ID, Display name,
  API key (masked), Discord URL, URL template, Requires key switch, error
  banner, Add source / Clear all.
- **Steam connection summary card:** detected/not found + path, Steam settings
  shortcut.
- All inputs are bound to controller state; LuaTools sign-in state is shared
  with Settings/overlays.

### 5.10 Settings (`Page::Settings`, `src/ui/pages/settings.rs`) — `15`

- Steam location card: auto-detected path/status, override input, Save, Reset
  to auto, stplug-in path + Open.
- Behavior card: switches for Auto update apps, FastFetch, Donate decryption
  keys with descriptions.
- DNS resolution card: segmented tabs Automatic / Always use Cloudflare / Use
  system DNS only + explanation.
- About card: app version, Check for updates, update status line, note that
  LuaTools-compatible backend is one source and steam-freebooter is the loader;
  links lua.tools, Discord, Source.

### 5.11 Overlays

- **Onboarding modal (`16`):** welcome copy; LuaTools source connect row
  (Connected or Sign in button); Recommended setup card with Yes please / No
  thanks segmented pills; footer `Skip for now` + `Let's go!`.
- **Sign-in modal (`17`):** description, `Continue with Discord` (or waiting
  state), divider, code input + `Redeem`, error banner, Close button.
- **Overwrite dialog:** appears when a download needs overwrite confirmation;
  title “Replace '<file>'?”, diff explanation, Added/Removed entries from
  `LuaDiff` (`id, has_key, manifest_id, comment`), Replace / Skip.
- **Confirm dialog:** generic title/body/confirm label + Cancel/Confirm danger
  button; used for deleting luas, reverting fixes, clearing history, saving
  stats when Steam must restart, restoring launch options, removing SteamStub.
- **Toast:** bottom-right glass card, title + body, error/success styling,
  auto-dismiss (4s/6s).

---

## 6. Architecture (post-rewrite)

- `src/controller/` — **all UI-agnostic logic and state**
  - `state.rs`: `Page`, `Toast`, `LuaTile`, `SourceRowView`, per-page states,
    `ConfirmAction/Dialog`, etc.
  - `mod.rs`: `Controller` (owns `AppCore`, `DownloadManager`, tokio runtime,
    task channel, watcher, cached image bytes) + `Controller::new/poll/spawn`,
    startup tasks, file watcher, startup URL handling, page switching, image
    fetch/disk cache, dropped paths.
  - `actions.rs` / `actions_ext.rs`: refreshes, search, downloads, vault,
    stats, fixes, mode, settings, sources and confirm actions.
  - `util.rs`: formatting/parsing/helpers.
- `src/ui/` — **pure GPUI presentation**
  - `mod.rs`: `run`, `AppView` shell/sidebar/backdrop, timer tick polling
    controller tasks, screenshot/debug env hooks.
  - `inputs.rs`: `InputState`/`TextareaState` binding to controller fields.
  - `theme.rs`, `widgets.rs`, `icons.rs`, `assets.rs`, `overlays.rs`.
  - `pages/*.rs`: one file per page.
- Old egui/eframe `src/gui/mod.rs` was deleted. The old in-Steam store-page
  plugin/CEF injection UI (`src/plugin.rs`, `src/cef.rs`, GUI page, startup
  injector/bridge, local plugin frontend files, CEF debug marker) was removed.
- Debug/screenshot env hooks in `ui::run`:
  - `LUATOOLS_START_PAGE=home|add|manage|builds|tools|mode|fixes|downloads|sources|settings`
  - `LUATOOLS_START_TOOL_TAB=playtime|achievements|stats|launch|drm`
  - `LUATOOLS_DEBUG_MODAL=onboarding|signin`
  - `LUATOOLS_DEBUG_BOUNDS=1`, `LUATOOLS_FIXED_BOUNDS=1`

---

## 7. Known rough edges / suggestions for the redesign AI

- Fixes “My games” cards currently stretch full width (`card()` has `w_full`);
  could become compact cards or a horizontal strip.
- Discover details view only shows sources after clicking `Fetch`; could
  auto-fetch on selection.
- Tools → Launch shows “no cached info” unless Steam’s appinfo cache is
  populated (expected, but a richer empty state with instructions could help).
- Backdrop art uses the currently selected/recent game header with a dark
  gradient; could be blurred or use a softer scrim.
- Sidebar has 10 items; at short window heights it scrolls, could be regrouped.
- Header/window brand is a neutral working title (“Steam Library”); easy to
  rename once the product name is decided.
- All data fields are accessible from `Controller` public state; use
  `docs/screenshots/` + this document as the visual/data spec for redesign.
