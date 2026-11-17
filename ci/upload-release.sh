#!/usr/bin/env bash
# Выкладка файлов в выпуск GitHub по метке CI_COMMIT_TAG; выпуск создаётся черновиком, если его нет.
# Вызывается из ci/release-local.sh. Нужен `gh auth login` или GH_TOKEN.
set -euo pipefail
tag=${CI_COMMIT_TAG:?только для сборки по метке}
repo=${CI_REPO:-petrpopov/kdr}
gh release view "$tag" -R "$repo" >/dev/null 2>&1 \
  || gh release create "$tag" -R "$repo" --draft --title "$tag" --generate-notes
gh release upload "$tag" -R "$repo" --clobber "$@"
