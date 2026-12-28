#!/usr/bin/env bash
# Вернуть файловый менеджер и FileChooser к прежним настройкам.
set -euo pipefail

# Файловый менеджер: убираем привязку inode/directory из mimeapps.list.
for apps in "$HOME/.config/mimeapps.list" "$HOME/.local/share/applications/mimeapps.list"; do
  if [ -f "$apps" ]; then
    sed -i -E '/^inode\/directory=ton\.desktop;?$/d; s#(^\[Default Applications\]|^\[Added Associations\])##' "$apps" 2>/dev/null || true
    sed -i -E 's#ton\.desktop;##g; s#;ton\.desktop##g; s#^inode/directory=$##' "$apps" 2>/dev/null || true
    # Удаляем пустые строки inode/directory
    sed -i -E '/^inode\/directory=$/d' "$apps" 2>/dev/null || true
  fi
done
if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default org.gnome.Nautilus.desktop inode/directory 2>/dev/null || true
fi

rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/environment.d/60-ton-portal.conf"
systemctl --user unset-environment PLASMA_INTEGRATION_USE_PORTAL >/dev/null 2>&1 || true

systemctl --user disable --now ton-portal.service >/dev/null 2>&1 || true
rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/ton-portal.service"
systemctl --user daemon-reload >/dev/null 2>&1 || true

rm -f "$HOME/.local/share/xdg-desktop-portal/portals/ton.portal"
rm -f "$HOME/.local/share/dbus-1/services/org.freedesktop.impl.portal.desktop.ton.service"

CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/xdg-desktop-portal"
for CONF in "$CFG_DIR/hyprland-portals.conf" "$CFG_DIR/portals.conf"; do
  if [ -f "$CONF.ton-backup" ]; then
    mv "$CONF.ton-backup" "$CONF"
  elif [ -f "$CONF" ]; then
    sed -i -E '/^org\.freedesktop\.impl\.portal\.FileChooser = ton$/d' "$CONF" 2>/dev/null || true
  fi
done
systemctl --user restart xdg-desktop-portal.service 2>/dev/null || true
echo "Привязки Tone к файловому менеджеру и FileChooser сняты."
