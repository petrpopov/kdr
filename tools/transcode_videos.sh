#!/usr/bin/env bash
# Offline dev tool — convert the game's Bink videos to H.264 Annex-B (.h264) + Vorbis (.ogg).
# ffmpeg is used HERE ONLY (never linked into the game). Assets are NOT committed; outputs land
# beside the .bik files in the game dir. Usage: GAME_DIR=/Volumes/T7/.../ParadiseCrackedRemaster \
#   tools/transcode_videos.sh
set -euo pipefail
GAME_DIR="${GAME_DIR:?set GAME_DIR to the game root}"
convert() { # <src.bik> <dst-base>
  # pad to even dims: libx264+yuv420p rejects odd sizes (e.g. binks-kdr/bink1.bik is 95x52).
  # baseline profile (no B-frames): the openh264 decoder drops B-frames, so anything higher
  # loses most of the clip.
  ffmpeg -y -i "$1" -an -vf 'pad=ceil(iw/2)*2:ceil(ih/2)*2' \
    -c:v libx264 -profile:v baseline -pix_fmt yuv420p -f h264 "$2.h264"
  # Звук: `libvorbis` есть не в каждой сборке ffmpeg (в 9.0.1 из homebrew его НЕТ), поэтому
  # пробуем его, а следом встроенный `vorbis` — он помечен экспериментальным и требует `-strict -2`.
  # ⚠️ Молчаливый `|| true` тут уже подвёл: на homebrew-сборке он проглатывал
  # `Unknown encoder 'libvorbis'`, и `.ogg` не появлялись без единого слова. Теперь провал ЗАМЕТЕН.
  # ⛔ И честная оговорка: сам порт `.ogg` НЕ ЧИТАЕТ — ролики в нём немые. Файлы пишутся впрок.
  ffmpeg -y -v error -i "$1" -vn -c:a libvorbis "$2.ogg" 2>/dev/null \
    || ffmpeg -y -v error -i "$1" -vn -c:a vorbis -strict -2 "$2.ogg" 2>/dev/null \
    || echo "  ! звук не перегнан: $1 (нет аудиодорожки или нет кодировщика vorbis)" >&2
  # sidecar fps (raw Annex-B has no container timing; clips range 10..30 fps): "30/1" → "30"
  ffprobe -v error -select_streams v:0 -show_entries stream=r_frame_rate \
    -of default=nw=1:nk=1 "$1" | cut -d/ -f1 > "$2.fps"
}
# ⛔ Здесь стоял список из трёх имён — `pub_logo mist_logo intro`, то есть только
# заставки загрузки. Из-за него пять сюжетных роликов (`episode1..4`, `add_final`)
# ШИПНУТЫ, но никогда не перегонялись, и меню «Ролики» показывало строку, которая
# по `ok` не играет ничего. Найдено живым прогоном владельца 2026-08-16.
# Теперь берём ВСЁ, что лежит в `Video/`, — список файлов задаёт каталог, а не скрипт.
for src in "$GAME_DIR"/Video/*.bik; do
  [ -e "$src" ] || continue
  convert "$src" "${src%.bik}"
done
# All menu-decoration loops (bink1..3, logo, rain, sign, heartbeat0, ...).
for src in "$GAME_DIR"/binks-kdr/*.bik; do
  convert "$src" "${src%.bik}"
done
echo "done — .h264/.ogg written beside the .bik files"
