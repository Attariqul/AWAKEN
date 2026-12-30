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
for rt in playerctl wl-clipboard kdialog; do
  if ! command -v "$rt" >/dev/null 2>&1; then
    echo "    (Opsional) menginstal utilitas runtime: $rt"
    sudo dnf install -y "$rt" || true
  fi
done
if ! command -v kdotool >/dev/null 2>&1; then
  echo "    Catatan: kdotool belum terinstal (opsional untuk integrasi daftar jendela KDE)."
  echo "    Instal dengan: cargo install kdotool  (atau melalui COPR kdotool)"
fi

echo "==> [2/6] Membangun binary Rust release..."
if ! command -v cargo >/dev/null 2>&1; then
  echo "ERROR: cargo belum terinstal. Jalankan: sudo dnf install rust cargo" >&2
  exit 1
fi
(cd "${REPO_ROOT}/desktop-rust" && cargo build --release)

echo "==> [3/6] Membuat backup konfigurasi KDE ke ${BACKUP_DIR}..."
mkdir -p "$BACKUP_DIR"
for f in "${HOME}/.config/kdeglobals" "${HOME}/.config/kwinrulesrc" "${HOME}/.config/kglobalshortcutsrc"; do
  [ -f "$f" ] && cp -a "$f" "$BACKUP_DIR/"
done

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
NoDisplay=true
EOF
  cat > "${APPS_DIR}/awaken-start-menu.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=AWAKEN Start Menu
Exec=${BIN_DIR}/awaken-desktop --toggle-start-menu
NoDisplay=true
EOF
  kwriteconfig6 --file kglobalshortcutsrc --group "awaken-launcher.desktop" --key "_launch" "Alt+Space,Alt+Space,Toggle AWAKEN Quick Launcher"
  kwriteconfig6 --file kglobalshortcutsrc --group "awaken-start-menu.desktop" --key "_launch" "Meta+Shift+A,Meta+Shift+A,Toggle AWAKEN Start Menu"
  kwriteconfig6 --file kglobalshortcutsrc --group "awaken-desktop.desktop" --key "_launch" "Meta+Ctrl+A,Meta+Ctrl+A,Toggle AWAKEN Console"
  kwriteconfig6 --file kglobalshortcutsrc --group "awaken-explorer.desktop" --key "_launch" "Meta+E,Meta+E,Open AWAKEN File Explorer"
  qdbus6 org.kde.KWin /KWin reconfigure >/dev/null 2>&1 || true
  kbuildsycoca6 >/dev/null 2>&1 || true
fi

echo "==> [6/6] Mengaktifkan layanan systemd --user..."
install -m 0644 "${SCRIPT_DIR}/systemd/awaken-desktop.service" "${SYSTEMD_DIR}/awaken-desktop.service"
systemctl --user daemon-reload
systemctl --user enable --now awaken-desktop.service

echo ""
echo "Selesai! AWAKEN Obsidian Carbon aktif di Fedora KDE Plasma 6."
echo "Rollback kapan saja: bash ${SCRIPT_DIR}/uninstall-fedora-kde.sh"
echo "Backup KDE lama tersimpan di: ${BACKUP_DIR}"
