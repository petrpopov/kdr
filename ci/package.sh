#!/usr/bin/env bash
# Упаковка выпуска: ci/package.sh <имя-архива> <каталог-с-программами> <расширение-программ>
# Кладёт kdr, kdr-options, kdr_update/ и README.md в dist/<имя>/ и пакует в dist/<имя>.zip.
set -euo pipefail
name=$1 bindir=$2 ext=${3:-}
out=dist/$name
rm -rf "$out" && mkdir -p "$out"
cp "$bindir/kdr$ext" "$bindir/kdr-options$ext" "$out/"
cp -R kdr_update "$out/"
cp README.md "$out/"
(cd dist && zip -qr "$name.zip" "$name")
echo "dist/$name.zip"
