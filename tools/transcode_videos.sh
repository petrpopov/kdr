#!/usr/bin/env bash
# Offline dev tool — convert the game's Bink videos to H.264 Annex-B (.h264) + Vorbis (.ogg).
# ffmpeg is used HERE ONLY (never linked into the game). Assets are NOT committed; outputs land
# beside the .bik files in the game dir. Usage: GAME_DIR=/Volumes/T7/.../ParadiseCrackedRemaster \
#   tools/transcode_videos.sh
set -euo pipefail
GAME_DIR="${GAME_DIR:?set GAME_DIR to the game root}"
convert() { # <src.bik> <dst-base>
  # pad to even dims: libx264+yuv420p rejects odd sizes (e.g. binks-kdr/bink1.bik is 95x52)
  ffmpeg -y -i "$1" -an -vf 'pad=ceil(iw/2)*2:ceil(ih/2)*2' \
    -c:v libx264 -pix_fmt yuv420p -f h264 "$2.h264"
  ffmpeg -y -i "$1" -vn -c:a libvorbis "$2.ogg" || true   # some clips have no audio track
}
for name in pub_logo mist_logo intro; do
  convert "$GAME_DIR/Video/$name.bik" "$GAME_DIR/Video/$name"
done
# All menu-decoration loops (bink1..3, logo, rain, sign, heartbeat0, ...).
for src in "$GAME_DIR"/binks-kdr/*.bik; do
  convert "$src" "${src%.bik}"
done
echo "done — .h264/.ogg written beside the .bik files"
