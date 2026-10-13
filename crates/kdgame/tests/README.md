# Тесты kdgame

Тесты разложены по слоям. Слой = один тестовый бинарь (`tests/<слой>/main.rs`), каждый бывший
файл — модуль внутри него. Общие помощники — `tests/common/` (пути к данным, золотые таблицы,
GPU-устройство, фильтр «шипнутого корпуса»).

| слой | что внутри | нужна игра | как включить |
|---|---|---|---|
| `lib` (в `src/`) | модульные тесты; тесты на настоящих данных помечены `ignore` | нет | всегда |
| `unit` | чистая логика, оракулы-золото, синтетические фикстуры | нет | всегда |
| `scene` | настоящий уровень (h_house и др.), без перебора всех карт | да | `--features scene` |
| `corpus` | золотые числа по всей поставке: все карты, гриды, шейдеры | да | `--features corpus` |
| `gpu` | внеэкранная отрисовка через wgpu | да + адаптер | `--features gpu` |

Тесты на данных внутри `lib` и `unit` помечены
`#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]`: без флага они
видны в выводе как `ignored`, а не проходят молча.

## Команды

Только debug (профиль dev), `CARGO_TARGET_DIR` не задавать.

```bash
cargo test -p kdgame                              # быстрый слой: lib + unit, без игры (секунды)
cargo test -p kdgame --features scene             # + тесты на настоящем уровне (lib и tests/scene)
cargo test -p kdgame --features corpus --test corpus   # перебор всей поставки
cargo test -p kdgame --features gpu --test gpu         # GPU
cargo test -p kdgame --all-features               # всё сразу (не для ежедневной работы)

# точечно
cargo test -p kdgame --features scene --test scene logic_hold::
cargo test -p kdgame --lib level::scene::tests::turns
cargo test -p kdgame --lib -- --ignored           # тяжёлые ignore (china_town/freezone/prison)
```

## Данные игры

Пути — ТОЛЬКО из переменных окружения, умолчаний-путей в коде нет. Имена определены в одном месте
— крейт `kdr_test_paths` (`crates/test_paths`), здесь им пользуется `common/paths.rs`.

| переменная | что | нет переменной |
|---|---|---|
| `KDR_GAME_DIR` | установка «Код Доступа: Рай», если задана явно | — |
| `KDR_REMASTER_DIR` | то же, если `KDR_GAME_DIR` не задан (так — в `[env]`) | ни той, ни другой — слои `scene`/`corpus`/`gpu` падают |
| `KDR_REMASTER205_DIR` | ремастер 2.05 | тест пропускается |
| `KDR_REMASTER21_DIR` | ремастер 2.1 | тест пропускается |
| `KDR_STOCK_DIR` | сток 1.64 «Власть Закона» | тест пропускается |
| `KDR_PC18_DIR` | КДР 1.8.0 до ремастера | тест пропускается |
| `KDR_MAPS`, `KDR_MODELS`, `KDR_DATA_UNPACKED` | отдельные каталоги | от основной установки |

Чтобы не экспортировать их в каждой оболочке, значения кладутся в `.cargo/config.toml` секцией
`[env]` в каталоге ВЫШЕ репозитория (у владельца — родительский каталог репозитория); cargo
подставляет их во все `cargo test`/`cargo run`. Сам `KDR_GAME_DIR` туда НЕ кладётся: игра и окно
настроек при `cargo run` взяли бы его первым и перебили бы выбор игры в окне. Подробно и пример файла — `docs/DEVELOPMENT.md`
(«Где лежат данные игр»).

Нет данных — тест слоя `scene`/`corpus`/`gpu` ПАДАЕТ с сообщением «не заданы ни KDR_GAME_DIR, ни
KDR_REMASTER_DIR» или «нет данных игры …» (`common::paths::game_dir`). Молчаливых пропусков нет. Быстрый
слой можно проверить без игры: `KDR_GAME_DIR=/nonexistent cargo test -p kdgame` — должен быть
зелёным.

## Как писать новый тест

* Нужны данные игры: зови `common::game_dir()` (в lib — `crate::test_support::paths::game_dir()`),
  кладись в `tests/scene/` (или `corpus/`, `gpu/`); в lib/unit добавь `cfg_attr`-метку выше.
* Не нужны данные: никакого `game_dir()` — слой `unit`. Фикстуры с оверлеем кладут файлы прямо в
  корень временного каталога (`<tmp>/Scripts/..`): `Data_unpacked` индекс `Assets` не обходит.
* Новый файл в слое — добавь `mod имя;` в `tests/<слой>/main.rs`.
* Адреса дизассемблера (`sub_XXXXXX`) пиши в doc-комментарии, а не в имени функции:
  `tools/portmap_gen.py` и `tools/port_coverage.py` читают комментарии.

## Полигон (`arena`)

Дуэли «стрелок → цель» по всей атакующей технике и роботам из `tech.txt`: состояния «враг» (дверь ИИ) и «взломан» (клик игрока после настоящего взлома), цели — человек без брони, в броне, техника; четыре дистанции. Не входит ни в быстрый слой, ни в `scene`: тесты слоя помечены `ignore`.

```sh
python3 tools/arena.py                  # вся матрица (~4 мин)
python3 tools/arena.py --filter spider  # часть стрелков
```

Отчёт — `target/arena/report.html` (+ `report.md`, `cases.json`). Красное — нарушения здравого смысла (попадания без урона, урон без строки ленты, выстрел без звука/эффекта/клипа, приказ без выстрела); известные открытые расхождения помечены в отчёте с причиной и полигон не роняют.

## Отладочный порт живой игры

Флаг `-debugport N` поднимает текстовый порт на `127.0.0.1:N` (только localhost, без флага сокета
нет; код — `crates/kdgame/src/core/debug_port.rs`, команды — `level/scene/debug/port.rs`):

```sh
KDR_GAME_DIR=<папка игры> cargo run -p kdr-game --bin kdrport --release -- -windowed -debugport 7777
python3 tools/kdr_debug.py ai          # одна команда
python3 tools/kdr_debug.py             # интерактивно, help — список
```

Команды: `state`, `ring`, `ai`, `body N`, `bodies`, `walks`, `campaign`, `pause`, `resume`,
`step [n]`, `dump`. Отвечает только сцена уровня, между кадрами; в меню/ролике клиент через 3 с
получает «нет ответа». Протокол: строка команды → текст, конец ответа — строка `.`.

## Известные красные


Нет: все слои зелёные. Новое падение — разбирать сразу, а не записывать сюда.
