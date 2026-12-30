# Changelog

Seluruh perubahan penting pada proyek **AWAKEN** didokumentasikan pada berkas ini.

Format mengacu pada [Keep a Changelog](https://keepachangelog.com/id/1.1.0/) dan penomoran versi mengikuti [Semantic Versioning 2.0.0](https://semver.org/) (`MAJOR.MINOR.PATCH`).

## [Unreleased]

## [3.6.0] - 2026-12-30

### Added
- **AWAKEN Taskbar Pengganti Plasma Panel (`desktop-rust/src/linux_kwin.rs`, `linux_icons.rs`, `taskbar_popups.rs`):** backend native **KWin 6 D-Bus** (`dbus = "0.9"`, tanpa `kdotool`), pelacak jendela aktif real-time (`awaken-active-tracker`), resolusi ikon `.desktop` / `icon-data` RGBA / SNI ARGB32, Virtual Desktop pills (`+`), SNI system tray, **Quick Settings** (Wi-Fi, Bluetooth, Volume, Audio Output, Brightness, Tema, KDE Settings), **Calendar & Agenda** popover, serta endpoint D-Bus **`id.awaken.Desktop` (`/AwakenControl`)** untuk tombol `Meta` tunggal.
- **AWAKEN File Explorer Pengganti Dolphin (`desktop-rust/src/explorer_ops.rs`, `explorer_ui.rs`):** Copy/Cut/Paste/Duplicate, prompt konflik, `wl-copy --type text/uri-list`, Undo stack, menu klik kanan + *Buka dengan…* (`gio mime`), Split View 50/50 (`F3`), Details & Grid thumbnail, Preview/Info panel (`F11`), FreeDesktop Trash (`trash:///` Restore & Empty), perangkat `lsblk`/`udisksctl` Mount/Eject, kompres/ekstrak `.zip`/`.tar.*`/`.7z`, dialog Properties dengan ukuran folder & `chmod` interaktif, live watcher `notify`, resolusi `file://` URI & `--select`, serta registrasi default `xdg-mime` (`inode/directory`).
- **Organisasi Repositori 3 Platform & Version Bumper Lintas OS:** menambahkan `android/README.md`, `linux/README.md`, `windows/{README.md,install-windows.ps1,uninstall-windows.ps1}`, `scripts/bump_version.sh`, serta memperbarui `README.md`, `linux/fedora-kde/README.md`, `AGENTS.md`, `CLAUDE.md`, dan `analysis_options.yaml`.

### Changed
- **Zona Tengah Taskbar & Tipografi Tajam (`desktop-rust/src/gfx.rs`, `taskbar_ui.rs`):** zona tengah taskbar kini hanya menampilkan ikon aplikasi yang sedang berjalan; rendering teks global ditingkatkan dengan LUT gamma sRGB & stem-darkening (`OnceLock`) serta pembulatan piksel bulat + ukuran/bobot teks taskbar lebih tegas.
- **Penyembunyian Panel Bawah Plasma 6 & Popup Wayland:** menggunakan `floating=false`, `hiding='windowsgobelow'`, `height=36` dengan backup/restore geometri asli di `~/.config/awaken-plasma-panel.state`, memperbaiki cabang `LayerShellHandler::configure` yang sebelumnya menutup popup taskbar, serta membatasi `mod taskbar_popups` dengan `#[cfg(any(target_os = "linux", test))]` agar build Windows tetap bersih.
- **Penyelarasan Versi `v3.6.0+24`:** memperbarui seluruh manifest (`pubspec.yaml`, `app_constants.dart`, `Cargo.toml`, `Cargo.lock`, `AppxManifest.xml`, `awaken.manifest`, dan `README.md`).

## [3.5.1] - 2026-12-30

### Fixed
- **Hardening Wayland/KDE & Kontras WCAG AA (PR #4 & #5):** menyempurnakan wiring Wayland/KDE, menegakkan kontras Obsidian Carbon WCAG AA, serta menjaga tes khusus Windows di Linux CI.

## [3.5.0] - 2026-12-30

### Added
- **Full Custom Linux Fedora KDE Plasma 6 Edition (`desktop-rust/src/linux_sys.rs`, `linux_wayland.rs`):** dukungan penuh Wayland native (`smithay-client-toolkit = "0.19"` + `wayland-client = "0.31"` + `zwlr_layer_shell_v1` & `xdg_toplevel`) untuk seluruh 6 permukaan AWAKEN (Dynamic Island `Layer::Top`, Custom Taskbar `Layer::Bottom` dengan exclusive zone, Quick Launcher `Alt+Space` & Start Menu `Meta+Shift+A` `Layer::Overlay` fokus keyboard eksklusif, Console & File Explorer `xdg_toplevel`).
- **Adaptor Sistem Native Linux (`linux_sys.rs`):** PipeWire (`wpctl`), MPRIS2 (`playerctl`), Clipboard (`wl-copy`/`wl-paste`), `/proc/stat`/`/proc/meminfo`/`/proc/self/statm`, `/sys/class/power_supply/*`, FreeDesktop Trash + `.trashinfo`, `/proc/mounts` + `libc::statvfs`, `notify = "7"` file watcher, `.desktop` app scanner, IPC Unix domain socket (`$XDG_RUNTIME_DIR/awaken.sock`), serta integrasi KDE Plasma 6 (`qdbus6` hide/restore panel & Show Desktop, `kdotool` window list/focus/minimize/close).
- **Paket Obsidian Carbon Fedora KDE (`linux/fedora-kde/`):** skema warna `AwakenObsidianCarbon.colors`, aturan KWin `awaken-window-rules.kwinrule`, shortcut global `awaken-kde-shortcuts.kksrc`, unit `systemd --user` dengan `ExecStopPost` `--restore-taskbar`, berkas `.desktop`, installer idempoten `install-fedora-kde.sh`, rollback `uninstall-fedora-kde.sh`, serta dokumentasi `README.md` (seluruh berkas berformat LF via `.gitattributes`).
- **CLI Toggle IPC & CI Linux:** menambahkan flag `--toggle-launcher`, `--toggle-start-menu`, `--toggle-console`, `--toggle-taskbar`, `--toggle-island`, job GitHub Actions `desktop-rust-linux` (`ubuntu-latest`), serta tes regresi `v350_linux_parsers_desktop_entries_proc_trash_and_mpris`.

### Changed
- **Multi-OS `Cargo.toml`:** memindahkan `keyring` `windows-native` ke `[target.'cfg(windows)'.dependencies]` dan membatasi seluruh dependensi Linux strictly di `[target.'cfg(target_os = "linux")'.dependencies]` sehingga build offline Windows tetap **0 crate baru** dan bebas warning.
- **Penyelarasan Versi `v3.5.0+23`:** memperbarui seluruh manifest & PRD via `scripts/bump_version.ps1 -Bump minor`.

## [3.4.0] - 2026-12-30

### Added
- **Global Command Palette / Quick Launcher (`desktop-rust/src/launcher.rs`):** dipicu via **`Alt+Space`** (nonaktif otomatis saat game fullscreen & Office) atau klik pill **`Cari...`** di Taskbar. Mendukung kalkulator ekspresi *recursive-descent* aman (`= 150000*12`, Enter menyalin hasil), perintah cepat (`explorer`, `console`, `sync`, `lock`, `sleep`, `restore-taskbar`, `kill <proses>`), pencarian aplikasi Start Menu, data lokal AWAKEN (dompet, habit, alarm), serta file terindeks.
- **Hybrid Fast File Index & Start Menu Catalog (`desktop-rust/src/file_index.rs`):** indexer in-memory non-Admin (maks `50.000` entri, melewati `.git`/`node_modules`/`target`/cache SDK) dengan *real-time watcher* `ReadDirectoryChangesW`, dipakai bersama oleh Launcher dan File Explorer (`Ctrl+F`), ditambah `scan_start_menu_apps()` untuk katalog `.lnk`/`.url`.
- **Virtual `.zip` Browser di File Explorer (`desktop-rust/src/explorer_{fs,ui,win}.rs`):** membuka berkas `.zip` secara read-only seperti folder virtual (`zip = "9.9.0"` offline dari `Cargo.lock`, tanpa download baru) lengkap dengan breadcrumb (`arsip.zip > folder`), tombol `↑`, tombol **"Ekstrak"**, dan proteksi **Zip-Slip** (`enclosed_name()` + batas `256 MB`).
- **Start Menu / App Drawer Popup (`desktop-rust/src/start_menu.rs`):** popup Obsidian Carbon (`420×520`) di tombol kiri `AwakenMark` Taskbar dengan pencarian multi-kata, 4 pintasan cepat AWAKEN, bar lompat huruf A–Z dinamis sesuai aplikasi terpasang, daftar aplikasi tervirtualisasi, serta footer daya (*Lock/Sleep/Restart/Shutdown* dengan konfirmasi 2-klik).
- **Tes & Preview `v3.4.0`:** menambahkan 4 tes regresi `v340_*` di `tests.rs` dan 4 preview PNG (`launcher_{dark,light}.png`, `start_menu_{dark,light}.png`).

### Changed
- **Fondasi `desktop-rust/`:** mengaktifkan fitur offline `Win32_System_IO` pada `windows-sys = "=0.61.2"` dan `zip = { version = "9", default-features = false, features = ["deflate"] }`; memperbarui hint search pill Taskbar ke `Alt+Space`; menyelaraskan manifest & PRD ke **`v3.4.0+22`**.

## [3.3.0] - 2026-12-29

### Added
- **Pure Rust Custom Taskbar AppBar (`desktop-rust/src/taskbar_{sys,ui,win}.rs`):** menggantikan taskbar bawah Windows secara penuh (`SHAppBarMessage`: `ABM_NEW`/`ABM_QUERYPOS`/`ABM_SETPOS`/`ABM_REMOVE`, tinggi logis `46px`, tema **Obsidian Carbon** gelap/terang, default `custom_taskbar_enabled = true`) dengan 3 zona (Start `AwakenMark`/Explorer/Search pill, ikon aplikasi *pinned* + jendela berjalan + ekstraksi `HICON → Pixmap` + indikator aktif + badge multi-window, System Tray mini CPU/RAM, Volume *scroll-wheel*, Baterai, Notifikasi, Jam/Tanggal `tabular-nums`, dan bilah Show Desktop).
- **4 Lapis Failsafe Taskbar Windows (`Shell_TrayWnd`):** (1) normal exit/toggle OFF otomatis `ABM_REMOVE` + `SW_SHOW`, (2) panic hook `main.rs`, (3) session guard `WM_ENDSESSION`, serta (4) menu klik kanan Tray/Taskbar/Pengaturan **"Pulihkan Taskbar Windows"** dan flag CLI `--restore-taskbar`.
- **Standalone Multi-Tab File Explorer (`desktop-rust/src/explorer_{fs,ui,win}.rs`):** jendela native mandiri (`1120×700`, Per-Monitor DPI v2, `Ctrl+Alt+E` atau CLI `--explorer [PATH]`) dengan multi-tab (`Ctrl+T`/`W`/`Tab`), breadcrumb interaktif + editable path bar (`Ctrl+L`), sidebar Akses Cepat/Favorit/Drive (bar kapasitas), daftar file tervirtualisasi (*case-insensitive natural sort* `file2` < `file10`), pencarian cepat instan + rekursif asinkron yang dapat dibatalkan, modal Folder Baru (`Ctrl+Shift+N`) & Rename (`F2`), hapus ke Recycle Bin (`SHFileOperationW`), Buka di Terminal, dan menu konteks klik kanan Win32.
- **Game Mode Auto-Pause Fullscreen:** ketika `ABN_FULLSCREENAPP` atau `is_fullscreen_or_busy_active()` aktif, Island & Custom Taskbar disembunyikan (`0 FPS`), global shortcut dinonaktifkan, dan capture audio/FFT Shazam Discord dijeda otomatis (`discord_jockie::set_fullscreen_paused`).
- **Pengaturan & Preview Suite:** menambahkan kartu **Custom Taskbar (AppBar)** di tab *Pengaturan* Console, tombol akses cepat **File Explorer** di sidebar, 12 ikon vektor baru di `gfx.rs`, 4 tes baru `v330_*` di `tests.rs`, serta 4 preview PNG (`taskbar_dark.png`, `taskbar_light.png`, `explorer_dark.png`, `explorer_light.png`).

### Changed
- **Fondasi `desktop-rust/`:** mengaktifkan 2 fitur offline `windows-sys = "=0.61.2"` (`Win32_Graphics_Dwm` & `Win32_Storage_FileSystem`) dengan **0 crate Cargo baru**; memperluas `EventBus` (`taskbar` & `explorer` `SubSlot`), `IslandSettings` (non-sync `app_meta`), dan hotkey `Ctrl+Alt+E`/`Ctrl+Alt+T` di `win32_notch.rs`.
- **Penyelarasan Versi `v3.3.0+21`:** memutakhirkan seluruh manifest (`pubspec.yaml`, `app_constants.dart`, `Cargo.toml`, `Cargo.lock`, `AppxManifest.xml`, `awaken.manifest`, `README.md`, `docs/PRD-V3.3-AUDIT-TASKBAR-EXPLORER.md`, dan `docs/PRD-NEXT-UPDATE.md`).

## [3.2.2] - 2026-12-29

### Fixed
- **Stabilitas Boot & Privasi Audio (`P0 #1–#2`):** mengganti `Instant::now() - Duration::from_secs(60)` pada `discord_jockie.rs` dengan `ProbeCooldown` (`Option<Instant>`) agar aman saat Windows boot `< 60` dtk; mengubah default `discord_jockie_lyrics` ke `false` (opt-in) dan menghapus fallback *device-loopback* seluruh sistem.
- **Keamanan Secret & Anti-Leak Gemini (`P0 #3`):** menambahkan mutex `SECRETS_FILE_LOCK` + tulis atomik temp+rename pada `crypto.rs` (fallback file hanya dipakai jika `keyring` gagal, membersihkan stale fallback saat vault sukses); mengirim API key Gemini melalui header `x-goog-api-key` + `e.without_url()` di Rust dan sanitasi error di Dart.
- **Anti-Cascade Delete Akun AI Android (`P0 #4`):** mengganti `ConflictAlgorithm.replace` di `AiTokenRepository` dengan `update`/`insert` agar riwayat `ai_usage_snapshots` tidak ikut terhapus oleh `ON DELETE CASCADE`.
- **Paritas Backup Lintas Platform (`P0 #5`):** menyamakan ekspor backup Rust & Android ke satu format `awaken-encrypted-backup-v1` (100.000 iterasi PBKDF2 + `EncryptedEnvelope` HMAC-SHA256) sambil tetap mendukung impor format flat lama `awaken_encrypted_backup_v1`, diverifikasi dengan *shared golden vector* byte-per-byte.
- **LAN Sync Watermark & Resolusi `habit_logs` (`P0 #6`):** menambahkan overlap buffer `35` dtk (`apply_watermark_overlap` / `subtractWatermarkOverlap`) dan pre-delta host watermark agar *clock skew* `<= 30` dtk tidak membuang data; menyamakan penanganan konflik & tombstone `UPDATE` `habit_logs` di Rust & Dart.
- **Alarm Desktop & Android (`P0 #7`):** menghubungkan `RemoteAlarmDismissed` ke `dismiss_alarm_by_id(id, true)` di Rust; menyimpan `repeatConfig['date']` otomatis untuk alarm `once` baru dan mencegah re-trigger alarm `once` lama setelah `lastDismissedAt`; membatalkan jadwal alarm per ID (tidak menghapus snooze) serta menjadwalkan ulang setelah merge host.
- **Durasi Layar Android WIB (`P0 #8`):** memindahkan kueri ke `UsageStatsManager.queryEvents(...)` pada `ExecutorService` latar dengan partisi tepat tengah malam lokal; melewati pencatatan sesi lokal ketika `Usage Access` aktif dan menimpa snapshot harian langsung agar bebas *double-count*.
- **Hardening Server LAN & Signing APK (`P0 #9`):** membatasi ukuran body HTTP (`16 KB` `/pair`, `10 MB` `/sync`) + serialisasi `_pairLock` + timeout + batas WS `64 KB` di Dart & Axum `DefaultBodyLimit`/timeout di Rust; memverifikasi token WS sebelum mencatat nonce dan memutus koneksi WS saat unpair; membaca release keystore Android dari `android/key.properties` / env var `AWAKEN_STORE_*` / `AWAKEN_KEY_*`.
- **Win32 Safety, GDI OOB & Modal Click-Through (`P0 #10`):** membungkus state jendela Win32 dengan `RefCell` dan menunda dialog/menu/`DestroyWindow` sampai borrow dilepas; memvalidasi panjang bitmap GDI sebelum render; membersihkan `hits` di awal `draw_form_overlay` agar klik backdrop modal tidak menembus sidebar/tombol.
- **Impor Excel/CSV & Biaya Anthropic `100×` (`P0 #11`):** memperbaiki `.has_headers(false)`, strip BOM, konversi float Excel & `Data::DateTime` ke `HH:MM`, serta pemindai token `\b([01]?\d|2[0-3])[:.]([0-5]\d)\b` di Rust; memperbaiki pengecekan OLE2 `.xls`, angka serial `00:01–00:14`, batas `maxCol <= 256`, dan parser CSV multiline RFC 4180 di Dart; membagi biaya Anthropic `cost_report` dengan `100.0` (sen USD) serta menambahkan paginasi `next_page` (`limit=31`).

### Changed
- **Efisiensi WinRT, Loop Render & Resource (`P1 #13`, `P1 #16–#17`, `P2 #19–#20`):** caching `access_info()` WinRT + RAII `RoGuard`; event `AppEvent::ScreenTimeUpdated` khusus Console; cache `cached_monitor` & worker thread persisten `awaken-dl-audio`; identitas COM SMTC & reset `cached_thumb_sig` saat cover `> 512 KB`; pruning `sync_logs` (`<= 300`), `screen_time_daily` (`90` hari), dan key alarm harian; shared `OnceLock<reqwest::Client>`, validasi `https://`, dan streaming cap (`512 KB` gambar / `1 MB` JSON); `PRAGMA busy_timeout = 5000`, CTE `ROW_NUMBER()` / subquery tunggal `get_ai_accounts`, `Ctrl+K` FocusSearch & cap `Ctrl+V` 512B, `read_unaligned` di `ping_host`, `GlobalSize` di `clipboard_get_text`, dan `MonitorFromWindow` di `suppress_osd_hwnd`.
- **Paritas Aturan Streak, Keuangan & Jam Hening (`P1 #14`):** menyamakan rolling 7-day freeze window, `anchor_date`, dan `(updated_at, updated_by_device)` tie-break di `streak.rs`; menyaring transaksi dompet yang sudah di-*soft-delete*, menetralkan formula Excel CSV (`'=`/`'+`/`'-`/`'@`), `budget.start_day.clamp(1, 31)`, dan `saturating_add`/`saturating_sub`; memperbaiki evaluasi hari pada *overnight quiet hours* di Rust & Dart.
- **Suite Tes Regresi (`P1 #15`):** menambahkan pengujian regresi untuk seluruh temuan P0 `#1`–`#11`, P1, dan P2 (36/36 Rust tests & 53/53 Flutter tests).

### Removed
- **Kode Mati Flutter-Windows & 5 Paket Dart (`P1 #12`):** menghapus 6 berkas sisa Dynamic Island Flutter-Windows (`lib/core/desktop/desktop_island_channel.dart`, `lib/features/island/*`, `test/{desktop_island_controller,dynamic_island_widget}_test.dart`) beserta wiring mati & komponen `AndroidManifest.xml`; menghapus `cupertino_icons`, `intl`, `android_alarm_manager_plus`, `sqlite3`, dan `sqlite3_flutter_libs` dari `pubspec.yaml` (memangkas `libsqlite3.so` dari APK), serta memindahkan `sqflite_common_ffi` ke `dev_dependencies`.
- **Deduplikasi Rust, Dead Code & Fitur Cargo (`P1 #18`):** menyatukan `DibSurface`, `ComGuard`, `process_basename_from_pid` ke `win_sys.rs` dan `point_in` ke `gfx.rs`; menghapus `#![allow(dead_code)]`, varian/field/fungsi tak terpakai hingga **0 warning `dead_code`** pada `rustc`, serta memangkas fitur `tokio` dan 3 fitur `windows` yang tak dipakai pada `desktop-rust/Cargo.toml`.

## [3.2.1] - 2026-12-29

### Changed
- **Pembersihan Struktur 100% Pure Rust Desktop (`desktop-rust/`):** meratakan seluruh crate Rust dari `desktop-rust/src-tauri/` langsung ke `desktop-rust/` (`Cargo.toml`, `Cargo.lock`, `build.rs`, `src/`, `assets/`, `icons/`, `sparse/`) sambil memindahkan `target/release/data/` (`awaken.db` & `.secrets.json`) secara utuh.
- **Pembaruan Tooling, CI & Pedoman:** memperbarui jalur `desktop-rust/` di `win_notifications.rs`, `sparse/register_sparse_identity.ps1`, `scripts/bump_version.ps1`, `.github/workflows/ci.yml`, `.gitignore`, `AGENTS.md`, `docs/BRANCHING.md`, dan `README.md`, serta menyelaraskan manifest ke `v3.2.1+19`.

### Removed
- **Sisa Artefak Tauri/Node & Runner Flutter Windows Warisan:** menghapus `desktop-rust/src-tauri/`, `desktop-rust/node_modules/`, `desktop-rust/dist/`, `desktop-rust/src-tauri/gen/`, dan folder C++/CMake `windows/` agar repositori hanya memiliki satu stack desktop (**Pure Rust + Win32 + `tiny-skia` + `fontdue`**) dan satu stack mobile (**Flutter Android**).

## [3.2.0] - 2026-12-28

### Added
- **Paritas Tema & Fitur Android `v3.2.0+18` (Tanpa Smart Notch):** menyelaraskan antarmuka **AWAKEN Android** ke tema gelap **Obsidian Carbon Monochrome** (`#09090B` / `#0E0E11` / `#141417`) dan mode terang *zinc*, menambahkan ikon brand vektor **`AwakenMark`** serta pembaruan ikon peluncur Android (`mipmap-mdpi`..`xxxhdpi`) dan splash screen `#09090B`.
- **Durasi Penggunaan Layar Native Android (`screen_time_daily` SQLite v4):** menambahkan tabel lokal non-sync `screen_time_daily` di SQLite v4, jembatan native `MethodChannel("com.nerium.awaken/screen_time")` ke `UsageStatsManager` (`MainActivity.kt` & `PACKAGE_USAGE_STATS` opt-in), serta pelacakan fallback sesi aktif lokal via `WidgetsBindingObserver`.
- **Dashboard 3 KPI Atas & Grafik Area 14 Hari Interaktif:** menambahkan 3 kartu KPI sejajar di bagian atas Dashboard (**Saldo Total**, **Konsistensi Habit**, **Sisa Kuota AI / Agenda**) serta kartu centerpiece **Durasi Penggunaan Layar** dengan grafik area gradien monokrom 14 hari yang mendukung tap/drag scrubbing, garis crosshair halus, tooltip tanggal + durasi, dan pill aplikasi teratas.
- **Pengujian Otomatis (`test/screen_time_test.dart`):** menambahkan unit & widget test untuk `formatDurationId`, agregasi 14 hari `ScreenTimeRepository` (termasuk pengecualian dari `syncTables`), rendering `AwakenMark`, serta interaksi `ScreenTimeChartCard` di tema Gelap/Terang (`390×844` & `1280×800`).

### Changed
- **Transisi & Kontrol Monokrom Android:** menambahkan gaya `SwitchThemeData` pill monokrom, `CupertinoPageTransitionsBuilder` pada Android/iOS, `AwakenHeroCard` bernuansa Obsidian Carbon, serta default `themeModeProvider` ke `ThemeMode.dark`.
- **Penyelarasan Versi `v3.2.0+18`:** memutakhirkan seluruh manifest (`pubspec.yaml`, `app_constants.dart`, `Cargo.toml`, `Cargo.lock`, `AppxManifest.xml`, `awaken.manifest`, `README.md`, dan `docs/PRD-NEXT-UPDATE.md`) ke `3.2.0`.

## [3.1.5] - 2026-12-28

### Added
- **Deteksi Lagu Bot Discord Jockie Music & Shazam Fingerprinting (`ad6c67a`, `322c310`):** menambahkan deteksi trek otomatis dari Discord melalui toast interceptor, pemindaian seluruh endpoint WASAPI (`EnumAudioEndpoints`), perekaman terisolasi proses `Discord.exe` via `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`, serta *acoustic fingerprinting* Shazam `0xCAFE2580` murni Rust (2048-pt FFT + IEEE CRC-32 di `src/shazam.rs` & `src/discord_jockie.rs`).
- **Sinkronisasi Lirik, Cover Art & Alat Diagnostik:** menambahkan tampilan cover art, tombol *re-detect* 1-klik pada panel musik Dynamic Island, serta flag CLI `--probe-discord-song` untuk pengujian deteksi langsung dari terminal.

### Changed
- **Penyelarasan Versi Rilis `v3.1.5+17`:** memperbarui seluruh manifest aplikasi (`pubspec.yaml`, `lib/core/constants/app_constants.dart`, `desktop-rust/src-tauri/Cargo.toml`, `Cargo.lock`, `sparse/AppxManifest.xml`, `assets/awaken.manifest`, `README.md`, dan `scripts/bump_version.ps1`) agar konsisten dengan arsitektur Pure Rust Desktop.

## [3.1.4] - 2026-12-28

### Added
- **Fisika Pegas Substepped & Animasi Halus (`4a9cb6d`):** menambahkan modul `anim.rs` dengan integrasi semi-implicit Euler ter-substep (`<= 1/240s`), transisi pudar via `Canvas::alpha_mul`, serta animasi *pill-stretch* pada kontrol toggle.

### Changed
- **Zero-Hitch Morphs & Loop VSync Console:** mengoptimalkan ulang penggunaan DIB/Pixmap envelope pada Dynamic Island serta menerapkan pacing `DwmFlush()` VSync, penanganan `WM_ERASEBKGND`, dan *mouse coalescing* di Island maupun Console penuh (0% CPU saat idle).

## [3.1.3] - 2026-12-28

### Changed
- **Tema Monokrom Obsidian Carbon (`877f735`):** menyelaraskan antarmuka Console Desktop ke palet gelap monokrom (`#09090B` / `#0E0E11` / `#141417`) dengan aksen minimal dan kontras tinggi.

### Added
- **Durasi Penggunaan Layar Lokal (`screen_time.rs`):** menambahkan pelacakan waktu layar lokal ke tabel SQLite `screen_time_daily` (non-sync) lengkap dengan grafik area gradien monokrom 14 hari dan 3 kartu KPI atas yang selaras.

## [3.1.2] - 2026-12-28

### Changed
- **Redesign Ikon Brand & UI Vektor Ala Luna Land (`8bbbfef`):** memperkenalkan ikon `AwakenMark` monokrom squircle (512×512 `icon.png` + 7-frame `icon.ico`), *waveform* mint 6-bar, efek karaoke wipe pada lirik, ikon transport *double-triangle*, dan kartu visual pada halaman Pengaturan.

## [3.1.1] - 2026-12-27

### Added
- **Luna Land Phase 2 — Media SMTC, Lirik Sinkron v3 & System HUD (`c18247a`):** menambahkan integrasi Windows SMTC (`win_media.rs`), lirik sinkron dari LRCLIB & NetEase dengan terjemahan ID/EN ber-cache lokal di Drive `D:` (`lyrics.rs`), HUD sistem untuk Volume/Kecerahan/Baterai/Daya (`win_sys.rs`), serta pemilih output audio WASAPI (`win_audio.rs`).

## [3.1.0] - 2026-12-27

### Changed
- **Migrasi Desktop ke Pure Rust Native Dynamic Island (`836b9b5`):** menggantikan runtime Tauri/WebView2/Node dengan mesin native Pure Rust + Win32 + `tiny-skia` + `fontdue` (Phase 1) berjejak RAM jauh lebih ringan.

### Added
- **Mode Pill/Flush Notch, Ultra-Mini & Multi-Monitor:** mendukung mode *Dynamic Pill* dan *Flush Notch*, mode Ultra-Mini, pemilihan monitor, serta pacing DWM VSync.

## [3.0.2] - 2026-12-13

### Added
- **Alur Kerja Branching Multi-AI & CI (`6f67b26`):** menambahkan pedoman `AGENTS.md`, `CLAUDE.md`, `docs/BRANCHING.md`, dan workflow GitHub Actions `.github/workflows/ci.yml`.

### Fixed
- **Perbaikan CI `flutter analyze` (`a524594`):** menambahkan flag `--no-fatal-infos` pada workflow CI agar info depresiasi Flutter 3.50 tidak menggagalkan pipeline.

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
