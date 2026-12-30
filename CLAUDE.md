# CLAUDE.md — Panduan Kerja Claude Code di AWAKEN

Sebelum menyunting kode apa pun, baca dan patuhi aturan lengkap di [AGENTS.md](AGENTS.md) serta panduan alur kerja di [docs/BRANCHING.md](docs/BRANCHING.md).

## Ringkasan Aturan Wajib untuk Claude

1. **Branch Tugas Khusus:** Selalu buat branch baru dari `integration` dengan format `ai/claude/<nama-tugas>` (contoh: `ai/claude/fix-secrets-dpapi`).
2. **Dilarang Push ke `main`:** Jangan pernah melakukan commit/push langsung ke `main`, dan jangan melakukan `--force` push ke `main` atau `integration`.
3. **Target Integrasi:** Arahkan semua perubahan kembali ke branch `integration` agar direview dan digabungkan oleh **Gemini** (pengintegrasi utama).
4. **Penyimpanan & Keamanan:** Di Windows simpan di Drive `D:` (bukan `C:`); di Linux gunakan `~/workspace/projects/AWAKEN`. Jangan pernah meng-commit secret, API key, `*.keystore`, `key.properties`, `*.db`, atau `.secrets.json`.
5. **Verifikasi Sebelum Selesai (sesuai area yang diubah):**
   - Desktop Pure Rust (Windows & Linux, di `desktop-rust/`): `cargo test --lib` dan `cargo build --release`
   - Android Flutter (di root repo): `flutter analyze --no-pub --no-fatal-infos` dan `flutter test --no-pub`
