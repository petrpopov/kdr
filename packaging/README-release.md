# KDRPort

Порт игры «Код Доступа: Рай» (Paradise Cracked) для Windows, macOS и Linux.

Игровые данные в поставку НЕ входят: нужна установленная игра (ремастер) с файлом `kdgame.exe` и папкой `Data`.

## Как запустить

1. Запустите `kdrport` (на macOS — `KDRPort.app`).
2. Если игра не найдена, откроется окно «Укажите папку с установленной игрой» — выберите папку, где лежат `kdgame.exe` и `Data`. Выбор запоминается; сменить его можно в `kdrport-options` (вкладка «Запуск», кнопка «Сменить папку игры…»).
3. Настройки — `kdrport-options` (на macOS — `KDRPort Options.app`).

Игра ищется в таком порядке: запомненная папка, переменная окружения `KDR_GAME_DIR`, папка с программой (на macOS ещё папка, где лежит `.app`), текущая папка.

Запомненный путь лежит в файле:

* macOS: `~/Library/Application Support/KDRPort/game_dir.txt`
* Windows: `%APPDATA%\KDRPort\game_dir.txt`
* Linux: `~/.config/kdrport/game_dir.txt`

## Что порт создаёт в папке игры

* `kdrport_config/` — настройки порта;
* `kdrport_logs/` — журналы запусков (при ошибке пришлите эту папку целиком);
* `kdrport_update/` — добавочные файлы (в поставке лежит рядом с программой);
* `.kdrport_cache/` — служебный кэш.

Сейвы лежат в `saves/`, как у оригинала.

## Ссылки

* Страница проекта: https://github.com/petrpopov/kdr (там же описание, что умеет порт).
* Новые версии: https://github.com/petrpopov/kdr/releases
* Справка по настройкам: https://github.com/petrpopov/kdr/blob/master/docs/wiki/README.md

Ролики игры записаны в формате Bink; порт показывает их после разовой перекодировки в H.264 скриптом `tools/transcode_videos.sh` из репозитория (нужен ffmpeg). Без неё на месте ролика будет карточка с именем недостающего файла.
