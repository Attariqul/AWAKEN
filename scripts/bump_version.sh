#!/usr/bin/env bash
set -euo pipefail

# Menyelaraskan versi SemVer (MAJOR.MINOR.PATCH) dan Android versionCode
# pada seluruh manifest AWAKEN (Linux/macOS equivalent of scripts/bump_version.ps1).
#
# Contoh:
#   bash scripts/bump_version.sh --bump patch
#   bash scripts/bump_version.sh --set-version 3.6.0 --build 24

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

BUMP=""
SET_VERSION=""
BUILD_NUMBER=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --bump)
      BUMP="${2:-}"
      shift 2
      ;;
    --set-version)
      SET_VERSION="${2:-}"
      shift 2
      ;;
    --build)
      BUILD_NUMBER="${2:-}"
      shift 2
      ;;
    -h|--help)
      echo "Usage: $0 (--bump major|minor|patch | --set-version X.Y.Z) [--build N]"
      exit 0
      ;;
    *)
      echo "Argumen tidak dikenal: $1" >&2
      exit 1
      ;;
  esac
done

if [ -n "$BUMP" ] && [ -n "$SET_VERSION" ]; then
  echo "ERROR: pilih salah satu --bump atau --set-version." >&2
  exit 1
fi
if [ -z "$BUMP" ] && [ -z "$SET_VERSION" ]; then
  echo "ERROR: wajib berikan --bump atau --set-version." >&2
  exit 1
fi

python3 - "$REPO_ROOT" "$BUMP" "$SET_VERSION" "$BUILD_NUMBER" <<'PY'
import pathlib
import re
import sys

repo = pathlib.Path(sys.argv[1])
bump, set_ver, build_arg = sys.argv[2], sys.argv[3], sys.argv[4]

pubspec = repo / "pubspec.yaml"
text = pubspec.read_text(encoding="utf-8")
m = re.search(r"(?m)^version:\s*(\d+)\.(\d+)\.(\d+)\+(\d+)", text)
if not m:
    raise SystemExit("Gagal membaca version dari pubspec.yaml")

maj, min_, pat, cur_build = map(int, m.groups())
cur_ver = f"{maj}.{min_}.{pat}"

if bump:
    if bump == "major":
        target_ver = f"{maj + 1}.0.0"
    elif bump == "minor":
        target_ver = f"{maj}.{min_ + 1}.0"
    elif bump == "patch":
        target_ver = f"{maj}.{min_}.{pat + 1}"
    else:
        raise SystemExit(f"Bump tidak valid: {bump}")
else:
    if not re.fullmatch(r"\d+\.\d+\.\d+", set_ver):
        raise SystemExit(f"Versi SemVer tidak valid: {set_ver}")
    target_ver = set_ver

target_build = int(build_arg) if build_arg else cur_build + 1
if target_build < 1:
    raise SystemExit("Build number harus >= 1")

def update_file(rel: str, pattern: str, new_val: str, required: bool = True, flags: int = 0) -> None:
    p = repo / rel
    if not p.is_file():
        if required:
            raise SystemExit(f"Manifest wajib tidak ditemukan: {p}")
        return
    src = p.read_text(encoding="utf-8")
    rx = re.compile(pattern, flags)
    match = rx.search(src)
    if not match:
        if required:
            raise SystemExit(f"Pola versi tidak ditemukan di {rel}")
        return
    old_val = match.group(0).strip()
    def repl(mm):
        if mm.lastindex and mm.lastindex >= 2:
            return mm.group(1) + new_val + mm.group(2)
        return new_val
    updated = rx.sub(repl, src, count=1)
    p.write_text(updated, encoding="utf-8", newline="\n")
    print(f"  {rel}: {old_val} -> {new_val}")

print(f"AWAKEN Version Bump: v{cur_ver}+{cur_build} -> v{target_ver}+{target_build}")
update_file("pubspec.yaml", r"(?m)^(version:\s*)\d+\.\d+\.\d+\+\d+()", f"{target_ver}+{target_build}")
update_file("lib/core/constants/app_constants.dart", r"(?m)(static const String appVersion\s*=\s*')[^']+(';)", target_ver)
update_file("desktop-rust/Cargo.toml", r'(?s)(\[package\].*?\r?\nversion\s*=\s*")[^"]+(")', target_ver)
update_file("desktop-rust/sparse/AppxManifest.xml", r'(?s)(<Identity\b[^>]*?\bVersion=")[^"]+(")', f"{target_ver}.0", required=False)
update_file("desktop-rust/assets/awaken.manifest", r'(?s)(<assemblyIdentity\b[^>]*?\bversion=")[^"]+(")', f"{target_ver}.0", required=False)
update_file("README.md", r"(Version-v)\d+\.\d+\.\d+(-)", target_ver, required=False)
print("Langkah lanjutan:")
print("  1. Perbarui catatan rilis pada CHANGELOG.md.")
print("  2. Jalankan 'cargo test --lib' di desktop-rust untuk menyegarkan Cargo.lock.")
PY
