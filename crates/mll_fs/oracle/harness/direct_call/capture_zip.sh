#!/usr/bin/env bash
# Drive the ORIGINAL mll_fs.dll zip_sub_fs (via harness.exe under wine) over a fixed set of paths
# in a real .pak and emit one golden line per path:
#   {"path":..,"exists":..,"size":..,"is_dir":..,"date":..}
# Deterministic (given a fixed wineserver TZ); commit to tests/golden/zip/meta.jsonl. Run build.sh
# first. Stages the pak into the run dir.
#
# NOTE on `date`: the original interprets the entry's DOS date/time as LOCAL time, so the value is
# host-timezone-dependent (= UTC value minus the host's UTC offset). Our port uses a deterministic
# UTC interpretation; the replay test confirms the two differ only by a whole timezone offset. See
# oracle/KNOWN_DIVERGENCES.md. Capture on a fixed-offset (no-DST) host for a clean golden.
set -euo pipefail
RUNDIR="${1:-/tmp/dcall}"
# Папка игры: KDR_GAME_DIR из окружения или из ../.cargo/config.toml (tools/kdr_env.py); нет — ошибка.
GAME="$(python3 "$(dirname "$0")/../../../../../tools/kdr_env.py" KDR_GAME_DIR)" || exit 1
PAK="${KDR_PAK_NAME:-kdr_scripts.pak}"
# Оригинальной DLL нужен сам пароль (порт хранит только ключи шифра): из приватного kdr-recon.
RECON="$(python3 "$(dirname "$0")/../../../../../tools/kdr_env.py" KDR_RECON_DIR)" || exit 1
PW="${KDR_PAK_PASSWORD:-$(sed -n 's/^- ремастер (КДР, 1\.x): `\([^`]*\)`.*/\1/p' "$RECON/PASSWORDS.md")}"
WINE="${WINE:-/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine}"
export WINEDEBUG=-all

cp -f "$GAME/Data/$PAK" "$RUNDIR/" 2>/dev/null || {
  echo "capture_zip: pak not found: $GAME/Data/$PAK" >&2
  exit 1
}

# Files, directories (with/without trailing slash + case variants), nested, and non-existent.
PATHS=(
  # files
  "Scripts/camera.txt"
  "Scripts/credits.txt"
  "Scripts/CAMERA.TXT"       # case-insensitive
  "scripts/camera.txt"       # already lowercase
  "Scripts/acts/ann.act"     # nested file
  "Pictures/Interface/MainMenu/Interface.tga"
  # directories (stored as "Scripts/" etc.)
  "Scripts"
  "Scripts/"                 # trailing slash normalizes away
  "scripts"                  # case
  "Pictures"
  "Pictures/Interface"
  "Pictures/Interface/MainMenu"
  "Scripts/acts"
  # non-existent / partial / not-a-boundary
  "Scr"
  "Script"
  "Scripts/camera"           # file without extension
  "Scripts/nope.txt"
  "nope/missing.txt"
  ""
)

cd "$RUNDIR"
for p in "${PATHS[@]}"; do
  "$WINE" harness.exe zip "$PAK" "$PW" "$p" 2>/dev/null
done | tr -d '\r' # wine emits CRLF in text mode; commit LF goldens
