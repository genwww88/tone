#!/usr/bin/env bash
# Удалить Tone из ~/.local/bin и меню приложений. Настройки в ~/.config/ton остаются.
set -euo pipefail

DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
if [ -x "$DIR/unset-default.sh" ] && { [ -f "$HOME/.local/share/xdg-desktop-portal/portals/ton.portal" ] || [ -f "$HOME/.local/share/applications/ton.desktop" ]; }; then
  "$DIR/unset-default.sh" >/dev/null 2>&1 || true
fi

rm -f "$HOME/.local/bin/ton"
rm -f "$HOME/.local/share/applications/ton.desktop"
rm -f "$HOME/.local/share/icons/hicolor/scalable/apps/ton.svg"
rm -f "$HOME/.local/share/icons/hicolor/256x256/apps/ton.png"
update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
echo "Tone удалён. Настройки: ~/.config/ton/prefs.json, кэш: ~/.cache/ton."
