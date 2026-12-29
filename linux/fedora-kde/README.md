# AWAKEN — Edisi Full Custom Fedora KDE Plasma 6 (Obsidian Carbon)

Paket ini memasang **AWAKEN Pure Rust Wayland** lengkap dengan tema **Obsidian Carbon** untuk **Fedora KDE Plasma 6 (Wayland)**:
- Dynamic Island (`zwlr_layer_shell_v1` `Layer::Top`, `Anchor::TOP`)
- Custom Taskbar (`Layer::Bottom`, `Anchor::BOTTOM | LEFT | RIGHT` + exclusive zone, auto-hide panel bawah Plasma)
- Quick Launcher (`Alt+Space`, `Layer::Overlay` dengan fokus keyboard eksklusif)
- Start Menu (`Meta+Shift+A`, `Layer::Overlay` sudut kiri bawah)
- Console (`Meta+Ctrl+A`, `xdg_toplevel`)
- Standalone File Explorer (`Meta+E` atau `awaken-desktop --explorer [PATH]`)
- Integrasi native Linux: PipeWire (`wpctl`), MPRIS2 (`playerctl`), Clipboard (`wl-copy`/`wl-paste`), `/proc` & `/sys`, FreeDesktop Trash, `notify` file watcher, `systemd --user`, dan `qdbus6`/`kdotool`.

## Instalasi 1 Perintah

```bash
bash linux/fedora-kde/install-fedora-kde.sh
```

Script ini bersifat idempoten, mem-backup konfigurasi KDE ke `~/.config/awaken-kde-backup-<timestamp>`, memasang binary ke `~/.local/bin/awaken-desktop`, menerapkan tema `AwakenObsidianCarbon.colors`, mendaftarkan shortcut & KWin rules, lalu menjalankan `systemd --user` service.

## Shortcut Global

| Shortcut | Aksi |
| --- | --- |
| `Alt+Space` | Toggle Quick Launcher |
| `Meta+Shift+A` | Toggle Start Menu |
| `Meta+Ctrl+A` | Toggle AWAKEN Console |
| `Meta+E` | Buka AWAKEN File Explorer |

## Utilitas CLI / IPC

```bash
awaken-desktop --toggle-launcher
awaken-desktop --toggle-start-menu
awaken-desktop --toggle-console
awaken-desktop --toggle-taskbar
awaken-desktop --toggle-island
awaken-desktop --explorer ~/Downloads
awaken-desktop --restore-taskbar
```

## Rollback / Uninstall

```bash
bash linux/fedora-kde/uninstall-fedora-kde.sh
```

`ExecStopPost` di `awaken-desktop.service` juga otomatis memanggil `--restore-taskbar` setiap kali layanan berhenti atau crash agar panel KDE Plasma selalu aman.
