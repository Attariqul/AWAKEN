# Panduan Branching Multi-AI & Integrasi Utama (AWAKEN)

Dokumen ini menjelaskan sistem *branching* GitHub untuk mengembangkan **AWAKEN** menggunakan banyak provider AI (**Claude**, **OpenCode**, **DeepSeek**) dengan **Gemini** sebagai pengintegrasi utama (*gatekeeper*).

---

## 1. Arsitektur 3 Lapisan Branch

```mermaid
flowchart LR
    M["main (Stabil · Siap Rilis)"]
    I["integration (Dikelola Gemini)"]
    C["ai/claude/fix-secrets"]
    O["ai/opencode/rust-tests"]
    D["ai/deepseek/alarms-ui"]

    I -->|Buat branch tugas| C
    I -->|Buat branch tugas| O
    I -->|Buat branch tugas| D

    C -->|PR + Review Gemini| I
    O -->|PR + Review Gemini| I
    D -->|PR + Review Gemini| I

    I -->|Milestone Lolos CI & Audit| M
```

| Lapisan | Nama / Pola Branch | Peran & Aturan |
| :--- | :--- | :--- |
| **Produksi** | `main` | Selalu stabil & siap rilis. Terkunci dari *direct push*; hanya menerima merge dari `integration`. |
| **Integrasi Utama** | `integration` | Dikelola oleh **Gemini**. Tempat menggabungkan PR antar-AI, menjaga keselarasan kontrak Pure Rust Desktop ↔ Flutter Android, dan memastikan CI hijau. |
| **Kerja per AI** | `ai/<provider>/<tugas>` | Branch berumur pendek untuk 1 tugas spesifik. Setelah di-merge ke `integration`, hapus branch dan buat branch baru dari `integration` terbaru. |

---

## 2. Pembagian Peran Provider AI

| Provider | Pola Branch | Fokus Tugas yang Paling Cocok |
| :--- | :--- | :--- |
| **Claude** | `ai/claude/<tugas>` | Keamanan & kriptografi (`crypto.rs`, `aes_hmac_crypto.dart`), refactor arsitektur Rust/Dart, dan bug sinkronisasi LAN. |
| **OpenCode** | `ai/opencode/<tugas>` | Perbaikan lintas-berkas, penambahan unit test (`tests.rs`, `test/*.dart`), skrip build/CLI, dan pembersihan kode warisan. |
| **DeepSeek** | `ai/deepseek/<tugas>` | Komponen UI terisolasi (`desktop-rust/src/console_ui.rs`, `desktop-rust/src/island_ui.rs`, `lib/features/`), kalkulator/parser, dan bugfix terfokus. |
| **Gemini (Gatekeeper)** | `integration` / `ai/gemini/<tugas>` | Review PR antar-AI, cek dampak (*blast radius*), penyelarasan kontrak Pure Rust Desktop ↔ Flutter Android/SQLite, serta rilis ke `main`. |

---

## 3. Alur Kerja Git Harian (Copy-Paste)

### A. Memulai Tugas Baru (untuk Claude / OpenCode / DeepSeek)

Selalu mulai dari `integration` terbaru:

```powershell
git checkout integration
git pull origin integration
git checkout -b ai/claude/fix-secrets
```

*(Ganti `claude` dengan `opencode` atau `deepseek`, dan `fix-secrets` sesuai nama tugas.)*

### B. Sinkronisasi Sebelum Push / PR

Jika `integration` sudah bergerak saat AI sedang bekerja, sinkronkan dulu agar tidak terjadi konflik:

```powershell
git fetch origin
git rebase origin/integration
```

Lalu jalankan verifikasi lokal sesuai area yang diubah:

```powershell
# Desktop Pure Rust (Win32 + tiny-skia)
cd desktop-rust
cargo test --lib
cargo build --release

# Flutter Android
cd ..
flutter analyze --no-pub --no-fatal-infos
flutter test --no-pub
```

Push branch ke GitHub dan buka **Pull Request** dengan target base `integration`:

```powershell
git push -u origin ai/claude/fix-secrets
```

### C. Checklist Review Gemini di `integration`

Sebelum menggabungkan PR dari `ai/<provider>/<tugas>` ke `integration`, Gemini memeriksa:
1. **Dampak Perubahan (`/codegraph`):** Cek *callers* & *impact* pada simbol yang diubah, pastikan kontrak `desktop-rust/src/models.rs` ↔ model Dart & skema SQLite tetap sinkron.
2. **Audit Kualitas (`/ponytail-review`):** Pastikan tidak ada bug regresi, kebocoran secret, duplikasi logika, atau perubahan file di luar cakupan tugas.
3. **CI Hijau:** Seluruh job pada `.github/workflows/ci.yml` (`desktop-rust`, `flutter-android`) lulus.
4. **Merge Bersih:** Gunakan **Squash and Merge** ke `integration`, lalu hapus branch `ai/<provider>/<tugas>`.
5. **Rilis Milestone ke `main`:** Setelah sekumpulan fitur/fix di `integration` stabil dan lolos uji menyeluruh, gabungkan `integration` → `main` via PR dan buat tag versi (`vX.Y.Z`).

---

## 4. Pengaturan Branch Protection di GitHub (`main`)

Untuk mengunci `main` agar tidak tersentuh secara tidak sengaja oleh AI atau perintah lokal:
1. Buka repositori `Attariqul/AWAKEN` di GitHub → **Settings** → **Branches** → **Add branch protection rule** (atau **Rulesets**).
2. Isi *Branch name pattern*: `main`.
3. Aktifkan:
   - **Require a pull request before merging**
   - **Require status checks to pass before merging** (pilih `desktop-rust`, `flutter-android` setelah CI berjalan minimal sekali)
   - **Do not allow bypassing the above settings** (opsional) dan matikan **Allow force pushes** / **Allow deletions**.
