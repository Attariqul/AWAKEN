<div align="center">

<br />

# ✦ A W A K E N ✦

### *Offline-First Personal Operations & Native Dynamic Island Ecosystem* — Pure Rust Desktop & Flutter Mobile

**Dynamic Island (Pure Rust) • Lirik Sinkron & Discord Jockie • Durasi Penggunaan Layar • AI Token Tracker • Filter Notifikasi • Keuangan 4 Timeline • Habit & Streak • Alarm Cerdas • LAN Sync Terenkripsi**

<br />

[![Version](https://img.shields.io/badge/Version-v3.2.1-2563EB?style=for-the-badge)](./CHANGELOG.md)
[![Desktop](https://img.shields.io/badge/Windows%20Desktop-Pure%20Rust%20%2B%20Win32-EA580C?style=for-the-badge&logo=rust&logoColor=white)](./desktop-rust)
[![UI](https://img.shields.io/badge/Renderer-tiny--skia%20%2B%20fontdue-0EA5E9?style=for-the-badge&logo=rust&logoColor=white)](./desktop-rust/src)
[![Mobile](https://img.shields.io/badge/Android-Flutter%203.47%2B-02569B?style=for-the-badge&logo=flutter&logoColor=white)](./lib)
[![Database](https://img.shields.io/badge/SQLite-WAL%20Schema%20v4-0F172A?style=for-the-badge&logo=sqlite&logoColor=white)](./lib/core/database/app_database.dart)
[![Security](https://img.shields.io/badge/LAN%20Sync-X25519%20%2B%20AES--256--GCM%20%2B%20HMAC-16A34A?style=for-the-badge)](#enkripsi--keamanan-jaringan-threat-model)
[![Tests](https://img.shields.io/badge/Verified%20Tests-54%20Flutter%20%2B%2030%20Rust-22C55E?style=for-the-badge)](#pengujian-otomatis)

<br />

*Data produktivitas lokal & privat via Wi-Fi LAN • Koneksi HTTPS opsional hanya untuk pelacakan kuota 6 provider AI (API Key tersimpan di Windows Credential Vault lokal), lirik/terjemahan (LRCLIB/NetEase/Translate), & pengenalan audio Discord (Shazam) • Zero Telemetry*

<br />

</div>

---

## ✨ Mengapa AWAKEN?

Sebagian besar aplikasi produktivitas memaksa data pribadi Anda melewati server cloud, lambat saat offline, dan terpisah-pisah antar-aplikasi. **AWAKEN** menyatukan **Dynamic Island**, **Durasi Penggunaan Layar**, **Keuangan**, **Habit Streak**, **Alarm Cerdas**, **Jadwal Mingguan**, **Filter Notifikasi Desktop**, dan **AI Token Tracker Online** ke dalam satu ekosistem lokal (*Pure Rust desktop + Flutter Android*) dengan sinkronisasi LAN terenkripsi:

| Node Perangkat | Teknologi Inti | Fokus Pengalaman |
| :--- | :--- | :--- |
| **Desktop (`desktop-rust/`)** | **Pure Rust + Win32 + `tiny-skia` + `fontdue` (Tanpa Tauri/WebView2/Node)** | **Dynamic Island** (mode *Dynamic Pill* / *Flush Notch* / *Ultra-Mini*) dengan fisika pegas DWM VSync, tema **Obsidian Carbon Monochrome**, **Durasi Penggunaan Layar**, SMTC + lirik sinkron (termasuk deteksi bot Discord Jockie via WASAPI process loopback + Shazam), System HUD, pemilih audio output, Filter Notifikasi per-app, AI Token Tracker, dan gelembung sensor **Mic & Kamera**. |
| **Mobile (`lib/`)** | **Flutter (Dart) + Riverpod + SQLite WAL v4 + MobileScanner v7** | Tema **Obsidian Carbon Monochrome** + ikon **`AwakenMark`** (tanpa Smart Notch di Android), 3 KPI atas + grafik **Durasi Penggunaan Layar** 14 hari native (`UsageStatsManager`), AI Token & Kuota Tracker (6 provider), diagram keuangan interaktif, pemindai QR kamera Android, dan manajemen izin alarm *HyperOS-ready* (*Exact Alarm*, *Autostart*, *Battery Saver*). |

---

## 🚀 Fitur Unggulan

### 1. Dynamic Island Native Pure Rust (`desktop-rust/`)

Sejak `v3.1.0`, aplikasi desktop **AWAKEN** dirender sepenuhnya dengan **Pure Rust + Win32 + `tiny-skia` + `fontdue`** (tanpa Tauri, WebView2, maupun Node.js), sehingga jejak RAM sangat ringan dengan *auto working-set trim* dan **0% CPU saat idle**:

- **Mode Pill / Flush Notch / Ultra-Mini & Multi-Monitor:** Pilih tampilan kapsul melayang (*Dynamic Pill*) atau rata bezel tepi atas (*Flush Notch*), *auto-shrink* **Ultra-Mini** saat jendela penuh (atau klik 2×), pemilihan monitor tampilan, serta *auto-hide* saat game/aplikasi Fullscreen aktif.
- **Fisika Pegas Halus & DWM VSync (`anim.rs`):** Animasi memakai integrasi *semi-implicit Euler* ter-substep (`<= 1/240s`, konsisten di 60Hz–240Hz), transisi pudar via `Canvas::alpha_mul`, efek *pill-stretch* pada toggle, morph *zero-hitch* dengan penggunaan ulang DIB/Pixmap envelope, pacing `DwmFlush()` VSync, `WM_ERASEBKGND`, dan *mouse coalescing*.
- **Media SMTC, Lirik Sinkron v3 & Deteksi Bot Discord Jockie Music (`win_media.rs`, `lyrics.rs`, `discord_jockie.rs`, `shazam.rs`):**
  - Integrasi Windows **SMTC** lengkap dengan *waveform* mint 6-bar, efek **karaoke wipe**, ikon transport *double-triangle*, lirik sinkron dari **LRCLIB & NetEase**, **terjemahan ID/EN** ber-cache lokal di Drive `D:`, serta offset sinkronisasi per lagu.
  - **Deteksi Otomatis Bot Discord Jockie Music:** menggabungkan *toast interceptor*, pemindaian seluruh endpoint WASAPI (`EnumAudioEndpoints`), perekaman audio terisolasi khusus proses `Discord.exe` via `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`, serta mesin *acoustic fingerprinting* murni Rust (**2048-pt FFT + IEEE CRC-32 + Shazam `0xCAFE2580`**) lengkap dengan *cover art* dan tombol *re-detect* 1-klik.
- **System HUD & Pemilih Audio Output (`win_sys.rs`, `win_audio.rs`):** HUD native untuk perubahan **Volume**, **Kecerahan**, **Baterai/Charger**, dan pemantau unduhan aktif, disertai pemilih perangkat output audio **WASAPI**.
- **Expanded Hub, Alert Alarm, Auto-Peek Toast & Privacy Satellites:**
  - **Expanded Hub** mencakup tab **Ikhtisar**, **Musik**, **Notifikasi**, **Mendatang**, dan **Pengaturan Cepat**.
  - **Alert Alarm** otomatis membesar dengan *waveform* dan aksi **Matikan**, **Tunda**, atau **+ Tandai Habit Selesai**.
  - **Auto-Peek Toast** menghormati guard **Fullscreen / Quiet Hours** agar beralih ke mode senyap saat Anda sedang sibuk.
  - **Gelembung Sensor Terpisah (*Privacy Satellites*):** indikator **Mikrofon** (*CapabilityAccessManager* & *WASAPI Active Capture Session*, klik langsung untuk **Mute/Unmute**) dan **Kamera** (hingga level perangkat keras `DEVPKEY_Device_PowerData == D0`).

#### Pintasan Keyboard Cerdas (*Smart Global Hotkey Guard*)

> [!NOTE]
> Seluruh pintasan global AWAKEN **dinonaktifkan otomatis** ketika Anda menjalankan aplikasi/game **Fullscreen** (`SHQueryUserNotificationState` / ukuran jendela penuh) maupun ketika sedang bekerja di **Microsoft Office / LibreOffice / WPS** (`winword.exe`, `excel.exe`, `powerpnt.exe`, dll.), sehingga tidak pernah mengganggu pekerjaan atau permainan Anda.

| Pintasan | Aksi |
| :--- | :--- |
| `Ctrl` + `+` *(utama / Numpad)* | Mematikan alarm yang sedang berbunyi seketika |
| `Ctrl` + `Alt` + `I` | Buka / tutup panel Dynamic Island |
| `Ctrl` + `Alt` + `W` | Beralih Mode **Dynamic Island ↔ Jendela Console** |
| `Ctrl` + `Alt` + `N` | Buka tab **Notifikasi** pada Dynamic Island |
| `Ctrl` + `Alt` + `S` | Jalankan **Sync LAN Sekarang** di latar belakang |
| `Ctrl` + `Alt` + `Z` | Tunda (*Snooze*) alarm yang sedang berbunyi |

---

### 2. Console Desktop Obsidian Carbon & Durasi Penggunaan Layar

Antarmuka Console Penuh (`console_ui.rs` & `console_win.rs`) dirender native dengan `tiny-skia` dan tipografi lokal `Inter` / `Geist`:

- **Tema Monokrom Obsidian Carbon (`v3.1.3`):** palet gelap berkarakter (`#09090B` / `#0E0E11` / `#141417`) dengan kontras tinggi, aksen minimal, dan ikon brand monokrom **`AwakenMark`** (squircle `512×512` `icon.png` + `7-frame` `icon.ico`).
- **Kartu Visual Pengaturan (`v3.1.2`):** pratinjau langsung mode *Dynamic Pill* dan *Flush Notch*, toggle animasi *pill-stretch*, pemilihan monitor, durasi fokus, serta tombol pembuka Island.
- **Durasi Penggunaan Layar Lokal (`screen_time.rs`):** melacak waktu aktif layar secara privat di tabel SQLite lokal `screen_time_daily` (tidak disinkronkan via LAN), lengkap dengan **grafik area gradien monokrom 14 hari** dan **3 kartu KPI atas** yang selaras.

---

### 3. Online Hybrid AI Token & Kuota Tracking (`v3.x.x`)

Pantau sisa kredit USD, pengeluaran bulanan, dan batas rate-limit token AI langsung dari Console Penuh Desktop (**AI Token**), bagian tengah **Dynamic Island**, serta **AWAKEN Android** (`AiTokensScreen`, tanpa Smart Notch di Android):

- **6 Provider AI Terintegrasi (`ai_tokens.rs` Desktop & `ai_token_service.dart` Android):** **OpenRouter** (`/credits` & `/auth/key`), **DeepSeek** (`/user/balance`), **OpenAI Admin** (`/organization/costs` & `/organization/usage/completions`, memerlukan `sk-admin-...`), **Anthropic Admin** (`/organizations/cost_report` & `/organizations/usage_report/messages`, memerlukan `sk-ant-admin...`), **Groq** (header `x-ratelimit-*` tanpa membakar token), serta **Gemini API** (validasi key + rate limit / kuota target).
- **Keamanan Kunci Lokal (`Credential Vault`):** Seluruh API Key disimpan hanya di **Windows Credential Manager** (`keyring` dengan fallback `.secrets.json` di Drive `D:`) atau **Android Keystore** (`flutter_secure_storage`), ditampilkan termasking di UI (`sk-o••••3210`), dan **dikecualikan** dari `SYNC_TABLES` LAN Sync.
- **Grafik Riwayat & Peringatan:** Menyimpan hingga 90 snapshot lokal di SQLite (`ai_provider_accounts` & `ai_usage_snapshots`) lengkap dengan grafik tren (**`tiny-skia`** di Desktop / **`CustomPainter`** di Android), peringatan kuota menipis otomatis 1×/hari di Dynamic Island Desktop, serta indikator provider aktif di Compact Island.

---

### 4. Desktop Per-App Notification Routing (`v2.3.x`)

Kendalikan aplikasi Windows mana yang tampil di **Dynamic Island** secara terpisah dari **Banner Windows** melalui halaman **Filter Notifikasi**:

- **Kebijakan Opt-In Anti-Spam (`Notch = OFF` by default):** Pemindai otomatis `HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\*` mendaftarkan aplikasi dengan default `show_in_notch = false` agar Island bebas spam sampai dinyalakan manual.
- **Kontrol Independen:** Toggle terpisah untuk **Tampil di Notch**, **Banner Popup Windows** (Registry `ShowBanner`), **Auto-Peek**, serta **Bersihkan dari Action Center**.
- **Sparse MSIX Package Identity di Drive `D:`:** Mengaktifkan WinRT `Windows.UI.Notifications.Management.UserNotificationListener` tanpa memindahkan biner maupun SQLite keluar dari Drive `D:`.

---

### 5. Visualisasi Keuangan 4 Timeline & Manajemen Anggaran

Tersedia konsisten baik di **Windows Desktop (`tiny-skia`)** maupun **Android (`CustomPainter`)**:

- **4 Timeline Interaktif:** **Harian** • **Mingguan** • **Bulanan** • **Tahunan**, lengkap dengan navigasi geser periode (`<` / `Kini` / `>`).
- **Diagram Arus Kas & Kategori:** Grafik batang **Pemasukan vs Pengeluaran** + **Donut Distribusi Pengeluaran** per kategori.
- **Akuntansi Integer Rupiah:** Seluruh transaksi (`income`, `expense`, `transfer`) dan saldo multi-dompet (`Tunai`, `Bank`, `E-Wallet`, `Tabungan`) dihitung menggunakan integer penuh bebas *floating-point drift*.
- **Budgeting & Ekspor CSV:** Pemantauan batas mingguan/bulanan dengan status kesehatan (**Aman** `<75%`, **Waspada** `75–99%`, **Melebihi** `≥100%`) dan ekspor transaksi berformat RFC 4180 ke `.csv`.

---

### 6. Habit & Streak Engine Deterministik

- Mendukung **3 pola jadwal fleksibel**: `daily` (harian), `alternate_day` (selang-seling; hari jeda diperlakukan `rest` tanpa memutus *streak*), dan `specific_days` (hari tertentu).
- **Streak Freeze** (`frozen`) dengan kuota bulanan/mingguan agar konsistensi tetap terjaga saat kondisi darurat.
- **Heatmap Konsistensi & Lencana:** Rekap tingkat keberhasilan 30 hari, *best streak*, serta integrasi langsung ke pengingat alarm (`linked_habit_id`).

---

### 7. Alarm Lintas Perangkat, Pengingat 15 Menit, & Import Excel

- **Alarm Desktop (`rodio` Synth) & Mobile (`Exact Alarm`):** Aturan pengulangan (`daily`, `weekdays`, `weekends`, `custom`, `once`), durasi snooze terkonfigurasi, dan **Cross-Device Sync Dismiss** via WebSocket terenkripsi.
- **Impor Jadwal `.xlsx` / `.xls` / `.csv`:** Didukung oleh `calamine` di Rust Desktop dan parser murni-Dart di Android (mendukung KRS multi-sheet maupun matriks jadwal mingguan), otomatis mengaktifkan pengingat **15 menit sebelum jadwal dimulai**.
- **Jam Hening (*Quiet Hours*):** Membisukan pemicuan alarm secara otomatis di rentang jam dan hari kuliah/kerja tertentu.

---

### 8. Encrypted LAN Sync & Offline Split-Brain Convergence

```mermaid
sequenceDiagram
    autonumber
    participant M as Mobile Node (Android)
    participant D as Desktop Node (Windows · Rust/Axum)

    D-->>M: 1. UDP Broadcast Discovery (54322) + QR Payload (Wi-Fi Priority IP)
    M->>D: 2. GET /api/v1/pair/challenge (Ephem X25519 Public Key Host)
    M->>M: Derive 256-bit Secret via X25519 + HKDF-SHA256("awaken-pair-v1:PIN")
    M->>D: 3. POST /api/v1/pair {client_pub, HMAC_pair_proof}
    D->>D: Verifikasi PIN (lockout 3x gagal) & Simpan Secret (Credential Manager + Fallback D:)
    D-->>M: 200 OK {host_proof} (Mutual Authentication)
    M->>D: 4. POST /api/v1/sync (Encrypted Envelope AES-256-GCM + HMAC-SHA256)
    D->>D: Validasi Replay (±60s, Nonce 120s), Clock Skew (≤30s), & Merge LWW Atomik
    D-->>M: 200 OK {delta_server, watermark} (terenkripsi)
    M<<-->>D: 5. WebSocket /api/v1/ws (Live data_updated & alarm_dismissed)
```

#### Enkripsi & Keamanan Jaringan (*Threat Model*)

| Lapisan Perlindungan | Implementasi di AWAKEN |
| :--- | :--- |
| **Pertukaran Kunci** | **X25519 ECDH** + **HKDF-SHA256** dengan garam PIN 6-digit (PIN tidak pernah dikirim *plaintext*), sesi pairing hanya terbuka **60 detik** & terkunci setelah **3× salah**. |
| **Kerahasiaan & Integritas** | Seluruh *body* `/api/v1/sync` dan frame `/api/v1/ws` dienkripsi **AES-256-GCM** + diverifikasi *constant-time* **HMAC-SHA256** (*Encrypt-then-MAC*). |
| **Anti-Replay & Waktu** | Nonce unik cache **120 detik**, jendela timestamp **±60 detik**, serta **Clock Skew Guard ≤30 detik**. |
| **Penyimpanan Secret** | **Android Keystore** (`flutter_secure_storage`) di Mobile; **Windows Credential Manager** (`keyring windows-native`) dengan *dual-write* cadangan terlokalisasi di Windows Desktop. |
| **Backup Portabel** | Ekspor & pulihkan penuh seluruh tabel melalui **JSON Terenkripsi (PBKDF2-HMAC-SHA256 + AES-256-GCM)**. |

---

## 🗂️ Struktur Repositori

```text
AWAKEN/
├── .github/workflows/ci.yml          # Pipeline CI GitHub Actions (Rust Desktop + Flutter Mobile)
├── AGENTS.md                         # Aturan kolaborasi multi-AI & branching
├── CHANGELOG.md                      # Riwayat perubahan versi (Keep a Changelog: v1.0.0–v3.1.5)
├── desktop-rust/                     # 🦀 Aplikasi Desktop Windows (Pure Rust + Win32 + tiny-skia)
│   ├── Cargo.toml & Cargo.lock       # Dependensi & versi paket desktop (3.1.5)
│   ├── build.rs                      # Embedding ikon & manifest Windows via rc.exe
│   ├── assets/                       # awaken.manifest, awaken.rc, font lokal Inter & Geist (.ttf)
│   ├── icons/                        # Ikon AwakenMark (icon.png 512×512 & icon.ico 7-frame)
│   ├── sparse/                       # AppxManifest.xml Sparse MSIX & register_sparse_identity.ps1 (Drive D:)
│   └── src/
│       ├── main.rs & lib.rs          # Entry CLI (clap), panic logger & bootstrap runtime
│       ├── app_core.rs & events.rs   # Orkestrasi state latar, scheduler & EventBus
│       ├── gfx.rs & anim.rs          # Kanvas tiny-skia/fontdue & fisika pegas substepped (<= 1/240s)
│       ├── island_ui.rs & island_win.rs   # UI Dynamic Island, hit-test & jendela Win32 DWM VSync
│       ├── console_ui.rs & console_win.rs # Console Obsidian Carbon, chart native & loop VSync
│       ├── win32_notch.rs            # Hook hotkey Ctrl++, Smart Hotkey Guard & deteksi Fullscreen
│       ├── win_media.rs & lyrics.rs  # Integrasi SMTC, lirik sinkron LRCLIB/NetEase & terjemahan ID/EN
│       ├── discord_jockie.rs & shazam.rs  # Deteksi lagu Discord (process loopback) & Shazam 0xCAFE2580
│       ├── win_audio.rs & win_sys.rs # Pemilih output WASAPI, HUD Volume/Brightness/Baterai & unduhan
│       ├── screen_time.rs            # Pelacak Durasi Penggunaan Layar lokal (non-sync)
│       ├── win_notifications.rs      # WinRT UserNotificationListener, routing per-app & ShowBanner
│       ├── ai_tokens.rs              # Poller HTTPS 6 provider AI, parser kuota & alert Island
│       ├── media_privacy.rs          # Monitor Registry + Hardware Kamera (D0) + WASAPI Mic/Mute
│       ├── db.rs & models.rs         # SQLite WAL, tabel lokal non-sync & atomic LWW merge
│       ├── finance.rs & streak.rs    # Kalkulator Rupiah 4 timeline & mesin habit streak/freeze
│       ├── alarm.rs & schedule_import.rs  # Mesin alarm rodio, pengingat 15 mnt & impor .xlsx/.csv
│       ├── crypto.rs & sync.rs       # Server LAN Axum (54321), UDP (54322), WS & Vault kripto
│       └── tests.rs                  # Suite pengujian unit Rust (30 test)
├── docs/
│   ├── BRANCHING.md                  # Panduan arsitektur branching multi-AI
│   └── PRD-NEXT-UPDATE.md            # Roadmap rilis (v3.1.5 → v3.2.0+ → v4.0.0)
├── lib/                              # 📱 Aplikasi Mobile (Flutter / Dart · Tanpa Smart Notch di Android)
│   ├── core/                         # Konstanta protokol, AES+HMAC crypto, SecretStore, SQLite v3 lokal & tema
│   ├── data/                         # Model & repository offline-first + ai_token_models & ai_token_repository
│   ├── domain/services/              # Kalkulator keuangan 4 timeline, streak, alarm, importer & ai_token_service
│   ├── features/                     # Dashboard (kartu AI Token), ai_tokens/, Finance Charts, Habits, Alarms/HyperOS & Sync/QR Scanner
│   └── sync/                         # Server & klien LAN sync, LWW merger & discovery
├── android/                          # Konfigurasi Gradle, ProGuard R8 & AndroidManifest
├── design-system/awaken/MASTER.md    # Token & panduan desain sistem AWAKEN
├── scripts/bump_version.ps1          # Otomasi pembaruan versi SemVer lintas manifest
└── test/                             # Suite pengujian unit, split-brain, AI Token & widget Flutter (51 test)
```

---

## 🛠️ Panduan Build & Pengembangan

### 1. AWAKEN Windows Desktop (`desktop-rust/`)

**Prasyarat:**
- [Rust Toolchain](https://www.rust-lang.org/tools/install) (`rustc` & `cargo`) + MSVC Build Tools (`Desktop development with C++`)
- Windows 10/11 SDK

```powershell
cd desktop-rust

# 1. Jalankan unit test backend, renderer, lirik & Shazam/loopback
cargo test --lib

# 2. Build binary rilis Windows native (.exe) tanpa Node/WebView2
cargo build --release
```
> Binary rilis dihasilkan di `desktop-rust/target/release/awaken-desktop.exe`.

#### Flag CLI Utilitas (`main.rs`)

| Flag | Fungsi |
| :--- | :--- |
| `--background` | Jalankan di latar belakang (langsung ke Dynamic Island & tray) |
| `--relaunch` | Mulai ulang instance AWAKEN yang sedang aktif |
| `--render-preview <dir>` | Render gambar pratinjau PNG seluruh state Island & Console ke folder `<dir>` |
| `--generate-icons <dir>` | Bangkitkan aset ikon monokrom `AwakenMark` (`icon.png` & `icon.ico`) |
| `--probe-discord-song <file>` | Uji deteksi lagu Discord Jockie via process loopback + Shazam & tulis laporan ke `<file>` |

---

### 2. AWAKEN Android (`lib/`)

**Prasyarat:**
- [Flutter SDK 3.47+](https://flutter.dev) / Dart `3.13+`
- Android SDK (`adb` & platform tools)

```bash
# 1. Unduh dependensi & analisis statis
flutter pub get
flutter analyze --no-pub --no-fatal-infos

# 2. Jalankan seluruh suite pengujian Flutter
flutter test --no-pub

# 3. Build APK Rilis Android
flutter build apk --release
```

#### Checklist Alarm Andal di Android / HyperOS (Xiaomi / POCO)
Buka menu **Alarm → Cek Kesehatan Alarm** di dalam aplikasi Android dan pastikan:
1. Izin **Exact Alarm** (`SCHEDULE_EXACT_ALARM`), **Kamera** (untuk scan QR pairing), dan **Notifikasi** aktif.
2. Aktifkan **Autostart** pada *App Info → AWAKEN*.
3. Setel **Battery Saver** ke **No restrictions** (*Tanpa pembatasan*) serta kunci aplikasi AWAKEN pada *Recents*.

---

## ✅ Pengujian Otomatis

| Ekosistem | Perintah Uji | Hasil Terverifikasi | Cakupan |
| :--- | :--- | :--- | :--- |
| **Rust Desktop** | `cargo test --lib` *(di `desktop-rust`)* | **30 / 30 Lulus** | Skema SQLite v2/v3 lokal & LWW merge, agregasi 4 timeline keuangan, streak & batch jadwal, X25519 + AES-GCM + HMAC + PBKDF2 backup, persistensi secret, parser mic/kamera, routing notifikasi + guard fullscreen/quiet hours, CRUD/vault/non-sync AI Token, durasi layar lokal, animasi pegas, lirik sinkron & Shazam/Discord Jockie loopback, serta validasi SemVer manifest. |
| **Flutter Mobile** | `flutter test --no-pub` | **54 / 54 Lulus** | Kriptografi X25519/AES-GCM + `SecretStore`, *Excel/CSV importer*, kalkulator & chart keuangan, *streak engine*, simulasi *LAN Split-Brain convergence*, SQLite v4 + *Screen Time* 14 hari (`UsageStatsManager` opt-in & non-sync) + `AwakenMark`, AI Token parser/CRUD/vault & widget test mobile, widget smoke test, & *Smart Notch controller/widget tests*. |

---

## 🏷️ Ringkasan Rilis Terbaru (`v3.0.2` – `v3.2.1`)

Riwayat lengkap tersedia di [CHANGELOG.md](./CHANGELOG.md).

- **`v3.2.1`** — Pembersihan total struktur **Pure Rust Desktop** (`desktop-rust/src-tauri/` diratakan langsung ke `desktop-rust/`, menghapus sisa `node_modules/`, `dist/`, `gen/`, serta runner warisan Flutter C++ `windows/`), pembaruan CI, skrip versi, dan dokumentasi.
- **`v3.2.0`** — Paritas **Android Obsidian Carbon Monochrome** (`#09090B`/`#0E0E11`/`#141417`), ikon brand **`AwakenMark`** & launcher Android baru, splash `#09090B`, SQLite v4 **`screen_time_daily`** (non-sync) + bridge native `UsageStatsManager`, 3 kartu KPI atas Dashboard, & grafik **Durasi Penggunaan Layar** 14 hari interaktif.
- **`v3.1.5`** — Deteksi lagu bot **Discord Jockie Music** (toast interceptor + all-endpoint WASAPI + isolated `Discord.exe` process loopback + pure-Rust Shazam `0xCAFE2580`), cover art, tombol *re-detect* 1-klik, & CLI `--probe-discord-song`.
- **`v3.1.4`** — Fisika pegas substepped (`anim.rs`), fade `Canvas::alpha_mul`, animasi *pill-stretch* toggle, *zero-hitch morphs*, & loop VSync `DwmFlush()` di Island & Console.
- **`v3.1.3`** — Tema **Obsidian Carbon Monochrome** (`#09090B`/`#0E0E11`/`#141417`) & fitur lokal **Durasi Penggunaan Layar** (grafik area 14 hari + 3 KPI).
- **`v3.1.2`** — Redesign ikon brand `AwakenMark` monokrom (PNG/ICO), 6-bar mint waveform, karaoke wipe, ikon transport *double-triangle*, & kartu visual Pengaturan.
- **`v3.1.1`** — **Luna Land Phase 2**: SMTC Media, Lirik Sinkron v3 (LRCLIB/NetEase), terjemahan ID/EN ber-cache di `D:`, System HUD, & WASAPI Audio Output Switcher.
- **`v3.1.0`** — Migrasi desktop penuh ke **Pure Rust + Win32 + `tiny-skia` + `fontdue`** (tanpa Tauri/WebView2/Node), Pill/Flush Notch, Ultra-Mini, & Multi-Monitor.
- **`v3.0.2`** — Alur kerja branching Multi-AI (`AGENTS.md`, `docs/BRANCHING.md`, CI GitHub Actions) & perbaikan CI `flutter analyze --no-fatal-infos`.

### 🗺️ Roadmap Berikutnya (`docs/PRD-NEXT-UPDATE.md`)
- **`v3.2.0+` (Lanjutan Jalur AI Token `3.x.x`):** Estimasi *burn-rate* & proyeksi habis kuota, rotasi/pin multi-AI di Compact Island, dan opsi telemetri *read-only* ke Android tanpa menyinkronkan API Key.
- **`v4.0.0` (Next Major):** Integrasi **Real-Time Read-Only E-Wallet Auto-Capture** (**DANA**, **OVO + OVO Points**, **GoPay + GoPay Coins**) via Android `NotificationListenerService` + **Cloudflare Workers Zero-Knowledge Relay** (D1 & Durable Object WSS).

---

<div align="center">

Dibangun dengan **Pure Rust** (*Win32 + tiny-skia + fontdue*) & **Flutter** untuk produktivitas pribadi yang cepat, privat, dan sepenuhnya berada dalam kendali Anda.

</div>
