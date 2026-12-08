# Changelog

Seluruh perubahan penting pada proyek **AWAKEN** didokumentasikan pada berkas ini.

Format mengacu pada [Keep a Changelog](https://keepachangelog.com/id/1.1.0/) dan penomoran versi mengikuti [Semantic Versioning 2.0.0](https://semver.org/) (`MAJOR.MINOR.PATCH`).

## [Unreleased]

## [2.2.0] - 2026-12-08

### Added
- Gelembung sensor privasi terpisah (*Detached Privacy Satellites*) di sisi kanan Smart Notch untuk **Mikrofon (Aktif/Mute + kontrol 1-klik Mute via WASAPI)** dan **Kamera (On/Preview `D0`)**.
- Tab **`Mendatang`** pada Smart Notch yang merangkum jadwal berlangsung/berikutnya, hitung mundur alarm aktif, dan habit harian yang belum selesai.
- Penyelarasan *Semantic Versioning* 3-angka (`2.2.0`, `versionCode 13`) di seluruh manifest (`pubspec.yaml`, `AppConstants.appVersion`, `package.json`, `Cargo.toml`, `tauri.conf.json`).
- Ekspos `app_version` pada `AppSnapshot` serta badge versi di sidebar `FullConsole`, sidebar Flutter, dan layar `SyncScreen`.
- `CHANGELOG.md` serta utilitas `scripts/bump_version.ps1` untuk menaikkan versi lintas manifest secara serentak.

## [2.1.2] - 2026-12-08

### Fixed
- Perbaikan **LAN Sync Android ↔ Desktop**: penyimpanan secret menggunakan `keyring` (`windows-native`) dengan fallback JSON di Drive `D:`, normalisasi padding token WebSocket, prioritas IP Wi-Fi, dan normalisasi nama perangkat `"AWAKEN Android"`.

## [2.1.1] - 2026-12-08

### Added
- Pintasan keyboard global `Ctrl + +` untuk mematikan alarm yang sedang berbunyi dengan *Smart Guard* untuk aplikasi fullscreen dan Office.

### Fixed
- Transisi jendela Win32 atomik menggunakan `SetWindowPos` dan perbaikan `window.show()` pada Smart Notch.

## [2.1.0] - 2026-12-08

### Added
- Tema penuh **Glassmorphism** (Terang/Gelap/Sistem) dan navigasi *hover-to-switch* pada Console maupun Smart Notch.

### Fixed
- Sinkronisasi frame jendela antara Smart Notch dan Console penuh.

## [2.0.0] - 2026-12-08

### Changed
- **Migrasi Desktop ke Rust (`Tauri v2` + React 19 + TypeScript + Tailwind CSS v4 + Framer Motion):** menggantikan shell desktop lama dengan Smart Notch rata tepi atas (`y = 0`) berlekuk cekung (*shoulder ears*) serta hit-testing Win32 16ms.

### Fixed
- Menghilangkan artefak kotak abu-abu pada tab Notifikasi Smart Notch.

## [1.4.0] - 2026-12-08

### Added
- Visualisasi **Diagram Keuangan 4 Timeline** (Harian, Mingguan, Bulanan, Tahunan) konsisten di Android dan Desktop.

### Fixed
- Perbaikan pemindaian QR pairing menggunakan kamera pada `mobile_scanner v7`.

## [1.3.3] - 2026-12-02

### Security
- Pengetatan validasi replay protection pada WebSocket LAN Sync dan batas iterasi PBKDF2 pada backup JSON terenkripsi (`b5e7456`).

## [1.3.2] - 2026-12-02

### Fixed
- Aturan ProGuard R8 untuk mempertahankan `Gson TypeToken`, pemutaran audio alarm, dukungan repeat/snooze, dan penjadwalan ulang alarm saat startup (`791bf33`).

## [1.3.1] - 2026-12-02

### Changed
- Aktivasi *core library desugaring* dan penyelarasan `compileSdk 36` pada build Android (`e08797f`).

## [1.3.0] - 2026-12-02

### Added
- Impor jadwal Excel multi-sheet KRS dan format matriks jadwal mingguan (`590a24f`).

## [1.2.0] - 2026-12-01

### Changed
- Redesign antarmuka **Bento Grid** dan penerapan design tokens (`design-system/awaken/MASTER.md`) beserta modal impor Excel (`01cf03e`, `e2a81fe`).

## [1.1.0] - 2026-12-01

### Added
- Modul Jadwal Mingguan, pengimpor Excel/CSV, migrasi skema database SQLite v2, dan perluasan sinkronisasi LAN (`023b6f1`).

## [1.0.0] - 2026-11-30

### Added
- Rilis perdana aplikasi produktivitas pribadi *offline-first* **AWAKEN** (Keuangan, Habit & Streak, Alarm & Quiet Hours) dengan LAN Sync terenkripsi X25519 + AES-256-GCM + HMAC-SHA256 (`3bfb13e`).
