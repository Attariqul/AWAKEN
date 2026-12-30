# AWAKEN — Edisi Android (Flutter)

Panduan khusus untuk membangun, menguji, dan memasang **AWAKEN Android** (`lib/` + `android/`).

## Struktur Terkait

```text
AWAKEN/
├── pubspec.yaml                  # Versi SemVer+buildNumber & dependensi Flutter
├── lib/                          # Kode sumber Dart/Flutter (Riverpod, GoRouter, SQLite v4)
│   ├── core/                     # Kripto AES-256-GCM/X25519, SecretStore, DB, Tema Obsidian Carbon
│   ├── data/                     # Model & repository offline-first (incl. Screen Time & AI Token)
│   ├── domain/services/          # Keuangan 4 timeline, streak, alarm, Excel/CSV importer, AI Token
│   ├── features/                 # Dashboard 3 KPI, AI Tokens, Finance Charts, Habits, Alarms, Sync/QR
│   └── sync/                     # Server/klien LAN sync, LWW merger & UDP discovery
├── android/                      # Konfigurasi Gradle, ProGuard R8, MainActivity.kt & AndroidManifest
└── test/                         # Suite pengujian unit, split-brain & widget Flutter (54 test)
```

## Prasyarat

- **Flutter SDK 3.47+** / **Dart 3.13+**
- **Android SDK** (`adb` & Platform Tools)

## Build, Analisis & Pengujian

Jalankan dari **root repositori `AWAKEN/`**:

```bash
flutter pub get
flutter analyze --no-pub --no-fatal-infos
flutter test --no-pub
flutter build apk --release
```

## Release Signing (Jangan Commit Keystore)

`android/app/build.gradle.kts` membaca konfigurasi penandatanganan rilis dari `android/key.properties` atau environment variable (`AWAKEN_STORE_*` / `AWAKEN_KEY_*`).
Dilarang melakukan *commit* terhadap `*.jks`, `*.keystore`, atau `key.properties`.

## Fitur Utama Android (`v3.6.0`)

- **Obsidian Carbon Monochrome + `AwakenMark`:** UI gelap/terang tanpa Smart Notch di Android.
- **Durasi Penggunaan Layar 14 Hari Native:** `UsageStatsManager` (`PACKAGE_USAGE_STATS` opt-in) via `MethodChannel("com.nerium.awaken/screen_time")` tersimpan lokal non-sync di SQLite WAL v4.
- **AI Token & Kuota Tracker (6 Provider):** OpenRouter, DeepSeek, OpenAI Admin, Anthropic Admin, Groq, dan Gemini (API Key di Android Keystore `flutter_secure_storage`, dikecualikan dari LAN Sync).
- **Keuangan 4 Timeline, Habit/Streak, Impor Jadwal `.xlsx`/`.csv`, & QR LAN Sync:** Terenkripsi end-to-end dengan X25519 + AES-256-GCM + HMAC-SHA256.

## Checklist Alarm Andal (HyperOS / MIUI / Android)

Buka **Alarm → Cek Kesehatan Alarm** di aplikasi dan pastikan:
1. Izin **Exact Alarm** (`SCHEDULE_EXACT_ALARM`), **Kamera** (scan QR pairing), dan **Notifikasi** aktif.
2. **Autostart** diaktifkan di *App Info → AWAKEN*.
3. **Battery Saver** diatur ke **No restrictions** dan aplikasi dikunci di *Recents*.
