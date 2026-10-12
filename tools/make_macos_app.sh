#!/bin/sh
# Собирает `KDRPort.app` (игра) и `KDRPort Options.app` (настройки) для macOS.
#   tools/make_macos_app.sh [версия] [каталог-с-программами] [каталог-вывода]
# По умолчанию: версия из Cargo.toml, программы из target/release (нужен `cargo build --release -p kdr-game
# -p options_ui`; бинари kdrport и kdrport-options), вывод в target/macos-app.
#
# В пакете: Contents/MacOS/<программа>, Contents/Resources/<иконка>.icns (собирается здесь из PNG
# assets/icons через sips + iconutil), Contents/Resources/kdrport_update (только у игры; внутри —
# каталоги по играм common/kdr/kdr21/vz/pc18),
# Contents/Info.plist. Пакеты подписываются «пустой» (ad-hoc) подписью, если есть codesign.
# Игру приложение ищет само: запомненный путь, KDR_GAME_DIR, папка рядом с .app (`options::game_dir`).
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
VERSION=${1:-$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}
VERSION=${VERSION:-0.1.0}
BIN=${2:-"$ROOT/target/release"}
OUT=${3:-"$ROOT/target/macos-app"}
ICONS="$ROOT/assets/icons"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# .icns из PNG: размеры набора iconutil получаются масштабированием самого большого PNG.
SET="$WORK/kdrport.iconset"
mkdir -p "$SET"
for size in 16 32 64 128 256 512 1024; do
    sips -z $size $size "$ICONS/kdr-512.png" --out "$WORK/$size.png" >/dev/null
done
cp "$WORK/16.png"   "$SET/icon_16x16.png"
cp "$WORK/32.png"   "$SET/icon_16x16@2x.png"
cp "$WORK/32.png"   "$SET/icon_32x32.png"
cp "$WORK/64.png"   "$SET/icon_32x32@2x.png"
cp "$WORK/128.png"  "$SET/icon_128x128.png"
cp "$WORK/256.png"  "$SET/icon_128x128@2x.png"
cp "$WORK/256.png"  "$SET/icon_256x256.png"
cp "$WORK/512.png"  "$SET/icon_256x256@2x.png"
cp "$WORK/512.png"  "$SET/icon_512x512.png"
cp "$WORK/1024.png" "$SET/icon_512x512@2x.png"
iconutil -c icns "$SET" -o "$WORK/kdrport.icns"

mkdir -p "$OUT"

make_app() { # имя-приложения исполняемый-файл идентификатор отображаемое-имя с-обновлением(1/0)
    app="$OUT/$1.app"
    [ -x "$BIN/$2" ] || { echo "нет $BIN/$2: сначала cargo build --release -p kdr-game -p options_ui" >&2; exit 1; }
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$BIN/$2" "$app/Contents/MacOS/$2"
    cp "$WORK/kdrport.icns" "$app/Contents/Resources/kdrport.icns"
    if [ "$5" = 1 ]; then
        cp -R "$ROOT/kdrport_update" "$app/Contents/Resources/kdrport_update"
    fi
    cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$4</string>
    <key>CFBundleDisplayName</key><string>$4</string>
    <key>CFBundleIdentifier</key><string>$3</string>
    <key>CFBundleExecutable</key><string>$2</string>
    <key>CFBundleIconFile</key><string>kdrport</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
</dict>
</plist>
PLIST
    if command -v codesign >/dev/null 2>&1; then
        codesign --force --sign - "$app" >/dev/null 2>&1 || echo "предупреждение: ad-hoc подпись $app не удалась" >&2
    fi
    echo "собрано: $app"
}

make_app "KDRPort" kdrport xyz.ezheg.kdrport "KDRPort" 1
make_app "KDRPort Options" kdrport-options xyz.ezheg.kdrport.options "KDRPort Options" 0
