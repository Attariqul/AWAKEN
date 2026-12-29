# PRD — AWAKEN v3.2.2 (Audit Hardening & Lean Cleanup) → v3.3.0 (Pure Rust Custom Taskbar & File Explorer)

**Tanggal:** `2026-12-29`  
**Status:** Fase 0 (`v3.2.2+20`) & Fase 1 (`v3.3.0+21`) Selesai & Terverifikasi — Siap Uji Live Windows; Default Taskbar v3.3.0 Terkunci: ON Langsung  
**Baseline Terverifikasi Sebelumnya:** `v3.2.1+19` (`main` @ `e049cda`)  
- **Desktop (`desktop-rust/`):** Pure Rust + Win32 + `tiny-skia` + `fontdue` (30/30 Rust unit tests lulus, zero Tauri/WebView2/Node)  
- **Mobile (`lib/`, `android/`):** Flutter Android Obsidian Carbon + SQLite v4 (54/54 Flutter tests lulus, `No issues found!`)  
**Aturan Workspace:** Seluruh kode, cache Cargo/MSVC/Android/Gradle/Pub **wajib** di Drive `D:` (`d:\laporan antigravity\projects\AWAKEN`).  
**Dependensi Baru:** **0 crate baru** — hanya mengaktifkan 2 fitur bawaan offline pada `windows-sys = "=0.61.2"` (`Win32_Graphics_Dwm` & `Win32_Storage_FileSystem`).

---

## 1. Ringkasan Eksekutif & Strategi 2-Tahap

Hasil audit menyeluruh (`/ponytail-audit` pada `v3.2.1+19`) menemukan **11 isu kritis (*Must Fix*)** terkait stabilitas boot, privasi rekaman audio Discord/Shazam, keamanan rahasia lokal, kehilangan data (*cascade delete* akun AI Android, watermark LAN sync, backup lintas platform tidak kompatibel, bug alarm & durasi layar WIB), serta **~4.040 baris kode mati** & **7 dependensi berlebih**.

Agar rilis besar desktop **Custom Taskbar (AppBar)** dan **Custom File Explorer** berdiri di atas fondasi yang benar-benar aman dan ringan, pekerjaan dibagi menjadi dua tahap berurutan:

```mermaid
flowchart LR
  B["Baseline v3.2.1+19<br/>(Pure Rust + Android v4)"] --> P0["Fase 0 · v3.2.2<br/>Audit Hardening & Lean Cleanup<br/>(P0 #1–#11, P1 #12–#18, P2 #19–#20)"]
  P0 --> P1["Fase 1 · v3.3.0<br/>Custom Taskbar (AppBar) +<br/>Standalone Multi-Tab File Explorer<br/>+ Game Mode Auto-Pause"]
  P1 --> M3["Roadmap Lanjutan · v4.0.0<br/>(E-Wallet Auto-Capture & Cloud Relay)"]
```

### Keputusan Produk Terkunci (Konfirmasi Pengguna)

| Aspek | Keputusan Terkunci |
| :--- | :--- |
| **Perilaku Custom Taskbar** | **Full-Width AppBar Replace** — menempel penuh di tepi bawah dengan reservasi area kerja resmi Windows (`SHAppBarMessage`), menyembunyikan taskbar bawaan Windows (`Shell_TrayWnd`) dilengkapi **4 lapis failsafe pemulihan**. |
| **Bentuk Custom File Explorer** | **Standalone Native Window** — jendela Pure Rust mandiri (`WS_OVERLAPPEDWINDOW`, Per-Monitor DPI v2), dibuka dari Taskbar, Console, `Ctrl+Alt+E`, atau CLI `--explorer [PATH]`. |
| **Fitur Inti File Explorer v1** | **Multi-Tab**, **Breadcrumb Interaktif + Path Bar**, **Sidebar Drive/Quick Access/Favorit**, **Pencarian Cepat** (filter instan + rekursif asinkron), serta operasi file esensial (Buka, Terminal, Salin Path, Folder Baru, Rename, Recycle Bin). |
| **Urutan Rilis Fitur Baru** | Custom Taskbar & Custom File Explorer dibangun **bersamaan dalam satu rilis besar `v3.3.0`** (setelah fondasi diamankan di `v3.2.2`). |
| **Performa Gaming** | **Auto-Pause Penuh saat Fullscreen** (`ABN_FULLSCREENAPP` + `is_fullscreen_or_busy_active()`): sembunyikan Island & Taskbar, hentikan render (0 FPS), nonaktifkan global shortcut, & jeda sementara capture audio Shazam Discord. |

---

## 2. Fase 0 — `v3.2.2` (Audit Hardening, Security, Cross-Platform Parity & Lean Cleanup)

Tujuan: menyelesaikan seluruh temuan `/ponytail-audit` (**`#1`–`#20`**) sehingga tidak ada bug kehilangan data, celah privasi/rahasia, crash boot/Win32, maupun kode mati yang terbawa ke `v3.3.0`.

### 2.1 P0 — Must Fix (`#1`–`#11`)

| # | Area | Lokasi Utama | Masalah Konkret | Perbaikan Terkecil | Tes Penerimaan |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **1** | **Crash Boot `< 60s`** | `desktop-rust/src/discord_jockie.rs:L1317` | `Instant::now() - Duration::from_secs(60)` underflow saat Windows boot < 60 dtk (`panic = "abort"` mematikan aplikasi). | Ubah `last_probe_at` ke `Option<Instant>` (`None`) atau `checked_sub`. | Unit test init state tanpa panic saat `uptime < 60s`. |
| **2** | **Privasi Audio Shazam** | `desktop-rust/src/discord_jockie.rs:L1139-L1145`, `app_core.rs:L67` | `discord_jockie_lyrics` default `true` (merekam suara call pribadi tiap 6–22 dtk) & fallback diam-diam merekam seluruh audio PC. | Ubah default ke `false` (opt-in eksplisit) dan hapus fallback *device-loopback* seluruh sistem. | Cek default `IslandSettings::default().discord_jockie_lyrics == false`. |
| **3** | **Secret Plaintext & Leak Gemini** | `desktop-rust/src/crypto.rs:L263-L370`, `ai_tokens.rs:L766-L779`, `lib/domain/services/ai_token_service.dart:L729-L731` | `.secrets.json` ditulis Base64 polos walau `keyring` sukses (tanpa mutex/atomic rename); `?key=` Gemini bocor ke `ai_usage_snapshots.error_message`. | Fallback file hanya jika `keyring` gagal (atau DPAPI) + mutex & tulis atomik temp+rename; kirim Gemini via header `x-goog-api-key` + `e.without_url()`. | Tes simpan secret tanpa fallback jika vault aktif & tes error Gemini bebas `AIza`. |
| **4** | **Cascade Wipe Akun AI Android** | `lib/data/repositories/ai_token_repository.dart:L119-L125`, `app_database.dart:L329-L332` | `ConflictAlgorithm.replace` (`INSERT OR REPLACE`) menghapus baris lama lalu memicu `ON DELETE CASCADE` yang menghapus seluruh riwayat kuota. | Pakai `db.update(...)` jika akun sudah ada (atau `INSERT ... ON CONFLICT(id) DO UPDATE`). | Edit akun **setelah** insert snapshot → seluruh snapshot tetap utuh. |
| **5** | **Backup Lintas Platform** | `lib/data/repositories/sync_repository.dart:L136-L249` vs `desktop-rust/src/crypto.rs:L201-L279` | Format JSON Android (`awaken-encrypted-backup-v1`, 50k iter, envelope+HMAC) tidak kompatibel dengan Desktop (`awaken_encrypted_backup_v1`, 100k iter, flat). | Samakan ekspor ke satu format `envelope` terotentikasi (100k PBKDF2) & tetap dukung format lama saat impor. | Shared golden-vector test Android ↔ Desktop round-trip. |
| **6** | **LAN Sync Watermark & `habit_logs`** | `desktop-rust/src/sync.rs:L419-L473`, `db.rs:L1141-L1235`, `lib/sync/lan_sync_client.dart:L195-L295` | `last_sync_at` tunggal dari jam server membuang data klien saat *clock skew* ≤ 30 dtk; `UPDATE` `habit_logs` di Rust gagal `UNIQUE` tanpa cek konflik & memakai hard delete tanpa tombstone. | Terapkan overlap buffer `35 dtk` (atau pisahkan `last_pushed_at`/`last_pulled_at`); samakan logika `_mergeHabitLogRow` (INSERT & UPDATE, soft-delete loser + tombstone, tolak string kosong). | Tes sync dengan jam klien `-15s` & tes split-brain `habit_logs` resurrection. |
| **7** | **Alarm Desktop & Android** | `desktop-rust/src/alarm.rs:L147-L190`, `island_win.rs:L1063-L1066`, `lib/domain/services/alarm_scheduler.dart:L271-L277,L488`, `app_providers.dart:L142` | Desktop: `RemoteAlarmDismissed` hanya menyembunyikan UI tanpa mematikan audio/mereset `active_ringing_alarm`. Android: alarm `once` tanpa `date` berbunyi tiap hari, alarm sync ke Host tak dijadwalkan, `cancelAll()` menghapus snooze. | Rust: panggil `dismiss_alarm_by_id(id, true)` saat event remote masuk. Android: simpan `date` / auto-disable `once`, jadwalkan ulang setelah host merge, batalkan per ID (bukan `cancelAll()`). | Unit test dismiss remote Rust + tes alarm `once` & preservasi snooze Dart. |
| **8** | **Screen Time Android Double-Count** | `android/.../MainActivity.kt:L28-L130`, `screen_time_repository.dart:L89-L131`, `lib/app.dart:L382-L398` | `INTERVAL_DAILY` berbasis UTC membuat WIB (UTC+7) menghitung ganda ~2×; 14 query berjalan di UI thread; `recordLocalSessionSeconds` menumpuk di atas total sistem. | Gunakan `UsageStatsManager.queryEvents(...)` di background `ExecutorService` dipartisi tepat tengah malam lokal; lewati sesi lokal saat `Usage Access` aktif; timpa nilai harian langsung. | Uji unit partisi midnight lokal + verifikasi UI bebas jank saat membuka Dashboard. |
| **9** | **Keamanan Server LAN & Signing APK** | `lib/sync/lan_sync_server.dart:L315-L404,L454-L525`, `desktop-rust/src/sync.rs:L932-L944`, `app_core.rs:L821-L827`, `android/app/build.gradle.kts:L34-L37` | `readAsString()` tanpa batas byte (OOM DoS sebelum HMAC); race lockout 3× PIN pairing; Rust mencatat nonce WS sebelum verifikasi token & tidak memutus WS peer yang dihapus; APK rilis memakai debug keystore. | Batasi body HTTP (16 KB `/pair`, 10 MB `/sync`) + serial lock pairing + timeout server; verifikasi token WS sebelum catat nonce; tutup WS saat unpair; baca release keystore dari `android/key.properties` / env var. | Tes reject payload > batas, tes lockout paralel 3× PIN, tes WS disconnect setelah unpair. |
| **10** | **Win32 Aliasing UB, GDI OOB & Modal Click-Through** | `desktop-rust/src/console_win.rs:L859-L875`, `island_win.rs:L1153-L1163`, `win_sys.rs:L679-L733`, `gfx.rs:L820-L943`, `console_ui.rs:L1835-L1900` | Re-entrancy `wnd_proc` lewat `GetOpenFileNameW`/`TrackPopupMenu`/`DestroyWindow` memicu `&mut` aliasing UB; bitmap GDI kosong memicu OOB panic; klik di luar modal Console menembus tombol Hapus/Keluar. | Bungkus state jendela dengan `RefCell` & tunda dialog/menu/`DestroyWindow` sampai borrow dilepas; kembalikan `None` bila bitmap GDI kurang panjang; bersihkan `hits` di awal `draw_form_overlay`. | Headless test glyph kosong + klik backdrop modal tidak memicu action di belakang. |
| **11** | **Impor Excel/CSV & Biaya Anthropic 100×** | `desktop-rust/src/schedule_import.rs:L51-L104,L221-L246`, `lib/domain/services/excel_schedule_importer.dart:L84-L99,L668-L875`, `ai_tokens.rs:L321-L333,L662-L732` | Rust CSV membuang Baris 0 & waktu Excel `0.5` jadi `"00:05"`. Dart cek `.xls` tidak tercapai & `00:01–00:14` ditolak. Anthropic `cost_report` mengembalikan sen USD (terhitung 100×) & mengabaikan paginasi `next_page` setelah hari ke-7. | Rust: `.has_headers(false)`, konversi float Excel `(f * 1440.0).round()`, regex waktu `\b([01]?\d|2[0-3])[:.]([0-5]\d)\b`. Dart: cek `.xls` sebelum `!isZipMagic`, hapus `!cleaned.contains('.00')`, cap `maxCol <= 256`, parse CSV multiline. AI: bagi `amount` Anthropic dengan `100.0`, `limit=31`, ikuti `next_page`. | Unit test `schedule_import.rs`, `excel_schedule_importer_test.dart`, & koreksi mock `tests.rs` Anthropic cents + paginasi. |

### 2.2 P1 — Should Fix & Lean Cleanup (`#12`–`#18`)

- **#12 — Hapus Kode Mati Flutter-Windows & Bersihkan `pubspec.yaml` (`~3.468 baris`, `-5 dependensi`):**
  - Hapus 6 file sisa Island Flutter: `lib/core/desktop/desktop_island_channel.dart`, `lib/features/island/{desktop_island_models,desktop_island_controller,dynamic_island_surface}.dart`, `test/{desktop_island_controller,dynamic_island_widget}_test.dart` serta wiring-nya di `app.dart`, `main.dart`, dan `app_providers.dart`.
  - Hapus dari `pubspec.yaml`: `cupertino_icons`, `intl`, `android_alarm_manager_plus` (+ komponen mati di `AndroidManifest.xml`), `sqlite3`, dan `sqlite3_flutter_libs` (memangkas `libsqlite3.so` dari APK). Pindahkan `sqflite_common_ffi` ke `dev_dependencies`.
- **#13 — Kebocoran WinRT & Loop Render Desktop:**
  - Gunakan `latest_access` cache pada `win_notifications.rs` dan refresh hanya di background thread dengan RAII `RoUninitialize`.
  - Tambahkan `AppEvent::ScreenTimeUpdated` khusus untuk Console agar flush 30 detik tidak memicu `AppCore::snapshot()` penuh.
  - Cache `(MonitorRect, dpi)` di `IslandHost` (refresh pada `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `SettingsChanged`, atau mode `"cursor"`), dan pindahkan scan `~/Downloads` + query audio COM dari `TIMER_DOWNLOADS_AUDIO` UI thread ke worker thread.
- **#14 — Paritas Aturan Streak, Keuangan & Jam Hening:**
  - Selaraskan `streak.rs` dengan `streak_engine.dart` (rolling 7-day freeze quota, hormati `anchor_date`, pertahankan `updated_at` terbaru pada duplikat, evaluasi dari `min(start, earliest_log)` dengan batas span aman).
  - Saring transaksi dompet yang sudah di-*soft-delete* dari `cash_flow`, `budgets`, `timelines`, dan CSV; netralkan formula Excel (`'=`/`'+`/`'-`/`'@`) di `export_transactions_csv`.
  - Perbaiki pengecekan hari untuk *overnight quiet hours* (`22:00–06:00`) di Rust (`alarm.rs`) dan Dart (`alarm_scheduler.dart` + update tesnya).
  - Validasi/normalisasi `time_hhmm` (`HH:MM`), `tx_date`, `start_date` di `db.rs`; clamp `budget.start_day` (`1..=31`) & gunakan `saturating_add`/`saturating_sub` di `finance.rs`.
- **#15 — Penambahan Tes Regresi:** Tambahkan tes terfokus untuk setiap bug P0 (`#1`–`#11`), `AiTokenService` HTTP error/timeout (`MockClient`), `alarm.rs`, `schedule_import.rs`, `finance.rs`, `streak.rs`, dan `win_notifications.rs`.
- **#16 — Stabilitas Media, Ping, Registry & Hardcoded Path:**
  - Bandingkan identitas COM sesi SMTC (`win_media.rs`) agar pindah tab browser terdeteksi; simpan signature cover terpisah saat ukuran `> 512 KB`; selalu reset `ping_busy` di `PingResult`; gunakan `media_clock.raw_position(now)` untuk auto-stop Jockie; tolak `\0` di `app_id` Registry (`win_notifications.rs`); hapus fallback hardcoded `D:\laporan antigravity\...` di `resolve_sparse_script_path()`.
- **#17 — Batas Pertumbuhan Data & HTTP Safety:**
  - Pangkas `sync_logs` (200–500 baris terbaru) dan `screen_time_daily` (90 hari) di Rust/Dart; bersihkan `AlarmRuntime::fired_minute_keys`/`fired_reminder_keys` saat ganti hari.
  - Tambahkan `dispose()` pada `AiTokenService` (`ref.onDispose`); gunakan satu `OnceLock<reqwest::Client>` bersama di `shazam.rs`/`lyrics.rs`/`ai_tokens.rs`; wajibkan `https://` untuk `base_url` dan `cover_url` + batas baca streaming `chunk()` (512 KB gambar, 1 MB JSON).
- **#18 — Deduplikasi, Dead Code & Fitur Cargo (`~530 baris`, `-2 crate transitif`):**
  - Pindahkan `DibSurface`, `ComGuard`, `process_basename_from_pid` ke `win_sys.rs`, dan `point_in` ke `gfx.rs`.
  - Hapus `#![allow(dead_code)]` di `gfx.rs`, hapus kode mati/write-only (`IconKind` tak terpakai, `compute_next_trigger`, `update_wallet`, `import_schedule_from_bytes`, `NotchHitRect`, `parse_discord_ui_lines` ke `#[cfg(test)]`, dll.).
  - Persempit `Cargo.toml`: hapus `pbkdf2 "simple"`, `chrono "serde"`, `tokio "full"` (hanya `rt-multi-thread`, `macros`, `net`, `sync`, `time`), dan 3 fitur `windows` tak terpakai.

### 2.3 P2 — Nice to Have (`#19`–`#20` & Cleanup Kecil)

- Cache `Pixmap` QR Code di tab Sync (`console_ui.rs`).
- Pinjam slice `&self.fft_outputs[...]` alih-alih menyalin 16 KB/hop di `shazam.rs`.
- Hilangkan query N+1 `get_ai_accounts()` di Rust & Dart memakai `ROW_NUMBER() OVER (PARTITION BY account_id ORDER BY fetched_at DESC) = 1`.
- Buka `OutputStream::try_default()` secara *lazy* saat alarm berbunyi di `alarm.rs` (tahan ganti headset Bluetooth/USB).
- Tambahkan `PRAGMA busy_timeout = 5000;` di `desktop-rust/src/db.rs`.
- Aktifkan shortcut `Ctrl+K` di `console_win.rs` (atau sesuaikan label di `console_ui.rs`).
- Opsional dalam pass yang sama: batas `GlobalSize` di `clipboard_get_text`, `read_unaligned` di `ping_host`, lepas `should_suppress_shortcuts()` dari `WH_KEYBOARD_LL`, perbaiki `suppress_osd_hwnd` di monitor sekunder, batasi paste `Ctrl+V` 512 byte, serta tangani `broadcast_data_updated` tanpa echo ke pengirim.

### 2.4 Acceptance Criteria Fase 0 (`v3.2.2`)
- Seluruh temuan P0 (`#1`–`#11`) tertutup dengan minimal 1 tes otomatis yang gagal sebelum fix dan lulus sesudahnya.
- `cargo test --lib --offline` (di `desktop-rust/`), `cargo build --release --offline`, `flutter analyze --no-pub --no-fatal-infos`, `flutter test --no-pub`, dan `flutter build apk --release --no-pub` lulus 100%.
- **0 warning `dead_code`** pada `rustc`, pengurangan ~4.040 baris kode mati/duplikat, dan ukuran APK Android turun signifikan setelah menghapus `sqlite3_flutter_libs` & `android_alarm_manager_plus`.
- `CHANGELOG.md`, `README.md`, dan manifest disinkronkan ke `v3.2.2+20` via `scripts/bump_version.ps1`.

---

## 3. Fase 1 — `v3.3.0`: Pure Rust Custom Taskbar (AppBar) & Standalone Custom File Explorer

### 3.1 Arsitektur Sistem

```mermaid
flowchart TB
  Core["AppCore (SQLite, Settings, EventBus)"]
  Island["Dynamic Island (island_win + island_ui)"]
  Console["AWAKEN Console (console_win + console_ui)"]
  Taskbar["Custom Taskbar AppBar (taskbar_win + taskbar_ui + taskbar_sys)"]
  Explorer["Standalone File Explorer (explorer_win + explorer_ui + explorer_fs)"]

  Core <-->|"EventBus (WM_APP_EVENT)"| Island
  Core <-->|"EventBus (WM_APP_EVENT)"| Console
  Core <-->|"EventBus (WM_APP_EVENT)"| Taskbar
  Core <-->|"EventBus (WM_APP_EVENT)"| Explorer

  Taskbar -->|"Klik ikon / Ctrl+Alt+E"| Explorer
  Taskbar -->|"Klik Start / Tray"| Console
  Taskbar -->|"Notif / Audio HUD"| Island
  Console -->|"Pengaturan Taskbar & Buka Explorer"| Taskbar
  Console -->|"Buka Explorer"| Explorer
```

### 3.2 Perubahan Fondasi (`Cargo.toml`, `events.rs`, `app_core.rs`, `win32_notch.rs`, `main.rs`, `lib.rs`)

- **`desktop-rust/Cargo.toml`:** Aktifkan fitur offline `windows-sys = "=0.61.2"`:
  - `"Win32_Graphics_Dwm"` (`DwmGetWindowAttribute` + `DWMWA_CLOAKED` untuk menyaring jendela UWP tersembunyi).
  - `"Win32_Storage_FileSystem"` (`GetLogicalDriveStringsW`, `GetDriveTypeW`, `GetVolumeInformationW`, `GetDiskFreeSpaceExW`).
- **`desktop-rust/src/events.rs`:** Tambah `SubSlot` `taskbar` & `explorer` pada `EventBus`, `ShortcutAction::OpenExplorer` (`Ctrl+Alt+E`), `ShortcutAction::ToggleTaskbar` (`Ctrl+Alt+T`), `AppEvent::OpenExplorer(Option<String>)`, dan `AppEvent::TaskbarSettingsChanged`.
- **`desktop-rust/src/app_core.rs`:** Tambah konfigurasi lokal (`app_meta`, non-sync) pada `IslandSettings`:
  - `custom_taskbar_enabled: bool` *(default `true` — ON langsung, dengan 4 lapis failsafe)*
  - `taskbar_hide_windows_bar: bool` (default `true`)
  - `taskbar_height: u32` (default `46` px logis)
  - `taskbar_show_sys_stats: bool` (default `true`)
  - `taskbar_pinned_apps: Vec<String>` (default `["awaken:console", "awaken:explorer"]`)
  - `explorer_favorites: Vec<String>`
  - `explorer_show_hidden: bool` (default `false`)
- **`desktop-rust/src/win32_notch.rs`:** Daftarkan hotkey `Ctrl+Alt+E` (`1006`) & `Ctrl+Alt+T` (`1007`) di bawah `should_suppress_shortcuts()`, dan kecualikan HWND Taskbar & Explorer dari deteksi fullscreen.
- **`desktop-rust/src/main.rs` & `lib.rs`:** Tambah flag CLI `--restore-taskbar` dan `--explorer [PATH]`, pasang `restore_windows_taskbar_emergency()` di `install_panic_hook()`, dan daftarkan 6 modul baru.

### 3.3 Spesifikasi Custom Taskbar (`taskbar_sys.rs`, `taskbar_ui.rs`, `taskbar_win.rs`)

> [!IMPORTANT]
> **Protokol 4 Lapis Failsafe Taskbar Windows (`Shell_TrayWnd`):**
> 1. **Normal Exit / Toggle OFF:** Otomatis memanggil `ABM_REMOVE` dan `ShowWindow(Shell_TrayWnd / Shell_SecondaryTrayWnd, SW_SHOW)`.
> 2. **Panic Hook (`main.rs`):** Memanggil `restore_windows_taskbar_emergency()` sebelum proses keluar jika terjadi panic.
> 3. **Windows Session Guard (`WM_ENDSESSION`):** Memulihkan taskbar bawaan saat logoff/restart.
> 4. **Emergency Recovery:** Menu klik-kanan Tray & Taskbar **"Pulihkan Taskbar Windows"** + flag CLI `awaken-desktop.exe --restore-taskbar`.

1. **`desktop-rust/src/taskbar_sys.rs`:**
   - Manajemen AppBar resmi: `register_appbar` / `update_appbar_pos` / `unregister_appbar` (`SHAppBarMessage`: `ABM_NEW`, `ABM_QUERYPOS`, `ABM_SETPOS`, `ABM_REMOVE`, `ABE_BOTTOM`) serta helper murni `compute_appbar_rect(monitor, height_px)`.
   - Guard idempoten `hide_windows_taskbar()` / `restore_windows_taskbar()` dengan flag atomik `WINDOWS_TASKBAR_HIDDEN`.
   - Enumerasi jendela real-time (`EnumWindows` + `IsWindowVisible` + filter `WS_EX_TOOLWINDOW`/`WS_EX_APPWINDOW` + owner null + `DWMWA_CLOAKED == 0`), pengelompokan *pinned + running* beserta *count badge*, dan aksi fokus/restore/minimize/close/launch/Show Desktop.
   - Ekstraksi & cache ikon aplikasi `HICON → tiny_skia::Pixmap` 32×32 RGBA premultiplied (`WM_GETICON` timeout 40ms → `GCLP_HICON` → `SHGetFileInfoW` → `GetIconInfo` + `GetDIBits`) di-cache berdasarkan path executable.
2. **`desktop-rust/src/taskbar_ui.rs` (Obsidian Carbon `#09090B`, tinggi logis `46px`, hairline `#232328`):**
   - **Zona Kiri:** tombol Start `AwakenMark` (`34×34`), tombol **File Explorer**, & kapsul pencarian cepat (`"Cari..."`).
   - **Zona Tengah:** aplikasi *pinned* + jendela berjalan (`22×22` ikon asli), animasi hover spring (`anim.rs`), pill fokus, garis indikator putih tipis di bawah jendela aktif, titik zinc untuk jendela berjalan lainnya, badge multi-window, & tooltip judul.
   - **Zona Kanan (System Tray Mini):** pill CPU/RAM opsional, Volume (scroll roda mouse langsung ubah volume sistem via `win_audio`), Baterai/Charger, lencana Notifikasi Island, Jam `HH:MM` + Tanggal `DD/MM/YYYY` (`tabular-nums`), dan bilah tipis **Show Desktop** (`6px`).
3. **`desktop-rust/src/taskbar_win.rs`:**
   - Thread khusus `awaken-taskbar` (`WS_POPUP | WS_CLIPCHILDREN`, `WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`), memakai state aman `RefCell` (bebas bug re-entrancy `#10`).
   - Event-driven `SetWinEventHook` (`WINEVENT_OUTOFCONTEXT`) + timer ringan 1 detik (jam/baterai/fallback sync).
   - Callback AppBar: `ABN_POSCHANGED` (atur ulang rect), `ABN_FULLSCREENAPP` (turunkan/sembunyikan saat game fullscreen & kembalikan saat keluar).
   - Menangani `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_ENDSESSION`, klik kanan menu konteks Win32 (pin/unpin, close/minimize, Explorer, Pengaturan, Pulihkan Taskbar Windows), klik tengah launch instance baru, dan `WM_MOUSEWHEEL` di zona volume.

### 3.4 Spesifikasi Standalone Custom File Explorer (`explorer_fs.rs`, `explorer_ui.rs`, `explorer_win.rs`)

1. **`desktop-rust/src/explorer_fs.rs`:**
   - Enumerasi drive (`GetLogicalDriveStringsW`, `GetDriveTypeW`, `GetVolumeInformationW`, `GetDiskFreeSpaceExW`: label volume, `free_bytes`, `total_bytes`).
   - Quick Access (Desktop, Downloads, Documents, Pictures, Music, Videos, Home) + Favorit pengguna.
   - `read_directory` dengan *case-insensitive natural sort* (`file2.txt` < `file10.txt`, folder selalu di atas), klasifikasi `FileKind`, dan `split_breadcrumbs(path)`.
   - Pencarian cepat: filter instan 0ms direktori aktif + pencarian rekursif asinkron (kedalaman maks 6, batas 250 item, lewati `.git`/`node_modules`/`target` kecuali dicari eksplisit) dengan pembatalan instan via `Arc<AtomicU64>` generation token.
   - Operasi esensial: `open_with_default_app` (`ShellExecuteW`), `open_in_terminal` (`wt.exe` / `powershell.exe`), `create_new_folder` (validasi nama Windows), `rename_entry`, `move_to_recycle_bin` (`SHFileOperationW` `FO_DELETE | FOF_ALLOWUNDO`), dan salin path ke clipboard.
2. **`desktop-rust/src/explorer_ui.rs` (Obsidian Carbon Monochrome):**
   - **Tab Bar (`36px`, `#09090B`):** multi-tab aktif/nonaktif, tombol tutup `×`, tombol `+`.
   - **Toolbar (`44px`, `#0E0E11`):** `←`, `→`, `↑`, `↻`, **Breadcrumb Bar interaktif** (beralih menjadi input teks saat diklik kosong atau `Ctrl+L`), tombol `+ Folder`, kotak **Pencarian Cepat (`Ctrl+F`)**.
   - **Sidebar Kiri (`224px`, `#09090B`):** *Akses Cepat*, *Favorit*, & *Drive Penyimpanan* (bar kapasitas monokrom/amber).
   - **Daftar File Tervirtualisasi (`#0E0E11`/`#141417`):** header sortir klikabel (`Nama`, `Diubah`, `Tipe`, `Ukuran`), hanya merender baris di viewport (mulus 60+ FPS untuk ribuan file), seleksi tunggal/multi, modal ringan Folder Baru & Rename.
   - **Status Bar (`28px`, `#09090B`):** jumlah item, ukuran terpilih, status pencarian rekursif, & toggle file tersembunyi (`Ctrl+H`).
3. **`desktop-rust/src/explorer_win.rs`:**
   - Jendela mandiri `AWAKEN_Explorer_Wnd` (`1120×700`, `WS_OVERLAPPEDWINDOW`, Per-Monitor DPI v2, `DibSurface` bersama dari `win_sys.rs`, `DwmFlush()` hanya saat animasi/scroll aktif, 0% CPU saat idle).
   - Pintasan lengkap: `Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`, `Ctrl+L`/`Alt+D`, `Ctrl+F`, `Ctrl+Shift+N`, `F2`, `F5`, `Delete` (Recycle Bin), `Backspace`/`Alt+Up`, `Alt+Left`/`Alt+Right`, `Ctrl+H`, panah + `Enter`, serta menu konteks klik-kanan Win32.

### 3.5 Integrasi UI, Grafik & Game Mode Fullscreen

- **`desktop-rust/src/gfx.rs`:** Tambah ikon vektor (`Folder`, `Drive`, `FileGeneric`, `FileCode`, `FileImage`, `FileAudio`, `FileArchive`, `ArrowLeft/Right/Up`, `Plus`, `Close`, `Pin`, `Trash`, `Terminal`, `TaskbarLayout`, `Battery`, `ShowDesktop`) dan helper `Canvas::draw_pixmap_scaled`.
- **`desktop-rust/src/console_ui.rs` & `console_win.rs`:** Tambah tombol akses cepat **"File Explorer"** dan seksi **Custom Taskbar (AppBar)** di halaman *Pengaturan* (toggle Custom Taskbar, sembunyikan taskbar Windows, tampilkan CPU/RAM, tombol Buka File Explorer & Pulihkan Taskbar Windows).
- **`desktop-rust/src/island_win.rs`:** Jalankan/hentikan thread `taskbar_win` dengan rapi (selalu restore taskbar Windows sebelum keluar), tambah menu tray **"Buka File Explorer"** & **"Pulihkan Taskbar Windows"**, serta perluas `--render-preview` untuk menghasilkan `taskbar_dark.png`, `taskbar_light.png`, `explorer_dark.png`, dan `explorer_light.png`.
- **Game Mode Auto-Pause saat Fullscreen:**
  - Ketika `ABN_FULLSCREENAPP` atau `is_fullscreen_or_busy_active()` bernilai `true`:
    1. Island & Custom Taskbar disembunyikan (`SW_HIDE`, **0 FPS redraw**).
    2. Global shortcut dinonaktifkan (`should_suppress_shortcuts()`).
    3. Loopback & FFT Shazam Discord di-pause otomatis selama fullscreen agar CPU benar-benar **~0.0%**.
  - **Keamanan Anti-Cheat:** Zero DLL injection, zero DirectX/Vulkan/DXGI hooks, zero pembacaan memori game — murni Win32 Shell API di luar proses game.

### 3.6 Anggaran Performa Target (1920×1080, GTX 1650)

| Skenario | Target RAM (Private / Working Set) | CPU *Idle* | CPU Aktif / Animasi | GPU / VRAM |
| :--- | :---: | :---: | :---: | :---: |
| **Mode Harian** *(Island + Custom Taskbar, Console & Explorer tertutup)* | **16 – 28 MB** | **0.0% – 0.4%** | **0.5% – 2.0%** *(hover ±200ms)* | **0% / 0 MB** |
| **+ Custom File Explorer Terbuka** *(1120×700, multi-tab)* | **25 – 42 MB** | **0.1% – 0.5%** | **1.5% – 4.0%** *(scroll)* · **5% – 12%** *(search sesaat)* | **0% / 0 MB** |
| **Semua Terbuka** *(Island + Taskbar + Console + Explorer)* | **35 – 55 MB** | **0.2% – 1.0%** | **3% – 8%** | **0% / 0 MB** |
| **Game / Video Fullscreen (Game Mode Aktif)** | **16 – 26 MB** | **~0.0%** | **0.0%** *(auto-hide & Shazam paused)* | **0% / 0 MB** |

---

## 4. Rencana Verifikasi & Acceptance Criteria

### 4.1 Perintah Otomatis (Drive `D:`, Offline)

```powershell
# 1. Pure Rust Desktop (Unit Tests & Release Build)
$vc = 'D:\data vs\product-vs\VC\Tools\MSVC\14.52.37025'
$wk = 'D:\Windows Kits\10'
$env:RUSTUP_HOME = 'D:\laporan antigravity\tools\.rustup'
$env:CARGO_HOME = 'D:\laporan antigravity\tools\.cargo'
$env:PATH = "$vc\bin\Hostx64\x64;$wk\bin\10.0.26100.0\x64;D:\laporan antigravity\tools\.cargo\bin;$env:PATH"
$env:INCLUDE = "$vc\include;$wk\Include\10.0.26100.0\ucrt;$wk\Include\10.0.26100.0\shared;$wk\Include\10.0.26100.0\um;$wk\Include\10.0.26100.0\winrt"
$env:LIB = "$vc\lib\x64;$wk\Lib\10.0.26100.0\ucrt\x64;$wk\Lib\10.0.26100.0\um\x64"
Set-Location 'd:\laporan antigravity\projects\AWAKEN\desktop-rust'
cargo test --lib --offline
cargo build --release --offline

# 2. Headless Visual QA Preview (Taskbar + Explorer + Island + Console)
Start-Process -FilePath '.\target\release\awaken-desktop.exe' -ArgumentList '--render-preview','.\target\preview' -WorkingDirectory 'd:\laporan antigravity\projects\AWAKEN\desktop-rust' -Wait

# 3. Flutter Android Regression & APK Build
$env:ANDROID_HOME = 'D:\laporan antigravity\tools\.android-sdk'
$env:ANDROID_SDK_ROOT = 'D:\laporan antigravity\tools\.android-sdk'
$env:ANDROID_USER_HOME = 'D:\laporan antigravity\tools\.android'
$env:GRADLE_USER_HOME = 'D:\laporan antigravity\tools\.gradle'
$env:PUB_CACHE = 'D:\laporan antigravity\tools\.pub-cache'
Set-Location 'd:\laporan antigravity\projects\AWAKEN'
flutter analyze --no-pub --no-fatal-infos
flutter test --no-pub
flutter build apk --release --no-pub
```

### 4.2 Checklist Uji Manual Live di Windows
- [ ] **AppBar Reserve:** Maksimalkan VS Code / Browser → tepi bawah berhenti tepat di atas Custom Taskbar (`1920 × 1034`).
- [ ] **4-Layer Failsafe:** Matikan toggle Custom Taskbar, klik **Pulihkan Taskbar Windows**, jalankan `--restore-taskbar`, dan tutup aplikasi → taskbar bawaan Windows selalu kembali utuh.
- [ ] **Taskbar Interaktif:** Klik ikon aplikasi (fokus/restore/minimize), klik kanan menu pin/close, klik tengah launch baru, scroll roda mouse di ikon volume.
- [ ] **Game Mode Fullscreen:** Buka game/video fullscreen → Island & Taskbar `SW_HIDE`, shortcut mati, Shazam dijeda; Alt-Tab/keluar → kembali normal.
- [ ] **Custom File Explorer:** Buka via Taskbar & `Ctrl+Alt+E`, pindah `C:\` ↔ `D:\`, klik segmen Breadcrumb, multi-tab (`Ctrl+T`/`W`/`Tab`), pencarian cepat (`Ctrl+F`), folder baru (`Ctrl+Shift+N`), rename (`F2`), hapus ke Recycle Bin (`Del`).
- [ ] **Uji RAM/CPU:** Ukur `Get-Process awaken-desktop` saat idle harian dan saat game fullscreen sesuai anggaran §3.6.

---

## 5. Keputusan Terbuka & Template Prompt Eksekusi

> [!NOTE]
> **Keputusan default taskbar untuk Fase 1 (`v3.3.0`) telah dikunci:**
> `custom_taskbar_enabled` bernilai **`true` (ON langsung)** — otomatis menggantikan taskbar bawaan Windows dilengkapi tombol matikan 1-klik & 4 lapis failsafe pemulihan.

### Template Prompt untuk Eksekusi Bertahap (Hemat Token)

- **Mulai Fase 0 (`v3.2.2` — Perbaikan Audit P0 + Lean Cleanup):**
  > `Baca @d:\laporan antigravity\projects\AWAKEN\docs\PRD-V3.3-AUDIT-TASKBAR-EXPLORER.md Bagian 2. Implementasikan Fase 0 (v3.2.2: selesaikan P0 #1–#11 dan P1 #12–#18 beserta tes regresinya), verifikasi Rust + Flutter lulus, lalu laporkan hasilnya.`

- **Mulai Fase 1 (`v3.3.0` — Custom Taskbar AppBar + Custom File Explorer):**
  > `Baca @d:\laporan antigravity\projects\AWAKEN\docs\PRD-V3.3-AUDIT-TASKBAR-EXPLORER.md Bagian 3–4. Implementasikan Fase 1 (v3.3.0: Custom Taskbar Full-Width AppBar + Standalone Multi-Tab File Explorer + Game Mode auto-pause, default taskbar: [ON/OFF]), verifikasi Rust tests + release build + Visual QA preview PNG + Flutter regression.`
