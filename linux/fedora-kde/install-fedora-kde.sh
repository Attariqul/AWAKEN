#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
APPS_DIR="${HOME}/.local/share/applications"
COLORS_DIR="${HOME}/.local/share/color-schemes"
ICONS_DIR="${HOME}/.local/share/icons/hicolor/256x256/apps"
SYSTEMD_DIR="${HOME}/.config/systemd/user"
BACKUP_DIR="${HOME}/.config/awaken-kde-backup-$(date +%Y%m%d-%H%M%S)"

run_qdbus() {
  for bin in qdbus6 qdbus-qt6 qdbus; do
    if command -v "$bin" >/dev/null 2>&1; then
      "$bin" "$@"
      return $?
    fi
  done
  return 1
}

echo "==> [1/6] Memeriksa dependensi Fedora KDE Plasma 6..."
MISSING_PKGS=()
for pkg in wayland-devel libxkbcommon-devel alsa-lib-devel dbus-devel pkgconf-pkg-config gcc; do
  if ! rpm -q "$pkg" >/dev/null 2>&1; then
    MISSING_PKGS+=("$pkg")
  fi
done
if [ "${#MISSING_PKGS[@]}" -gt 0 ]; then
  echo "    Menginstal dependensi build: ${MISSING_PKGS[*]}"
  sudo dnf install -y "${MISSING_PKGS[@]}"
fi
for entry in "playerctl:playerctl" "wl-copy:wl-clipboard" "kdialog:kdialog"; do
  bin="${entry%%:*}"
  pkg="${entry##*:}"
  if ! command -v "$bin" >/dev/null 2>&1; then
    echo "    (Opsional) menginstal utilitas runtime: $pkg"
    sudo dnf install -y "$pkg" || true
  fi
done

echo "==> [2/6] Membangun binary Rust release..."
if ! command -v cargo >/dev/null 2>&1; then
  echo "ERROR: cargo belum terinstal. Jalankan: sudo dnf install rust cargo" >&2
  exit 1
fi
(cd "${REPO_ROOT}/desktop-rust" && cargo build --release)

echo "==> [3/6] Membuat backup konfigurasi KDE ke ${BACKUP_DIR}..."
mkdir -p "$BACKUP_DIR"
for f in "${HOME}/.config/kdeglobals" "${HOME}/.config/kwinrc" "${HOME}/.config/kwinrulesrc" "${HOME}/.config/kglobalshortcutsrc" "${HOME}/.config/plasmashellrc"; do
  [ -f "$f" ] && cp -a "$f" "$BACKUP_DIR/"
done
if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime query default inode/directory > "${BACKUP_DIR}/prev-file-manager.txt" 2>/dev/null || true
fi

echo "==> [4/6] Memasang binary, ikon, dan .desktop entry..."
mkdir -p "$BIN_DIR" "$APPS_DIR" "$COLORS_DIR" "$ICONS_DIR" "$SYSTEMD_DIR"
install -m 0755 "${REPO_ROOT}/desktop-rust/target/release/awaken-desktop" "${BIN_DIR}/awaken-desktop"
if [ -f "${REPO_ROOT}/desktop-rust/icons/icon.png" ]; then
  install -m 0644 "${REPO_ROOT}/desktop-rust/icons/icon.png" "${ICONS_DIR}/awaken-desktop.png"
fi
sed "s|^Exec=awaken-desktop|Exec=${BIN_DIR}/awaken-desktop|" \
  "${SCRIPT_DIR}/awaken-desktop.desktop" > "${APPS_DIR}/awaken-desktop.desktop"
chmod 0644 "${APPS_DIR}/awaken-desktop.desktop"
sed "s|^Exec=awaken-desktop|Exec=${BIN_DIR}/awaken-desktop|" \
  "${SCRIPT_DIR}/awaken-explorer.desktop" > "${APPS_DIR}/awaken-explorer.desktop"
chmod 0644 "${APPS_DIR}/awaken-explorer.desktop"
update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true

# Daftarkan AWAKEN File Explorer sebagai file manager default (pengganti Dolphin)
if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default awaken-explorer.desktop inode/directory >/dev/null 2>&1 || true
fi

echo "==> [5/6] Menerapkan tema Obsidian Carbon, KWin rules, dan global shortcuts..."
install -m 0644 "${SCRIPT_DIR}/themes/AwakenObsidianCarbon.colors" "${COLORS_DIR}/AwakenObsidianCarbon.colors"
if command -v plasma-apply-colorscheme >/dev/null 2>&1; then
  plasma-apply-colorscheme AwakenObsidianCarbon || true
fi

if command -v kwriteconfig6 >/dev/null 2>&1; then
  # Merge AWAKEN rules non-destructively into existing kwinrulesrc.
  EXISTING_RULES=""
  if command -v kreadconfig6 >/dev/null 2>&1; then
    EXISTING_RULES="$(kreadconfig6 --file kwinrulesrc --group General --key rules 2>/dev/null || true)"
  fi
  MERGED_RULES=()
  IFS=',' read -ra RAW_RULES <<< "$EXISTING_RULES"
  for r in "${RAW_RULES[@]}"; do
    r="${r//[[:space:]]/}"
    if [ -n "$r" ] && [ "$r" != "awaken-console" ] && [ "$r" != "awaken-explorer" ]; then
      MERGED_RULES+=("$r")
    fi
  done
  MERGED_RULES+=("awaken-console" "awaken-explorer")
  RULES_CSV="$(IFS=','; echo "${MERGED_RULES[*]}")"

  kwriteconfig6 --file kwinrulesrc --group General --key count "${#MERGED_RULES[@]}"
  kwriteconfig6 --file kwinrulesrc --group General --key rules "$RULES_CSV"
  kwriteconfig6 --file kwinrulesrc --group "awaken-console" --key Description "AWAKEN Console - Obsidian Carbon"
  kwriteconfig6 --file kwinrulesrc --group "awaken-console" --key wmclass "id.awaken.desktop"
  kwriteconfig6 --file kwinrulesrc --group "awaken-console" --key wmclassmatch 1
  kwriteconfig6 --file kwinrulesrc --group "awaken-console" --key placement "centered"
  kwriteconfig6 --file kwinrulesrc --group "awaken-console" --key placementrule 3
  kwriteconfig6 --file kwinrulesrc --group "awaken-explorer" --key Description "AWAKEN File Explorer - Obsidian Carbon"
  kwriteconfig6 --file kwinrulesrc --group "awaken-explorer" --key wmclass "id.awaken.explorer"
  kwriteconfig6 --file kwinrulesrc --group "awaken-explorer" --key wmclassmatch 1
  kwriteconfig6 --file kwinrulesrc --group "awaken-explorer" --key placement "centered"
  kwriteconfig6 --file kwinrulesrc --group "awaken-explorer" --key placementrule 3

  # Global shortcuts (via wrapper .desktop entries in ~/.local/share/applications)
  cat > "${APPS_DIR}/awaken-launcher.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=AWAKEN Quick Launcher
Exec=${BIN_DIR}/awaken-desktop --toggle-launcher
X-KDE-Shortcuts=Alt+Space
NoDisplay=true
EOF
  cat > "${APPS_DIR}/awaken-start-menu.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=AWAKEN Start Menu
Exec=${BIN_DIR}/awaken-desktop --toggle-start-menu
X-KDE-Shortcuts=Meta+Shift+A
NoDisplay=true
EOF
  for desk in "awaken-launcher.desktop" "awaken-start-menu.desktop" "awaken-desktop.desktop" "awaken-explorer.desktop"; do
    kwriteconfig6 --file kglobalshortcutsrc --group "$desk" --delete --key "_launch" >/dev/null 2>&1 || true
  done
  kwriteconfig6 --file kglobalshortcutsrc --group services --group "awaken-launcher.desktop" --key "_launch" "Alt+Space"
  kwriteconfig6 --file kglobalshortcutsrc --group services --group "awaken-start-menu.desktop" --key "_launch" "Meta+Shift+A"
  kwriteconfig6 --file kglobalshortcutsrc --group services --group "awaken-desktop.desktop" --key "_launch" "Meta+Ctrl+A"
  kwriteconfig6 --file kglobalshortcutsrc --group services --group "awaken-explorer.desktop" --key "_launch" "Meta+E"
  kwriteconfig6 --file kglobalshortcutsrc --group services --group "org.kde.dolphin.desktop" --key "_launch" "none"

  # Arahkan tombol Super (Meta tunggal) langsung ke endpoint D-Bus AWAKEN
  kwriteconfig6 --file kwinrc --group "ModifierOnlyShortcuts" --key "Meta" "id.awaken.Desktop,/AwakenControl,id.awaken.Desktop,ToggleStartMenu"

  kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
  run_qdbus org.kde.KWin /KWin reconfigure >/dev/null 2>&1 || true
fi

echo "==> [6/6] Mengaktifkan layanan systemd --user & menyembunyikan panel bawah Plasma..."
install -m 0644 "${SCRIPT_DIR}/systemd/awaken-desktop.service" "${SYSTEMD_DIR}/awaken-desktop.service"
PANEL_STATE_FILE="${HOME}/.config/awaken-plasma-panel.state"
if [ ! -f "$PANEL_STATE_FILE" ]; then
  PREV_PANEL_STATE="$(run_qdbus org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript \
    "panels().forEach(function(p) { if (p.location == 'bottom') print(p.floating + ':' + p.height); });" 2>/dev/null | grep ':' | head -n 1 | tr -d '[:space:]' || true)"
  if [ -n "$PREV_PANEL_STATE" ]; then
    printf '%s' "$PREV_PANEL_STATE" > "$PANEL_STATE_FILE"
  fi
fi
systemctl --user daemon-reload
systemctl --user enable awaken-desktop.service
systemctl --user restart awaken-desktop.service
run_qdbus org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript \
  "panels().forEach(function(p) { if (p.location == 'bottom') { p.floating = false; p.hiding = 'windowsgobelow'; if (p.height > 36) p.height = 36; } });" >/dev/null 2>&1 || true

echo ""
echo "Selesai! AWAKEN Taskbar & File Explorer aktif menggantikan Plasma Panel & Dolphin di Fedora KDE Plasma 6."
echo "Rollback kapan saja: bash ${SCRIPT_DIR}/uninstall-fedora-kde.sh"
echo "Backup KDE lama tersimpan di: ${BACKUP_DIR}"
