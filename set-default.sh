#!/usr/bin/env bash
# Сделать Tone файловым менеджером по умолчанию (inode/directory)
# и бэкендом xdg-desktop-portal FileChooser (Hyprland / wlroots).
set -euo pipefail

DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
BIN="${TON_BIN:-$HOME/.local/bin/ton}"
if [ ! -x "$BIN" ]; then
  echo "Не найден $BIN — сначала выполните ./install.sh" >&2
  exit 1
fi

DESKTOP="$HOME/.local/share/applications/ton.desktop"
if [ -f "$DESKTOP" ] && ! grep -q '^MimeType=' "$DESKTOP"; then
  printf 'MimeType=inode/directory;\n' >> "$DESKTOP"
fi
if [ -f "$DESKTOP" ]; then
  update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
  xdg-mime default ton.desktop inode/directory
fi

# Портал FileChooser.
PORTAL_DIR="$HOME/.local/share/xdg-desktop-portal/portals"
SERVICE_DIR="$HOME/.local/share/dbus-1/services"
mkdir -p "$PORTAL_DIR" "$SERVICE_DIR"
cat > "$PORTAL_DIR/ton.portal" <<'PORTAL'
[portal]
DBusName=org.freedesktop.impl.portal.desktop.ton
Interfaces=org.freedesktop.impl.portal.FileChooser;
UseIn=wlroots;Hyprland;hyprland;sway;
PORTAL
cat > "$SERVICE_DIR/org.freedesktop.impl.portal.desktop.ton.service" <<SERVICE
[D-BUS Service]
Name=org.freedesktop.impl.portal.desktop.ton
Exec=$BIN --portal-service
SERVICE

# Конфигурация xdg-desktop-portal: для Hyprland используется hyprland-portals.conf.
CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/xdg-desktop-portal"
mkdir -p "$CFG_DIR"
CONF="$CFG_DIR/hyprland-portals.conf"
if [ ! -f "$CONF" ] && [ -f "$CFG_DIR/portals.conf" ]; then
  CONF="$CFG_DIR/portals.conf"
fi
if [ -f "$CONF" ]; then
  if [ ! -f "$CONF.ton-backup" ]; then
    cp "$CONF" "$CONF.ton-backup"
  fi
  if grep -q '^org\.freedesktop\.impl\.portal\.FileChooser' "$CONF"; then
    sed -i -E 's#^org\.freedesktop\.impl\.portal\.FileChooser.*#org.freedesktop.impl.portal.FileChooser = ton#' "$CONF"
  elif grep -q '^\[preferred\]' "$CONF"; then
    sed -i -E '/^\[preferred\]/a org.freedesktop.impl.portal.FileChooser = ton' "$CONF"
  else
    printf '\n[preferred]\norg.freedesktop.impl.portal.FileChooser = ton\n' >> "$CONF"
  fi
else
  cat > "$CONF" <<'CONF'
[preferred]
default = hyprland;gtk
org.freedesktop.impl.portal.FileChooser = ton
CONF
fi

# Qt-приложения с KDE-темой (например, Telegram) по умолчанию используют свой
# файловый диалог KDE и не обращаются к порталу. PLASMA_INTEGRATION_USE_PORTAL=1
# переключает их на xdg-desktop-portal (а значит, на Tone).
ENV_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/environment.d"
mkdir -p "$ENV_DIR"
cat > "$ENV_DIR/60-ton-portal.conf" <<'ENV'
PLASMA_INTEGRATION_USE_PORTAL=1
ENV
systemctl --user set-environment PLASMA_INTEGRATION_USE_PORTAL=1 2>/dev/null || true
if command -v dbus-update-activation-environment >/dev/null 2>&1; then
  dbus-update-activation-environment --systemd PLASMA_INTEGRATION_USE_PORTAL=1 >/dev/null 2>&1 || true
fi

# systemd-сервис бэкенда: dbus-broker на Arch не всегда видит ~/.local/share/dbus-1/services,
# поэтому дополнительно запускаем бэкенд как пользовательский сервис.
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
mkdir -p "$UNIT_DIR"
cat > "$UNIT_DIR/ton-portal.service" <<UNIT
[Unit]
Description=Tone file chooser portal backend
After=graphical-session.target

[Service]
Type=simple
ExecStart=$BIN --portal-service
Restart=on-failure

[Install]
WantedBy=default.target
UNIT
systemctl --user daemon-reload 2>/dev/null || true
systemctl --user enable ton-portal.service >/dev/null 2>&1 || true
systemctl --user restart ton-portal.service 2>/dev/null || true
systemctl --user restart xdg-desktop-portal.service 2>/dev/null || true

echo "Tone назначен по умолчанию:"
echo "  файловый менеджер: $(xdg-mime query default inode/directory 2>/dev/null || echo '?')"
echo "  FileChooser: ton ($CONF)"
echo "  portal: $PORTAL_DIR/ton.portal"
echo "  Qt/KDE (Telegram и др.): PLASMA_INTEGRATION_USE_PORTAL=1 (после перезахода в сессию; приложение нужно перезапустить)"
