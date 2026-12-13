# CLAUDE.md — Panduan Kerja Claude Code di AWAKEN

Sebelum menyunting kode apa pun, baca dan patuhi aturan lengkap di [AGENTS.md](AGENTS.md) serta panduan alur kerja di [docs/BRANCHING.md](docs/BRANCHING.md).

## Ringkasan Aturan Wajib untuk Claude

1. **Branch Tugas Khusus:** Selalu buat branch baru dari `integration` dengan format `ai/claude/<nama-tugas>` (contoh: `ai/claude/fix-secrets-dpapi`).
2. **Dilarang Push ke `main`:** Jangan pernah melakukan commit/push langsung ke `main`, dan jangan melakukan `--force` push ke `main` atau `integration`.
3. **Target Integrasi:** Arahkan semua perubahan kembali ke branch `integration` agar direview dan digabungkan oleh **Gemini** (pengintegrasi utama).
4. **Simpan di Drive `D:`:** Jangan menyimpan file proyek, cache, atau script di drive `C:`; jangan pernah meng-commit secret, API key, atau file `.secrets.json`.
5. **Verifikasi Sebelum Selesai:** Pastikan perintah berikut lulus sesuai area yang diubah:
   - `cargo test --lib` (di `desktop-rust/src-tauri`)
   - `npm run build` (di `desktop-rust`)
   - `flutter analyze --no-pub` & `flutter test --no-pub` (di root repo)
