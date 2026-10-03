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

| переменная | что | умолчание |
|---|---|---|
| `KDR_GAME_DIR` | установка «Код Доступа: Рай» | `/Volumes/T7/Games/ParadiseCrackedRemaster` |
| `KDR_STOCK_DIR` | сток 1.64 | `/Volumes/T7/Games/PowerOfLawMissions` |
| `KDR_MAPS`, `KDR_MODELS`, `KDR_DATA_UNPACKED` | отдельные каталоги | от `KDR_GAME_DIR` |

Нет данных — тест слоя `scene`/`corpus`/`gpu` ПАДАЕТ с сообщением «нет данных игры …»
(`common::paths::game_dir`). Молчаливых пропусков нет. Быстрый слой можно проверить без игры:
`KDR_GAME_DIR=/nonexistent cargo test -p kdgame` — должен быть зелёным.

## Как писать новый тест

* Нужны данные игры: зови `common::game_dir()` (в lib — `crate::test_support::paths::game_dir()`),
  кладись в `tests/scene/` (или `corpus/`, `gpu/`); в lib/unit добавь `cfg_attr`-метку выше.
* Не нужны данные: никакого `game_dir()` — слой `unit`. Фикстуры с оверлеем кладут файлы прямо в
  корень временного каталога (`<tmp>/Scripts/..`): `Data_unpacked` индекс `Assets` не обходит.
* Новый файл в слое — добавь `mod имя;` в `tests/<слой>/main.rs`.
* Адреса дизассемблера (`sub_XXXXXX`) пиши в doc-комментарии, а не в имени функции:
  `tools/portmap_gen.py` и `tools/port_coverage.py` читают комментарии.

## Известные красные (были на HEAD до реструктуризации)

* `scene::logic_movepoints::every_placed_bodys_*` (2) — 710 тел вместо 711 (дрейф данных).
* `scene::logic_observer_bus_wiring::a_death_sends_six_then_three_then_five_…` — приёмников 4, а не 3.
* `corpus::shader_corpus::*` (5) — в каталоге 87 `.shader`, а золото говорит 45.
* `corpus::interface_corpus::screen_file_resolves_both_interface_overlays_…` — путь идёт через `.kdr_vfs_cache`.
* `gpu::level_person_camera::the_body_whose_eyes_we_borrow_…`, `gpu::level_shadows::a_real_characters_shadow_extents_…`,
  `gpu::level_rebuild_transforms::a_corpse_survives_the_rebuild_where_it_fell`.
