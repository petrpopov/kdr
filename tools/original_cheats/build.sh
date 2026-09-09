#!/bin/zsh
# Сборка kdr_trainer.exe (x86-32) кросс-компилятором mingw с Mac.
# Трейнер — внешний процесс: НЕ правит kdgame.exe, НЕ инжектится.
set -e
cd "$(dirname "$0")"
mkdir -p build
i686-w64-mingw32-gcc -O2 -Wall -Wextra -mwindows -o build/kdr_trainer.exe kdr_trainer.c -lws2_32
ls -l build/kdr_trainer.exe
