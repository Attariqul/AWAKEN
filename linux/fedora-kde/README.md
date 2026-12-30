# AWAKEN — Edisi Full Custom Fedora KDE Plasma 6 (Obsidian Carbon)

Paket ini memasang **AWAKEN Pure Rust Wayland (`v3.6.0`)** untuk menggantikan **Plasma Bottom Panel** dan **Dolphin** di **Fedora KDE Plasma 6 (Wayland)**:

- **Dynamic Island** (`zwlr_layer_shell_v1` `Layer::Top`, `Anchor::TOP`).
- **Custom Taskbar** (`Layer::Top`, `Anchor::BOTTOM | LEFT | RIGHT` + *exclusive zone*):
  - Zona tengah **hanya menampilkan ikon aplikasi yang sedang berjalan**.
  - Pelacakan & kontrol jendela native **KWin 6 D-Bus** (`dbus = "0.9"`, tanpa `kdotool`), resolusi ikon `.desktop` / `icon-data` RGBA / SNI ARGB32.
  - Virtual Desktop pills (`+` tambah desktop), SNI system tray, **Quick Settings** (Wi-Fi, Bluetooth, Volume, Audio Output, Brightness, Tema, KDE Settings), serta **Calendar & Agenda** popover.
  - Penyembunyian panel bawah Plasma 6 (`floating=false`, `hiding='windowsgobelow'`, `height=36`) tanpa *edge hover popup*, dengan backup/restore geometri asli di `~/.config/awaken-plasma-panel.state`.
- **Standar Tipografi Tajam:** LUT koreksi gamma sRGB & stem-darkening di `gfx.rs` dengan snapping piksel bulat & ukuran/bobot teks taskbar yang diperjelas.
- **Quick Launcher** (`Alt+Space`) & **Start Menu** (`Meta` tunggal via D-Bus `id.awaken.Desktop`, atau `Meta+Shift+A`).
- **Standalone File Explorer Pengganti Dolphin** (`Meta+E`, default `inode/directory` via `xdg-mime`):
  - Copy/Cut/Paste/Duplicate, prompt konflik, `wl-copy --type text/uri-list`, Undo stack, menu klik kanan + *Buka dengan…* (`gio mime`).
  - Split View 50/50 (`F3`), Details & Grid dengan thumbnail gambar, Preview/Info panel (`F11`), live watcher `notify`, `file://` URI & `--select`.
  - FreeDesktop Trash (`trash:///`: Restore & Empty), perangkat `lsblk`/`udisksctl` Mount/Eject, arsip `.zip`/`.tar.*`/`.7z`, serta dialog Properties dengan ukuran folder & `chmod` interaktif.
- **Integrasi Native Linux:** PipeWire (`wpctl`), MPRIS2 (`playerctl`), Clipboard (`wl-copy`/`wl-paste`), `/proc` & `/sys`, dan `systemd --user` dengan `ExecStopPost --restore-taskbar`.

## Instalasi 1 Perintah

```bash
bash linux/fedora-kde/install-fedora-kde.sh
```

Script ini bersifat idempoten, mem-backup konfigurasi KDE ke `~/.config/awaken-kde-backup-<timestamp>`, memasang binary ke `~/.local/bin/awaken-desktop`, menerapkan tema `AwakenObsidianCarbon.colors`, mendaftarkan `xdg-mime default awaken-explorer.desktop inode/directory`, memperbarui `kglobalaccel` & `ModifierOnlyShortcuts` (`Meta` → `id.awaken.Desktop`), lalu merestart `awaken-desktop.service`.

## Shortcut Global KDE Plasma 6

| Shortcut | Aksi |
| --- | --- |
| `Meta` *(Super tunggal)* | Toggle Start Menu (endpoint D-Bus `id.awaken.Desktop`) |
| `Meta+Shift+A` | Toggle Start Menu (`kglobalaccel`) |
| `Alt+Space` | Toggle Quick Launcher |
| `Meta+Ctrl+A` | Toggle AWAKEN Console |
| `Meta+E` | Buka AWAKEN File Explorer *(menggantikan Dolphin)* |

## Shortcut AWAKEN File Explorer

| Shortcut | Aksi |
| --- | --- |
| `F3` / `Tab` | Toggle Split View 50/50 / Pindah panel aktif |
| `F11` | Toggle Preview / Info Panel |
| `F4` | Buka di Terminal |
| `Alt+Enter` | Dialog Properties & `chmod` interaktif |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` / `Ctrl+Z` / `Ctrl+A` | Salin / Potong / Tempel / Duplikat / Undo / Pilih semua |
| `Ctrl+1` / `Ctrl+2` | Tampilan Details / Grid Thumbnail |
| `Shift+Del` | Hapus permanen |
| `F2` / `F5` / `F6` | Rename / Refresh / Edit address bar |

## Utilitas CLI / IPC

```bash
awaken-desktop --toggle-launcher
awaken-desktop --toggle-start-menu
awaken-desktop --toggle-console
awaken-desktop --toggle-taskbar
awaken-desktop --toggle-island
awaken-desktop --explorer file:///home/$USER/Downloads
awaken-desktop --restore-taskbar
```

## Rollback / Uninstall

```bash
bash linux/fedora-kde/uninstall-fedora-kde.sh
```

Menghentikan `awaken-desktop.service`, mengembalikan file manager default sebelumnya, menghapus aturan KWin & shortcut AWAKEN (memulihkan `Meta+E` Dolphin), serta mengembalikan geometri panel bawah Plasma dari `~/.config/awaken-plasma-panel.state`.
