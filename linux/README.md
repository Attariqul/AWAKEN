# AWAKEN — Edisi Desktop Linux (Wayland · KDE Plasma 6)

Panduan ringkas untuk menjalankan **AWAKEN Pure Rust** di desktop Linux. Saat ini paket distribusi & integrasi penuh tersedia untuk **Fedora KDE Plasma 6 (Wayland)** di [`fedora-kde/`](./fedora-kde/README.md).

## Struktur Terkait

```text
AWAKEN/
├── desktop-rust/                 # Kode sumber Rust bersama (Windows & Linux)
│   └── src/
│       ├── linux_wayland.rs      # Wayland layer-shell (Island, Taskbar, Launcher, Start Menu) & xdg_toplevel
│       ├── linux_kwin.rs         # Backend native KWin 6 D-Bus, Virtual Desktop, SNI, Wi-Fi/BT, id.awaken.Desktop
│       ├── linux_icons.rs        # Resolver ikon .desktop, KWin icon-data RGBA & SNI ARGB32
│       ├── linux_sys.rs          # PipeWire, MPRIS2, Clipboard, /proc, /sys, Trash, IPC & Plasma panel backup
│       ├── taskbar_popups.rs     # Switcher multi-window, menu klik kanan, Quick Settings & Calendar
│       └── explorer_ops.rs       # Operasi Dolphin-grade: Copy/Cut/Paste/Undo, arsip, Trash, lsblk/udisksctl, chmod
└── linux/
    └── fedora-kde/               # Installer, rollback, .desktop, tema Obsidian Carbon & systemd --user
```

## Prasyarat Build (Fedora)

```bash
sudo dnf install -y wayland-devel libxkbcommon-devel alsa-lib-devel dbus-devel pkgconf-pkg-config gcc rust cargo playerctl wl-clipboard kdialog
```

*(Untuk Ubuntu/Debian: `libwayland-dev libxkbcommon-dev libasound2-dev libdbus-1-dev pkg-config`.)*

## Instalasi & Rollback (1 Perintah)

```bash
# Install / update binary release, tema, shortcut, xdg-mime & systemd --user
bash linux/fedora-kde/install-fedora-kde.sh

# Rollback penuh ke Plasma Panel & Dolphin
bash linux/fedora-kde/uninstall-fedora-kde.sh
```

Lihat dokumentasi lengkap shortcut, flag CLI/IPC, dan perilaku panel Plasma di [`linux/fedora-kde/README.md`](./fedora-kde/README.md).
