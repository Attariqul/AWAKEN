# PRD — AWAKEN Next Update Roadmap (`v2.2.0` → `v2.3.x` → `v3.x.x` → `v4.0.0`)

**Status:** Active Roadmap · `v3.4.0+22` (Quick Launcher, Virtual `.zip` Explorer, Hybrid File Index & Start Menu) Verified  
**Tanggal Pembaruan:** 2026-12-29  
**Repositori:** `d:\laporan antigravity\projects\AWAKEN` (`origin/main` · baseline commit `e049cda`)  

> **PRD Aktif Berikutnya (`v3.2.2` → `v3.3.0`):** Lihat [PRD-V3.3-AUDIT-TASKBAR-EXPLORER.md](./PRD-V3.3-AUDIT-TASKBAR-EXPLORER.md) untuk rencana perbaikan hasil `/ponytail-audit` (**Fase 0 · `v3.2.2`**) dan implementasi Pure Rust **Custom Taskbar (AppBar)** + **Standalone Custom File Explorer** (**Fase 1 · `v3.3.0`**).

---

## 1. Ringkasan Ekosistem & Aturan Kerja (Konteks Handoff)

**AWAKEN** adalah aplikasi produktivitas pribadi *offline-first* lintas perangkat dengan *Encrypted LAN Sync*:
- **Desktop Node (`desktop-rust/`):** Rust (`Tauri v2`) + React 19 + TypeScript + Tailwind CSS v4 + Framer Motion Glassmorphism + Win32 Native API (`win32_notch.rs`, `media_privacy.rs`).
- **Mobile Node (`lib/`):** Flutter (Dart) + Riverpod + SQLite WAL + `mobile_scanner v7` QR Scanner + HyperOS Alarm Diagnostics.
- **Database Lokal & Sinkronisasi Saat Ini:** SQLite Schema v2 (10 tabel) + `LwwMerger` atomik + X25519 ECDH / HKDF-SHA256 / AES-256-GCM / HMAC-SHA256 (`EncryptedEnvelope`) + Windows Credential Manager (`keyring` fitur `windows-native` + fallback `secrets_fallback.json` di Drive `D:`).

### Aturan Wajib Lingkungan (`AGENTS.md`)
- **Dilarang keras menyimpan SDK, toolchain, cache, atau data database proyek di drive `C:`:**
  - Rust toolchain & Cargo cache: `D:\laporan antigravity\tools\.rustup` & `D:\laporan antigravity\tools\.cargo`
  - NPM cache: `D:\laporan antigravity\tools\.npm-cache`
  - Android/Flutter tools & cache: `D:\laporan antigravity\tools\.android-sdk`, `.gradle`, `.pub-cache`
  - SQLite desktop disimpan relatif terhadap binary di folder `data\awaken.db` pada Drive `D:`.
- Untuk setiap perintah `cargo` / `npx tauri build`, gunakan environment:
  ```powershell
  $env:RUSTUP_HOME = "D:\laporan antigravity\tools\.rustup"
  $env:CARGO_HOME = "D:\laporan antigravity\tools\.cargo"
  $env:npm_config_cache = "D:\laporan antigravity\tools\.npm-cache"
  $env:PATH = "D:\laporan antigravity\tools\.cargo\bin;$env:PATH"
  ```

### Baseline Terverifikasi (`v3.0.1+16`)
- **Rust Desktop:** `cargo test --lib --offline` **11/11 lulus**; `npm run build` **2.412 modul lulus**; `npx tauri build --no-bundle` sukses (`desktop-rust/src-tauri/target/release/awaken-desktop.exe`).
- **Flutter Android:** `flutter analyze --no-pub` bersih; `flutter test --no-pub` **48/48 lulus**; APK rilis sukses dibuild.
- **Shortcut Windows:** Desktop & Start Menu `AWAKEN.lnk` menunjuk ke `awaken-desktop.exe`.

---

## 2. Urutan Eksekusi Milestone

Semua fitur selanjutnya dikerjakan **berurutan** sesuai keputusan produk yang sudah dikunci:

1. **Milestone 0 (`v2.2.0` — ✅ Selesai):** Penyelarasan *Semantic Versioning* 3-angka + `CHANGELOG.md` + `scripts/bump_version.ps1` + badge versi di UI.
2. **Milestone 1 (`v2.3.0` & `v2.3.1` — ✅ Selesai · Plan B):** *Desktop Per-App Notification Routing* — kendalikan aplikasi Windows mana yang boleh tampil di **Dynamic Notch** secara terpisah dari banner **Windows Notifications** (default: **nyalakan manual**), ditambah patch stabilitas animasi hover & antrean navigasi pop-out toast.
3. **Milestone 2 (`v3.x.x` — ✅ `v3.0.0` & `v3.0.1` Selesai · Lanjut `v3.1.0+`):** *AWAKEN Online Hybrid — AI Token & Quota Tracking* (pemantauan sisa saldo USD, spend bulanan, & rate-limit 6 provider AI secara online, Credential Vault lokal, serta indikator ikon AI aktif dengan glow + persentase sisa token di tengah Compact Notch).
4. **Milestone 3 (`v4.0.0` — 🔜 Next Major · Plan A):** *AWAKEN Online Hybrid + Real-Time Read-Only E-Wallet Auto-Capture* (**DANA, OVO + OVO Points, GoPay + GoPay Coins**, langsung catat & tandai) + **Cloudflare Workers Zero-Knowledge Relay**.

---

## 3. Milestone 0 — `v2.2.0`: Semantic Versioning Baseline & Tooling

### 3.1 Aturan 3 Kode Angka (`MAJOR.MINOR.PATCH`)
- **`MAJOR` (Angka 1):** Migrasi arsitektur/engine utama atau perubahan skema protokol besar (*breaking*).
- **`MINOR` (Angka 2):** Penambahan fitur baru yang kompatibel ke belakang (mereset `PATCH` ke `0`).
- **`PATCH` (Angka 3):** Perbaikan bug, penambalan keamanan, optimasi performa, & perbaikan konfigurasi build.

### 3.2 Audit Posisi Versi Saat Ini (`v3.2.1`, `versionCode 19`)

| Versi | Basis Commit / Rilis | Tipe | Cakupan Utama |
| :--- | :--- | :--- | :--- |
| `v1.0.0` | `3bfb13e` (2026-11-30) | Major | Rilis perdana Flutter offline-first + LAN sync terenkripsi |
| `v1.1.0` | `023b6f1` (2026-12-01) | Minor | Jadwal Mingguan, Excel/CSV importer, SQLite v2 |
| `v1.2.0` | `01cf03e`, `e2a81fe` | Minor | Redesign Bento UI + Design Tokens (`MASTER.md`) |
| `v1.3.0` | `590a24f` (2026-12-02) | Minor | Impor Excel multi-sheet KRS & matriks jadwal mingguan |
| `v1.3.1` | `e08797f` (2026-12-02) | Patch | Core library desugaring & alignment `compileSdk 36` |
| `v1.3.2` | `791bf33` (2026-12-02) | Patch | Fix R8 `Gson TypeToken`, audio alarm, repeat/snooze, startup reschedule |
| `v1.3.3` | `b5e7456` (2026-12-02) | Patch | Security fix: validasi WebSocket replay & batas PBKDF2 |
| `v1.4.0` | *(dalam `9a9197d`)* | Minor | Diagram Keuangan 4 Timeline (Harian/Mingguan/Bulanan/Tahunan) & fix kamera QR `mobile_scanner v7` |
| `v2.0.0` | `9a9197d` (2026-12-08) | Major | Migrasi Desktop ke Rust (`Tauri v2` + React 19 + Framer Motion), MacBook Concave Notch `y=0`, fix kotak abu-abu tab Notifikasi |
| `v2.1.0` | `9a9197d` (2026-12-08) | Minor | Tema penuh Glassmorphism, navigasi *hover-to-switch*, fix sinkronisasi frame jendela |
| `v2.1.1` | `9a9197d` (2026-12-08) | Patch | Transisi Win32 atomik `SetWindowPos`, shortcut `Ctrl + +` alarm, fix `window.show()` Notch |
| `v2.1.2` | `9a9197d` (2026-12-08) | Patch | Fix LAN Sync Android↔Desktop (`keyring windows-native`, padding WS token, prioritas IP Wi-Fi, normalisasi `"AWAKEN Android"`) |
| `v2.2.0` | `abb6f3c` (2026-12-08) | Minor | Gelembung sensor terpisah **Mic (Aktif/Mute)** & **Kamera (On/Preview `D0`)** di kanan Notch + tab **`Mendatang`** |
| `v2.3.0` | `2026-12-09` | Minor | *Desktop Per-App Notification Routing* (Notch vs Windows Banner), Sparse MSIX Identity, Auto-Peek Toast + Fullscreen Guard |
| `v2.3.1` | `2026-12-09` | Patch | Fix animasi hover Notch (`backgroundThrottling: "disabled"`, `.notch-shell-morph`, Win32 hysteresis) + antrean & navigasi cepat pop-out toast |
| `v3.0.0` | `2026-12-09` | Major | **Online Hybrid AI Token & Kuota Tracking (Fase 1 Desktop):** 6 provider AI, Credential Vault lokal, SQLite cache + Recharts, peringatan kuota Notch |
| `v3.0.1` | `140d1c5` (2026-12-09) | Patch | Kembalikan tema kaca pra-palet (*Deep Slate / Cool Slate*) + indikator tengah Compact Notch (ikon AI aktif glow + persentase sisa token) |
| `v3.0.2` | `a524594` (2026-12-13) | Patch | Alur kerja branching Multi-AI (`AGENTS.md`, `docs/BRANCHING.md`, `.github/workflows/ci.yml`) & perbaikan CI `flutter analyze --no-fatal-infos` |
| `v3.1.0` | `836b9b5` (2026-12-27) | Minor | **Pure Rust Native Dynamic Island (Phase 1):** migrasi desktop penuh ke Pure Rust + Win32 + `tiny-skia` + `fontdue`, Pill/Flush Notch, Ultra-Mini, Multi-Monitor, DWM VSync |
| `v3.1.1` | `c18247a` (2026-12-27) | Patch | **Luna Land Phase 2:** SMTC Media Player, Lirik Sinkron v3 (LRCLIB/NetEase), terjemahan ID/EN ber-cache di `D:`, System HUD & WASAPI Audio Output Switcher |
| `v3.1.2` | `8bbbfef` (2026-12-28) | Patch | Redesign ikon brand `AwakenMark` monokrom (PNG/ICO), 6-bar mint waveform, karaoke wipe, ikon transport double-triangle, & kartu visual pengaturan |
| `v3.1.3` | `877f735` (2026-12-28) | Patch | Tema **Obsidian Carbon Monochrome** (`#09090B`/`#0E0E11`/`#141417`) & fitur lokal **Durasi Penggunaan Layar** (`screen_time_daily`, grafik 14 hari + 3 KPI) |
| `v3.1.4` | `4a9cb6d` (2026-12-28) | Patch | Fisika pegas substepped (`anim.rs`), fade `Canvas::alpha_mul`, toggle pill-stretch, zero-hitch DIB/Pixmap morph, & loop VSync `DwmFlush()` Console |
| `v3.1.5` | `0526be6` (2026-12-28) | Patch | **Deteksi Lagu Bot Discord Jockie Music:** toast interceptor + all-endpoint WASAPI + isolated `Discord.exe` process loopback + pure-Rust Shazam `0xCAFE2580`, cover art, 1-klik re-detect, & CLI `--probe-discord-song` |
| `v3.2.0` | `e143096` (2026-12-28) | Minor | **Paritas Android `v3.2.0+18`:** tema Obsidian Carbon Monochrome, ikon `AwakenMark` & launcher/splash baru, SQLite v4 `screen_time_daily` + bridge `UsageStatsManager`, 3 KPI atas, & grafik Durasi Penggunaan Layar 14 hari interaktif |
| **`v3.2.1`** | `HEAD` (2026-12-29) | **Patch** | **Pembersihan Struktur Pure Rust Desktop:** meratakan `desktop-rust/src-tauri/` ke `desktop-rust/`, menghapus sisa Tauri/Node (`node_modules/`, `dist/`, `gen/`) & runner warisan `windows/`, memperbarui CI/skrip/dokumen |

### 3.3 Spesifikasi Perubahan Milestone 0
1. Sinkronkan ke **`2.2.0`** pada seluruh manifest:
   - `pubspec.yaml` → `version: 2.2.0+13`
   - `lib/core/constants/app_constants.dart` → `static const String appVersion = '2.2.0';`
   - `desktop-rust/package.json` → `"version": "2.2.0"`
   - `desktop-rust/src-tauri/Cargo.toml` → `version = "2.2.0"`
   - `desktop-rust/src-tauri/tauri.conf.json` → `"version": "2.2.0"`
2. Ekspos `app_version: env!("CARGO_PKG_VERSION").to_string()` di `AppSnapshot` (`models.rs` + `lib.rs` + `types.ts`) dan tampilkan badge kecil versi di sidebar `FullConsole.tsx` serta layar info di Flutter.
3. Buat `CHANGELOG.md` di root repo (format *Keep a Changelog* memuat `v1.0.0`–`v2.2.0`) dan perbarui badge versi di `README.md`.
4. Buat script `scripts/bump_version.ps1` dengan parameter `-Bump major|minor|patch` (atau `-SetVersion x.y.z`) yang memutakhirkan ke-5 manifest sekaligus menaikkan `versionCode` Android `+1`.
5. **Acceptance Criteria:** Semua manifest konsisten `2.2.0`, `bump_version.ps1 -WhatIf` berjalan bersih, `cargo test --lib` + `npm run build` + `flutter test --no-pub` lulus, commit & tag Git `v2.2.0`.

---

## 4. Milestone 1 — `v2.3.0` & `v2.3.1` (Plan B — ✅ Selesai & Terverifikasi): Desktop Per-App Notification Routing

> **Status Implementasi:** Selesai pada `2026-12-09` (`v2.3.0` routing inti + patch stabilitas `v2.3.1`). Seluruh fitur berjalan tanpa regresi dari `v2.2.0`.

### 4.1 Keputusan Produk Terkunci
- Pengguna dapat menyalakan/mematikan secara **independen per aplikasi Windows**:
  1. **Tampil di Dynamic Notch (`show_in_notch`)**
  2. **Tampil sebagai Banner Windows (`allow_windows_banner`)**
- **Default Aplikasi Baru:** **Notch = OFF** (*Opt-in / Nyalakan Manual*). Aplikasi baru yang terdeteksi otomatis masuk ke daftar pengaturan dengan `show_in_notch = 0` agar Notch bebas spam sampai pengguna menyalakannya secara sadar.
- **Fullscreen / Quiet Hours Guard:** Saat ada aplikasi/game fullscreen (`should_suppress_shortcuts()` sudah ada di `win32_notch.rs`) atau Quiet Hours aktif, notifikasi yang diizinkan tetap masuk ke tab **Notifikasi** di Notch tanpa memunculkan *auto-peek* popup di layar.

### 4.2 Arsitektur Teknis Windows 11

```mermaid
flowchart LR
  AppWin["Aplikasi Windows<br/>(WhatsApp, Discord, Chrome, dll.)"] --> WNP["Windows Notification Platform"]
  WNP --> UNL["Rust WinRT Listener<br/>UserNotificationListener (Sparse MSIX)"]
  UNL --> Rule["Cek Tabel notification_app_rules<br/>(Default: show_in_notch = 0)"]
  Rule -- "OFF" --> Skip["Abaikan dari Notch"]
  Rule -- "ON" --> Guard["Cek Fullscreen / Quiet Hours"]
  Guard -- "Normal" --> Peek["Auto-Peek 4–5 dtk di Notch<br/>+ Tambah ke Tab Notifikasi"]
  Guard -- "Fullscreen" --> InboxOnly["Simpan ke Tab Notifikasi (Senyap)"]
```

#### Persyaratan Penting Windows API (`UserNotificationListener`)
1. **Package Identity via Sparse MSIX Package:**
   - API WinRT `Windows.UI.Notifications.Management.UserNotificationListener` menolak akses untuk aplikasi `.exe` *unpackaged* biasa.
   - Solusi resmi Microsoft: tambahkan manifest identitas **Sparse MSIX** (`desktop-rust/src-tauri/sparse/AppxManifest.xml` dengan `<uap10:AllowExternalContent>true</uap10:AllowExternalContent>` dan `<uap10:Capability Name="userNotificationListener" />`) + skrip registrasi PowerShell (`Add-AppxPackage -Register ... -ExternalLocation "D:\laporan antigravity\projects\AWAKEN\desktop-rust\src-tauri\target\release\"`) dengan sertifikat *self-signed* lokal.
   - **Keuntungan:** `awaken-desktop.exe` dan `data/awaken.db` **tetap tinggal di Drive `D:`**, tidak pindah ke `C:\Program Files\WindowsApps`.
2. **Pemisahan Notch ON/OFF vs Windows Banner ON/OFF:**
   - Windows tetap harus mengirim notifikasi ke saluran sistem (`Registry ...\Notifications\Settings\<AUMID>\Enabled != 0`) agar `UserNotificationListener` bisa membacanya.
   - Untuk mematikan **Banner Popup Windows** tanpa memutus `UserNotificationListener`: set nilai DWORD `ShowBanner = 0` di `HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\<AUMID>`, serta sediakan opsi per-aplikasi `clear_from_action_center` (`listener.RemoveNotification(notif_id)`) + tombol pintasan `ms-settings:notifications`.

| Notch | Windows Banner | Efek Nyata di Desktop |
| :---: | :---: | :--- |
| **ON** | **ON** | Muncul di Dynamic Notch & tetap muncul di pojok kanan bawah Windows. |
| **ON** | **OFF** | Banner Windows disembunyikan (`ShowBanner = 0`) → hanya tampil elegan di Dynamic Notch. |
| **OFF** | **ON** | Diabaikan AWAKEN → hanya tampil di Windows seperti biasa. |
| **OFF** | **OFF** | Tidak muncul di Notch maupun banner Windows. |

### 4.3 Komponen yang Akan Diubah / Ditambah
1. **`desktop-rust/src-tauri/Cargo.toml`:** Tambah fitur `windows 0.58`: `"UI_Notifications"`, `"UI_Notifications_Management"`, `"Win32_System_WinRT"`, `"ApplicationModel"`.
2. **[NEW] `desktop-rust/src-tauri/sparse/AppxManifest.xml`** & **`desktop-rust/src-tauri/sparse/register_sparse_identity.ps1`**.
3. **`desktop-rust/src-tauri/src/db.rs` & `models.rs`:**
   - Tambah tabel lokal `notification_app_rules` (`app_id PK`, `display_name`, `show_in_notch`, `auto_peek`, `allow_windows_banner`, `clear_from_action_center`, `updated_at`). *(Hanya lokal Desktop, tidak masuk tabel sync Android).*
4. **[NEW] `desktop-rust/src-tauri/src/win_notifications.rs`:**
   - Pemindai daftar AUMID dari `HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\*` + auto-register AUMID baru saat notifikasi masuk.
   - Poller / event listener `UserNotificationListener` yang memfilter berdasarkan `show_in_notch`, me-route ke `AlarmEngine::push_notification(...)`, dan mengirim event `awaken://notch-toast` untuk *auto-peek*.
   - Helper baca/tulis `ShowBanner` Registry & buka `ms-settings:notifications`.
5. **Frontend (`src/components/DynamicNotch.tsx` + halaman pengaturan di `FullConsole.tsx`):**
   - Tambah halaman/tab **Pengaturan Notifikasi** di sidebar Console Penuh: bar status izin *Notification Access* + tombol *Minta Izin* / *Registrasi Identitas Sparse*, pencarian aplikasi, dan daftar aplikasi dengan 2 toggle sejajar (**Tampil di Notch** & **Banner Windows**) + toggle **Auto-Peek**.
   - Tambah state `toast` *auto-peek* 4–5 detik di `DynamicNotch.tsx` (tampilkan ikon/nama aplikasi, judul, 1 baris pesan, tombol klik ke tab Notifikasi / dismiss `X`).

### 4.4 Acceptance Criteria Milestone 1 (`v2.3.0` & `v2.3.1` — ✅ Lulus)
- Aplikasi baru yang muncul otomatis berstatus **Notch = OFF**.
- Mengaktifkan WhatsApp (`Notch ON`, `Banner Windows OFF`) & Chrome (`Notch OFF`, `Banner Windows ON`) berjalan sesuai tabel routing tanpa mengganggu game Fullscreen.
- Patch `v2.3.1`: animasi hover & auto-peek Notch konsisten bebas jitter (`backgroundThrottling: "disabled"`, `.notch-shell-morph`, Win32 hysteresis + `focusGraceUntilRef`), dilengkapi antrean `toastQueue` & tombol navigasi cepat (`Notifikasi`, `Ikhtisar`, `Mendatang`, `Filter`).
- `cargo test --lib` (termasuk unit test CRUD `notification_app_rules` & filter AUMID), `npm run build`, dan `npx tauri build --no-bundle` lulus 100%.

---

## 5. Milestone 2 — `v3.x.x` (`v3.0.0` & `v3.0.1` ✅ Selesai · Lanjut `v3.1.0+`): Online Hybrid AI Token & Quota Tracking

### 5.1 Arsitektur & Fitur Terimplementasi (`v3.0.0` & `v3.0.1`)
- **6 Provider AI Online (`desktop-rust/src-tauri/src/ai_tokens.rs`):**
  1. **OpenRouter** (`GET /credits` & `GET /auth/key`) — sisa kredit USD & pemakaian.
  2. **DeepSeek** (`GET /user/balance`) — `total_balance`, `granted_balance`, `topped_up_balance`.
  3. **OpenAI Admin** (`GET /organization/costs` & `/organization/usage/completions`, memerlukan Admin Key `sk-admin-...`).
  4. **Anthropic Admin** (`GET /organizations/cost_report` & `/organizations/usage_report/messages`, memerlukan Admin Key `sk-ant-admin...`).
  5. **Groq** (`x-ratelimit-remaining-tokens`, `x-ratelimit-limit-tokens`, `x-ratelimit-remaining-requests` tanpa membakar token).
  6. **Gemini API** (validasi key + pembacaan header rate limit / target kuota pengguna).
- **Keamanan Kunci & Penyimpanan Lokal:**
  - API Key disimpan terpisah di Windows Credential Vault (`keyring` + `.secrets.json` di Drive `D:`, dikelola `crypto.rs`), dimasking (`sk-o••••3210`) saat dikirim ke UI, serta **dikecualikan** dari `SYNC_TABLES` LAN Sync.
  - Riwayat polling disimpan secara lokal pada tabel `ai_provider_accounts` dan `ai_usage_snapshots` (`db.rs`, retensi 90 snapshot/akun).
- **UI & Indikator Dynamic Notch (`v3.0.0` + `v3.0.1`):**
  - Halaman penuh **`AI Token`** (`AiTokensPage.tsx`): ringkasan KPI saldo/spend, form 6 provider + **Uji Koneksi**, kartu akun, serta grafik riwayat Recharts (`AreaChart`).
  - Kartu ringkas **AI Token & Kuota** pada tab **`Ikhtisar`** di `DynamicNotch.tsx` + peringatan kuota menipis otomatis 1×/hari (`awaken://notch-toast`) yang menghormati guard Fullscreen & Jam Hening.
  - **`v3.0.1` — Tema Pra-Palet & Tengah Compact Notch:** mengembalikan gaya *Deep Slate / Cool Slate Glass* dan menambahkan indikator aktif tepat di **bagian tengah Compact Dynamic Notch** (`width: 272px`, `AiProviderIcon.tsx`) yang menampilkan ikon AI spesifik dengan aura glow halus (`.ai-glow-aura`) beserta persentase sisa token (`XX%`) di sebelahnya.

### 5.2 Rencana Lanjutan Jalur `v3.x.x` (`v3.1.0+`)
- **Burn-Rate & Proyeksi Habis Kuota:** kalkulasi kecepatan pemakaian harian/jam dari `ai_usage_snapshots` serta estimasi sisa hari sebelum saldo/token mencapai ambang peringatan.
- **Pinned / Multi-AI Rotation di Tengah Notch:** opsi pin akun utama atau rotasi otomatis antar-provider aktif di bagian tengah Compact Notch.
- **Read-Only Telemetry ke Android (Opsional Online Hybrid):** sinkronkan status ringkas (`label`, `remaining_pct`, `fetched_at`) secara *read-only* ke Flutter tanpa pernah menyentuh atau mengirim API Key keluar dari Desktop Vault.

---

## 6. Milestone 3 — `v4.0.0` (Plan A — Next Major): Online Hybrid + Real-Time Read-Only E-Wallet & Cloudflare Workers

### 6.1 Keputusan Produk Terkunci
- **Jalur Integrasi:** **Opsi A — Android `NotificationListenerService` + Cloudflare Workers (Zero-Knowledge E2EE)** *(100% Read-Only, tanpa PIN/password/OTP e-wallet, tanpa PT/BI-SNAP)*.
- **Target E-Wallet Prioritas:** **DANA, OVO (termasuk OVO Points), dan GoPay (termasuk GoPay Coins)**.
- **Perilaku Pencatatan:** **Langsung catat & tandai** (*immediate balance & chart update* dengan status `confirmed`, diberi lencana sumber `source` + status `review_status = needs_review` bila kategori merchant perlu konfirmasi).
- **Split Payment Poin/Koin:** Mendukung pemetaan hingga **5 dompet/sub-saldo** (`DANA`, `OVO Cash`, `OVO Points`, `GoPay`, `GoPay Coins`) dan memecah pembayaran campuran (mis. `GoPay Rp 20.000 + GoPay Coins Rp 5.000`) secara akurat.
- **Cloudflare Workers:** Dibangun sebagai proyek siap-deploy (`cloud-relay/`), di-deploy ke akun Cloudflare saat pengguna siap.

### 6.2 Evolusi Skema SQLite v3 (Android `app_database.dart` & Desktop `db.rs` + `lww_merger`)
Tambahkan 3 kolom *backward-compatible* pada tabel `transactions`:
```sql
ALTER TABLE transactions ADD COLUMN source TEXT NOT NULL DEFAULT 'manual';
-- Nilai: 'manual' | 'notif_dana' | 'notif_ovo' | 'notif_gopay'

ALTER TABLE transactions ADD COLUMN external_ref_hash TEXT;
-- SHA-256(wallet_id | tx_type | amount | normalized_merchant | floor(epoch_sec / 120))

ALTER TABLE transactions ADD COLUMN review_status TEXT NOT NULL DEFAULT 'confirmed';
-- Nilai: 'confirmed' | 'needs_review'

CREATE UNIQUE INDEX IF NOT EXISTS uq_tx_external_ref
  ON transactions(external_ref_hash)
  WHERE external_ref_hash IS NOT NULL AND deleted_at IS NULL;
```
- **Penting untuk Sync LWW:** Perbarui daftar kolom yang diizinkan pada `LwwMerger` (Flutter & `allowed_columns("transactions")` di `desktop-rust/src-tauri/src/db.rs`) serta model JSON sehingga kolom `source`, `external_ref_hash`, dan `review_status` ikut tersinkron bersih tanpa terpotong sanitasi!

### 6.3 Android Native Listener, Parser, & Transfer Matcher (`android/` & `lib/`)
1. **Allowlist Package Ketat (Hanya 3 E-Wallet):**
   - `id.dana` (DANA)
   - `ovo.id` (OVO)
   - `com.gojek.gopay`, `com.gojek.app` (GoPay)
2. **Kotlin Native Service (`EwalletNotificationListenerService.kt`):**
   - Didaftarkan di `AndroidManifest.xml` dengan `BIND_NOTIFICATION_LISTENER_SERVICE`.
   - Menangkap notifikasi meski UI AWAKEN sedang mati → menyaring paket allowlist → menulis ke tabel antrean lokal (`ewallet_raw_queue`) → memicu *MethodChannel* (bila engine hidup) atau *WorkManager* untuk langsung parse + push ke Cloudflare Relay.
3. **Parser & Anti-Promo Filter (`lib/domain/services/ewallet_notification_parser.dart`):**
   - Tolak notifikasi OTP/promo/iklan (`promo`, `voucher`, `cashback hingga`, `diskon`, `kode otp`, `jangan bagikan`, `yuk`, dsb.) maupun pesan tanpa angka `Rp` valid.
   - Ekstrak nominal rupiah, jenis (`expense` / `income`), nominal OVO Points / GoPay Coins bila ada (*split payment*), nama merchant, & *auto-categorize* (`Makan`, `Belanja`, `Transportasi`, `Tagihan`, `Lainnya`). Bila kategori tidak yakin → `review_status = 'needs_review'`.
4. **Transfer Matcher (`±3 menit`):**
   - Mendeteksi pasangan `expense` & `income` antar-dompet dalam jendela `±180 detik` dengan nominal sama (atau selisih admin Rp 500–Rp 2.500), lalu menggabungkannya menjadi transaksi `transfer` agar pemasukan/pengeluaran bulanan tidak menggelembung.
5. **UI Flutter Baru:**
   - Halaman pengaturan **Auto-Catat E-Wallet**: status izin *Notification Access* (plus panduan HyperOS *"Allow restricted settings"* + *Autostart*), pemetaan 5 dompet (`DANA`, `OVO Cash`, `OVO Points`, `GoPay`, `GoPay Coins`), dan daftar cepat transaksi bertanda `Perlu Ditinjau`.

### 6.4 Arsitektur Cloudflare Workers (`cloud-relay/`) — Zero-Knowledge Relay

| Komponen | Fungsi | Keamanan |
| :--- | :--- | :--- |
| **`cloud-relay/src/index.ts`** | Worker Router (`POST /v1/sync/push`, `GET /v1/sync/pull`, `GET /v1/ws`) | `VAULT_API_TOKEN` (via Wrangler Secrets) + rate limit + HTTPS TLS 1.3 |
| **Cloudflare D1** | Menyimpan `seq` + *ciphertext* `EncryptedEnvelope` + `sender_device_id` + `created_at` | **Zero-Knowledge:** Cloudflare hanya melihat JSON terenkripsi AES-256-GCM + HMAC |
| **Durable Object (`SyncRoom`)** | WebSocket Hibernation API untuk *broadcast real-time* `< 1 dtk` ke Desktop | Token sesi HMAC + auto-hibernate hemat kuota Free Plan |

- **Kunci Enkripsi Cloud (*Vault Master Key*):** Tetap disimpan lokal (Android Keystore & Windows Credential Manager) dan dibagikan 1× melalui QR Pairing antara HP ↔ Laptop sehingga server Cloudflare tidak pernah bisa membaca data transaksi pengguna.

### 6.5 Integrasi AWAKEN Desktop (Rust)
- Tambah `CloudSyncClient` di `desktop-rust/src-tauri/src/sync.rs` + konfigurasi URL Worker & Vault Token di `SyncPage.tsx`:
  - Startup → `GET /v1/sync/pull?after_seq=<last>` + buka WebSocket ke `wss://<worker>/v1/ws`.
  - Transport hybrid cerdas: prioritas **LAN Sync** jika perangkat di Wi-Fi sama, otomatis pakai **Cloud Relay WSS** di luar rumah / 4G-5G.
  - Saat transaksi e-wallet masuk → dekripsi, merge SQLite v3, update 4 diagram keuangan seketika, dan munculkan notifikasi di **Dynamic Notch** (mis. `DANA • -Rp 25.000 · Indomaret`).

### 6.6 Acceptance Criteria Milestone 3 (`v4.0.0`)
- Unit test Dart (`flutter test --no-pub`): parser positif/negatif (promo, OTP, split payment OVO Points & GoPay Coins), *Transfer Matcher*, & idempotensi `external_ref_hash`.
- Unit test Rust (`cargo test --lib`): migrasi SQLite Schema v3 + `LwwMerger` kolom baru.
- Worker test lokal via Miniflare/Vitest (`push` → `pull` → `WSS broadcast`) lulus.
- Uji nyata di HP Android (jaringan seluler 4G/5G): transaksi QRIS DANA/OVO/GoPay tercatat otomatis tanpa duplikasi di HP dan muncul di Dynamic Notch Windows.

---

## 7. Template Prompt untuk Memulai Conversation Baru

Salin dan kirim salah satu prompt di bawah ini saat membuka *conversation* baru agar AI langsung bekerja hemat token tanpa mengulang diskusi:

- **Lanjutkan Fitur AI Token Jalur `v3.x.x` (`v3.1.0` — Burn-Rate, Multi-AI Rotation, & Mobile Telemetry):**
  > `Baca @d:\laporan antigravity\projects\AWAKEN\docs\PRD-NEXT-UPDATE.md Bagian 5.2 dan @d:\laporan antigravity\AGENTS.md. Implementasikan Milestone lanjutan v3.1.0 (Burn-rate proyeksi kuota AI, opsi pin/rotasi provider di tengah Dynamic Notch, dan verifikasi seluruh test lulus).`

- **Langsung ke Milestone 3 (`v4.0.0` — E-Wallet Online + Cloudflare Workers):**
  > `Baca @d:\laporan antigravity\projects\AWAKEN\docs\PRD-NEXT-UPDATE.md Bagian 6 dan @d:\laporan antigravity\AGENTS.md. Implementasikan Milestone 3 (v4.0.0 - Auto-Capture DANA/OVO/GoPay, SQLite v3, dan cloud-relay Cloudflare Workers).`
