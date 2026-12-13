#!/bin/sh
# Installs jbzdesktop for the current user (no root needed).
set -e
cd "$(dirname "$0")"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/256x256/apps"
install -m 755 jbzdesktop "$HOME/.local/bin/jbzdesktop"
install -m 644 jbzdesktop.png "$HOME/.local/share/icons/hicolor/256x256/apps/jbzdesktop.png"
sed "s|^Exec=.*|Exec=$HOME/.local/bin/jbzdesktop|" jbzdesktop.desktop > "$HOME/.local/share/applications/jbzdesktop.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$HOME/.local/share/applications" || true
echo "Installed. Find \"jbzdesktop\" in your app menu."
