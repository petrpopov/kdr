#!/usr/bin/env bash
# Выпуск KDRPort на Mac (Apple Silicon): сборка трёх систем на этой машине и выкладка черновиком в GitHub Releases.
# Сервера сборок больше нет, .woodpecker/ не используется.
#
#   ci/release-local.sh <метка> [--no-upload]
#
# Собирается коммит метки (не рабочее дерево): `git archive` в отдельный каталог KDR_RELEASE_WORK
# (по умолчанию ~/.cache/kdrport-release), неизменённые файлы не трогаются, поэтому повторная сборка быстрая.
#   macOS   — универсальная программа: x86_64 + aarch64 через lipo, MACOSX_DEPLOYMENT_TARGET=11.0 -> dmg;
#   Windows — x86_64-pc-windows-gnu через mingw-w64 (brew install mingw-w64) -> zip;
#   Linux   — x86_64 в docker (--platform linux/amd64) на rust:<версия rustc>-bookworm (glibc 2.36, программам нужна не новее 2.35
#             — проверяется после сборки); крейты из ~/.cargo хозяина, target — в томе kdr-target-linux -> tar.gz.
# Пакеты кладутся в dist/ репозитория. Без --no-upload они выкладываются через ci/upload-release.sh
# (нужен `gh auth login` или GH_TOKEN); перед выкладкой метка должна быть отправлена на GitHub.
#
# Переменные:
#   KDR_RELEASE_REF        что собирать вместо метки (пробная сборка, например master); только с --no-upload
#   KDR_RELEASE_PLATFORMS  какие системы, по умолчанию "macos windows linux"
#   KDR_RELEASE_WORK       рабочий каталог (исходники и кэши сборки)
#   KDR_DEBIAN_MIRROR      зеркало Debian для образа Linux, по умолчанию mirror.yandex.ru
set -euo pipefail

tag=${1:?использование: ci/release-local.sh <метка v*> [--no-upload]}
upload=1
[ "${2:-}" = --no-upload ] && upload=0
case $tag in v*) ;; *) echo "метка должна начинаться с v: $tag" >&2; exit 2 ;; esac

root=$(cd "$(dirname "$0")/.." && pwd)
ref=${KDR_RELEASE_REF:-$tag}
platforms=${KDR_RELEASE_PLATFORMS:-macos windows linux}
work=${KDR_RELEASE_WORK:-$HOME/.cache/kdrport-release}
# Rust в образе Linux — той же версии, что локальный тулчейн.
rust_version=$(rustc --version | cut -d' ' -f2)
image=kdrport-release-linux:$rust_version
cargo_home=${CARGO_HOME:-$HOME/.cargo}
mirror=${KDR_DEBIAN_MIRROR:-mirror.yandex.ru}

sha=$(git -C "$root" rev-parse --verify "$ref^{commit}")
if [ "$upload" = 1 ]; then
  tag_sha=$(git -C "$root" rev-parse --verify "$tag^{commit}")
  [ "$sha" = "$tag_sha" ] || { echo "KDR_RELEASE_REF ($ref) не совпадает с меткой $tag: выкладка только с --no-upload" >&2; exit 2; }
  # Без метки на GitHub `gh release create` поставил бы её сам на конец ветки по умолчанию.
  remote_sha=$(git -C "$root" ls-remote --tags origin "refs/tags/$tag^{}" "refs/tags/$tag" | sort -k2 | tail -1 | cut -f1)
  [ "$remote_sha" = "$sha" ] || { echo "метка $tag на GitHub не указывает на $sha: сначала git push origin $tag" >&2; exit 2; }
  command -v gh >/dev/null || { echo "нет gh (brew install gh)" >&2; exit 2; }
fi

echo "== $tag: коммит $sha ($ref), системы: $platforms"
export KDRPORT_RELEASE_TAG=$tag KDRPORT_COMMIT=$sha CARGO_TERM_COLOR=${CARGO_TERM_COLOR:-always}
# Пути к исходникам крейтов и к созданным при сборке файлам в программах (сообщения паник) — без домашней папки.
remap="--remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$work=/build"

# Исходники коммита. rsync по содержимому сохраняет время у неизменённых файлов, и cargo их не пересобирает.
src=$work/src
mkdir -p "$src"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
git -C "$root" archive --format=tar "$sha" | tar -x -C "$tmp"
rsync -rlc --delete --exclude /dist "$tmp/" "$src/"
rm -rf "$src/dist"
mkdir -p "$root/dist"

elapsed() { echo "   $(( $(date +%s) - $1 )) с"; }

build_macos() {
  local t0; t0=$(date +%s)
  echo "== macOS (universal)"
  rustup target add x86_64-apple-darwin aarch64-apple-darwin >/dev/null
  local target=$work/target-macos
  (cd "$src" && MACOSX_DEPLOYMENT_TARGET=11.0 CARGO_TARGET_DIR=$target RUSTFLAGS=$remap \
    cargo build --release --locked --target x86_64-apple-darwin --target aarch64-apple-darwin -p kdr-game -p options_ui)
  mkdir -p "$target/universal"
  for b in kdrport kdrport-options; do
    lipo -create -output "$target/universal/$b" \
      "$target/x86_64-apple-darwin/release/$b" "$target/aarch64-apple-darwin/release/$b"
  done
  "$src/ci/package.sh" macos "$tag" "$target/universal"
  elapsed "$t0"
}

build_windows() {
  local t0; t0=$(date +%s)
  echo "== Windows x86_64"
  command -v x86_64-w64-mingw32-gcc >/dev/null || { echo "нет mingw-w64 (brew install mingw-w64)" >&2; exit 2; }
  rustup target add x86_64-pc-windows-gnu >/dev/null
  local target=$work/target-windows
  (cd "$src" && CARGO_TARGET_DIR=$target RUSTFLAGS=$remap \
    cargo build --release --locked --target x86_64-pc-windows-gnu -p kdr-game -p options_ui)
  "$src/ci/package.sh" windows "$tag" "$target/x86_64-pc-windows-gnu/release"
  elapsed "$t0"
}

build_linux() {
  local t0; t0=$(date +%s)
  echo "== Linux x86_64 (docker, $image)"
  # Образ: тот же Debian bookworm (glibc 2.36), что у бывшего kdr-ci-linux:1, но только с тем,
  # что нужно для сборки под Linux. Из контейнера на этой машине не открываются deb.debian.org, crates.io и
  # GitHub, поэтому пакеты Debian — с зеркала KDR_DEBIAN_MIRROR, а крейты — из ~/.cargo хозяина (cargo fetch ниже).
  if ! docker image inspect "$image" >/dev/null 2>&1; then
    docker build --platform linux/amd64 -t "$image" --build-arg RUST="$rust_version" --build-arg MIRROR="$mirror" - <<'DOCKERFILE'
ARG RUST
FROM rust:${RUST}-bookworm
ARG MIRROR
RUN sed -i "s|deb.debian.org|$MIRROR|g" /etc/apt/sources.list.d/debian.sources \
 && apt-get update \
 && apt-get install -y --no-install-recommends pkg-config libasound2-dev \
 && rm -rf /var/lib/apt/lists/*
ENV CARGO_INCREMENTAL=0
DOCKERFILE
  fi
  (cd "$src" && cargo fetch --locked)
  mkdir -p "$cargo_home/registry" "$cargo_home/git"
  # Сборка и упаковка внутри образа, как раньше на сервере: tar из Linux, без служебных файлов macOS.
  # target — в томе kdr-target-linux (повторная сборка быстрая).
  docker run --rm -i --platform linux/amd64 \
    -v "$cargo_home/registry":/usr/local/cargo/registry \
    -v "$cargo_home/git":/usr/local/cargo/git \
    -v kdr-target-linux:/target \
    -v "$src":/src \
    -w /src \
    -e CARGO_TARGET_DIR=/target -e CARGO_NET_OFFLINE=true \
    -e KDRPORT_RELEASE_TAG -e KDRPORT_COMMIT -e CARGO_TERM_COLOR -e HOST_IDS="$(id -u):$(id -g)" \
    "$image" bash -s <<'IN'
set -euo pipefail
cargo build --release --locked -p kdr-game -p options_ui
# Самая новая версия glibc, которую требуют программы: должна быть не новее 2.35 (Ubuntu 22.04).
need=$(objdump -T /target/release/kdrport /target/release/kdrport-options | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)
echo "glibc: нужна $need"
[ "$(printf '%s\n' "$need" GLIBC_2.35 | sort -V | tail -1)" = GLIBC_2.35 ] || { echo "программам нужна glibc новее 2.35" >&2; exit 1; }
ci/package.sh linux "$KDRPORT_RELEASE_TAG" /target/release
chown -R "$HOST_IDS" dist
IN
  elapsed "$t0"
}

for p in $platforms; do
  case $p in
    macos) build_macos ;;
    windows) build_windows ;;
    linux) build_linux ;;
    *) echo "неизвестная система: $p (macos|windows|linux)" >&2; exit 2 ;;
  esac
done

files=()
for f in "$src"/dist/KDRPort-"$tag"-*; do
  [ -f "$f" ] || continue
  mv -f "$f" "$root/dist/"
  files+=("$root/dist/$(basename "$f")")
done
[ ${#files[@]} -gt 0 ] || { echo "пакетов нет" >&2; exit 1; }
echo "== пакеты"
(cd "$root/dist" && ls -l "${files[@]##*/}" && shasum -a 256 "${files[@]##*/}")

if [ "$upload" = 1 ]; then
  echo "== выкладка в черновик $tag"
  CI_COMMIT_TAG=$tag "$root/ci/upload-release.sh" "${files[@]}"
else
  echo "== без выкладки (--no-upload)"
fi
