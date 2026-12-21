#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"

data="${XDG_DATA_HOME:-$HOME/.local/share}"
binary="$HOME/.local/lib/sys-dashboard/sys-dashboard"
launcher="$data/applications/sys-dashboard.desktop"
cargo build --locked --release
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/sys-dashboard" "$binary.new"
mv -f -- "$binary.new" "$binary"
for icon in assets/hicolor/*/apps/sys-dashboard.*; do
    install -Dm644 "$icon" "$data/icons/${icon#assets/}"
done
install -d "$data/applications"
awk -v bin="$binary" '/^Exec=/ {print "Exec=\"" bin "\""; next} {print}' sys-dashboard.desktop > "$launcher"
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -q -f -t "$data/icons/hicolor"
fi
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$data/applications"
fi
