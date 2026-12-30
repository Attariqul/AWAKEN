<div align="center">

<br />

# ✦ A W A K E N ✦

### *Offline-First Personal Operations & Native Dynamic Island Ecosystem*

**3 Edisi Terorganisir: Android (Flutter) • Desktop Linux (Wayland · KDE Plasma 6) • Desktop Windows (Win32 + DWM)**

<br />

[![Version](https://img.shields.io/badge/Version-v3.6.0-2563EB?style=for-the-badge)](./CHANGELOG.md)
[![Desktop Linux](https://img.shields.io/badge/Linux%20Desktop-Wayland%20%C2%B7%20KDE%20Plasma%206-1D4ED8?style=for-the-badge&logo=linux&logoColor=white)](./linux/README.md)
[![Desktop Windows](https://img.shields.io/badge/Windows%20Desktop-Pure%20Rust%20%2B%20Win32-EA580C?style=for-the-badge&logo=rust&logoColor=white)](./windows/README.md)
[![Android](https://img.shields.io/badge/Android-Flutter%203.47%2B-02569B?style=for-the-badge&logo=flutter&logoColor=white)](./android/README.md)
[![Renderer](https://img.shields.io/badge/Renderer-tiny--skia%20%2B%20fontdue-0EA5E9?style=for-the-badge&logo=rust&logoColor=white)](./desktop-rust/src)
[![Database](https://img.shields.io/badge/SQLite-WAL%20Schema%20v4-0F172A?style=for-the-badge&logo=sqlite&logoColor=white)](./lib/core/database/app_database.dart)
[![Security](https://img.shields.io/badge/LAN%20Sync-X25519%20%2B%20AES--256--GCM%20%2B%20HMAC-16A34A?style=for-the-badge)](#enkripsi--keamanan-jaringan-threat-model)
[![Tests](https://img.shields.io/badge/Verified%20Tests-56%20Rust%20%2B%2054%20Flutter-22C55E?style=for-the-badge)](#pengujian-otomatis)

<br />

*Data produktivitas lokal & privat via Wi-Fi LAN • Koneksi HTTPS opsional hanya untuk kuota 6 provider AI (API Key tersimpan di Credential Vault lokal), lirik/terjemahan (LRCLIB/NetEase/Translate), & pengenalan audio Discord (Shazam) • Zero Telemetry*

<br />

</div>

---

## ✨ Matriks 3 Edisi AWAKEN

Repositori **AWAKEN** kini terorganisir rapi untuk **2 aplikasi utama** dan **2 varian desktop** tanpa memindahkan root build (`lib/` + `android/` + `pubspec.yaml` dan kode inti bersama `desktop-rust/`):

| Edisi | Folder Utama & Panduan | Stack Teknologi | Fokus Pengalaman |
| :--- | :--- | :--- | :--- |
| **Android (Mobile)** | [`lib/`](./lib) + [`android/`](./android/README.md) | **Flutter 3.47+ · Riverpod · SQLite WAL v4 · MobileScanner v7** | Tema **Obsidian Carbon Monochrome** + `AwakenMark`, 3 KPI atas, **Durasi Penggunaan Layar 14 hari** native (`UsageStatsManager`), AI Token Tracker (6 provider), diagram keuangan, scan QR pairing, & alarm *HyperOS-ready*. |
| **Desktop Linux** | [`desktop-rust/`](./desktop-rust) + [`linux/`](./linux/README.md) | **Pure Rust · Wayland (`zwlr_layer_shell_v1`) · KWin 6 D-Bus · PipeWire** | Pengganti penuh **Plasma Panel & Dolphin** di Fedora KDE Plasma 6: Dynamic Island (`Layer::Top`), Taskbar `Layer::Top` (zona tengah aplikasi berjalan saja, Virtual Desktop, SNI tray, Quick Settings, Calendar), Quick Launcher (`Alt+Space`), Start Menu (`Meta` via `id.awaken.Desktop`), & File Explorer Dolphin-grade (`F3` Split View, `F11` Preview, Trash, `lsblk`/`udisksctl`, `chmod`). |
| **Desktop Windows** | [`desktop-rust/`](./desktop-rust) + [`windows/`](./windows/README.md) | **Pure Rust · Win32 + DWM VSync · `tiny-skia` · Sparse MSIX** | Dynamic Island (*Pill / Flush Notch / Ultra-Mini*), Custom Taskbar AppBar (`Shell_TrayWnd` 4 lapis failsafe), Standalone Multi-Tab File Explorer, SMTC + lirik sinkron + deteksi bot Discord Jockie (WASAPI loopback + Shazam `0xCAFE2580`), System HUD, & Filter Notifikasi per-app. |

---

## 🚀 Fitur Unggulan

### 1. Dynamic Island Native Pure Rust (`desktop-rust/`)
Dirender 100% dengan **Pure Rust + `tiny-skia` + `fontdue`** (tanpa Tauri, WebView2, maupun Node.js), **0% CPU saat idle**, dan tipografi tajam dengan **LUT gamma sRGB + stem-darkening** (`gfx.rs`):
- **Mode Pill / Flush Notch / Ultra-Mini & Multi-Monitor** dengan fisika pegas substepped (`anim.rs`, `<= 1/240s`).
- **Media, Lirik Sinkron & Discord Jockie:** SMTC (Windows) / MPRIS2 (Linux), waveform mint 6-bar, karaoke wipe, lirik LRCLIB/NetEase + terjemahan ID/EN, serta fingerprinting Shazam `0xCAFE2580` untuk bot Discord Jockie (Windows).
- **System HUD & Audio Output:** Volume, Kecerahan, Baterai/Charger, dan pemilih perangkat output audio (WASAPI / PipeWire).
- **Privacy Satellites & Auto-Peek Toast:** Indikator **Mic/Kamera** terpisah (Windows) serta guard otomatis saat *Fullscreen* atau *Quiet Hours*.

### 2. Custom Taskbar (Pengganti Plasma Panel & Windows Taskbar)
- **Zona Tengah Fokus Aplikasi Berjalan:** Hanya menampilkan ikon aplikasi yang sedang aktif/terbuka (`!windows.is_empty()`), sehingga tidak penuh oleh ikon pin yang belum dijalankan.
- **Linux KDE Plasma 6 (`linux_kwin.rs`, `taskbar_popups.rs`):**
  - Pelacakan & kontrol jendela native **KWin 6 D-Bus** (`dbus = "0.9"`, tanpa `kdotool`), resolusi ikon `.desktop` / `icon-data` RGBA / SNI ARGB32.
  - Switcher multi-window, menu klik kanan (Pin/Unpin, Minimize/Maximize/Close), Virtual Desktop pills (`+` tambah desktop), SNI system tray, **Quick Settings** (Wi-Fi, Bluetooth, Volume, Audio Output, Brightness, Tema, KDE Settings), serta **Calendar & Agenda** popover.
  - Tombol `Meta` tunggal terhubung langsung ke endpoint D-Bus **`id.awaken.Desktop` (`/AwakenControl`)**, dan panel bawah Plasma disembunyikan bersih dengan backup/restore geometri di `~/.config/awaken-plasma-panel.state`.
- **Windows AppBar (`taskbar_win.rs`):** `SHAppBarMessage` penuh dengan **4 lapis failsafe** `Shell_TrayWnd` (`--restore-taskbar`).

### 3. Standalone File Explorer (Pengganti Dolphin)
- **Multi-Tab, Split View & Preview (`explorer_ui.rs`, `explorer_ops.rs`):** Tab ganda, **Split View 50/50 (`F3`)**, mode **Details & Grid Thumbnail** (`Ctrl+1`/`Ctrl+2`), dan **Preview/Info Panel (`F11`)**.
- **Operasi Berkas Lengkap:** Copy/Cut/Paste/Duplicate, prompt konflik, `wl-copy --type text/uri-list`, Undo stack, menu klik kanan + *Buka dengan…* (`gio mime`), *live directory watcher* (`notify`), dukungan `file://` URI & `--select`.
- **Arsip, Trash, Perangkat & Properties:** Browse & ekstrak/kompres `.zip`/`.tar.*`/`.7z` (dengan proteksi Zip-Slip), FreeDesktop Trash (`trash:///`: Restore & Empty), perangkat ter-mount/belum ter-mount (`lsblk`/`udisksctl` Mount/Eject), serta dialog Properties dengan ukuran folder & **`chmod` interaktif**.
- **Default File Manager Linux:** Didaftarkan otomatis via `xdg-mime default awaken-explorer.desktop inode/directory`.

### 4. Quick Launcher, Start Menu & Console Obsidian Carbon
- **Quick Launcher (`Alt+Space`):** Kalkulator ekspresi aman (`= 150000*12`), perintah cepat, pencarian aplikasi, data lokal AWAKEN, dan file terindeks (`file_index.rs`).
- **Start Menu (`Meta` / `Meta+Shift+A`):** Pencarian multi-kata, pintasan cepat AWAKEN, lompat huruf A–Z, dan kontrol daya 2-klik.
- **Console Obsidian Carbon & Screen Time (`screen_time.rs`):** Tema gelap/terang WCAG AA + grafik durasi penggunaan layar lokal 14 hari (non-sync) baik di Desktop maupun Android.

### 5. AI Token Tracker, Notifikasi, Keuangan, Habit & Alarm
- **6 Provider AI (`ai_tokens.rs` & `ai_token_service.dart`):** OpenRouter, DeepSeek, OpenAI Admin, Anthropic Admin, Groq, dan Gemini — API Key disimpan lokal di Credential Vault (tidak disinkronkan).
- **Filter Notifikasi Desktop Per-App (Windows):** Opt-in (`Notch = OFF` default) via Sparse MSIX `UserNotificationListener` di Drive `D:`.
- **Keuangan 4 Timeline (Integer Rupiah):** Harian/Mingguan/Bulanan/Tahunan, grafik batang & donut, budgeting, dan ekspor CSV.
- **Habit & Streak Deterministik:** Jadwal `daily`, `alternate_day`, `specific_days`, dan `Streak Freeze`.
- **Alarm Lintas Perangkat & Import `.xlsx`/`.xls`/`.csv`:** Pengingat 15 menit sebelum jadwal, *Quiet Hours*, & sinkronisasi *dismiss*.

### 6. Encrypted LAN Sync & Offline Split-Brain Convergence

```mermaid
sequenceDiagram
    autonumber
    participant M as Mobile Node (Android)
    participant D as Desktop Node (Linux / Windows · Rust/Axum)

    D-->>M: 1. UDP Broadcast Discovery (54322) + QR Payload (Wi-Fi Priority IP)
    M->>D: 2. GET /api/v1/pair/challenge (Ephem X25519 Public Key Host)
    M->>M: Derive 256-bit Secret via X25519 + HKDF-SHA256("awaken-pair-v1:PIN")
    M->>D: 3. POST /api/v1/pair {client_pub, HMAC_pair_proof}
    D->>D: Verifikasi PIN (lockout 3x gagal) & Simpan Secret di Vault lokal
    D-->>M: 200 OK {host_proof} (Mutual Authentication)
    M->>D: 4. POST /api/v1/sync (Encrypted Envelope AES-256-GCM + HMAC-SHA256)
    D->>D: Validasi Replay (±60s, Nonce 120s), Clock Skew (≤30s), & Merge LWW Atomik
    D-->>M: 200 OK {delta_server, watermark} (terenkripsi)
    M<<-->>D: 5. WebSocket /api/v1/ws (Live data_updated & alarm_dismissed)
```

#### Enkripsi & Keamanan Jaringan (*Threat Model*)

| Lapisan Perlindungan | Implementasi di AWAKEN |
| :--- | :--- |
| **Pertukaran Kunci** | **X25519 ECDH** + **HKDF-SHA256** + PIN 6-digit (sesi 60 detik, lockout 3× salah). |
| **Kerahasiaan & Integritas** | **AES-256-GCM** + **HMAC-SHA256** (*Encrypt-then-MAC*, *constant-time*). |
| **Anti-Replay & Waktu** | Nonce cache **120 dtk**, jendela timestamp **±60 dtk**, Clock Skew Guard **≤30 dtk**. |
| **Penyimpanan Secret** | **Android Keystore**, **Windows Credential Manager**, atau **Linux Secret Service** (`.secrets.json` fallback `0600`). |
| **Backup Portabel** | JSON Terenkripsi (**PBKDF2-HMAC-SHA256** 100.000 iterasi + **AES-256-GCM**). |

---

## 🗂️ Struktur Repositori (3 Platform)

```text
AWAKEN/
├── .github/workflows/ci.yml          # CI 3 platform (Windows Rust, Linux Wayland Rust, Flutter Android)
├── AGENTS.md & CLAUDE.md             # Aturan kolaborasi multi-AI & branching
├── CHANGELOG.md                      # Riwayat perubahan versi (Keep a Changelog)
├── desktop-rust/                     # 🦀 Core Desktop Bersama (Pure Rust + tiny-skia + fontdue)
│   ├── Cargo.toml & build.rs         # Dependensi multi-OS terpisah cfg(windows) & cfg(linux)
│   ├── assets/ & icons/              # awaken.manifest, awaken.rc, Inter/Geist TTF, AwakenMark
│   ├── sparse/                       # AppxManifest.xml Sparse MSIX & register_sparse_identity.ps1
│   └── src/                          # Modul bersama + adapter linux_*.rs & win_*.rs
├── linux/                            # 🐧 Paket Desktop Linux (Wayland · KDE Plasma 6)
│   ├── README.md                     # Panduan edisi Linux
│   └── fedora-kde/                   # install/uninstall script, .desktop, tema, KWin, systemd --user
├── windows/                          # 🪟 Paket Desktop Windows (Win32 + DWM + Sparse MSIX)
│   ├── README.md                     # Panduan edisi Windows
│   ├── install-windows.ps1           # Installer & shortcut Start Menu idempoten
│   └── uninstall-windows.ps1         # Rollback taskbar & Sparse MSIX
├── android/                          # 🤖 Konfigurasi Android & Panduan (Gradle, ProGuard, Signing)
│   └── README.md                     # Panduan edisi Android
├── lib/                              # 📱 Kode Sumber Flutter/Dart (Android)
├── test/                             # Suite pengujian Flutter (54 test)
├── design-system/awaken/MASTER.md    # Token desain Obsidian Carbon (WCAG AA)
├── docs/                             # BRANCHING.md & PRD
└── scripts/
    ├── bump_version.ps1              # Bump versi SemVer (Windows PowerShell)
    └── bump_version.sh               # Bump versi SemVer (Linux/macOS Bash)
```

---

## 🛠️ Panduan Build & Instalasi

### 1. Desktop Linux — Fedora KDE Plasma 6 ([`linux/README.md`](./linux/README.md))

```bash
bash linux/fedora-kde/install-fedora-kde.sh     # Install / update + tema + shortcut + xdg-mime + systemd
bash linux/fedora-kde/uninstall-fedora-kde.sh   # Rollback penuh ke Plasma Panel & Dolphin
```

### 2. Desktop Windows — Win32 + DWM ([`windows/README.md`](./windows/README.md))

```powershell
.\windows\install-windows.ps1 -CreateShortcuts -Launch                  # Build release + shortcut + jalan
.\windows\install-windows.ps1 -RegisterSparse -CreateShortcuts -Launch  # + WinRT Notification Listener
.\windows\uninstall-windows.ps1                                         # Rollback taskbar & Sparse MSIX
```

### 3. Android — Flutter ([`android/README.md`](./android/README.md))

```bash
flutter pub get
flutter analyze --no-pub --no-fatal-infos
flutter test --no-pub
flutter build apk --release
```

### Flag CLI Desktop (`awaken-desktop`)

| Flag | Fungsi |
| :--- | :--- |
| `--background` | Jalankan di latar belakang (Island + Taskbar + Tray) |
| `--relaunch` | Mulai ulang instance aktif |
| `--explorer [PATH\|URI]` | Buka File Explorer (mendukung `file://` URI & IPC cepat) |
| `--toggle-launcher` / `--toggle-start-menu` | Toggle Quick Launcher / Start Menu (Linux IPC) |
| `--toggle-console` / `--toggle-taskbar` / `--toggle-island` | Toggle permukaan AWAKEN (Linux IPC) |
| `--restore-taskbar` | Failsafe pulihkan taskbar bawaan OS (Windows & Plasma) |
| `--render-preview <dir>` | Render PNG preview seluruh UI ke `<dir>` |
| `--generate-icons <dir>` | Bangkitkan aset `AwakenMark` (`icon.png` & `icon.ico`) |
| `--probe-discord-song <file>` | Uji deteksi lagu Discord Jockie + Shazam (Windows) |

---

## ✅ Pengujian Otomatis

| Ekosistem | Perintah Uji | Hasil Terverifikasi | Cakupan |
| :--- | :--- | :--- | :--- |
| **Rust Desktop (Linux & Windows)** | `cargo test --lib` *(di `desktop-rust`)* | **56 / 56 Lulus** | SQLite WAL & LWW merge, 4 timeline keuangan, streak, kripto X25519/AES-GCM/PBKDF2, AI Token, Screen Time, animasi pegas, lirik & Shazam, Taskbar & Explorer (`v330`–`v360`), KWin D-Bus/device parsers, archive/trash/undo/URI, serta konsistensi aset 3 platform. |
| **Flutter Android** | `flutter test --no-pub` | **54 / 54 Lulus** | Kriptografi & `SecretStore`, importer Excel/CSV, chart keuangan, streak, LAN split-brain convergence, SQLite v4 + Screen Time 14 hari, AI Token, dan widget tests. |

---

## 🏷️ Ringkasan Rilis Terbaru (`v3.1.0` – `v3.6.0`)

Riwayat lengkap tersedia di [CHANGELOG.md](./CHANGELOG.md).

- **`v3.6.0`** — Penggantian penuh **Plasma Panel & Dolphin** di Fedora KDE Plasma 6 (native KWin 6 D-Bus, Virtual Desktops, SNI tray, Quick Settings, Calendar, `id.awaken.Desktop` untuk `Meta`, Dolphin-grade File Explorer dengan Split View `F3`, Grid thumbnails, Preview `F11`, arsip, Trash, `lsblk`/`udisksctl`, `chmod`), zona tengah taskbar khusus aplikasi berjalan, **LUT font gamma sRGB**, serta reorganisasi rapi **3 platform** (`android/`, `linux/`, `windows/`, `scripts/bump_version.sh`).
- **`v3.5.1`** — Hardening Wayland/KDE, kontras Obsidian Carbon **WCAG AA**, dan CI guard Linux.
- **`v3.5.0`** — Edisi perdana **Fedora KDE Plasma 6 Wayland** (`linux_sys.rs`, `linux_wayland.rs`, `linux/fedora-kde/`).
- **`v3.4.0`** — Quick Launcher (`Alt+Space`), browser `.zip` virtual, hybrid `FileIndex`, & Start Menu.
- **`v3.3.0`** — Custom Taskbar AppBar (`Shell_TrayWnd` failsafe), Standalone Multi-Tab File Explorer, & Game Mode auto-pause.
- **`v3.2.2`** — Audit hardening P0–P2 & paritas lintas platform.
- **`v3.2.1`** — Struktur 100% Pure Rust Desktop (`desktop-rust/`).
- **`v3.2.0`** — Paritas Android Obsidian Carbon, `AwakenMark`, & Screen Time 14 hari.
- **`v3.1.0–v3.1.5`** — Pure Rust Win32 Dynamic Island, SMTC + lirik sinkron, Discord Jockie + Shazam, & DWM VSync spring physics.

---

<div align="center">

Dibangun dengan **Pure Rust** (*Wayland / Win32 + tiny-skia + fontdue*) & **Flutter** untuk produktivitas pribadi yang cepat, privat, dan sepenuhnya berada dalam kendali Anda.

</div>
