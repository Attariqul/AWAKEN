<div align="center">

<br />

# ✦ A W A K E N ✦

### *Offline-First Personal Operations Ecosystem* — Mobile & Glassmorphism Smart Notch

**Sinkronisasi P2P Terenkripsi • Smart Notch (Rust) • Keuangan 4 Timeline • Habit & Streak • Alarm Cerdas**

<br />

[![Version](https://img.shields.io/badge/Version-v2.2.0-2563EB?style=for-the-badge)](./CHANGELOG.md)
[![Desktop](https://img.shields.io/badge/Windows%20Desktop-Rust%20%2B%20Tauri%20v2-EA580C?style=for-the-badge&logo=rust&logoColor=white)](./desktop-rust)
[![UI](https://img.shields.io/badge/Notch%20UI-React%2019%20%2B%20Framer%20Motion-0EA5E9?style=for-the-badge&logo=react&logoColor=white)](./desktop-rust/src)
[![Mobile](https://img.shields.io/badge/Android-Flutter%203.47%2B-02569B?style=for-the-badge&logo=flutter&logoColor=white)](./lib)
[![Database](https://img.shields.io/badge/SQLite-WAL%20Schema%20v2-0F172A?style=for-the-badge&logo=sqlite&logoColor=white)](./desktop-rust/src-tauri/src/db.rs)
[![Security](https://img.shields.io/badge/LAN%20Sync-X25519%20%2B%20AES--256--GCM%20%2B%20HMAC-16A34A?style=for-the-badge)](#enkripsi--keamanan-jaringan-threat-model)
[![Tests](https://img.shields.io/badge/Verified%20Tests-48%20Flutter%20%2B%207%20Rust-22C55E?style=for-the-badge)](#pengujian-otomatis)

<br />

*100% lokal tanpa server cloud • Zero Telemetry • State deterministik • Sync kilat antarperangkat via Wi-Fi lokal*

<br />

</div>

---

## ✨ Mengapa AWAKEN?

Sebagian besar aplikasi produktivitas memaksa data pribadi Anda melewati server cloud, lambat saat offline, dan terpisah-pisah antar-aplikasi. **AWAKEN** menyatukan **Keuangan**, **Habit Streak**, **Alarm Cerdas**, dan **Jadwal Mingguan** ke dalam satu ekosistem lokal yang sinkron langsung antara **Smartphone Android** dan **Laptop/PC Windows**:

| Node Perangkat | Teknologi Inti | Fokus Pengalaman |
| :--- | :--- | :--- |
| **Desktop (`desktop-rust/`)** | **Rust + Tauri v2 + React 19 + Tailwind CSS v4 + Framer Motion + Win32 Native** | **Smart Notch** menempel rata di tepi atas layar (`y = 0`), tema **Glassmorphism Terang/Gelap**, navigasi *hover-to-switch*, gelembung sensor **Mic & Kamera**, serta Console penuh. |
| **Mobile (`lib/`)** | **Flutter (Dart) + Riverpod + SQLite WAL + MobileScanner v7** | Antarmuka *Bento Grid*, diagram keuangan interaktif, pemindai QR kamera Android, dan manajemen izin alarm *HyperOS-ready* (*Exact Alarm*, *Autostart*, *Battery Saver*). |

---

## 🚀 Fitur Unggulan

### 1. Smart Notch & Glassmorphism (`desktop-rust/`)

Dirancang ulang dari awal di atas **Rust + Tauri v2 + WebView2 Transparan** dengan fisika pegas (*spring physics*) GPU 60+ FPS:

- **Menempel Sempurna (`y = 0`, Tanpa Gap):** Posisi jendela presisi di tepi atas monitor dilengkapi **kurva cekung (*shoulder ears*)** di sisi kiri & kanan sehingga menyatu langsung dengan bezel atas layar.
- **Tembus Klik Cerdas (Win32 Hit-Testing 16ms):** Area transparan di luar Notch otomatis `click-through` ke jendela kerja Anda di belakangnya; mengarahkan kursor tepat ke kapsul memicu animasi *Peek* tanpa mencuri fokus secara paksa.
- **4 Status Dinamis Cair:**
  1. **Compact** — Jam *rolling digits* (`tabular-nums`), titik status live, lencana notifikasi belum dibaca, dan jam jadwal/alarm terdekat.
  2. **Peek (Hover)** — Tanggal lengkap, jam berdetik, pratinjau agenda terdekat, serta tombol buka Console penuh.
  3. **Alert Alarm (Auto-Expand)** — Aura garis bercahaya (*luminous border sweep*), visualizer *audio waveform*, aksi **Matikan**, **Tunda**, atau **+ Tandai Habit Selesai**.
  4. **Expanded Hub (3 Tab Ringkas):**
     - **Ikhtisar** — Kartu sensor **Mikrofon & Kamera** (+ kontrol 1-klik Mute), saldo dompet, habit hari ini, dan jadwal hari ini.
     - **Notifikasi** — Umpan aktivitas & pengingat jadwal otomatis **15 menit sebelum mulai** dengan scroll area terikat (*bounded*).
     - **Mendatang** — Timeline kronologis jadwal berlangsung/berikutnya, hitung mundur alarm aktif beserta habit terkait, serta daftar habit harian yang belum dicentang.
- **Gelembung Sensor Terpisah (*Detached Privacy Satellites*):**
  - Saat **Mikrofon** aktif (dipantau via *Windows CapabilityAccessManager* & *WASAPI Active Capture Session*) atau **Kamera** aktif—**termasuk mode preview-only** (dipantau hingga level perangkat keras `DEVPKEY_Device_PowerData == D0`)—pil indikator terpisah otomatis muncul dengan animasi *spring* di **sebelah kanan Notch**.
  - Klik langsung gelembung **Mic** untuk **Mute / Unmute mikrofon sistem** (`WASAPI IAudioEndpointVolume::SetMute`).
  - Saat tidak digunakan, gelembung otomatis menghilang menyisakan Notch utama saja.
- **Glassmorphism Terang/Gelap + Navigasi *Hover-to-Switch*:**
  - Seluruh Notch & jendela Console *frameless* mengikuti mode Terang, Gelap, atau Sistem.
  - Mengarahkan kursor ke menu sidebar (*Dasbor*, *Keuangan*, *Habit*, *Alarm & Jadwal*, *Sync LAN*), tab Notch, maupun filter timeline keuangan langsung berpindah secara fluid tanpa perlu klik.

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

### 2. Visualisasi Keuangan 4 Timeline & Manajemen Anggaran

Tersedia konsisten baik di **Android** maupun **Windows Desktop (Recharts)**:
- **4 Timeline Interaktif:** **Harian** • **Mingguan** • **Bulanan** • **Tahunan**, lengkap dengan navigasi geser periode (`<` / `Kini` / `>`).
- **Diagram Arus Kas & Kategori:** Grafik batang **Pemasukan vs Pengeluaran** + **Donut Distribusi Pengeluaran** per kategori.
- **Akuntansi Integer Rupiah:** Seluruh transaksi (`income`, `expense`, `transfer`) dan saldo multi-dompet (`Tunai`, `Bank`, `E-Wallet`, `Tabungan`) dihitung menggunakan integer penuh bebas *floating-point drift*.
- **Budgeting & Ekspor CSV:** Pemantauan batas mingguan/bulanan dengan status kesehatan (**Aman** `<75%`, **Waspada** `75–99%`, **Melebihi** `≥100%`) dan ekspor transaksi berformat RFC 4180 ke `.csv`.

---

### 3. Habit & Streak Engine Deterministik

- Mendukung **3 pola jadwal fleksibel**: `daily` (harian), `alternate_day` (selang-seling; hari jeda diperlakukan `rest` tanpa memutus *streak*), dan `specific_days` (hari tertentu).
- **Streak Freeze** (`frozen`) dengan kuota bulanan/mingguan agar konsistensi tetap terjaga saat kondisi darurat.
- **Heatmap Konsistensi & Lencana:** Rekap tingkat keberhasilan 30 hari, *best streak*, serta integrasi langsung ke pengingat alarm (`linked_habit_id`).

---

### 4. Alarm Lintas Perangkat, Pengingat 15 Menit, & Import Excel

- **Alarm Desktop (`rodio` Synth) & Mobile (`Exact Alarm`):** Aturan pengulangan (`daily`, `weekdays`, `weekends`, `custom`, `once`), durasi snooze terkonfigurasi, dan **Cross-Device Sync Dismiss** via WebSocket terenkripsi.
- **Impor Jadwal `.xlsx` / `.xls` / `.csv`:** Didukung oleh `calamine` di Rust Desktop dan parser murni-Dart di Android (mendukung KRS multi-sheet maupun matriks jadwal mingguan), otomatis mengaktifkan pengingat **15 menit sebelum jadwal dimulai**.
- **Jam Hening (*Quiet Hours*):** Membisukan pemicuan alarm secara otomatis di rentang jam dan hari kuliah/kerja tertentu.

---

### 5. Encrypted LAN Sync & Offline Split-Brain Convergence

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
│   │   │   ├── DynamicNotch.tsx      # Smart Notch, Gelembung Mic/Kamera & 3-Tab Hub
│   │   │   ├── FullConsole.tsx       # Console Glassmorphism frameless & navigasi hover
│   │   │   └── ErrorBoundary.tsx     # Isolasi error panel UI
│   │   └── pages/                    # DashboardPage, FinancePage, HabitsPage, AlarmsPage, SyncPage
│   └── src-tauri/
│       ├── tauri.conf.json           # Konfigurasi jendela transparan 620×400 alwaysOnTop
│       └── src/
│           ├── lib.rs                # IPC Tauri, System Tray & inisialisasi thread latar
│           ├── win32_notch.rs        # Penempatan y=0 atomik, click-through 16ms, hook Ctrl++ & guard
│           ├── media_privacy.rs      # Monitor Registry + Hardware Kamera (D0) + WASAPI Mic/Mute
│           ├── db.rs & models.rs     # SQLite Schema v2 (WAL) & atomic LWW merge
│           ├── finance.rs            # Kalkulator Rupiah & agregator 4 timeline
│           ├── streak.rs             # Evaluasi habit streak & freeze
│           ├── alarm.rs              # Mesin alarm, sintesis audio rodio & pengingat jadwal 15 mnt
│           ├── schedule_import.rs    # Impor Excel (.xlsx/.xls) & CSV via calamine
│           ├── crypto.rs & sync.rs   # Server LAN Axum (54321), UDP (54322), WS & enkripsi
│           └── tests.rs              # Suite pengujian unit Rust (7 test)
├── lib/                              # 📱 Aplikasi Mobile (Flutter / Dart)
│   ├── core/                         # Konstanta protokol, AES+HMAC crypto, SecretStore, SQLite & tema
│   ├── data/                         # Model & repository offline-first
│   ├── domain/services/              # Kalkulator keuangan 4 timeline, streak, alarm & importer
│   ├── features/                     # Dashboard, Finance Charts, Habits, Alarms/HyperOS & Sync/QR Scanner
│   └── sync/                         # Server & klien LAN sync, LWW merger & discovery
├── android/                          # Konfigurasi Gradle, ProGuard R8 & AndroidManifest
├── design-system/awaken/MASTER.md    # Token & panduan desain sistem AWAKEN
├── scripts/bump_version.ps1          # Otomasi pembaruan versi SemVer lintas manifest
├── CHANGELOG.md                      # Riwayat perubahan versi (Keep a Changelog)
└── test/                             # Suite pengujian unit, integrasi split-brain & widget Flutter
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
| **Rust Desktop** | `cargo test --lib` *(di `desktop-rust/src-tauri`)* | **7 / 7 Lulus** | Skema SQLite v2 & LWW merge, agregasi 4 timeline keuangan, streak & batch jadwal, X25519 + AES-GCM + HMAC + PBKDF2 backup, persistensi secret & padding token WS, parser nama aplikasi mic/kamera & sensor Windows, serta validasi SemVer manifest. |
| **Frontend UI** | `npm run build` *(`tsc --noEmit && vite build`)* | **Lulus (Exit 0)** | Verifikasi ketat TypeScript & bundling React + Framer Motion + Recharts. |
| **Flutter Mobile** | `flutter test --no-pub` | **Lulus** | Kriptografi X25519/AES-GCM, *Excel/CSV importer*, kalkulator & chart keuangan, *streak engine*, simulasi *LAN Split-Brain convergence*, widget smoke test, & *Smart Notch controller/widget tests*. |

---

<div align="center">

Dibangun dengan **Rust**, **Tauri**, **React**, & **Flutter** untuk produktivitas pribadi yang cepat, privat, dan sepenuhnya berada dalam kendali Anda.

</div>
