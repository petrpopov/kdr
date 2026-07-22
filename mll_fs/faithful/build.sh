#!/usr/bin/env bash
# Thin wrapper: configure + build the faithful mll_fs module via CMake presets.
#   ./build.sh                 # win-mingw-debug (default)
#   ./build.sh mac-native-tests
set -euo pipefail
cd "$(dirname "$0")"
PRESET="${1:-win-mingw-debug}"
cmake --preset "$PRESET"
cmake --build --preset "$PRESET"
echo "OK -> build/$PRESET"
