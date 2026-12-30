# AWAKEN — Edisi Desktop Windows (Pure Rust · Win32 + DWM + Sparse MSIX)

Panduan khusus untuk membangun, memasang, dan memulihkan **AWAKEN Windows Desktop** (`desktop-rust/` + `windows/`).

## Struktur Terkait

```text
AWAKEN/
├── desktop-rust/                 # Kode sumber Rust bersama (Windows & Linux)
│   ├── Cargo.toml & build.rs     # Embedding ikon & manifest Windows (rc.exe)
│   ├── assets/                   # awaken.manifest, awaken.rc, font lokal Inter & Geist
│   ├── icons/                    # AwakenMark (icon.png 512×512 & icon.ico 7-frame)
│   ├── sparse/                   # AppxManifest.xml & register_sparse_identity.ps1 (Drive D:)
│   └── src/
│       ├── island_win.rs & console_win.rs   # Jendela Win32 DWM VSync (0% CPU saat idle)
│       ├── taskbar_win.rs & explorer_win.rs # AppBar Windows & Multi-Tab File Explorer
│       ├── win32_notch.rs                   # Smart Global Hotkey Guard & deteksi Fullscreen
│       ├── win_media.rs & discord_jockie.rs # SMTC, WASAPI process loopback & Shazam 0xCAFE2580
│       └── win_notifications.rs             # WinRT UserNotificationListener & ShowBanner routing
└── windows/
    ├── install-windows.ps1       # Build release, registrasi Sparse MSIX opsional & shortcut Start Menu
    ├── uninstall-windows.ps1     # Pulihkan taskbar Windows, unregister Sparse MSIX & hapus shortcut
    └── README.md
```

## Prasyarat

- **Rust Toolchain** (`rustc` & `cargo`) + **MSVC Build Tools** (*Desktop development with C++*)
- **Windows 10/11 SDK**
- Sesuai aturan workspace Windows, simpan repositori, data SQLite (`data\awaken.db`), dan cache build di **Drive `D:`** (`d:\laporan antigravity`).

## Build, Instalasi & Rollback

Jalankan dari **root repositori `AWAKEN\`** menggunakan PowerShell:

```powershell
# Build release + buat shortcut Start Menu + jalankan di latar belakang
.\windows\install-windows.ps1 -CreateShortcuts -Launch

# Tambahkan -RegisterSparse untuk mengaktifkan WinRT UserNotificationListener
.\windows\install-windows.ps1 -RegisterSparse -CreateShortcuts

# Hanya build & unit test manual
cd desktop-rust
cargo test --lib
cargo build --release

# Rollback (pulihkan taskbar Windows, hapus Sparse MSIX & shortcut)
.\windows\uninstall-windows.ps1
```

Binary rilis berada di `desktop-rust\target\release\awaken-desktop.exe`.

## Failsafe Taskbar Windows (`Shell_TrayWnd`)

Taskbar bawaan Windows dilindungi oleh **4 lapis failsafe**:
1. Keluar normal / toggle OFF memanggil `ABM_REMOVE` + `SW_SHOW`.
2. Panic hook pada `main.rs`.
3. Session guard `WM_ENDSESSION`.
4. Menu **Pulihkan Taskbar Windows** atau flag CLI:
   ```powershell
   .\desktop-rust\target\release\awaken-desktop.exe --restore-taskbar
   ```

## Pintasan Keyboard Global (*Smart Hotkey Guard*)

Otomatis nonaktif saat game/aplikasi **Fullscreen** atau saat bekerja di **Microsoft Office / LibreOffice / WPS**.

| Pintasan | Aksi |
| --- | --- |
| `Ctrl` + `+` *(utama / Numpad)* | Matikan alarm aktif seketika |
| `Ctrl` + `Alt` + `I` | Toggle Dynamic Island |
| `Ctrl` + `Alt` + `W` | Beralih Mode Island ↔ Console |
| `Ctrl` + `Alt` + `N` | Buka tab Notifikasi |
| `Ctrl` + `Alt` + `S` | Sync LAN sekarang |
| `Ctrl` + `Alt` + `Z` | Snooze alarm aktif |
| `Ctrl` + `Alt` + `E` | Buka AWAKEN File Explorer |
| `Alt` + `Space` | Toggle Quick Launcher |
