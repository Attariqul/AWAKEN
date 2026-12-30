# AWAKEN — Multi-AI Agent Guidelines

Aturan kerja wajib untuk seluruh agen AI (**Claude**, **OpenCode**, **DeepSeek**, **Gemini**, dan agen lainnya) yang bekerja di repositori `AWAKEN`.

## 1. Aturan Penyimpanan Lintas OS

- **Windows:** Seluruh data proyek, indeks lokal (`.codegraph/`), cache build, maupun file uji tambahan **wajib** berada di Drive `D:` (`d:\laporan antigravity`), **tidak** di drive sistem `C:`.
- **Linux (Fedora KDE Plasma 6):** Gunakan `~/workspace/projects/AWAKEN` (atau `~/antigravity`).
- **Dilarang keras** melakukan *commit* terhadap rahasia, API Key, *keystore* rilis (`*.jks`, `*.keystore`, `key.properties`), sertifikat (`*.cer`, `*.pfx`), database lokal (`*.db`, `*.sqlite`), maupun cadangan secret lokal (`secrets_fallback.json`, `.secrets.json`).

## 2. Arsitektur 3 Platform & Branching Multi-AI

Repositori berisi 2 aplikasi utama (**Android** & **Desktop Pure Rust**) dengan 2 varian desktop (**Linux** & **Windows**):
- `lib/` + `android/` — Android (Flutter)
- `desktop-rust/` + `linux/` — Desktop Linux (Wayland · KDE Plasma 6)
- `desktop-rust/` + `windows/` — Desktop Windows (Win32 + DWM + Sparse MSIX)

Alur branching 3 lapis dengan **Gemini sebagai pengintegrasi utama (*gatekeeper*)**:

```text
main (Stabil · Siap Rilis · Protected)
 └── integration (Dikelola Gemini · Merge & Verifikasi Kontrak)
      ├── ai/claude/<nama-tugas>
      ├── ai/opencode/<nama-tugas>
      ├── ai/deepseek/<nama-tugas>
      └── ai/gemini/<nama-tugas>
```

- **Selalu buat branch dari `integration` terbaru:** Gunakan format `ai/<provider>/<nama-tugas>` berumur pendek (satu tugas = satu branch).
- **Target Pull Request (PR):** Semua branch `ai/<provider>/<nama-tugas>` wajib diarahkan ke `integration` (bukan langsung ke `main`).
- **Larangan keras:**
  - Dilarang `git push` langsung ke `main`.
  - Dilarang `git push --force` ke `main` maupun `integration`.

## 3. Kepemilikan File Inti & Kontrak Bersama

- **Skema SQLite & Merger:** `desktop-rust/src/db.rs`, `lib/core/database/app_database.dart`, `lib/sync/lww_merger.dart`
- **Protokol LAN Sync & Kripto:** `desktop-rust/src/sync.rs`, `desktop-rust/src/crypto.rs`, `lib/sync/lan_sync_server.dart`, `lib/sync/lan_sync_client.dart`, `lib/core/crypto/aes_hmac_crypto.dart`
- **Kontrak Model Data:** `desktop-rust/src/models.rs`, `desktop-rust/src/events.rs`, `lib/data/models/`

## 4. Verifikasi Wajib Sebelum Membuat PR

- **Rust Desktop (Windows & Linux)** (di `desktop-rust/`):
  ```bash
  cargo test --lib
  cargo build --release
  ```
- **Flutter Android / Mobile** (di root `AWAKEN/`):
  ```bash
  flutter analyze --no-pub --no-fatal-infos
  flutter test --no-pub
  ```
- **Bump Versi Lintas Platform:** gunakan `scripts/bump_version.ps1` (Windows) atau `scripts/bump_version.sh` (Linux/macOS).

Lihat panduan alur kerja lengkap di [docs/BRANCHING.md](docs/BRANCHING.md).
