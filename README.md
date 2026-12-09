<div align="center">

<br />

# ✦ A W A K E N ✦

### *Offline-First Personal Operations & Online AI Token Ecosystem* — Mobile & Glassmorphism Smart Notch

**Sinkronisasi P2P Terenkripsi • Smart Notch (Rust) • Filter Notifikasi Desktop • AI Token Tracker • Keuangan 4 Timeline • Habit & Streak • Alarm Cerdas**

<br />

[![Version](https://img.shields.io/badge/Version-v3.0.1-2563EB?style=for-the-badge)](./CHANGELOG.md)
[![Desktop](https://img.shields.io/badge/Windows%20Desktop-Rust%20%2B%20Tauri%20v2-EA580C?style=for-the-badge&logo=rust&logoColor=white)](./desktop-rust)
[![UI](https://img.shields.io/badge/Notch%20UI-React%2019%20%2B%20Framer%20Motion-0EA5E9?style=for-the-badge&logo=react&logoColor=white)](./desktop-rust/src)
[![Mobile](https://img.shields.io/badge/Android-Flutter%203.47%2B-02569B?style=for-the-badge&logo=flutter&logoColor=white)](./lib)
[![Database](https://img.shields.io/badge/SQLite-WAL%20Schema%20v3-0F172A?style=for-the-badge&logo=sqlite&logoColor=white)](./lib/core/database/app_database.dart)
[![Security](https://img.shields.io/badge/LAN%20Sync-X25519%20%2B%20AES--256--GCM%20%2B%20HMAC-16A34A?style=for-the-badge)](#enkripsi--keamanan-jaringan-threat-model)
[![Tests](https://img.shields.io/badge/Verified%20Tests-51%20Flutter%20%2B%2011%20Rust-22C55E?style=for-the-badge)](#pengujian-otomatis)

<br />

*Data produktivitas lokal & privat via Wi-Fi LAN • Koneksi HTTPS opsional hanya untuk pelacakan kuota 6 provider AI (API Key tersimpan di Windows Credential Vault lokal) • Zero Telemetry*

<br />

</div>

---

## ✨ Mengapa AWAKEN?

Sebagian besar aplikasi produktivitas memaksa data pribadi Anda melewati server cloud, lambat saat offline, dan terpisah-pisah antar-aplikasi. **AWAKEN** menyatukan **Keuangan**, **Habit Streak**, **Alarm Cerdas**, **Jadwal Mingguan**, **Filter Notifikasi Desktop**, dan **AI Token Tracker Online** ke dalam satu ekosistem lokal (*desktop + Android*) dengan sinkronisasi LAN terenkripsi:

| Node Perangkat | Teknologi Inti | Fokus Pengalaman |
| :--- | :--- | :--- |
| **Desktop (`desktop-rust/`)** | **Rust + Tauri v2 + React 19 + Tailwind CSS v4 + Framer Motion + Win32 Native** | **Smart Notch** menempel rata di tepi atas layar (`y = 0`), indikator AI aktif glow & sisa kuota di tengah Notch, Filter Notifikasi per-app (Sparse MSIX), tema **Glassmorphism Terang/Gelap**, gelembung sensor **Mic & Kamera**, serta Console penuh. |
| **Mobile (`lib/`)** | **Flutter (Dart) + Riverpod + SQLite WAL + MobileScanner v7** | Antarmuka *Bento Grid* (tanpa Smart Notch di Android), AI Token & Kuota Tracker (6 provider), diagram keuangan interaktif, pemindai QR kamera Android, dan manajemen izin alarm *HyperOS-ready* (*Exact Alarm*, *Autostart*, *Battery Saver*). |

---

## 🚀 Fitur Unggulan

### 1. Smart Notch & Glassmorphism (`desktop-rust/`)

Dirancang ulang dari awal di atas **Rust + Tauri v2 + WebView2 Transparan** dengan fisika pegas (*spring physics*) GPU 60+ FPS:

- **Menempel Sempurna (`y = 0`, Tanpa Gap):** Posisi jendela presisi di tepi atas monitor dilengkapi **kurva cekung (*shoulder ears*)** di sisi kiri & kanan sehingga menyatu langsung dengan bezel atas layar.
- **Tembus Klik Cerdas (Win32 Hit-Testing 16ms):** Area transparan di luar Notch otomatis `click-through` ke jendela kerja Anda di belakangnya; mengarahkan kursor tepat ke kapsul memicu animasi *Peek* tanpa mencuri fokus secara paksa.
- **5 Status Dinamis Cair:**
  1. **Compact (`272×34px`)** — Jam *rolling digits* (`tabular-nums`) di kiri, **ikon AI aktif dengan aura glow + persentase sisa token (`XX%`) di bagian tengah**, serta lencana notifikasi belum dibaca & jam agenda terdekat di kanan.
  2. **Peek (Hover)** — Animasi ekspansi `.notch-shell-morph` deterministik di compositor GPU (WebView2 `backgroundThrottling: "disabled"` + Win32 hysteresis) menampilkan tanggal, jam berdetik, agenda terdekat, dan tombol buka Console penuh.
  3. **Auto-Peek Toast (`awaken://notch-toast`)** — Popup notifikasi Glassmorphism 5 detik dengan antrean multi-toast (`prev`/`next`), jeda countdown saat kursor hover di atas toast, serta bilah navigasi cepat (**Notifikasi**, **Ikhtisar**, **Mendatang**, **Filter**). Otomatis beralih ke mode senyap saat **Fullscreen / Quiet Hours** aktif.
  4. **Alert Alarm (Auto-Expand)** — Aura garis bercahaya (*luminous border sweep*), visualizer *audio waveform*, aksi **Matikan**, **Tunda**, atau **+ Tandai Habit Selesai**.
  5. **Expanded Hub (3 Tab Ringkas):**
     - **Ikhtisar** — Kartu sensor **Mikrofon & Kamera** (+ kontrol 1-klik Mute), ringkasan saldo & habit hari ini, kartu **AI Token & Kuota** aktif, dan jadwal hari ini.
     - **Notifikasi** — Umpan aktivitas, notifikasi aplikasi Windows terpilih, dan pengingat jadwal otomatis **15 menit sebelum mulai** dengan scroll area terikat (*bounded*).
     - **Mendatang** — Timeline kronologis jadwal berlangsung/berikutnya, hitung mundur alarm aktif beserta habit terkait, serta daftar habit harian yang belum dicentang.
- **Gelembung Sensor Terpisah (*Detached Privacy Satellites*):**
  - Saat **Mikrofon** aktif (dipantau via *Windows CapabilityAccessManager* & *WASAPI Active Capture Session*) atau **Kamera** aktif—**termasuk mode preview-only** (dipantau hingga level perangkat keras `DEVPKEY_Device_PowerData == D0`)—pil indikator terpisah otomatis muncul dengan animasi *spring* di **sebelah kanan Notch**.
  - Klik langsung gelembung **Mic** untuk **Mute / Unmute mikrofon sistem** (`WASAPI IAudioEndpointVolume::SetMute`).
  - Saat tidak digunakan, gelembung otomatis menghilang menyisakan Notch utama saja.
- **Glassmorphism Terang/Gelap + Navigasi *Hover-to-Switch*:**
  - Seluruh Notch & jendela Console *frameless* mengikuti mode Terang, Gelap, atau Sistem.
  - Mengarahkan kursor ke menu sidebar (*Dasbor*, *Keuangan*, *Habit*, *Alarm & Jadwal*, *Filter Notifikasi*, *AI Token*, *Sync LAN*), tab Notch, maupun filter timeline keuangan langsung berpindah secara fluid tanpa perlu klik.

#### Pintasan Keyboard Cerdas (*Smart Global Hotkey Guard*)

> [!NOTE]
> Seluruh pintasan global AWAKEN **dinonaktifkan otomatis** ketika Anda menjalankan aplikasi/game **Fullscreen** (`SHQueryUserNotificationState` / ukuran jendela penuh) maupun ketika sedang bekerja di **Microsoft Office / LibreOffice / WPS** (`winword.exe`, `excel.exe`, `powerpnt.exe`, dll.), sehingga tidak pernah mengganggu pekerjaan atau permainan Anda.

| Pintasan | Aksi |
| :--- | :--- |
| `Ctrl` + `+` *(utama / Numpad)* | Mematikan alarm yang sedang berbunyi seketika |
| `Ctrl` + `Alt` + `I` | Buka / tutup panel Smart Notch |
| `Ctrl` + `Alt` + `W` | Beralih Mode **Smart Notch ↔ Jendela Penuh** |
| `Ctrl` + `Alt` + `N` | Buka tab **Notifikasi** pada Smart Notch |
| `Ctrl` + `Alt` + `S` | Jalankan **Sync LAN Sekarang** di latar belakang |
| `Ctrl` + `Alt` + `Z` | Tunda (*Snooze*) alarm yang sedang berbunyi |

---

### 2. Online Hybrid AI Token & Kuota Tracking (`v3.x.x`)

Pantau sisa kredit USD, pengeluaran bulanan, dan batas rate-limit token AI langsung dari Console Penuh Desktop (**AI Token**), bagian tengah **Compact Dynamic Notch** (`v3.0.1`), serta **AWAKEN Android** (`AiTokensScreen`, tanpa Smart Notch di Android):
- **6 Provider AI Terintegrasi (`ai_tokens.rs` Desktop & `ai_token_service.dart` Android):** **OpenRouter** (`/credits` & `/auth/key`), **DeepSeek** (`/user/balance`), **OpenAI Admin** (`/organization/costs` & `/organization/usage/completions`, memerlukan `sk-admin-...`), **Anthropic Admin** (`/organizations/cost_report` & `/organizations/usage_report/messages`, memerlukan `sk-ant-admin...`), **Groq** (header `x-ratelimit-*` tanpa membakar token), serta **Gemini API** (validasi key + rate limit / kuota target).
- **Keamanan Kunci Lokal (`Credential Vault`):** Seluruh API Key disimpan hanya di **Windows Credential Manager** (`keyring` dengan fallback `.secrets.json` di Drive `D:`) atau **Android Keystore** (`flutter_secure_storage`), ditampilkan termasking di UI (`sk-o••••3210`), dan **dikecualikan** dari `SYNC_TABLES` LAN Sync.
- **Grafik Riwayat & Peringatan:** Menyimpan hingga 90 snapshot lokal di SQLite (`ai_provider_accounts` & `ai_usage_snapshots`) lengkap dengan grafik tren (**Recharts** di Desktop / **`CustomPainter`** di Android), peringatan kuota menipis otomatis 1×/hari di Dynamic Notch Desktop, serta ikon provider glowing di tengah Compact Notch.

---

### 3. Desktop Per-App Notification Routing (`v2.3.x`)

Kendalikan aplikasi Windows mana yang tampil di **Dynamic Notch** secara terpisah dari **Banner Windows** melalui halaman **Filter Notifikasi**:
- **Kebijakan Opt-In Anti-Spam (`Notch = OFF` by default):** Pemindai otomatis `HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\*` mendaftarkan aplikasi dengan default `show_in_notch = false` agar Notch bebas spam sampai dinyalakan manual.
- **Kontrol Independen:** Toggle terpisah untuk **Tampil di Notch**, **Banner Popup Windows** (Registry `ShowBanner`), **Auto-Peek**, serta **Bersihkan dari Action Center**.
- **Sparse MSIX Package Identity di Drive `D:`:** Mengaktifkan WinRT `Windows.UI.Notifications.Management.UserNotificationListener` tanpa memindahkan biner maupun SQLite keluar dari Drive `D:`.

---

### 4. Visualisasi Keuangan 4 Timeline & Manajemen Anggaran

Tersedia konsisten baik di **Android** maupun **Windows Desktop (Recharts)**:
- **4 Timeline Interaktif:** **Harian** • **Mingguan** • **Bulanan** • **Tahunan**, lengkap dengan navigasi geser periode (`<` / `Kini` / `>`).
- **Diagram Arus Kas & Kategori:** Grafik batang **Pemasukan vs Pengeluaran** + **Donut Distribusi Pengeluaran** per kategori.
- **Akuntansi Integer Rupiah:** Seluruh transaksi (`income`, `expense`, `transfer`) dan saldo multi-dompet (`Tunai`, `Bank`, `E-Wallet`, `Tabungan`) dihitung menggunakan integer penuh bebas *floating-point drift*.
- **Budgeting & Ekspor CSV:** Pemantauan batas mingguan/bulanan dengan status kesehatan (**Aman** `<75%`, **Waspada** `75–99%`, **Melebihi** `≥100%`) dan ekspor transaksi berformat RFC 4180 ke `.csv`.

---

### 5. Habit & Streak Engine Deterministik

- Mendukung **3 pola jadwal fleksibel**: `daily` (harian), `alternate_day` (selang-seling; hari jeda diperlakukan `rest` tanpa memutus *streak*), dan `specific_days` (hari tertentu).
- **Streak Freeze** (`frozen`) dengan kuota bulanan/mingguan agar konsistensi tetap terjaga saat kondisi darurat.
- **Heatmap Konsistensi & Lencana:** Rekap tingkat keberhasilan 30 hari, *best streak*, serta integrasi langsung ke pengingat alarm (`linked_habit_id`).

---

### 6. Alarm Lintas Perangkat, Pengingat 15 Menit, & Import Excel

- **Alarm Desktop (`rodio` Synth) & Mobile (`Exact Alarm`):** Aturan pengulangan (`daily`, `weekdays`, `weekends`, `custom`, `once`), durasi snooze terkonfigurasi, dan **Cross-Device Sync Dismiss** via WebSocket terenkripsi.
- **Impor Jadwal `.xlsx` / `.xls` / `.csv`:** Didukung oleh `calamine` di Rust Desktop dan parser murni-Dart di Android (mendukung KRS multi-sheet maupun matriks jadwal mingguan), otomatis mengaktifkan pengingat **15 menit sebelum jadwal dimulai**.
- **Jam Hening (*Quiet Hours*):** Membisukan pemicuan alarm secara otomatis di rentang jam dan hari kuliah/kerja tertentu.

---

### 7. Encrypted LAN Sync & Offline Split-Brain Convergence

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
├── desktop-rust/                     # 🦀 Aplikasi Desktop Windows (Rust + Tauri v2 + React)
│   ├── src/
│   │   ├── App.tsx                   # State root, listener shortcut/privacy/tray & koreografi transisi
│   │   ├── api.ts & types.ts         # Wrapper IPC Tauri & definisi tipe sinkron
│   │   ├── index.css                 # Sistem desain Glassmorphism (Terang & Gelap)
│   │   ├── components/
│   │   │   ├── DynamicNotch.tsx      # Smart Notch (5 state), AI tengah glow, & Gelembung Mic/Kamera
│   │   │   ├── AiProviderIcon.tsx    # Ikon vektor 6 provider AI & konfigurasi warna glow
│   │   │   ├── FullConsole.tsx       # Console Glassmorphism frameless & navigasi hover
│   │   │   └── ErrorBoundary.tsx     # Isolasi error panel UI
│   │   └── pages/                    # DashboardPage, FinancePage, HabitsPage, AlarmsPage, NotificationSettingsPage, AiTokensPage, SyncPage
│   └── src-tauri/
│       ├── tauri.conf.json           # Konfigurasi jendela transparan 620×400 alwaysOnTop + WebView2 GPU args
│       ├── sparse/                   # AppxManifest.xml Sparse MSIX & register_sparse_identity.ps1 (Drive D:)
│       └── src/
│           ├── lib.rs                # IPC Tauri, System Tray & inisialisasi thread latar
│           ├── win32_notch.rs        # Penempatan y=0 atomik, click-through 16ms, hysteresis, hook Ctrl++ & guard
│           ├── win_notifications.rs  # WinRT UserNotificationListener, routing per-app & Registry ShowBanner
│           ├── ai_tokens.rs          # Poller HTTPS 6 provider AI, parser kuota, & guard alert Notch
│           ├── media_privacy.rs      # Monitor Registry + Hardware Kamera (D0) + WASAPI Mic/Mute
│           ├── db.rs & models.rs     # SQLite Schema v2 (WAL), tabel lokal AI/Notif & atomic LWW merge
│           ├── finance.rs            # Kalkulator Rupiah & agregator 4 timeline
│           ├── streak.rs             # Evaluasi habit streak & freeze
│           ├── alarm.rs              # Mesin alarm, sintesis audio rodio & pengingat jadwal 15 mnt
│           ├── schedule_import.rs    # Impor Excel (.xlsx/.xls) & CSV via calamine
│           ├── crypto.rs & sync.rs   # Server LAN Axum (54321), UDP (54322), WS & enkripsi Vault
│           └── tests.rs              # Suite pengujian unit Rust (11 test)
├── docs/PRD-NEXT-UPDATE.md           # Roadmap rilis (v2.2.0 → v2.3.x → v3.x.x AI Token → v4.0.0 E-Wallet & Cloudflare)
├── lib/                              # 📱 Aplikasi Mobile (Flutter / Dart · Tanpa Smart Notch di Android)
│   ├── core/                         # Konstanta protokol, AES+HMAC crypto, SecretStore (Android Keystore), SQLite v3 lokal (AI Token non-sync) & tema
│   ├── data/                         # Model & repository offline-first + ai_token_models.dart & ai_token_repository.dart
│   ├── domain/services/              # Kalkulator keuangan 4 timeline, streak, alarm, importer, & ai_token_service.dart (6 provider AI)
│   ├── features/                     # Dashboard (kartu AI Token), ai_tokens/ (AiTokensScreen), Finance Charts, Habits, Alarms/HyperOS & Sync/QR Scanner
│   └── sync/                         # Server & klien LAN sync, LWW merger & discovery
├── android/                          # Konfigurasi Gradle, ProGuard R8 & AndroidManifest
├── design-system/awaken/MASTER.md    # Token & panduan desain sistem AWAKEN
├── scripts/bump_version.ps1          # Otomasi pembaruan versi SemVer lintas manifest
├── CHANGELOG.md                      # Riwayat perubahan versi (Keep a Changelog)
└── test/                             # Suite pengujian unit, integrasi split-brain, ai_token_tracker_test.dart, & widget Flutter (51 test)
```

---

## 🛠️ Panduan Build & Pengembangan

### 1. AWAKEN Windows Desktop (`desktop-rust/`)

**Prasyarat:**
- [Rust Toolchain](https://www.rust-lang.org/tools/install) (`rustc` & `cargo`) + MSVC Build Tools (`Desktop development with C++`)
- [Node.js 20+](https://nodejs.org/) & npm
- Microsoft Edge WebView2 Runtime (bawaan Windows 10/11)

```powershell
cd desktop-rust

# 1. Pasang dependensi frontend
npm install

# 2. Jalankan unit test backend Rust (database, LWW merge, 4 timeline, kripto, secret store, privacy)
cd src-tauri
cargo test --lib
cd ..

# 3. Verifikasi TypeScript + Vite & build binary rilis Windows (.exe)
npm run build
npx tauri build --no-bundle
```
> Binary rilis dihasilkan di `desktop-rust/src-tauri/target/release/awaken-desktop.exe`.

---

### 2. AWAKEN Android (`lib/`)

**Prasyarat:**
- [Flutter SDK 3.47+](https://flutter.dev) / Dart `3.13+`
- Android SDK (`adb` & platform tools)

```bash
# 1. Unduh dependensi & analisis statis
flutter pub get
flutter analyze --no-pub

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
| **Rust Desktop** | `cargo test --lib` *(di `desktop-rust/src-tauri`)* | **11 / 11 Lulus** | Skema SQLite v2 & LWW merge, agregasi 4 timeline keuangan, streak & batch jadwal, X25519 + AES-GCM + HMAC + PBKDF2 backup, persistensi secret & padding token WS, parser mic/kamera, routing notifikasi + guard fullscreen/quiet hours, CRUD/vault/non-sync AI Token, parser 6 provider AI + low-quota alert, serta validasi SemVer manifest. |
| **Frontend UI** | `npm run build` *(`tsc --noEmit && vite build`)* | **Lulus (Exit 0)** | Verifikasi ketat TypeScript & bundling React + Framer Motion + Recharts (`2.412` modul). |
| **Flutter Mobile** | `flutter test --no-pub` | **51 / 51 Lulus** | Kriptografi X25519/AES-GCM + `SecretStore`, *Excel/CSV importer*, kalkulator & chart keuangan, *streak engine*, simulasi *LAN Split-Brain convergence*, SQLite v3 + AI Token parser/CRUD/vault & widget test mobile, widget smoke test, & *Smart Notch controller/widget tests*. |

### 🗺️ Roadmap Berikutnya (`docs/PRD-NEXT-UPDATE.md`)
- **`v3.1.0+` (Lanjutan Jalur AI Token `3.x.x`):** Estimasi *burn-rate* & proyeksi habis kuota, rotasi/pin multi-AI di tengah Compact Notch, dan opsi telemetri *read-only* ke Android tanpa menyinkronkan API Key.
- **`v4.0.0` (Next Major):** Integrasi **Real-Time Read-Only E-Wallet Auto-Capture** (**DANA**, **OVO + OVO Points**, **GoPay + GoPay Coins**) via Android `NotificationListenerService` + **Cloudflare Workers Zero-Knowledge Relay** (D1 & Durable Object WSS).

---

<div align="center">

Dibangun dengan **Rust**, **Tauri**, **React**, & **Flutter** untuk produktivitas pribadi yang cepat, privat, dan sepenuhnya berada dalam kendali Anda.

</div>
