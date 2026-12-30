#!/usr/bin/env bash
set -euo pipefail

BIN_DIR="${HOME}/.local/bin"
APPS_DIR="${HOME}/.local/share/applications"
COLORS_DIR="${HOME}/.local/share/color-schemes"
ICONS_DIR="${HOME}/.local/share/icons/hicolor/256x256/apps"
SYSTEMD_DIR="${HOME}/.config/systemd/user"

run_qdbus() {
  for bin in qdbus6 qdbus-qt6 qdbus; do
    if command -v "$bin" >/dev/null 2>&1; then
      "$bin" "$@"
      return $?
    fi
  done
  return 1
}

echo "==> [1/4] Menghentikan layanan AWAKEN & memulihkan panel KDE Plasma..."
systemctl --user disable --now awaken-desktop.service >/dev/null 2>&1 || true
if [ -x "${BIN_DIR}/awaken-desktop" ]; then
  "${BIN_DIR}/awaken-desktop" --restore-taskbar || true
fi

echo "==> [2/4] Memulihkan skema warna Breeze Dark & file manager default..."
if command -v plasma-apply-colorscheme >/dev/null 2>&1; then
  plasma-apply-colorscheme BreezeDark || true
fi
if command -v xdg-mime >/dev/null 2>&1; then
  PREV_FM="org.kde.dolphin.desktop"
  LATEST_BACKUP="$(ls -dt "${HOME}/.config/awaken-kde-backup-"* 2>/dev/null | head -n 1 || true)"
  if [ -n "$LATEST_BACKUP" ] && [ -s "${LATEST_BACKUP}/prev-file-manager.txt" ]; then
    PREV_FM="$(cat "${LATEST_BACKUP}/prev-file-manager.txt" | tr -d '[:space:]')"
  fi
  xdg-mime default "${PREV_FM:-org.kde.dolphin.desktop}" inode/directory >/dev/null 2>&1 || true
fi

echo "==> [3/4] Menghapus berkas & aturan KWin AWAKEN..."
if command -v kwriteconfig6 >/dev/null 2>&1 && command -v kreadconfig6 >/dev/null 2>&1; then
  EXISTING_RULES="$(kreadconfig6 --file kwinrulesrc --group General --key rules 2>/dev/null || true)"
  KEPT_RULES=()
  IFS=',' read -ra RAW_RULES <<< "$EXISTING_RULES"
  for r in "${RAW_RULES[@]}"; do
    r="${r//[[:space:]]/}"
    if [ -n "$r" ] && [ "$r" != "awaken-console" ] && [ "$r" != "awaken-explorer" ]; then
      KEPT_RULES+=("$r")
    fi
  done
  RULES_CSV="$(IFS=','; echo "${KEPT_RULES[*]}")"
  kwriteconfig6 --file kwinrulesrc --group General --key count "${#KEPT_RULES[@]}"
  kwriteconfig6 --file kwinrulesrc --group General --key rules "$RULES_CSV"
  for grp in "awaken-console" "awaken-explorer"; do
    for key in Description wmclass wmclassmatch placement placementrule; do
      kwriteconfig6 --file kwinrulesrc --group "$grp" --delete --key "$key" >/dev/null 2>&1 || true
    done
  done
  for desk in "awaken-launcher.desktop" "awaken-start-menu.desktop" "awaken-desktop.desktop" "awaken-explorer.desktop"; do
    kwriteconfig6 --file kglobalshortcutsrc --group services --group "$desk" --delete --key "_launch" >/dev/null 2>&1 || true
    kwriteconfig6 --file kglobalshortcutsrc --group "$desk" --delete --key "_launch" >/dev/null 2>&1 || true
  done
  kwriteconfig6 --file kglobalshortcutsrc --group services --group "org.kde.dolphin.desktop" --delete --key "_launch" >/dev/null 2>&1 || true
  kwriteconfig6 --file kwinrc --group "ModifierOnlyShortcuts" --delete --key "Meta" >/dev/null 2>&1 || true
  kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
  run_qdbus org.kde.KWin /KWin reconfigure >/dev/null 2>&1 || true
fi
rm -f \
  "${SYSTEMD_DIR}/awaken-desktop.service" \
  "${BIN_DIR}/awaken-desktop" \
  "${APPS_DIR}/awaken-desktop.desktop" \
  "${APPS_DIR}/awaken-explorer.desktop" \
  "${APPS_DIR}/awaken-launcher.desktop" \
  "${APPS_DIR}/awaken-start-menu.desktop" \
  "${COLORS_DIR}/AwakenObsidianCarbon.colors" \
  "${ICONS_DIR}/awaken-desktop.png"
systemctl --user daemon-reload >/dev/null 2>&1 || true
update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true

echo "==> [4/4] Memastikan panel KDE Plasma kembali terlihat..."
PANEL_STATE_FILE="${HOME}/.config/awaken-plasma-panel.state"
if [ -f "$PANEL_STATE_FILE" ]; then
  SAVED_STATE="$(cat "$PANEL_STATE_FILE" | tr -d '[:space:]')"
  rm -f "$PANEL_STATE_FILE"
  SAVED_FLOATING="${SAVED_STATE%%:*}"
  SAVED_HEIGHT="${SAVED_STATE##*:}"
  case "$SAVED_FLOATING" in true|false) ;; *) SAVED_FLOATING="true" ;; esac
  case "$SAVED_HEIGHT" in ''|*[!0-9]*) SAVED_HEIGHT="46" ;; esac
  run_qdbus org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript \
    "panels().forEach(function(p) { if (p.location == 'bottom') { p.hiding = 'normal'; p.floating = ${SAVED_FLOATING}; p.height = ${SAVED_HEIGHT}; } else { p.hiding = 'normal'; } });" >/dev/null 2>&1 || true
else
  run_qdbus org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript \
    "panels().forEach(function(p) { p.hiding = 'normal'; });" >/dev/null 2>&1 || true
fi

echo "Selesai! Fedora KDE Plasma 6 (Plasma Panel & Dolphin) telah dikembalikan ke kondisi semula."
echo "Jika ingin memulihkan konfigurasi KWin/shortcut lama, salin dari ~/.config/awaken-kde-backup-*."
