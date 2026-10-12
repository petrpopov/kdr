#!/bin/sh
# Устанавливает добавочные файлы порта (каталог kdrport_update/ из репозитория) поверх установки игры.
# Использование: tools/install_update.sh <каталог_игры>
# Результат: <каталог_игры>/kdrport_update/ с подкаталогами по играм (common, kdr, kdr21, vz, pc18).
# Порт сам берёт common/ и каталог своей игры (игру определяет по данным): приоритет выше обычных
# файлов каталога игры, паков polmis/Data, ниже модов (docs/data-priority.md).
# При запуске из репозитория (cargo run) ставить не обязательно: порт находит kdrport_update/ в корне репозитория.
set -eu
[ $# -eq 1 ] || { echo "usage: $0 <game_dir>" >&2; exit 2; }
src="$(cd "$(dirname "$0")/.." && pwd)/kdrport_update"
dst="$1/kdrport_update"
[ -d "$1" ] || { echo "no such game dir: $1" >&2; exit 1; }
mkdir -p "$dst"
cp -R "$src/." "$dst/"
echo "installed: $dst"
