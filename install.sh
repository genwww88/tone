#!/usr/bin/env bash
# Сборка и установка Tone в меню приложений и ~/.local/bin/ton.
set -euo pipefail

DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
cd "$DIR"
export PATH="$HOME/.cargo/bin:$PATH"

echo "Сборка Tone (cargo build --release)…"
cargo build --release

BIN="$HOME/.local/bin/ton"
DESKTOP_DIR="$HOME/.local/share/applications"
ICON_SCALABLE="$HOME/.local/share/icons/hicolor/scalable/apps"
ICON_256="$HOME/.local/share/icons/hicolor/256x256/apps"
mkdir -p "$HOME/.local/bin" "$DESKTOP_DIR" "$ICON_SCALABLE" "$ICON_256"

install -m 755 target/release/ton "$BIN"
install -m 644 assets/icon.svg "$ICON_SCALABLE/ton.svg"
install -m 644 assets/icon-256.png "$ICON_256/ton.png"

cat > "$DESKTOP_DIR/ton.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Version=1.0
Name=Tone
GenericName=File Manager
Comment=Minimal file manager with a wallpaper-matched dark theme
Exec=$BIN %f
Icon=ton
Terminal=false
Categories=System;FileTools;FileManager;Utility;
MimeType=inode/directory;
Keywords=files;manager;wallpaper;theme;tones;
StartupNotify=true
StartupWMClass=ton
DESKTOP
chmod 644 "$DESKTOP_DIR/ton.desktop"

update-desktop-database "$DESKTOP_DIR" >/dev/null 2>&1 || true
gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
# Если Tone уже назначен окном выбора файла, перезапускаем его D-Bus-бэкенд,
# чтобы он работал с только что установленным бинарником.
if systemctl --user is-enabled ton-portal.service >/dev/null 2>&1; then
  systemctl --user restart ton-portal.service >/dev/null 2>&1 || true
fi
echo "Готово: Tone добавлен в меню приложений, команда — ton."
echo "Чтобы сделать Tone файловым менеджером и окном выбора файла по умолчанию: ./set-default.sh"
