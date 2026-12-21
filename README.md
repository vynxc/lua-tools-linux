# LuaTools — Linux native port

A lightweight, Linux-native port of [LuaTools](https://lua.tools/) 1.3.4, built around the
native Rust [steam-freebooter](https://github.com/vynxc/steam-freebooter) loader/DRM
backend. It reuses the same LuaTools account, Supabase auth, backend endpoints, manifest
sources, daily limits and Hubcap key support as the Windows build, while integrating
directly with a Linux Steam installation.

Built with Rust + `egui`/`eframe` (`glow` renderer). A single native binary with no
Wine and no embedded browser runtime; the GUI and all LuaTools/steam-freebooter logic
run in-process. The optional DepotDownloaderMod sidecar (the only .NET component) is
used solely for depot content downloads.

> Unofficial community port reconstructed from the shipped 1.3.4 Windows build. It is
> not affiliated with lua.tools or Valve. Use it responsibly and respect the licences of
> the software you use it with.

## Features

| Area | Status |
| --- | --- |
| **Auth** | Same LuaTools auth: Discord OAuth PKCE on `localhost:53789`, bot code redemption (`/login` in Discord + `/api/auth/code/redeem` + Supabase `magiclink`), refresh-token rotation, same Supabase project/anon key. Token file `auth.json` is mode `0600` instead of Windows DPAPI. |
| **Onboarding** | First-run welcome flow: Discord sign-in, recommended settings (`steam-freebooter` + FastFetch), plugin install. |
| **Home** | Account/usage, Steam status, detected/selected mode, plugin status, recently added games with cover art, protocol URLs (`luatools://game|install|install/silent|manage|fix/<appid>`), drag-and-drop installs. |
| **Add** | Steam store search, featured Top Sellers/New Releases, game details + cover, source availability (lua.tools backend + Hubcap), FastFetch, overwrite diff preview, DLC info + `.lua` generation, direct `.lua`/`.manifest`/`.zip` install. |
| **Manage** | Installed luas, parsed depots/DLC/pins, cover/overview/details, type/genre/year/price/content filters, adult hiding, sorting (recent/name/release/Metacritic/reviews), configurable page size + pagination, background Steam appdetails backfill, delete, re-download, open store/Steam, show `.lua`, jump to Depots/Tools. |
| **Depots** | Lua editor, lock/unlock `setManifestid`, enable/disable `addappid`, default/build/preset variants, apply/save/rename/delete presets, steamcmd depot metadata, public manifest fetching, and **content downloads via bundled DepotDownloaderMod** with progress, pause/resume, cancel, retry and history. |
| **Tools** | Per-game tabs: **Playtime** editor, **Achievements** editor (search, unlock/lock all, protected/hidden, progress bars, save/revert), **Stats** editor, **Launch options** editor (add/delete/reorder/apply/restore individual or all, backed up `appinfo.vdf`), and **DRM / SteamStub** (runs the embedded `sf-steamstub`-derived SteamStub v3 unpacker on demand with `.steamstub-backup` originals). |
| **Fixes** | Denuvo listings, manifests, file fixes with backups, conflict-safe revert and applied-fix index. |
| **Mode** | First-class `steam-freebooter` integration (dev build and public layout): never overwrites an existing dev build, falls back to the public Linux release only when nothing is installed, edits `config.yaml` Settings (family-share lock, play-not-owned, logging) and per-entry `spacewar_fix` / `epic_fix` / `force_offline` flags live, shows launcher/config/lua/log/cloud paths, and also supports `SLSsteam` and Custom Unlocker. |
| **Plugin** | Downloads official `plugin.zip` (`madoiscool/LTSP`), injects `luatools.js` into Steam store tabs via CEF remote debugging, runs the local bridge (`127.0.0.1:6767` plus in-process dispatch when occupied), and **live-reloads** `luatools.js` into open store tabs when the frontend changes. |
| **Live reload** | Filesystem watcher refreshes Home/Manage/Depots/Fixes/Mode automatically when lua files, vault variants, plugin files or steam-freebooter `config.yaml` change (including external changes by steam-freebooter/editors), and re-arms itself when the lua folder is created later. |
| **Downloads** | Concurrent queue, progress, pause/resume for depot jobs, cancel/retry/remove, overwrite confirmation, persistent history (last 100), reveal in folder. |
| **Settings** | Account, Steam folder override, Hubcap key validation + sync into steam-freebooter `config.yaml`, optional extra manifest-source URL templates (`{appid}`/`{key}`), auto-update-apps, FastFetch, donate keys, Cloudflare DoH (`Auto`/`Always`/`Never`), update check. |
| **CLI** | `steam`, `freebooter`, `auth`, `search`, `details`, `sources`, `add`, `list`, `remove`, `install`, `vault`, `fixes`, `plugin`, `dispatch`, `depot-download`, `launch`, `stats`, `stats-set`, `ach-set`, `serve`, `update-check`. |

### steam-freebooter integration (native Linux backend)

`steam-freebooter` is the Rust replacement for the Windows BetterSteamTools/OpenSteamTool unlocker plus Steamless/SteamAutoCrack/CloudRedirect:

- **Layout detection**: external/dev builds (`~/.local/share/steam-freebooter/bin/freebooter-steam` + `libfreebooter_injector.so`) and legacy public builds (`lib32/sf-injector.so` + `steam-freebooter-steam`) are detected. LuaTools never installs over an external dev build; if none is present it installs/updates its **bundled updated 64-bit SteamRT3 runtime** (`vendor/freebooter/lib64/libfreebooter_injector.so`, built from the local `freebooter-core` rewrite) and replaces the old 32-bit public fallback. The Mode page shows 64-bit/32-bit injector readiness and launcher/config/lua paths.
- **Steam launch/restart**: every restart path (launch-options apply, playtime save, plugin install, Tools actions, the top-bar restart button) prefers `bin/freebooter-steam`, so Steam always starts injected. The updated 64-bit injector handles current SteamRT3 (`steamrt64/steam` under pressure-vessel via `pv-run.sh`) as well as the legacy 32-bit client path.
- **Loader-aware files**: with steam-freebooter active, luas go to `~/.config/steam-freebooter/lua`; `SLSsteam` / `Custom` use `<Steam>/config/stplug-in`. Manifests go to `<Steam>/depotcache/`; the lua dialect matches OpenSteamTool/LuaLoader/steam-freebooter.
- **`config.yaml` sync**: adding/removing/unlocking a game in the GUI, CLI or plugin bridge mirrors its `kind: steam` entry in `Entries` (preserving flags and non-steam entries), and changing the Hubcap key updates `Settings.hubcap_api_key`. Live edits in Mode cover `disable_family_share_lock`, `play_not_owned_games`, `extended_logging`, `log_level` and per-entry flags.
- **SteamStub DRM removal**: the minimal `sf-steamstub` unpacker from steam-freebooter is embedded (`src/steamstub`, AGPL-3.0-or-later) and exposed under Tools -> DRM / SteamStub (`luatools freebooter remove-steamstub`). steam-freebooter also runs it automatically on startup/launch; `.steamstub-backup` copies are kept.
- **Cloud / tickets / EOS / offline achievements**: handled by steam-freebooter itself; Mode shows the cloud RPC endpoint (`SF_CLOUD_BASE_URL`, default `https://cloud.steam.syek.tech`) and config status. No Windows CloudRedirect/LuaCloud DLL is needed.
- **Live reload**:
  - steam-freebooter hot-reloads `~/.config/steam-freebooter/lua` and `config.yaml`; LuaTools watches the same folders (vault, plugin, config) and refreshes its views automatically.
  - Added a 64-bit `BuildDepotDependency` hook so Lua manifest pins/sizes are applied to Steam's download depot list at install time (fixes wrong/0-byte download sizes for pinned manifests).
  - New or removed games while Steam is running trigger a prominent "Restart Steam now" banner/prompt in LuaTools (and an automatic restart prompt after LuaTools finishes installing a game) so Steam reloads appinfo, manifests and depot keys cleanly instead of showing Play with missing files / downloading 0 bytes. LuaTools UI refresh and plugin JS live reload remain seamless without restart.
  - Editing/replacing `plugin/luatools.js` reloads open Steam store tabs and reinjects the new script.
- **CEF debugging port**: probes steam-freebooter's recorded port (`~/.local/share/steam-freebooter/cef-debug-port` or `SF_CEF_REMOTE_DEBUGGING_PORT`) and Steam's default 8080, using whichever actually answers `/json` so stale port files from older Steam clients don't break store-page injection.
- **Steam discovery**: `STEAM_DIR`, `STEAM_ROOT`, `STEAM_COMPAT_CLIENT_INSTALL_PATH`, `~/.local/share/Steam`, `~/.steam/steam`, `~/.steam/root`, Flatpak paths, `$XDG_DATA_HOME/Steam`.
- **Plugin loader**: CEF injection replaces the Windows `winmm.dll` loader; no Windows DLL is written into Steam. Install creates `.cef-enable-remote-debugging`; restart Steam once after install/update.
- **Depot downloader**: `vendor/depotdownloader/` contains a Linux x64 build of [SteamAutoCracks/DepotDownloaderMod](https://github.com/SteamAutoCracks/DepotDownloaderMod) (GPL-2.0, license included). It requires the .NET 10+ runtime (`dotnet` on `PATH`); `scripts/install.sh` installs the sidecar into `~/.local/share/luatools/depotdownloader`.

## Build

Requirements: Rust toolchain (tested with 1.98), a C linker, and the usual Linux desktop
libraries available at runtime (X11 or Wayland, OpenGL / Mesa). On Arch/CachyOS:

```bash
cargo build --release
./target/release/luatools
```

The release profile is size-optimised (`opt-level = "z"`, LTO, stripped); the stripped
binary is about 25 MB including the embedded 6.4 MB updated 64-bit steam-freebooter
injector (`vendor/freebooter/lib64/libfreebooter_injector.so`).

Install into `~/.local` (binary, icon, desktop entry and `luatools://` scheme handler):

```bash
./scripts/install.sh
```

Use `PREFIX=/usr/local ./scripts/install.sh` for a system-wide install or `SKIP_BUILD=1`
to reuse an existing release build.

### Run

```bash
# GUI
./target/release/luatools

# Protocol URL
./target/release/luatools "luatools://game/730"
```

Optional environment variables:

- `LUATOOLS_CONFIG_DIR` — config/data directory (default `~/.config/luatools`)
- `LUATOOLS_VAULT_DIR` — lua vault directory (default `<config>/luavault`)
- `STEAM_DIR` — Steam root override (also settable in Settings)
- `LUATOOLS_STEAM_DIR` — same

## CLI examples

```bash
luatools steam                     # detected Steam + libraries + installed luas
luatools freebooter status         # steam-freebooter backend, config entries/settings, paths
luatools freebooter sync           # mirror luas + Hubcap key into config.yaml
luatools freebooter install-bundled # install/upgrade the bundled 64-bit SteamRT3 runtime (never overwrites an external dev build)
luatools freebooter set log_level 3
luatools freebooter flag 730 spacewar_fix true
luatools freebooter remove-steamstub 730   # run SteamStub unpacker now
luatools auth status               # account + daily usage
luatools auth code A3X9K2          # redeem Discord /login code
luatools auth login                # browser OAuth PKCE
luatools search "counter strike"
luatools details 730
luatools sources 730
luatools add 730 --source Luie
luatools list
luatools install 730.zip
luatools vault 730
luatools fixes 730
luatools plugin status|install|uninstall
luatools dispatch GET /has/730     # exercise the in-process plugin bridge
luatools dispatch POST /add-source/730 '{"source":"Luie"}'
luatools depot-download <appid> <depot> <manifest> <outDir>
luatools launch 730                # read launch options from appinfo.vdf
luatools stats 1808500             # schema/achievements/stats summary
luatools stats-set <appid> <stat> <value>
luatools ach-set <appid> <api_name> true
luatools serve                     # optional HTTP bridge on 127.0.0.1:6767
```

`luatools add` is non-interactive (no overwrite preview); the GUI shows the overwrite
diff modal.

## Configuration files

All under `~/.config/luatools` (or `LUATOOLS_CONFIG_DIR`):

- `auth.json` (0600) — Supabase access/refresh tokens + profile
- `settings.json` — Steam override, mode, Hubcap key, FastFetch, AutoUpdate, DonateKeys,
  DNS mode, page sizes, optional `ExtraSources` URL templates
- `cache.json` — download history, loaded/donated/hardware app ids, Steam API rate window
- `luavault/<appid>/index.json` + `<hash>.lua` — variants/presets
- `details/<appid>.json` — cached Steam appdetails
- `steam-applist.json` — Steam app name cache (14 days)
- `plugin/` — installed LuaTools store-page frontend
- `applied-fixes.json` — index of applied Denuvo fixes
- `launchmods.json` — original/desired launch-option overrides for restore/drift detection
- `depotdownloader/` — sidecar copy fallback (normally `vendor/depotdownloader` or installed share dir)

## How this port was reconstructed

REA (`rea-agents` 6.7.0) was used first for managed static inspection of the shipped
`LuaTools.dll` (`rea-dotnet-static` provider): artifact identity, 865 types / 6,384
methods, P/Invoke boundaries, ldstr strings and call edges. The managed assembly was then
decompiled to C# for service logic and ported module by module.

See [`docs/rea-evidence.md`](docs/rea-evidence.md) for exact commands, evidence IDs,
digests and findings.

## Tests

```bash
cargo test
```

18 unit tests cover the Lua parser/diff, manifest metadata + key check, installer zip
extraction, VDF key extraction, playtime editing, PKCE/auth pages, binary KeyValue stats
round-trip, appinfo launch-options read/write for appinfo v27/v28/v29, steam-freebooter
YAML entry/settings sync, extra source templates, and the plugin bridge dispatch contract (all `/has`, `/add-status`,
`/download-status`, `/loaded-apps`, `/api-list`, `/icon`, `/remove`, `/open-url`, 404/400
validation routes, both in-process and over a raw loopback HTTP connection).
