#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

if [[ "${SKIP_BUILD:-0}" != "1" ]]; then
  cargo build --release
fi

prefix="${PREFIX:-$HOME/.local}"
bindir="$prefix/bin"
appdir="$prefix/share/applications"
icondir="$prefix/share/icons/hicolor/scalable/apps"

install -Dm755 target/release/luatools "$bindir/luatools"
install -Dm644 assets/luatools.svg "$icondir/luatools.svg"
install -Dm644 assets/luatools.desktop "$appdir/luatools.desktop"

# Bundle the DepotDownloaderMod sidecar (Linux x64, .NET 10+ runtime required).
if [[ -d vendor/depotdownloader ]]; then
  tool_dir="$prefix/share/luatools/depotdownloader"
  mkdir -p "$tool_dir"
  cp -r vendor/depotdownloader/. "$tool_dir/"
  chmod 755 "$tool_dir/DepotDownloaderMod" 2>/dev/null || true
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$appdir" >/dev/null 2>&1 || true
fi
if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default luatools.desktop x-scheme-handler/luatools >/dev/null 2>&1 || true
fi

echo "Installed LuaTools to $bindir/luatools"
echo "Desktop entry: $appdir/luatools.desktop"
case ":$PATH:" in
  *":$bindir:"*) ;;
  *) echo "Note: $bindir is not on PATH. Add it or run $bindir/luatools directly." ;;
esac
