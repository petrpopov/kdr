#!/usr/bin/env bash
# Thin wrapper: configure + build the faithful Windows Options.exe via CMake presets.
set -euo pipefail
cd "$(dirname "$0")"
PRESET="${1:-win-mingw-debug}"
cmake --preset "$PRESET"
cmake --build --preset "$PRESET"
echo "OK -> build/$PRESET/Options.exe"
