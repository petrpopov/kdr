#!/usr/bin/env bash
# Упаковка выпуска KDRPort. Пакеты кладутся в dist/:
#   ci/package.sh windows <метка> <каталог-с-программами>   -> KDRPort-<метка>-windows-x86_64.zip
#   ci/package.sh linux   <метка> <каталог-с-программами>   -> KDRPort-<метка>-linux-x86_64.tar.gz
#   ci/package.sh macos   <метка> <каталог-с-программами>   -> KDRPort-<метка>-macos.dmg
# Метка выпуска — `v1.2.3` или любая строка; в Info.plist версия берётся без первой `v`.
# Программы: kdrport и kdrport-options (на Windows с .exe); для macOS — универсальные (lipo).
# Игровые данные в пакеты не входят.
set -euo pipefail
os=${1:?windows|linux|macos}
tag=${2:?метка выпуска}
bindir=${3:?каталог с программами}
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

mkdir -p dist
stage=dist/stage-$os
rm -rf "$stage" && mkdir -p "$stage"

# Общая папка KDRPort/ для zip и tar.gz.
fill_folder() { # папка расширение-программ
  mkdir -p "$1"
  cp "$bindir/kdrport$2" "$bindir/kdrport-options$2" "$1/"
  # Добавочные файлы по играм (common/kdr/vz/pc18); порт берёт common и каталог своей игры.
  cp -R kdrport_update "$1/"
  cp packaging/README-release.md "$1/README.md"
  cp LICENSE "$1/LICENSE"
  cp NOTICE "$1/NOTICE"
}

case $os in
  windows)
    out=dist/KDRPort-$tag-windows-x86_64.zip
    fill_folder "$stage/KDRPort" .exe
    rm -f "$out"
    (cd "$stage" && zip -qr "$root/$out" KDRPort)
    ;;
  linux)
    out=dist/KDRPort-$tag-linux-x86_64.tar.gz
    fill_folder "$stage/KDRPort" ""
    cp packaging/linux/kdrport.desktop packaging/linux/kdrport-options.desktop \
       packaging/linux/kdrport.png "$stage/KDRPort/"
    # README поставки остаётся README.md, заметки по ярлыкам — отдельным файлом.
    cp packaging/linux/README.md "$stage/KDRPort/README-linux.md"
    tar -C "$stage" -czf "$out" KDRPort
    ;;
  macos)
    out=dist/KDRPort-$tag-macos.dmg
    version=${tag#v}
    tools/make_macos_app.sh "$version" "$bindir" "$stage/dmg"
    ln -s /Applications "$stage/dmg/Applications"
    cp packaging/README-release.md "$stage/dmg/README.md"
    cp LICENSE "$stage/dmg/LICENSE"
    cp NOTICE "$stage/dmg/NOTICE"
    rm -f "$out"
    hdiutil create -quiet -volname "KDRPort" -srcfolder "$stage/dmg" -ov -format UDZO "$out"
    ;;
  *)
    echo "неизвестная платформа: $os (windows|linux|macos)" >&2
    exit 2
    ;;
esac

rm -rf "$stage"
echo "$out"
