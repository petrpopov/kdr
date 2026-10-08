#!/bin/sh
# Собирает `Kod Dostupa.app` (игра) и `KDR Options.app` (настройки) для macOS без подписи.
#   tools/make_macos_app.sh [каталог-вывода]   (по умолчанию target/macos-app)
# Нужно: `cargo build --release -p kdr-game -p options_ui` (бинари kdr и kdr-options; другой каталог — KDR_BIN_DIR);
# готовая иконка assets/icons/kdr.icns лежит в репозитории.
# Игра ищет данные через KDR_GAME_DIR / текущий каталог (см. docs): .app кладёт путь из переменной окружения
# KDR_GAME_DIR, заданной при запуске; без неё — как у `cargo run`.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=${1:-"$ROOT/target/macos-app"}
BIN=${KDR_BIN_DIR:-"$ROOT/target/release"}
ICNS="$ROOT/assets/icons/kdr.icns"
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)
VERSION=${VERSION:-0.1.0}

make_app() { # имя-приложения исполняемый-файл идентификатор отображаемое-имя
    app="$OUT/$1.app"
    [ -x "$BIN/$2" ] || { echo "нет $BIN/$2: сначала cargo build --release -p kdr-game -p options_ui" >&2; exit 1; }
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$BIN/$2" "$app/Contents/MacOS/$2"
    cp "$ICNS" "$app/Contents/Resources/kdr.icns"
    cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$4</string>
    <key>CFBundleDisplayName</key><string>$4</string>
    <key>CFBundleIdentifier</key><string>$3</string>
    <key>CFBundleExecutable</key><string>$2</string>
    <key>CFBundleIconFile</key><string>kdr</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
</dict>
</plist>
PLIST
    echo "собрано: $app"
}

make_app "Kod Dostupa" kdr io.github.petrpopov.kdr "Код Доступа: Рай"
make_app "KDR Options" kdr-options io.github.petrpopov.kdr-options "KDR Options"
