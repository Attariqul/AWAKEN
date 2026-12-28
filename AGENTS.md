# AWAKEN — Multi-AI Agent Guidelines

Aturan kerja wajib untuk seluruh agen AI (**Claude**, **OpenCode**, **DeepSeek**, **Gemini**, dan agen lainnya) yang bekerja di repositori `AWAKEN`.

## 1. Aturan Penyimpanan Drive `D:`

- Seluruh data proyek, indeks lokal (`.codegraph/`), cache build, maupun file uji tambahan **wajib** berada di Drive `D:` (`d:\laporan antigravity`), **tidak** di drive sistem `C:`.
- **Dilarang keras** melakukan *commit* terhadap rahasia, API Key, *keystore* rilis (`*.jks`, `*.keystore`, `key.properties`), sertifikat (`*.cer`, `*.pfx`), maupun cadangan secret lokal (`secrets_fallback.json`, `.secrets.json`).

## 2. Arsitektur Branching Multi-AI

Repositori memakai alur 3 lapis dengan **Gemini sebagai pengintegrasi utama (*gatekeeper*)**:

```text
main (Stabil · Siap Rilis · Protected)
 └── integration (Dikelola Gemini · Merge & Verifikasi Kontrak)
      ├── ai/claude/<nama-tugas>
      ├── ai/opencode/<nama-tugas>
      ├── ai/deepseek/<nama-tugas>
      └── ai/gemini/<nama-tugas>
```

- **Selalu buat branch dari `integration` terbaru:** Gunakan format `ai/<provider>/<nama-tugas>` berumur pendek (satu tugas = satu branch, mis. `ai/claude/fix-secrets`, `ai/opencode/rust-tests`, `ai/deepseek/alarms-ui`).
- **Target Pull Request (PR):** Semua branch `ai/<provider>/<nama-tugas>` wajib diarahkan ke `integration` (bukan langsung ke `main`).
- **Larangan keras:**
  - Dilarang `git push` langsung ke `main`.
  - Dilarang `git push --force` ke `main` maupun `integration`.
  - Jangan menumpuk tugas berbeda pada satu branch yang sama; setelah di-merge ke `integration`, hapus branch lama lalu buat branch baru dari `integration` terbaru.

## 3. Kepemilikan File Inti & Kontrak Bersama

Karena `AWAKEN` memiliki dua aplikasi yang saling terhubung (`desktop-rust/` dan `lib/`), hindari mengedit file inti berikut secara bersamaan oleh lebih dari satu AI pada waktu yang sama:

- **Skema SQLite & Merger:** `desktop-rust/src/db.rs`, `lib/core/database/app_database.dart`, `lib/sync/lww_merger.dart`
- **Protokol LAN Sync & Kripto:** `desktop-rust/src/sync.rs`, `desktop-rust/src/crypto.rs`, `lib/sync/lan_sync_server.dart`, `lib/sync/lan_sync_client.dart`, `lib/core/crypto/aes_hmac_crypto.dart`
- **Kontrak Model Data:** `desktop-rust/src/models.rs`, `desktop-rust/src/events.rs`, `lib/data/models/`

Setiap perubahan pada skema SQLite, payload LAN Sync/Backup, atau kontrak model Rust Desktop ↔ Flutter Android wajib ditinjau dan diselaraskan oleh **Gemini** di branch `integration`.

## 4. Verifikasi Wajib Sebelum Membuat PR ke `integration`

Jalankan perintah sesuai bagian yang diubah sebelum menandai tugas selesai:

- **Rust Desktop (Pure Rust + Win32 + `tiny-skia`)** (di `desktop-rust/`):
  ```powershell
  cargo test --lib
  cargo build --release
  ```
- **Flutter Android / Mobile** (di root `AWAKEN/`):
  ```powershell
  flutter analyze --no-pub --no-fatal-infos
  flutter test --no-pub
  ```

Lihat panduan alur kerja lengkap di [docs/BRANCHING.md](docs/BRANCHING.md).
