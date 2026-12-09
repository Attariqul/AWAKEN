# Changelog

Seluruh perubahan penting pada proyek **AWAKEN** didokumentasikan pada berkas ini.

Format mengacu pada [Keep a Changelog](https://keepachangelog.com/id/1.1.0/) dan penomoran versi mengikuti [Semantic Versioning 2.0.0](https://semver.org/) (`MAJOR.MINOR.PATCH`).

## [Unreleased]

## [3.0.1] - 2026-12-09

### Changed
- **Pengembalian Tema Pra-Palet (*Deep Slate / Cool Slate Glass*):** mengembalikan token warna tema pada Desktop (`index.css`, `DynamicNotch.tsx`, `FullConsole.tsx`, dan seluruh halaman Console), Flutter (`lib/core/theme/awaken_theme.dart`), serta `design-system/awaken/MASTER.md` ke gaya kaca slate/biru asli sambil mempertahankan seluruh perbaikan animasi dan navigasi Notch terbaru.

### Added
- **Indikator AI Aktif & Persentase Sisa Token di Tengah Dynamic Notch:** menambahkan komponen `AiProviderIcon.tsx` (ikon vektor spesifik 6 provider AI + fallback) serta menampilkan ikon AI yang sedang berjalan dengan efek glow lembut (`.ai-glow-aura` + `drop-shadow`) di samping persentase sisa token (`XX%`, `ERR`, atau `--%`) tepat di tengah Compact Notch (`width: 272px`, Win32 initial `hit_rect: 300px`).
- **Paritas Android `v3.0.1+16` — Online Hybrid AI Token Tracker (Tanpa Smart Notch):** menambahkan skema SQLite lokal v3 (`ai_provider_accounts`, `ai_usage_snapshots`, tidak masuk `syncTables`), penyimpanan API Key aman di Android Keystore (`SecretStore`), layanan polling 6 provider AI (`AiTokenService`), halaman penuh `AiTokensScreen` (KPI, form tambah/edit + Uji Koneksi, kartu akun, grafik riwayat `CustomPainter`), kartu ringkas AI Token di `DashboardScreen`, serta guard `!Platform.isAndroid` agar Smart Notch tetap nonaktif di Android.

## [3.0.0] - 2026-12-09

### Added
- **Online Hybrid AI Token & Kuota Tracking (Fase 1 Desktop — jalur `v3.x.x`):** halaman penuh **AI Token** (`AiTokensPage.tsx`) di Console dan kartu ringkas **AI Token & Kuota** pada tab **`Ikhtisar`** Dynamic Notch.
- **Dukungan 6 Provider AI Online:** OpenRouter (`/credits` & `/auth/key`), DeepSeek (`/user/balance`), OpenAI Admin (`/organization/costs` & `/organization/usage/completions`), Anthropic Admin (`/organizations/cost_report` & `/organizations/usage_report/messages`), Groq (`x-ratelimit-*` headers), dan Gemini API (validasi koneksi + header rate limit / kuota target) via `reqwest 0.12` (`rustls-tls`).
- **Penyimpanan Kunci Aman & Cache Lokal:** API Key disimpan hanya di Windows Credential Vault (`keyring` dengan fallback `.secrets.json` di Drive `D:`), tidak pernah dikirim mentah ke UI maupun disinkronkan via LAN Sync (`SYNC_TABLES`), dengan riwayat snapshot lokal di SQLite (`ai_provider_accounts`, `ai_usage_snapshots`) dan grafik tren Recharts.
- **Peringatan Kuota Menipis di Dynamic Notch:** notifikasi toast otomatis (`awaken://notch-toast`) sekali per hari saat sisa kuota/saldo `<= alert_threshold_pct` (tetap menghormati guard Fullscreen & Jam Hening).

## [2.3.1] - 2026-12-09

### Fixed
- **Stabilitas & Kehalusan Animasi Hover Dynamic Notch:** menonaktifkan WebView2 background throttling (`backgroundThrottling: "disabled"` + flag GPU Chromium di `tauri.conf.json`), memindah transisi ukuran/radius kapsul Notch ke CSS deterministik `.notch-shell-morph`, memperketat hysteresis Win32 hover tracker (`win32_notch.rs`), dan menambahkan `focusGraceUntilRef` di `App.tsx`.

### Added
- **Antrean & Navigasi Cepat Pop-Out Toast:** menambahkan `toastQueue` (prev/next), jeda countdown otomatis saat kursor hover di atas pop-out toast, tombol pintas navigasi (`Notifikasi`, `Ikhtisar`, `Mendatang`, `Filter`) pada popup toast, dan inline banner di dalam Expanded Notch saat toast muncul pada tab lain.

## [2.3.0] - 2026-12-09

### Added
- **Desktop Per-App Notification Routing (Dynamic Notch vs Windows Banner):** halaman baru **Filter Notifikasi** pada Console Penuh untuk mengatur secara independen aplikasi Windows mana yang tampil di **Dynamic Notch** (`show_in_notch`), menampilkan **Banner Windows** (`allow_windows_banner` via Registry `ShowBanner`), serta **Auto-Peek** (`auto_peek`) dan opsi pembersihan dari Action Center (`clear_from_action_center`).
- **Kebijakan Anti-Spam Opt-In (`Notch = OFF` by default):** pemindai otomatis `HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\*` dan auto-discovery aplikasi baru mendaftarkan seluruh aplikasi ke tabel lokal `notification_app_rules` dengan default `show_in_notch = false` sampai dinyalakan manual oleh pengguna.
- **Auto-Peek Toast 4,5 Detik & Fullscreen/Quiet Hours Guard:** state `toast` Glassmorphism baru pada `DynamicNotch.tsx` yang menampilkan lencana aplikasi, judul, dan pesan singkat selama 4,5 detik, serta otomatis beralih ke mode senyap (masuk ke tab Notifikasi tanpa popup) saat ada game/aplikasi Fullscreen atau Jam Hening aktif.
- **Sparse MSIX Package Identity di Drive `D:`:** manifest `desktop-rust/src-tauri/sparse/AppxManifest.xml` (`AllowExternalContent` + `userNotificationListener`) dan skrip `register_sparse_identity.ps1` untuk mengaktifkan `Windows.UI.Notifications.Management.UserNotificationListener` tanpa memindahkan `awaken-desktop.exe` atau `data/awaken.db` dari Drive `D:`.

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
