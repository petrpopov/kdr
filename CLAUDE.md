# KDR — порт «Код Доступа: Рай / Paradise Cracked»

Кроссплатформенный порт (Mac/Linux/Windows) стокового движка 1.64: функциональная переимплементация, диффим ПОВЕДЕНИЕ, не байты. Исходников нет, только бинарники.

- Отвечать по-русски, кратко, без жаргона («не „гейт“, а „проверки“»).
- Перед работой читать `docs/00-canonical-module-flow.md`: единственный актуальный док (playbook модуля, четыре запрета, пометки `[ДИЗ]`/`[ПСК]`/`[ДАН]`/`[ВЫВ]` (в коде — `{ДИЗ}` и т.д.), проверки перед сдачей). Остальное в `docs/archive/` (часть) и `docs/archive.tar.xz` (полный архив: `tar -xJf docs/archive.tar.xz -C docs`).
- Очередь и задачи: `notebook-todo.md` в корне репозитория.

## Инварианты и ловушки
- КДР = чистый data-мод стока 1.64: все 13 DLL идентичны оригиналу «Власть Закона: Полицейские истории», единственная правка кода — 64 байта пароля паков в kdgame.exe. Баги родные для 1.64 или от ДАННЫХ, в коде движка их не искать.
- Оригинал крашится под wine без причин: «не запустилось» ≠ регрессия порта (смотреть `report.html`, `*.log`, `spawnerr.log`).
- Псевдокод Hex-Rays — гипотеза, пока не подтверждён дизассемблером или данными.
- Модуль не готов, пока не подключён к рантайму: `python3 tools/check_wiring.py` (exit 0).
- Тесты kdgame только в dev-профиле (не release), не задавать `CARGO_TARGET_DIR`. Слои: `cargo test -p kdgame` — быстрые, без данных игры; `--features scene` — реальные уровни; `--features corpus --test corpus` — все карты; `--features gpu --test gpu`; всё — `--all-features`. Подробно: `crates/kdgame/tests/README.md`.
- Пошаговая отладка в lldb: `--profile debugging` (без оптимизаций, полная отладочная информация).

## Тулчейн
- IDA Pro 9.4 headless (idalib): venv `.venv-ida`, шаблон `tools/ida_headless_test.py`, декомпиляция `tools/ida_dump.py`. Только по копии в /tmp; не запускать два idalib-процесса на один бинарник. Recon kdgame через граф/корпус (`docs/archive/RECON-CHEATSHEET.md`), не grep. Корпус (`$KDR_RECON_DIR`) — отдельный приватный репозиторий `github.com/petrpopov/kdr-recon` (база IDA там сжатая, `kdgame.exe.i64.zst`); в этот репозиторий не коммитить.
- Windows-кросс: mingw-w64 (`i686-w64-mingw32-*`). Оракл модуля: `<модуль>/faithful/oracle/` (DLL под wine direct-call, exe через Frida).
- Запуск: `KDR_GAME_DIR=<папка игры> cargo run -p kdr-game --bin kdrport --release -- -nointro -nofilms -windowed -level h_house`

## Данные
- Пути к играм — только переменные окружения (`KDR_GAME_DIR` явно, иначе `KDR_REMASTER_DIR`; `KDR_REMASTER205_DIR`, `KDR_REMASTER21_DIR`, `KDR_STOCK_DIR`, `KDR_PC18_DIR`, `KDR_RECON_DIR`; описание — `docs/DEVELOPMENT.md`). Значения машины владельца — в `../.cargo/config.toml` секцией `[env]` (вне репозитория; cargo подставляет сам, скрипты читают через `tools/kdr_env.py`). `KDR_GAME_DIR` туда не класть: при `cargo run` он перебил бы выбор игры в окне настроек. Путей машины в репозиторий не писать.
- Сток для сравнения: `$KDR_STOCK_DIR/`.
- Пароли паков: у каждой версии свой, лежат в `kdr-recon/PASSWORDS.md`; порт хранит только ключи шифра (`crates/mll_fs/src/pak_keys.rs`, генерирует `kdr-recon/tools/pak_keys.py`) и подбирает ключ к паку сам. Распаковать вручную: `unzip -P '<pw>' file.pak -d out/`.
- Память: engram (проект `kdr`) + `~/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/memory/`.
