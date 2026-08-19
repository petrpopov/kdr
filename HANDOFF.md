# KDR — состояние

Очередь работ — `PLAN.md`. Правила — `docs/REGLAMENT.md`. Отличия порта —
`crates/kdgame/oracle/KNOWN_DIVERGENCES.md`. Дефекты — `docs/bugs/`. История — `docs/history/`.

**Обновлено 2026-08-19, после раунда 7 живого прогона.**

---

## Где порт сейчас

Играбельно: меню, настройки, загрузка уровня, тактический слой, бой, ИИ, инвентарь, торговля,
переход между картами, ролики, титры. Скриптовый движок подключён и **меняет мир, играет сцены и
говорит** (веха S, сессии A–E): 53 файла `Scripts/acts/`, все шестнадцать глаголов мира, реплики
окном с портретом, разговор по клику, торговля после разговора.

## Запуск

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
cargo run -p kdr-game --bin kdr --release -- -nointro -nofilms -windowed -level h_house
```

Флаги: `-nointro` `-nofilms` `-windowed` `-level <имя>` `-phase <N>` `-autoturn` `-path-preview`.

## Проверки перед сдачей (`REGLAMENT` §4)

```bash
cargo test -p kdgame --lib                            # debug, НЕ release
cargo test -p kdgame --test <бинари по радиусу правки>
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
python3 tools/check_wiring.py                         # exit 0
python3 tools/portmap_gen.py                          # wired=false не должен расти
```

⛔ Не задавать `CARGO_TARGET_DIR`. Полный прогон по дереву — только по слову владельца.

## Числа последнего замера (2026-08-19, раунд 7)

```
--lib 2170 passed, 1 ignored          level_rebuild_transforms 1
level_shadows 5 из 6                  level_capture 6   gpu_smoke 28   level_character 8
logic_pol_say 13   logic_trade_screen 10   logic_pol_talk 6
fmt / clippy чисто   check_wiring exit 0   portmap wired=false 102
```

⚠️ `--lib` гонять в debug: `logic::path::tests::path_to_refuses_a_truncated_path_…` падает под
`--release` и на чистом `main`.

## Красные тесты — оба СТАРШЕ вехи S, доказано прогоном на `2b658cf`

* `level_shadows::a_real_characters_shadow_extents_…` — «half_u drifted 0.641354»
  (`docs/bugs/2026-08-19-shadow-extents-test-red-before-session-c.md`, строка 0b);
* `logic_movement` 26 из 31 — тесты помнят тело №0 на `h_house` в клетке 2567, а оно на 1476.

## Что закрыто в раундах 6–7 (ждёт проверки глазами)

| что смотреть | как |
|---|---|
| текст реплики печатается СЛЕВА НАПРАВО | `-level h_house`, первая реплика: первая буква у левого края рамки и не двигается, между словами обычные пробелы |
| кнопка `Ok` вдавливается | зажать мышь на кнопке — картинка меняется, окно ещё висит; отпустить над ней — закроется; отпустить в стороне — нет |
| боец слушается мыши на `china_town` | `Cmd`+`Tab` и любые системные комбинации больше не залипают; строк «поворот курсором» быть не должно |
| тень едет с бойцом по ступеням | `-level h_house`, спецназ бежит в дом: тень остаётся под фигурами |
| фигура не уезжает в точку высадки | `china_town`: поговорить с Джобом, сдать ход, дождаться своего — фигура всё время там же, где кольцо |

## Главная ловушка порта, помнить при любой правке рендера

Состояние тела живёт **дважды**: логически в `PopulationPlacement` (место, поворот, поза, ход) и в
инстансах рендера, построенных из `PreparedLevel::characters` — **слепка загрузки**. Всё, что
сообщается рендеру после загрузки, — разовые пуши, и **пересборка уровня их теряет**. Пересборку
делают скриптовый спавн (`spawn_by_sys_id`) и снятие тела (`undraw_bodies`).

Раунд 7 переустанавливает после пересборки **только трансформы** (`GameScene::all_body_transforms`).
Позы, действие и предмет в руке — **нет**: это открытый дефект L15.

## Незакоммиченное в рабочем дереве

`Cargo.toml` несёт правку владельца `[profile.dev] debug = "line-tables-only"` от 2026-08-12.
Не потерять.
