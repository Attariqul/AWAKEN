<div align="center">

# AWAKEN

**Aplikasi Produktivitas, Alarm Lintas Perangkat, Pencatatan Keuangan, & *Habit Tracker* Berbasis *Offline-First* dengan *Encrypted LAN Sync***

[![Flutter](https://img.shields.io/badge/Flutter-3.47%2B-02569B?logo=flutter&logoColor=white)](https://flutter.dev)
[![Dart](https://img.shields.io/badge/Dart-3.13%2B-0175C2?logo=dart&logoColor=white)](https://dart.dev)
[![Database](https://img.shields.io/badge/SQLite-WAL%20Mode-003B57?logo=sqlite&logoColor=white)](https://www.sqlite.org/wal.html)
[![Security](https://img.shields.io/badge/LAN%20Sync-AES--256--GCM%20%2B%20HMAC--SHA256-16A34A)](https://en.wikipedia.org/wiki/Authenticated_encryption)
[![Platforms](https://img.shields.io/badge/Platforms-Android%20%7C%20Windows-6366F1)](#target-perangkat)
[![Tests](https://img.shields.io/badge/Tests-27%2F27%20Passing-22C55E)](#pengujian-otomatis)

*100% lokal tanpa server cloud • State deterministik berbasis event log • Terenkripsi end-to-end di jaringan Wi-Fi bersama*

</div>

---

## Ringkasan Sistem

**AWAKEN** adalah aplikasi produktivitas pribadi (*single-actor*) yang dibangun dengan satu *codebase* **Flutter (Dart)** untuk **Android** dan **Windows Desktop**. Setiap perangkat beroperasi mandiri secara **100% offline** menggunakan basis data **SQLite (WAL mode)**, lalu menyinkronkan data secara *peer-to-peer* ketika kedua perangkat berada di jaringan Wi-Fi/LAN yang sama—tanpa cloud, akun daring, atau ketergantungan internet.

### Target Perangkat
- **Node Mobile:** Android / HyperOS (dioptimalkan untuk POCO F6 termasuk diagnostik izin *Exact Alarm*, *Autostart*, & *Battery Saver*).
- **Node Desktop:** Windows Desktop (responsif dengan `NavigationRail`, *toast* & *audio chime* lokal ringan untuk laptop seperti ASUS TUF Gaming F15).

### 4 Prinsip Desain Inti
1. ***Local-First & Zero Cloud Dependency*:** Seluruh fitur (keuangan, *habit streak*, alarm, notifikasi, ekspor CSV, *backup* terenkripsi) berjalan penuh di SQLite lokal.
2. ***Deterministic State*:** Saldo dompet (`initial_balance + mutasi`) dan nilai *streak* dihitung ulang langsung dari catatan peristiwa (`transactions` & `habit_logs`), sehingga aman dari selisih atau duplikasi pasca sinkronisasi.
3. ***Secure over Untrusted LAN*:** Seluruh pertukaran data di Wi-Fi bersama dilindungi **X25519 ECDH + HKDF-SHA256**, **AES-256-GCM**, **HMAC-SHA256 (*Encrypt-then-MAC*)**, *replay protection*, *nonce cache*, dan *clock skew guard*.
4. ***HyperOS & Low-Power Friendly*:** Mendukung `SCHEDULE_EXACT_ALARM` + *boot receiver* di Android serta penjadwalan timer tunggal ringan di Windows Desktop.

---

## Fitur Utama per Modul

### 1. Dashboard Terpadu (*Bento UI* & *Design System*)
- Antarmuka *Bento Grid* responsif berbasis token semantik (`AwakenTokens` / `AwakenTheme`) dengan kontras WCAG AA (`>= 4.5:1`) di mode Gelap & Terang, angka tabular untuk saldo dan jam, serta komponen reusable (`AwakenHeroCard`, `AwakenSurfaceCard`, `AwakenStatusBadge`, `AwakenMetricTile`) terdokumentasi di `design-system/awaken/MASTER.md`.
- Ringkasan **Total Saldo**, pemasukan, dan pengeluaran bulan berjalan secara deterministik.
- Kartu **Jadwal Hari Ini** yang menampilkan agenda dari modul Jadwal Mingguan beserta tombol cepat **Import Jadwal Excel**.
- Daftar **Habit Hari Ini** dengan tombol *check-in* 1-ketuk, bilah progres harian, dan indikator *streak* tertinggi (ikon vektor penuh).
- Kartu **Alarm Terdekat** dengan sakelar aktif/nonaktif cepat.
- Indikator status jaringan LAN (*Host Aktif*, *Terhubung*, atau *Mode Offline*) serta tombol *Quick Actions*.

### 2. Pencatatan Keuangan (*Offline Personal Finance*)
- **Multi-Dompet:** Dukungan dompet `Tunai` (`cash`), `E-Wallet` (`ewallet`), `Bank` (`bank`), dan `Tabungan` (`savings`) beserta fitur arsip dan *soft-delete*.
- **Transaksi 3 Tipe (`income`, `expense`, `transfer`):** Seluruh nominal disimpan sebagai **INTEGER Rupiah** untuk mencegah galat pembulatan *floating-point*, lengkap dengan validasi `amount > 0` dan larangan transfer ke dompet yang sama.
- **Anggaran (*Budgeting*):** Batas pengeluaran mingguan (`weekly`) dan bulanan (`monthly`) per kategori dengan status visual:
  - **Aman** (`< 75%`)
  - **Waspada** (`75% – 99%`)
  - **Melebihi** (`≥ 100%`)
- **Rincian Kategori & Ekspor CSV:** Ringkasan pengeluaran per kategori dan ekspor transaksi berformat RFC 4180 ke berkas `.csv`.

### 3. *Habit & Streak Engine*
- **3 Pola Jadwal Fleksibel:**
  - `daily` — kebiasaan harian.
  - `alternate_day` — pola selang 1 hari (hari jeda dicatat/diperlakukan otomatis sebagai `rest` sehingga **tidak memutus *streak***).
  - `specific_days` — hari tertentu dalam seminggu (Senin–Minggu).
- **Kalkulasi *Streak* Deterministik:** Menghitung `current_streak`, `best_streak`, dan total hari selesai langsung dari `habit_logs` (hari ini yang belum dicentang berstatus `pending` tanpa memutus *streak* kemarin).
- ***Streak Freeze*:** Perlindungan *streak* berstatus `frozen` dengan kuota bergulir per 7 hari (`freeze_quota`).
- **Lencana & *Heatmap* Konsistensi:** Lencana pencapaian (`3`, `7`, `14`, `30`, `60`, `100` hari) dan kalender *heatmap* **28 hari & 90 hari**.

### 4. Alarm Lintas Perangkat, Jadwal Mingguan & Import Excel (`.xlsx` / `.csv`)
- **CRUD Alarm Lengkap:** Judul, format 24-jam `HH:MM`, aturan pengulangan (`once`, `daily`, `alternate_day`, `specific_days`), durasi *snooze* (`1..60` menit), opsi `sync_dismiss`, dan penautan ke *Habit* (`linked_habit_id`).
- **Import Jadwal dari Excel (`.xlsx` / `.csv`):**
  - Parser murni-Dart (`ExcelScheduleImporter`) yang mendukung workbook `.xlsx` multi-sheet maupun `.csv` (pemisah `,` dan `;`).
  - Deteksi kolom otomatis (Indonesia & Inggris: `Hari`, `Jam Mulai`, `Jam Selesai`, `Judul`/`Mata Kuliah`, `Kategori`, `Ruang/Lokasi`, `Catatan`), pemecahan rentang waktu (`07:30 - 09:10`), konversi angka serial waktu Excel, serta ekspansi multi-hari (`Senin, Rabu`, `Sen-Kam`, `Setiap Hari`).
  - Pembuatan template `.xlsx` siap pakai (`Simpan Template .xlsx` / `Unduh Template .xlsx`), pratinjau dengan *checkbox*, opsi lewati duplikat, dan pembuatan **alarm otomatis** per jadwal (`Tepat jam`, `-10 mnt`, `-15 mnt`, `-30 mnt`).
- **Tab Jadwal Mingguan:** Filter harian (`Semua`, `Sen`–`Min`), tambah jadwal manual, pembuatan alarm 1-klik per item jadwal, serta sinkronisasi antarperangkat via LAN (`schedule_items`).
- **Tautan Alarm → Habit:** Notifikasi/dialog alarm berbunyi menyediakan aksi langsung **Matikan**, **Snooze**, dan **Tandai Habit Selesai**.
- ***Profil Senyap Kuliah* (*Quiet Hours*):** Opsi penundaan pemicuan terjadwal di hari & jam kuliah aktif (default Senin–Kamis).
- **Cek Kesehatan Alarm HyperOS (`/alarms/diagnostics`):** Memeriksa izin *Exact Alarm*, *Notifikasi*, dan *Battery Optimization* di Android serta menampilkan panduan konfigurasi *Autostart*, *No Restrictions*, dan *Lock in Recents* untuk POCO F6.
- ***Cross-Device Sync Dismiss*:** Mematikan alarm di satu perangkat otomatis mengirim sinyal `alarm_dismissed` terenkripsi melalui WebSocket LAN ke perangkat pasangan.

### 5. *Encrypted LAN Sync Engine* & *Backup*
- **Pairing QR Code & PIN 6 Digit:** Jendela *pairing* hanya terbuka **60 detik**, membentuk *shared secret* 256-bit via **X25519 ECDH + HKDF-SHA256** (PIN tidak pernah dikirim dalam *plaintext*), dan otomatis terkunci setelah **3× percobaan gagal**.
- **Discovery Otomatis + Fallback Manual:** Penemuan perangkat via UDP Broadcast (port `54322`) & mDNS (`_awaken._tcp`), dilengkapi input **IP Manual + PIN 6 Digit** sebagai antisipasi Wi-Fi dengan *AP/Client Isolation*.
- **Delta Sync Dua Arah (LWW):** Hanya mengirim dan menarik baris yang berubah (`updated_at > last_sync_at`) dalam 1 transaksi SQLite atomik, mendukung *tombstone deletion* (`deleted_at`), *tie-breaker* leksikografis `updated_by_device`, serta resolusi tabrakan unik `habit_logs(habit_id, log_date)` saat *split-brain*.
- **Real-Time WebSocket & Audit Log:** Kanal `/api/v1/ws` untuk pembaruan data seketika dan *sync dismiss* alarm, plus pencatatan riwayat ke `sync_logs`.
- **Ekspor/Impor *Backup* Terenkripsi:** Pencadangan JSON terenkripsi kata sandi (PBKDF2-HMAC-SHA256 + AES-256-GCM + HMAC-SHA256).

---

## Arsitektur & Protokol Sinkronisasi LAN

### Alur Sinkronisasi Terenkripsi

```mermaid
sequenceDiagram
    participant C as "Sync Client (Android / POCO F6)"
    participant H as "Sync Host (Windows / TUF F15)"

    C->>H: "1. Discovery (UDP 54322 / mDNS / IP Manual)"
    C->>H: "2. GET /api/v1/health"
    H-->>C: "200 OK {device_id, server_utc}"
    Note over C,H: "Clock Skew Guard: tolak jika selisih jam > 30 detik"
    C->>C: "Ambil delta lokal + Enkripsi AES-256-GCM + HMAC-SHA256"
    C->>H: "3. POST /api/v1/sync {nonce, ts, iv, ciphertext, tag, hmac}"
    H->>H: "Verifikasi HMAC, Nonce (120 dtk), & Timestamp (±60 dtk)"
    H->>H: "Dekripsi & Merge LWW atomik dalam 1 transaksi SQLite"
    H-->>C: "4. 200 OK {server_changes, new_sync_watermark} (terenkripsi)"
    C->>C: "Dekripsi, Merge LWW, hitung ulang saldo & streak"
    C-->>H: "5. WebSocket /api/v1/ws (Live data_updated & alarm_dismissed)"
```

### Spesifikasi Endpoint Lokal (Default Port `54321`)

| Endpoint | Metode | Autentikasi | Fungsi |
| :--- | :--- | :--- | :--- |
| `/api/v1/health` | `GET` | Publik (LAN) | Mengembalikan `app`, `protocol_version`, `device_id`, `device_name`, `platform`, dan `server_utc`. |
| `/api/v1/pair/challenge` | `GET` | Jendela Pairing 60 dtk | Mengembalikan kunci publik ephemeral X25519 Host saat mode pairing aktif. |
| `/api/v1/pair` | `POST` | X25519 + PIN 6 Digit | Pertukaran kunci ECDH + verifikasi `pair_proof` berbasis HMAC (terkunci otomatis setelah 3× gagal). |
| `/api/v1/sync` | `POST` | HMAC-SHA256 + AES-256-GCM | Pertukaran *delta* dua arah untuk `wallets`, `transactions`, `budgets`, `habits`, `habit_logs`, dan `alarms`. |
| `/api/v1/ws` | `GET` (WS) | Token HMAC Sesi | Kanal *real-time* terenkripsi untuk `data_updated` dan `alarm_dismissed`. |

### Keamanan Jaringan (*Threat Model*)

| Ancaman | Mitigasi Implementasi |
| :--- | :--- |
| ***Packet Sniffing*** di Wi-Fi bersama | Body `/api/v1/sync` & frame WebSocket dienkripsi **AES-256-GCM** dengan subkunci turunan **HKDF-SHA256**. |
| **Akses Tidak Sah** ke port `54321` | Setiap permintaan wajib lolos verifikasi *constant-time* **HMAC-SHA256** atas `(method\|path\|ts\|nonce\|iv\|ciphertext\|tag)`. |
| ***Replay Attack*** | `ts` dibatasi **±60 detik** dan setiap `nonce` disimpan di *in-memory cache* berumur **120 detik** (sekali pakai). |
| ***Brute-Force* PIN Pairing** | `/api/v1/pair` hanya aktif **60 detik** atas izin Host dan terkunci permanen untuk sesi tersebut setelah **3× gagal**. |
| **Selisih Jam Perangkat** | *Clock Skew Guard* membatalkan *sync* bila selisih waktu sistem antarperangkat melebihi **30 detik**. |
| **SQL Injection & Konflik Data** | Seluruh kueri memakai *parameterized binding* (`?`) dan *merge* dijalankan dalam 1 transaksi atomik. |

---

## Skema Basis Data & Evolusi Modular

### SQLite WAL (Schema v2: 10 Tabel + 10 Indeks)
Database diinisialisasi oleh `AppDatabase` (`lib/core/database/app_database.dart`) dengan `PRAGMA foreign_keys = ON`, `PRAGMA journal_mode = WAL`, dan `PRAGMA synchronous = NORMAL`:
- **Lokal (tidak disinkronkan):** `app_meta`, `paired_devices`, `sync_logs` *(shared secret disimpan terpisah di OS Keystore / Windows Credential Manager melalui `SecretStore`)*.
- **Tersinkronisasi via LAN:** `wallets`, `transactions`, `budgets`, `habits`, `habit_logs` *(dengan indeks unik parsial `uq_habit_log_active`)*, `alarms`, dan `schedule_items`.

### Jalur Evolusi v2.0 (Rust FFI Ready)
Lapisan kriptografi (`CryptoProvider`) dan transport sinkronisasi (`SyncTransport`) dipisahkan di balik antarmuka abstrak, sehingga modul kripto/jaringan Dart dapat digantikan implementasi Rust via `flutter_rust_bridge` di masa mendatang tanpa mengubah UI maupun skema SQLite.

---

## Struktur Proyek

```text
AWAKEN/
├── android/
│   └── app/src/main/AndroidManifest.xml
├── design-system/
│   └── awaken/
│       └── MASTER.md
├── lib/
│   ├── main.dart
│   ├── app.dart
│   ├── core/
│   │   ├── constants/app_constants.dart
│   │   ├── crypto/
│   │   │   ├── crypto_provider.dart
│   │   │   ├── aes_hmac_crypto.dart
│   │   │   └── secret_store.dart
│   │   ├── database/
│   │   │   ├── app_database.dart
│   │   │   └── sync_record_mixin.dart
│   │   ├── providers/app_providers.dart
│   │   ├── theme/
│   │   │   └── awaken_theme.dart
│   │   ├── utils/
│   │   │   ├── currency_formatter.dart
│   │   │   └── date_time_utils.dart
│   │   └── widgets/
│   │       └── awaken_ui.dart
│   ├── data/
│   │   ├── models/        # 9 model (Wallet, Transaction, Budget, Habit, HabitLog, Alarm, ScheduleItem, PairedDevice, SyncLog)
│   │   └── repositories/  # FinanceRepository, HabitRepository, AlarmRepository, ScheduleRepository, SyncRepository
│   ├── domain/services/
│   │   ├── finance_calculator.dart
│   │   ├── streak_engine.dart
│   │   ├── alarm_scheduler.dart
│   │   └── excel_schedule_importer.dart
│   ├── features/
│   │   ├── dashboard/dashboard_screen.dart
│   │   ├── finance/finance_screen.dart
│   │   ├── habits/habits_screen.dart
│   │   ├── alarms/
│   │   │   ├── alarms_screen.dart
│   │   │   ├── excel_import_dialog.dart
│   │   │   └── hyperos_diagnostics_screen.dart
│   │   └── sync/sync_screen.dart
│   └── sync/
│       ├── sync_transport.dart
│       ├── lww_merger.dart
│       ├── lan_sync_server.dart
│       ├── lan_sync_client.dart
│       └── lan_discovery.dart
└── test/
    ├── aes_hmac_crypto_test.dart
    ├── excel_schedule_importer_test.dart
    ├── finance_calculator_test.dart
    ├── streak_engine_test.dart
    ├── lww_merger_test.dart
    ├── lan_sync_integration_test.dart
    └── widget_smoke_test.dart
```

---

## Panduan Menjalankan & Build

### Prasyarat
- **Flutter SDK** `3.47.4+` / **Dart** `3.13.3+`
- Untuk build **Android APK**: Android SDK & platform-tools (`adb`)
- Untuk build **Windows Desktop**: Visual Studio dengan workload *Desktop development with C++* dan **Developer Mode** aktif di Windows (`start ms-settings:developers`)

### 1. Ambil Dependensi & Analisis Statis
```bash
flutter pub get
flutter analyze --no-pub
```

### 2. Jalankan Pengujian Otomatis
```bash
flutter test --no-pub
```

### 3. Build Target Produksi
```bash
# Android APK (POCO F6)
flutter build apk --release

# Windows Desktop (ASUS TUF Gaming F15)
flutter build windows --release
```

### Checklist Pengaturan HyperOS (POCO F6)
Agar alarm tepat waktu meski layar terkunci atau setelah ponsel *restart*, buka menu **Alarm → Cek Kesehatan Alarm** di aplikasi dan pastikan:
1. Izin **Exact Alarm** (`SCHEDULE_EXACT_ALARM`) dan **Notifikasi** aktif.
2. **Autostart** aktif pada *App Info → AWAKEN*.
3. **Battery Saver** disetel ke **No restrictions** (*Tanpa pembatasan*).
4. Kunci kartu aplikasi AWAKEN di menu *Recents*.

---

## Pengujian Otomatis

Seluruh **27 pengujian** di 7 berkas *test suite* tervalidasi lulus (`flutter analyze --no-pub` bersih tanpa isu):

| Suite Tes | Cakupan Verifikasi |
| :--- | :--- |
| `aes_hmac_crypto_test.dart` | Derivasi kunci X25519 + PIN HKDF, *round-trip* AES-256-GCM + HMAC-SHA256, penolakan *tampering*, token WebSocket. |
| `excel_schedule_importer_test.dart` | *Round-trip* template `.xlsx`, deteksi header ID/EN, pemecahan rentang jam & serial Excel, ekspansi multi-hari, CSV `;`, dan sinkronisasi `schedule_items` via `LwwMerger`. |
| `finance_calculator_test.dart` | Saldo multi-dompet (`income`/`expense`/`transfer`), pengabaian *soft-delete*, status anggaran `<75%`/`75–99%`/`≥100%`, ekspor CSV. |
| `streak_engine_test.dart` | `daily`, `alternate_day` (`rest` menjaga *streak*), `specific_days`, kuota *Streak Freeze*, lencana, *heatmap* 28/90 hari. |
| `lww_merger_test.dart` | *Merge* LWW atomik SQLite, *tie-breaker* `updated_by_device`, *tombstone*, resolusi tabrakan `uq_habit_log_active`. |
| `lan_sync_integration_test.dart` | Simulasi **Offline Split-Brain** 2 DB + server & klien LAN nyata: *lockout* 3× PIN salah, konvergensi data, *replay/clock skew*, WebSocket `alarm_dismissed`. |
| `widget_smoke_test.dart` | Rendering penuh `AwakenApp` pada 5 tab utama, rute diagnostik HyperOS, alur dompet/*habit*/alarm, serta uji responsif tab Jadwal & dialog Import Excel di desktop (`1280×800`) dan mobile (`390×844`). |
