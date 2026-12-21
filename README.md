# Steam Library (LuaTools backend) — Linux/Windows desktop app

A native Rust Steam library, depot and source manager built on
[GPUI](https://gpui.rs/) (`gpui-kit 0.7.1`) and the native Linux
[steam-freebooter](https://github.com/vynxc/steam-freebooter) backend.

The UI is **source-agnostic**: LuaTools is one connectable source (account,
manifests, DLC unlocks, usage limits) alongside Hubcap, extra manifest providers
and future launcher/store sources. It is no longer a LuaTools-branded egui app.
The old egui UI and the old in-Steam store plugin/CEF frontend were removed.

The new design is a Heronite-inspired dark glass desktop UI (ice-blue accent,
Cabin/Rubik typography, glass cards, pill buttons). It is written with
cross-platform GPUI primitives so Windows support can be added without a UI
rewrite. Screenshots of every page and a full design/data handoff live in
[`docs/ui-design-brief.md`](docs/ui-design-brief.md) and
[`docs/screenshots/`](docs/screenshots/).

## Features

- **Home** — library/Steam/loader/source status cards, recently added games with
  cached cover art, drag-and-drop `.lua`/`.manifest`/`.zip` installs.
- **Discover** — Steam search / App ID / link, game details, DLC depot info,
  featured top sellers & new releases, source availability and FastFetch.
- **Installed** — search, filters (type/genre/year/price/content), sorting,
  pagination, depots/DLC table, update/delete/open/steam links and per-game
  actions.
- **Depots** — Lua editor, manifest pin/disable toggles, saved variants/presets,
  steamcmd depot metadata (OS/language tags), public manifest fetching and
  DepotDownloaderMod content downloads.
- **Tools** — per-game Playtime, Achievements, Stats, Launch options and
  SteamStub DRM removal.
- **Steam** — steam-freebooter backend install/update/switch, SLSsteam and
  Custom modes, live `config.yaml` settings and entry flags.
- **Fixes** — Denuvo fix listings for installed and all games, with
  apply/revert and cached metadata.
- **Downloads** — active queue, pause/resume/retry/cancel/remove and history.
- **Sources** — connections for LuaTools, Hubcap, extra manifest source
  templates and Steam.
- **Settings** — Steam folder override, auto-update/FastFetch/donate keys, DNS
  mode, updates and links.
- **Local cloud saves** — steam-freebooter injector stores saves under
  `~/.config/steam-freebooter/cloudsave/<account>/<appid>/…` with a loopback
  HTTP blob server (no S3/remote cloud; local Steam AutoCloud RPC backend).
- **Local metadata & media cache** — details JSON, app list, cover/header art,
  featured lists, DLC info, fixes, depot metadata and configu are persisted so
  pages remain populated offline:
  - `~/.config/luatools/details/<appid>.json`
  - `~/.config/luatools/steam-applist.json`
  - `~/.config/luatools/cache/media/<sha256(url)>.img`
  - `~/.config/luatools/cache/metadata/{featured.json,dlc_<appid>.json,fixes_listings.json,fixes_<appid>.json,depots_<appid>.json}`

## Architecture

- `src/controller/` — UI-agnostic application logic and state:
  - `state.rs` — all page/UI state types (`Page`, `AddState`, `ManageState`,
    `BuildsState`, `ToolsState`, `FixesState`, `SourceRowView`, `ConfirmAction`, …)
  - `mod.rs` — `Controller`: core services, tokio runtime, background task queue,
    file watcher, startup tasks, cached image loading, drag/drop, startup URL
  - `actions.rs`, `actions_ext.rs` — refreshes, search, downloads, fixes, tools,
    mode, settings, sources and confirm flows
  - `util.rs` — pure helpers
- `src/ui/` — GPUI presentation only (no backend I/O):
  - `mod.rs` — `AppView`, sidebar/shell/backdrop, render loop polling controller
  - `theme.rs`, `widgets.rs`, `icons.rs`, `assets.rs`, `overlays.rs`
  - `pages/` — `home`, `add`, `manage`, `builds`, `tools`, `mode`, `fixes`,
    `downloads`, `sources`, `settings`
- Existing backend modules remain: `api`, `appinfo`, `auth`, `cache`, `config`,
  `core`, `depotdl`, `downloads`, `fixes`, `freebooter`, `gamestats`,
  `http_util`, `installer`, `lua`, `manifest`, `models`, `net`, `paths`,
  `playtime`, `settings`, `sources`, `steam`, `steamdata`, `steamstub`,
  `vault`, `cli`, `bridge`.

## Build

Requirements: Rust toolchain, a C linker, and Linux desktop development
libraries used by GPUI: `libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev
libx11-xcb-dev libwayland-dev libudev-dev libfontconfig-dev libfreetype-dev`
(plus fontconfig/freetype runtime libraries). On Arch/CachyOS install the
equivalent `libxkbcommon`, `libxcb`, `wayland`, `fontconfig`, `freetype2`
packages.

```bash
cargo build --release
./target/release/luatools
```

Install into `~/.local`:

```bash
./scripts/install.sh
```

The optional DepotDownloaderMod sidecar (`vendor/depotdownloader`, Linux x64
.NET 10+) is installed by `scripts/install.sh` into
`~/.local/share/luatools/depotdownloader`.

## Run & debug hooks

- `luatools` launches the GPUI GUI.
- `luatools <command>` runs the CLI (`steam`, `freebooter`, `auth`, `sources`,
  `search`, `details`, `add`, `list`, `remove`, `install`, `vault`, `fixes`,
  `dispatch`, `depot-download`, `launch`, `stats`, `stats-set`, `ach-set`,
  `serve`, `update-check`).
- Screenshot/design iteration env vars:
  - `LUATOOLS_START_PAGE=home|add|manage|builds|tools|mode|fixes|downloads|sources|settings`
  - `LUATOOLS_START_TOOL_TAB=playtime|achievements|stats|launch|drm`
  - `LUATOOLS_DEBUG_MODAL=onboarding|signin`
  - `LUATOOLS_FIXED_BOUNDS=1`, `LUATOOLS_DEBUG_BOUNDS=1`

## Attribution

- Theme/design language inspired by [Heronite](https://github.com/RafaelGoulartB/Heronite)
  (GPL-3.0-only); see [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md).
- Fonts: Cabin, Rubik, Noto Sans Mono (SIL OFL 1.1; bundled under
  `assets/fonts/`, license in `licenses/OFL-1.1.txt`).
- Icons: subset of Material Icons via `@mui/icons-material` (Apache-2.0 / MIT;
  license texts in `licenses/`).
- steam-freebooter injector: AGPL-3.0-or-later (`vendor/freebooter/`).
- DepotDownloaderMod: GPL-2.0 (`vendor/depotdownloader/`).
