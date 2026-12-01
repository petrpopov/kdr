# YOLO «группа отряда» — план реализации

> Архив выполненного плана. Актуальное описание реализации находится в связанной спецификации.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Цель:** выделение отряда группой (Ctrl/Cmd+A, Shift+цифра), групповой приказ идти (каждому своя клетка), групповые R/S/W, групповая отмена хода; Cmd вместо Ctrl на macOS.

**Архитектура:** группа — отдельный список `World::group` рядом с `World::selected`; пока группа есть, `selected == None` (нижняя панель пуста сама). Раздача клеток — чистая функция слоя логики (`logic/motion/group_cells.rs`) поверх `PassField`. Групповой приказ — цикл `order_player_move_ignoring` по членам; идущие по групповому приказу лежат в `MovementState::group_walkers`, через него работают общий стоп по врагу, мгновенный доход, отложенный конец хода и групповая отмена.

**Стек:** Rust, крейт `kdgame` (слои `logic` → `level/scene`), крейт `options` (каталог/раскладка/справка).

**Спека:** [дизайн группового приказа](../../../superpowers/specs/2026-10-17-yolo-squad-group-order-design.md).

---

## Правила проекта (читать до начала)

- [Порядок работы с модулями](../../00-canonical-module-flow.md), раздел «Правила работы». Это функция порта, которой у
  оригинала нет: в комментариях `{ВЫВ решение порта}`; адреса оригинала не выдумывать.
- Тесты kdgame только в dev-профиле, НЕ задавать `CARGO_TARGET_DIR`. Полный прогон дерева —
  только по слову владельца; гонять точечно.
- Сценические тесты: `cargo test -p kdgame --lib --features scene <фильтр>`; без игры они
  `ignore`. Путь к игре даёт `../.cargo/config.toml`.
- Коммит после КАЖДОЙ задачи. Комментарии и сообщения коммитов — по-русски, в стиле соседнего
  кода.
- Игру не запускать (проверку глазами делает владелец).

## Карта файлов

| Файл | Что |
|---|---|
| `crates/kdgame/src/logic/motion/group_cells.rs` | НОВЫЙ: `ranked_cells`, `assign_group_cells` + тесты |
| `crates/kdgame/src/logic/motion/mod.rs`, `crates/kdgame/src/logic/mod.rs` | регистрация модуля |
| `crates/kdgame/src/level/scene/tactical/squad_group.rs` | НОВЫЙ: группа, приказ, стойки, курсор |
| `crates/kdgame/src/level/scene/tactical/mod.rs` | `mod squad_group;` |
| `crates/kdgame/src/level/scene/state/world.rs`, `load/fresh_scene.rs` | поле `group` |
| `crates/kdgame/src/level/scene/state/movement_state.rs`, `load/fresh_scene.rs` | `group_walkers`, `group_halt` |
| `crates/kdgame/src/level/scene/tactical/selection.rs` | `select`/`deselect` снимают группу; кольца |
| `crates/kdgame/src/level/scene/tactical/click.rs` | `order_player_move_ignoring`; ветка группы |
| `crates/kdgame/src/level/scene/tactical/concurrent_orders.rs` | `ignore` в резерве; конец хода; публичный `concurrent_gate_locked` |
| `crates/kdgame/src/level/scene/tactical/movement.rs` | мгновенный доход группы; стоп группы |
| `crates/kdgame/src/level/scene/tactical/undo_move.rs` | групповой снимок |
| `crates/kdgame/src/level/scene/input/events.rs` | `SelectAll`, Cmd на macOS, Shift+цифра, R/S/W группы |
| `crates/kdgame/src/level/scene/input/cursor_hints.rs` | менеджер курсора при группе |
| `crates/kdgame/src/level/scene/ui/hud_state.rs` | портреты группы |
| `crates/kdgame/src/core/config.rs` | ключ `port.yolo.squad_group` |
| `crates/options/src/keymap.rs`, `catalog.rs`, `help_data.rs` | действие `select_all`, опция, справка |
| `crates/kdgame/src/level/scene/tests/squad_group.rs`, `tests/mod.rs` | НОВЫЙ: сценические тесты |

---

### Task 0: Починить «параллельные приказы» (живой путь)

Из очереди: «не работает отправка второго бойца, пока идёт анимация первого, хотя опцию такую
добавляли». Существующие тесты (`tests/concurrent_orders.rs`) зовут `debug_click_body` /
`debug_tactical_click` в обход событий окна и зелёные — значит, ломается живой путь событий.
Память проекта: тест клика без движения мыши между нажатием и отпусканием слеп
(`kdr-click-needs-jitter-test`).

**Files:**
- Test: `crates/kdgame/src/level/scene/tests/concurrent_orders.rs`
- Modify: по итогам разбора

- [ ] **Step 1: Использовать superpowers:systematic-debugging.** Гипотезы, проверить по порядку:
  1. Клик по АВАТАРКЕ второго бойца (`ui/screen_click.rs:18` `handle_hud_click`): до него
     `on_mouse_button` зовёт `activity_input_press(was_double)` с `world.selected == A` —
     ходьба A получает `ActivityInput::Locked`; затем выбор B. Проверить, не запирает ли что-то
     дальше приказ B (`concurrent_blocker_in_flight`, `rig.takes` слежения камеры за A:
     `hand_camera_to_latest_order` снимает чужие takes только ПОСЛЕ приказа, а до него
     `rig.takes` с владельцем A — допустимы, т.к. A «допускает приказы»; проверить на живом
     пути).
  2. Курсор над полом при выбранном B, пока A идёт: `cursor_kind`/`refresh_cursor_manager`
     могут отдавать не `Move` (например, `cursor_input_locked`), и клик уходит не в тот менеджер.
  3. Клавиши-цифры: `digit_key` → `selection_input_locked` — должно пускать.
  4. Двойной клик: второй клик по полу в окне двойного клика после клика по аватарке.
- [ ] **Step 2: Написать падающий тест по живому пути** (добавить в конец
  `tests/concurrent_orders.rs`). Вызовы — настоящие события окна (`scene.on_event`) с
  движением мыши между нажатием и отпусканием. Найти в `tests/input.rs` готовые помощники
  событий мыши (`grep -n "fn .*mouse\|CursorMoved\|MouseButton" tests/input.rs tests/mod.rs`)
  и использовать их. Шаблон:

```rust
/// Живой путь: первый идёт, клик по аватарке второго и клик по полу настоящими событиями окна (с дрожью мыши) — второй идёт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn live_events_send_the_second_soldier_while_the_first_walks() {
    let (mut scene, pair) = pair(true);
    send_a(&mut scene, &pair);
    // 1) щелчок по аватарке второго: координаты панели — из hud (найти помощник,
    //    которым input.rs кликает по монитору отряда), нажатие, сдвиг на 1 px, отпускание;
    // 2) курсор над целевым гексом второго, нажатие, сдвиг на 1 px, отпускание;
    // 3) кадр.
    assert_eq!(scene.world.selected, Some(pair.b), "второй выбран аватаркой");
    assert!(walking(&scene, pair.b), "второй пошёл, пока первый идёт");
    done();
}
```

  Конкретные вызовы событий заполнить по найденным помощникам; тест обязан ПАДАТЬ до правки.
- [ ] **Step 3:** `cargo test -p kdgame --lib --features scene concurrent_orders` — новый тест
  FAIL, причина в выводе совпадает с найденной гипотезой.
- [ ] **Step 4:** Минимальная правка причины (без новых опций).
- [ ] **Step 5:** `cargo test -p kdgame --lib --features scene concurrent_orders` — все PASS.
- [ ] **Step 6: Commit**

```bash
git add -A crates/kdgame/src/level/scene
git commit -m "Параллельные приказы: второй боец уходит и по живым событиям окна (<причина>)"
```

Если за разумное время причина не найдена — остановиться и доложить владельцу (не переходить к
Task 6, который зависит от того же механизма).

---

### Task 1: Ключ опции `port.yolo.squad_group`

**Files:**
- Modify: `crates/kdgame/src/core/config.rs` (doc-список ~:156, `PORT_DEFAULTS` ~:199, константы ~:310)
- Modify: `crates/options/src/catalog.rs` (`yolo_section` :90-94, записи :430-480)
- Modify: `crates/options/src/help_data.rs` (:128-144)
- Regenerate: `docs/options-keys.md`, `docs/wiki/*`

- [ ] **Step 1: Падающий тест** — в `crates/kdgame/src/level/scene/tactical/squad_group.rs`
  (новый файл; подключить `mod squad_group;` в `tactical/mod.rs` рядом с `mod stance;`):

```rust
//! Тактика: YOLO «группа отряда» (`port.yolo.squad_group`): выделение нескольких бойцов, групповой приказ идти, групповые стойки.
//!
//! {ВЫВ решение порта} У оригинала игрок выделяет одно тело (`GameForm+0x30`); групповая ходьба `PoL::MultiMoveActivity` (`sub_5ADBC0`) есть только у скриптов. Функция живёт за галкой и общим YOLO; выключено — ни одна клавиша сюда не ведёт.

use crate::level::scene::*;

impl GameScene {
    /// Включена ли функция (общий YOLO и своя галка).
    #[must_use]
    pub(in crate::level::scene) fn squad_group_on(&self) -> bool {
        yolo_on(crate::core::config::YOLO_SQUAD_GROUP_KEY)
    }
}

#[cfg(test)]
mod tests {
    use crate::core::config::{registered_default, Setting, YOLO_SQUAD_GROUP_KEY};

    /// Ключ зарегистрирован выключенным.
    #[test]
    fn the_key_is_registered_off() {
        assert_eq!(registered_default(YOLO_SQUAD_GROUP_KEY), Some(Setting::Int(0)));
    }
}
```

- [ ] **Step 2:** `cargo test -p kdgame --lib squad_group` — FAIL: нет `YOLO_SQUAD_GROUP_KEY`.
- [ ] **Step 3: Регистрация.** В `config.rs`:
  - после строки `/// * [`YOLO_SCRIPT_DOORS_NO_WAIT_KEY`] …` добавить
    `/// * [`YOLO_SQUAD_GROUP_KEY`] — YOLO: выделение отряда группой (Ctrl/Cmd+A, Shift+цифра) и групповой приказ идти (`0`: один выбранный, как в оригинале);`
  - в `PORT_DEFAULTS` после `(YOLO_BOARD_TRAMS_KEY, Setting::Int(0)),` добавить
    `(YOLO_SQUAD_GROUP_KEY, Setting::Int(0)),`
  - после `pub const YOLO_BOARD_TRAMS_KEY …;`:

```rust
/// Ключ порта: YOLO «группа отряда», см. [`crate::core::yolo::flag`] и [`PORT_DEFAULTS`].
pub const YOLO_SQUAD_GROUP_KEY: &str = "port.yolo.squad_group";
```

  В `catalog.rs`: в `yolo_section` добавить `| "port.yolo.squad_group"` к ветке «Тактика»; запись
  по алфавиту (сразу после `p("port.yolo.script_doors_no_wait", …)` и её трёх строк):

```rust
    p("port.yolo.squad_group", G::Yolo, Basic, K::Bool, D::Int(0),
        "Выделение отряда группой", "Ctrl+A (на Mac Cmd+A) или Shift+цифра выделяют несколько бойцов; щелчок по полу отправляет всех, каждый встаёт на свою клетку.",
        "Ключ порта: у оригинала игрок выделяет одно тело (GameForm+0x30), групповая ходьба PoL::MultiMoveActivity (sub_5ADBC0) есть только у скриптов. Читает level::scene::tactical::squad_group."),
```

  В `help_data.rs` по алфавиту (после `h("port.yolo.script_doors_no_wait", …)`):

```rust
    h("port.yolo.squad_group", Now, "", "Ctrl+A (на Mac Cmd+A) выделяет всех бойцов отряда, Shift+цифра добавляет бойца к выбранным или убирает его из группы. Пока выделена группа, внизу слева пусто: стрелять группой нельзя. Щелчок по полу отправляет всех: первый встаёт в указанную клетку, остальные на ближайшие свободные. Каждый идёт своим шагом и на свои очки хода; заметил врага один — останавливаются все. Двойной щелчок доводит всех сразу. R, S и W меняют стойку всем. Отмена хода откатывает весь групповой приказ. Щелчок по одному бойцу, цифра или Esc снимают группу.", &[("port.yolo.enabled", "без него галка не действует")]),
```

- [ ] **Step 4: Перегенерация и сверка:**

```bash
cargo run -p options_ui -- --keys-md > docs/options-keys.md
UPDATE_WIKI=1 cargo test -p options wiki_files_are_in_sync
cargo test -p options
cargo test -p kdgame --lib squad_group
cargo test -p kdgame --test unit config_golden
```

  Ожидание: всё PASS (если `config_golden` сверяет файл значений по умолчанию побайтно и
  предлагает команду перегенерации — выполнить её).
- [ ] **Step 5: Commit**

```bash
git add crates/kdgame/src/core/config.rs crates/options/src crates/kdgame/src/level/scene/tactical docs/options-keys.md docs/wiki crates/kdgame/tests
git commit -m "YOLO «Выделение отряда группой»: ключ port.yolo.squad_group, каталог, справка"
```

---

### Task 2: Раздача клеток (слой логики)

**Files:**
- Create: `crates/kdgame/src/logic/motion/group_cells.rs`
- Modify: `crates/kdgame/src/logic/motion/mod.rs` (`pub mod group_cells;` по алфавиту после `facing`)
- Modify: `crates/kdgame/src/logic/mod.rs:15` (`pub use motion::{…, group_cells, …}`)

- [ ] **Step 1: Файл целиком** (тесты и код; порядок TDD — в Step 2):

```rust
//! Раздача конечных клеток группе бойцов вокруг точки (YOLO «группа отряда»).
//!
//! {ВЫВ решение порта} У оригинала игрок водит одно тело; групповой приказ — добавка порта. Клетки ранжируются по расстоянию ПО ПУТИ от точки (волна [`PassField`] из точки), не по прямой: соседняя клетка за стеной уходит в конец списка. Занятые чужими клетки не выдаются; клетки самих членов группы вызывающий считает свободными.

use crate::logic::path::PassField;

/// Свободные клетки, достижимые волной `field` (пущенной ИЗ точки приказа), по возрастанию расстояния от точки; при равенстве — по номеру клетки. Точка (`field.start()`) первая, если не занята. `occupied(hex)` — занята ли клетка чужим телом.
#[must_use]
pub fn ranked_cells(field: &PassField, occupied: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut cells: Vec<(u32, usize)> = field
        .reachable(u32::MAX)
        .filter(|&hex| !occupied(hex))
        .filter_map(|hex| field.distance(hex).map(|hops| (hops, hex)))
        .collect();
    cells.sort_unstable();
    cells.into_iter().map(|(_, hex)| hex).collect()
}

/// Клетка каждому из `members` бойцов по порядку: первому — первая из `ranked`, до которой он дойдёт (`reachable(боец, клетка)`), каждому следующему — первая ещё не выданная, до которой дойдёт ОН. `None` — свободной достижимой клетки не нашлось, боец стоит.
#[must_use]
pub fn assign_group_cells(
    ranked: &[usize],
    members: usize,
    mut reachable: impl FnMut(usize, usize) -> bool,
) -> Vec<Option<usize>> {
    let mut taken = std::collections::HashSet::new();
    (0..members)
        .map(|member| {
            let cell = ranked
                .iter()
                .copied()
                .find(|&hex| !taken.contains(&hex) && reachable(member, hex))?;
            taken.insert(cell);
            Some(cell)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Grid, Hex, EDGES};
    use crate::logic::hex::{self, SealedGrid};

    /// Открытая заплатка `width` x `height`, x-major, как `open_grid` в `path.rs`.
    fn open_grid(width: usize, height: usize) -> Grid {
        let mut hexes = Vec::with_capacity(width * height);
        for x in 0..width {
            for y in 0..height {
                hexes.push(Hex {
                    center: hex::hex_to_world(x, y, 0.0),
                    costs: [0; EDGES],
                    property: None,
                });
            }
        }
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: Vec::new(),
        }
    }

    #[test]
    fn a_free_target_goes_to_the_first_member_and_neighbours_to_the_rest() {
        let grid = SealedGrid::seal(open_grid(5, 5));
        let target = grid.index(2, 2).expect("центр");
        let field = PassField::compute_original(&grid, target, |_| None);
        let ranked = ranked_cells(&field, |_| false);
        assert_eq!(ranked[0], target);
        let cells = assign_group_cells(&ranked, 3, |_, _| true);
        assert_eq!(cells[0], Some(target));
        for cell in &cells[1..] {
            assert_eq!(field.distance(cell.expect("клетка есть")), Some(1), "сосед точки");
        }
        assert_ne!(cells[1], cells[2], "клетки разные");
    }

    #[test]
    fn an_occupied_target_is_never_handed_out() {
        let grid = SealedGrid::seal(open_grid(5, 5));
        let target = grid.index(2, 2).expect("центр");
        let field = PassField::compute_original(&grid, target, |_| None);
        let ranked = ranked_cells(&field, |hex| hex == target);
        assert!(!ranked.contains(&target));
        let cells = assign_group_cells(&ranked, 2, |_, _| true);
        assert!(cells.iter().all(|cell| cell.is_some_and(|hex| hex != target)));
    }

    #[test]
    fn a_neighbour_behind_a_wall_ranks_after_the_open_ring() {
        let mut raw = open_grid(5, 1);
        // Стена между клетками 2 и 3 по обоим рёбрам: до 3 только в обход — обхода в полосе 5x1 нет.
        let (two, three) = (2usize, 3usize);
        let sealed_probe = SealedGrid::seal(raw.clone());
        let (x2, y2) = sealed_probe.coords(two).expect("клетка 2");
        for dir in 0..EDGES {
            if sealed_probe.neighbour(x2, y2, dir) == Some(three) {
                raw.hexes[two].costs[dir] = 100;
                raw.hexes[three].costs[(dir + 3) % 6] = 100;
            }
        }
        let grid = SealedGrid::seal(raw);
        let field = PassField::compute_original(&grid, two, |_| None);
        let ranked = ranked_cells(&field, |_| false);
        assert!(!ranked.contains(&three), "за стеной без обхода клетки нет вовсе");
        assert_eq!(&ranked[..2], &[2, 1]);
    }

    #[test]
    fn a_member_gets_only_a_cell_he_can_reach() {
        let ranked = [10, 11, 12];
        // Второй боец до 11 не дойдёт.
        let cells = assign_group_cells(&ranked, 2, |member, hex| !(member == 1 && hex == 11));
        assert_eq!(cells, vec![Some(10), Some(12)]);
    }

    #[test]
    fn with_fewer_cells_than_members_the_rest_stay() {
        let cells = assign_group_cells(&[7], 3, |_, _| true);
        assert_eq!(cells, vec![Some(7), None, None]);
    }

    #[test]
    fn a_one_hex_corridor_lines_the_group_up_along_it() {
        let grid = SealedGrid::seal(open_grid(6, 1));
        let field = PassField::compute_original(&grid, 0, |_| None);
        let ranked = ranked_cells(&field, |_| false);
        let cells = assign_group_cells(&ranked, 3, |_, _| true);
        assert_eq!(cells, vec![Some(0), Some(1), Some(2)]);
    }
}
```

  Проверить по коду `hex.rs` точные пути `hex_to_world`, `SealedGrid::coords/neighbour/index`
  (в `path.rs` тестах они те же) — поправить `use`, если модуль `hex` лежит под другим путём.
- [ ] **Step 2:** `cargo test -p kdgame --lib group_cells` — сначала собрать без тел функций
  (тела временно `Vec::new()`), увидеть FAIL тестов; затем вернуть тела выше.
- [ ] **Step 3:** `cargo test -p kdgame --lib group_cells` — PASS (6 тестов).
- [ ] **Step 4:** `python3 tools/check_layers.py` — exit 0.
- [ ] **Step 5: Commit**

```bash
git add crates/kdgame/src/logic
git commit -m "Логика: раздача конечных клеток группе вокруг точки (по пути от точки, занятые не выдаются)"
```

---

### Task 3: Состояние группы и выделение

**Files:**
- Modify: `crates/kdgame/src/level/scene/state/world.rs` (поле после `selected`)
- Modify: `crates/kdgame/src/level/scene/load/fresh_scene.rs:~206` (`group: Vec::new(),` после `selected: None,`)
- Modify: `crates/kdgame/src/level/scene/tactical/selection.rs` (`select`, `deselect`)
- Modify: `crates/kdgame/src/level/scene/tactical/squad_group.rs`
- Modify: `crates/kdgame/src/level/scene/gpu_scene.rs:10` (кадровая чистка)
- Create: `crates/kdgame/src/level/scene/tests/squad_group.rs`; `tests/mod.rs` — `mod squad_group;` рядом с `mod undo_move;`

- [ ] **Step 1: Поле.** В `World` после `selected`:

```rust
    /// YOLO «группа отряда»: выделенные группой бойцы в порядке панели ([`GameScene::squad_panel_order`]). Пусто — группы нет. Пока не пусто, [`Self::selected`] — `None`: нижняя панель, выстрел и инвентарь без выбранного недоступны сами.
    pub(in crate::level::scene) group: Vec<usize>,
```

- [ ] **Step 2: Падающие сценические тесты** — `tests/squad_group.rs`:

```rust
//! Тесты сцены: YOLO «группа отряда» (`port.yolo.squad_group`) на h_house. Клавиши — настоящими событиями окна.

use super::*;
use crate::core::config::YOLO_SQUAD_GROUP_KEY;

const FRAME: Duration = Duration::from_millis(16);

/// Отряд из трёх на h_house: свой герой, Бартоломью и ещё один житель, переведённые в отряд. Вне боя, очки с запасом.
fn trio(option: bool) -> (GameScene, Vec<usize>) {
    set_test_flag(YOLO_SQUAD_GROUP_KEY, Some(option));
    let mut scene = real_h_house();
    quiet_after_load();
    let hero = squad_body(&scene);
    let mut extra: Vec<usize> = scene
        .bodies()
        .filter(|(number, placement)| {
            *number != hero && !placement.is_vehicle && placement.health.is_some_and(|h| h.current > 0)
        })
        .map(|(number, _)| number)
        .collect();
    // Бартоломью первым, остальные — по номеру.
    extra.sort_by_key(|&n| (scene.body(n).sys_name != "bartolomiu", n));
    for &body in extra.iter().take(2) {
        assert!(scene.debug_set_body_team(body, registry::TEAM_PLAYER_SQUAD));
    }
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_cheat_squad_mp(999);
    scene.debug_set_frame_size(1280, 720);
    let members = scene.squad_panel_order();
    assert_eq!(members.len(), 3, "в отряде трое");
    assert!(scene.debug_select(members[0]));
    (scene, members)
}

fn done() {
    set_test_flag(YOLO_SQUAD_GROUP_KEY, None);
}

fn chord(scene: &mut GameScene, modifier: KeyCode, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (1280, 720);
    scene.on_event(key_event(modifier, true), &mut ctx);
    scene.on_event(key_event(code, true), &mut ctx);
    scene.on_event(key_event(code, false), &mut ctx);
    scene.on_event(key_event(modifier, false), &mut ctx);
}

fn tap(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (1280, 720);
    scene.on_event(key_event(code, true), &mut ctx);
    scene.on_event(key_event(code, false), &mut ctx);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ctrl_a_selects_the_whole_squad_and_empties_the_lower_panel() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    assert_eq!(scene.world.group, members, "в группе все, порядком панели");
    assert_eq!(scene.world.selected, None, "одиночного выбора нет");
    let hud = scene.hud_state();
    assert!(hud.selected.is_none(), "нижняя панель пуста");
    assert!(
        hud.monitors.iter().all(|row| row.portrait == crate::level::hud::PortraitState::Normal),
        "все аватарки подсвечены"
    );
    assert_eq!(
        scene.messages.lines.last().map(String::as_str),
        Some("Выделено бойцов: 3")
    );
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn without_the_option_ctrl_a_does_nothing() {
    let (mut scene, members) = trio(false);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[0]));
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shift_digit_builds_the_group_and_toggles_a_member_out() {
    let (mut scene, members) = trio(true);
    // Выбран первый; Shift+3 — группа {1, 3}.
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit3);
    assert_eq!(scene.world.group, vec![members[0], members[2]]);
    assert_eq!(scene.world.selected, None);
    // Shift+2 — добавить второго; порядок — порядок панели.
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit2);
    assert_eq!(scene.world.group, members);
    // Shift+3 повторно — третий выходит.
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit3);
    assert_eq!(scene.world.group, vec![members[0], members[1]]);
    // Shift+2 — остался один: он становится обычным выбранным.
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit2);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[0]));
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shift_digit_with_nothing_selected_selects_that_member() {
    let (mut scene, members) = trio(true);
    scene.deselect();
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit2);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[1]));
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_plain_digit_or_escape_drops_the_group() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    tap(&mut scene, KeyCode::Digit2);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[1]));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    tap(&mut scene, KeyCode::Escape);
    assert!(scene.world.group.is_empty());
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_dead_member_leaves_the_group_and_the_last_one_becomes_selected() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    for &body in &members[1..] {
        scene.body_mut(body).health.as_mut().expect("здоровье").current = 0;
    }
    scene.prune_squad_group();
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[0]));
    done();
}
```

  Проверить имена `PortraitState`, `hud.monitors`, `row.portrait` по `level/hud/state.rs`
  (`:37`, `:101`) и `is_gone` (смерть может требовать не только `health = 0` — если `is_gone`
  смотрит другое поле, использовать готовый отладочный помощник смерти из `tests/death.rs`).
- [ ] **Step 3:** `cargo test -p kdgame --lib --features scene squad_group` — FAIL (нет
  `world.group`/клавиш/`prune_squad_group`). Тесты клавиш пройдут только после Task 4 — это
  нормально; в этой задаче добиваемся PASS у `a_dead_member_leaves…` и компиляции.
- [ ] **Step 4: Ядро группы** — дописать в `impl GameScene` файла `squad_group.rs`:

```rust
    /// Люди отряда, которых можно взять в группу: порядок панели, без сидящих в носителе.
    fn group_candidates(&self) -> Vec<usize> {
        self.squad_panel_order()
            .into_iter()
            .filter(|&body| self.carrier_of(body).is_none())
            .collect()
    }

    /// Поставить группу `bodies` (берутся только кандидаты, порядком панели): два и больше — группа, `selected` снят; один — обычный выбор; ноль — ничего не меняется. Лента: «Выделено бойцов: N».
    pub(in crate::level::scene) fn set_squad_group(&mut self, bodies: &[usize]) {
        let group: Vec<usize> = self
            .group_candidates()
            .into_iter()
            .filter(|body| bodies.contains(body))
            .collect();
        match group.len() {
            0 => {}
            1 => {
                self.select(group[0]);
                self.announce_selection(group[0]);
            }
            count => {
                self.world.selected = None;
                self.world.group = group;
                self.post_message(format!("Выделено бойцов: {count}"));
                eprintln!(
                    "kdr level {}: squad group = {:?} (YOLO squad_group)",
                    self.level.name, self.world.group
                );
            }
        }
    }

    /// Ctrl/Cmd+A: весь отряд.
    pub(in crate::level::scene) fn select_whole_squad(&mut self) {
        if !self.squad_group_on() || self.selection_input_locked() {
            return;
        }
        let all = self.group_candidates();
        self.set_squad_group(&all);
    }

    /// Shift+цифра: боец слота `slot` (с 1) входит в группу (или выходит, если уже в ней); при одиночном выборе группа = {выбранный, боец}; ни группы, ни выбора — обычный выбор слота.
    pub(in crate::level::scene) fn toggle_squad_slot_in_group(&mut self, slot: usize) {
        let Some(body) = self.squad_member_index(slot) else {
            return;
        };
        let mut wanted: Vec<usize> = if self.world.group.is_empty() {
            self.world.selected.into_iter().collect()
        } else {
            self.world.group.clone()
        };
        if let Some(at) = wanted.iter().position(|&member| member == body) {
            wanted.remove(at);
        } else {
            wanted.push(body);
        }
        if wanted.is_empty() {
            return;
        }
        if wanted.len() == 1 && self.world.group.is_empty() {
            self.select_squad_slot(slot);
            return;
        }
        self.set_squad_group(&wanted);
    }

    /// Раз в кадр: выбывшие (погибли, ушли с карты, сели в носитель, перестали быть отрядом) уходят из группы; остался один — обычный выбор; сценарий ведёт игру — группа снимается.
    pub(in crate::level::scene) fn prune_squad_group(&mut self) {
        if self.world.group.is_empty() {
            return;
        }
        if self.script_leads_the_game() {
            self.world.group.clear();
            return;
        }
        let alive = self.group_candidates();
        self.world.group.retain(|body| alive.contains(body));
        if self.world.group.len() == 1 {
            let last = self.world.group.remove(0);
            self.select(last);
        }
    }
```

  В `selection.rs`: первой строкой `select` — `self.world.group.clear();`; в `deselect`:

```rust
    pub(in crate::level::scene) fn deselect(&mut self) {
        self.world.group.clear();
        if self.world.selected.take().is_some() {
            eprintln!("kdr level {}: selection cleared", self.level.name);
        }
    }
```

  ⚠️ `set_squad_group` пишет `world.group` ПОСЛЕ — не через `select`, иначе очистит сама себя.
  В `gpu_scene.rs:10` рядом с `self.watch_move_undo_seals();` добавить `self.prune_squad_group();`.
  Проверить, что `Esc` (`escape_cascade`) доходит до `deselect` при пустых окнах — если нет,
  тест `a_plain_digit_or_escape_drops_the_group` покажет; тогда добавить в ту ветку каскада
  `self.world.group.clear()`.
- [ ] **Step 5:** `cargo test -p kdgame --lib --features scene squad_group::a_dead` — PASS;
  `cargo build -p kdgame` без предупреждений (`#[cfg_attr(not(feature="internals"), expect(dead_code…))]`
  не ставить: функции подключаются в Task 4).
- [ ] **Step 6: Commit**

```bash
git add crates/kdgame/src/level/scene
git commit -m "YOLO группа отряда: состояние группы рядом с выбором, одиночный выбор снимает группу, выбывшие уходят"
```

---

### Task 4: Клавиши — Ctrl/Cmd+A, Shift+цифра, Cmd на macOS

**Files:**
- Modify: `crates/options/src/keymap.rs` (после `undo_move` :203-206; подписи Ctrl-действий)
- Modify: `crates/kdgame/src/level/scene/input/events.rs` (`HotKey`, `from_id`, вызов `from_key` :406-411, `run_hotkey`, `run_port_hotkey`, `digit_key`)
- Modify: `crates/kdgame/src/level/scene/input/keymap.rs:236-270` (счётчик привязок в тесте)

- [ ] **Step 1: Падающие тесты** — добавить в `tests/squad_group.rs`:

```rust
/// На macOS Cmd+буква = Ctrl+буква для Ctrl-действий: Cmd+A выделяет отряд.
#[cfg(target_os = "macos")]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cmd_a_selects_the_whole_squad_on_macos() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::SuperLeft, KeyCode::KeyA);
    assert_eq!(scene.world.group, members);
    done();
}
```

  И в `tests/undo_move.rs` (рядом с `press_undo`):

```rust
/// Cmd+Z на macOS — та же отмена хода.
#[cfg(target_os = "macos")]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cmd_z_undoes_the_move_on_macos() {
    option_on();
    let mut scene = real_h_house();
    let rig = rig(&mut scene);
    give_budget(&mut scene, &rig, 6);
    let before = state_of(&scene, rig.body);
    click_walk(&mut scene, rig.near);
    run_walk_out(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::SuperLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyZ, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyZ, false), &mut ctx);
    scene.on_event(key_event(KeyCode::SuperLeft, false), &mut ctx);
    assert_eq!(state_of(&scene, rig.body), before, "Cmd+Z вернул бойца");
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}
```

- [ ] **Step 2:** `cargo test -p kdgame --lib --features scene squad_group cmd_z` — FAIL.
- [ ] **Step 3: Раскладка.** В `keymap.rs` после блока `undo_move`:

```rust
    ActionDef {
        ctrl: true,
        ..a("select_all", S::Port, "Выделить весь отряд (YOLO), Ctrl+ (на Mac Cmd+)", "Нужна галка «Выделение отряда группой» на вкладке YOLO.", Press, Port, &["KeyA"])
    },
```

  Подписи остальных Ctrl-действий дописать тем же хвостом: `"Отменить ход (YOLO), Ctrl+ (на Mac Cmd+)"`,
  `"Управлять любым, Ctrl+ (на Mac Cmd+)"`, `"Инспектор гекса, Ctrl+ (на Mac Cmd+)"`.
- [ ] **Step 4: Разбор.** В `events.rs`:
  - в enum `HotKey` добавить вариант `SelectAll` (рядом с `UndoMove`), в `from_id` —
    `"select_all" => Self::SelectAll,`;
  - в `run_hotkey` добавить `| HotKey::SelectAll` в ветку `run_port_hotkey`, а в
    `run_port_hotkey` — `HotKey::SelectAll => self.select_whole_squad(),`;
  - метод-помощник рядом с `latch_input`:

```rust
    /// Держит ли игрок «командную» клавишу Ctrl-действий: Ctrl, а на macOS ещё и Cmd ({ВЫВ решение порта}: на Mac сочетания с Cmd привычнее; Cmd с мышью по-прежнему «использовать», `HeldKeys::use_`).
    fn command_modifier_held(&self) -> bool {
        self.input.held_keys.ctrl || (cfg!(target_os = "macos") && self.input.held_keys.logo)
    }
```

  - в вызове `HotKey::from_key(…)` (:406-411) последний аргумент
    `self.input.held_keys.ctrl` → `self.command_modifier_held()`;
  - `digit_key` — Shift+цифра до прочих веток:

```rust
            } else {
                // YOLO «группа отряда»: Shift+цифра добавляет бойца в группу или убирает из неё.
                if self.input.held_keys.shift && self.squad_group_on() && slot <= 8 {
                    self.toggle_squad_slot_in_group(slot as usize);
                    return;
                }
                let (ctrl, alt) = (self.input.held_keys.ctrl, self.input.held_keys.alt);
```

- [ ] **Step 5: Счётчик раскладки.** `cargo test -p kdgame --lib keymap` — тест
  `input/keymap.rs:236-270` упадёт на числе привязок; увеличить `+5` на единицу (`+6`) и
  дописать в комментарий теста `select_all`.
- [ ] **Step 6:**

```bash
cargo test -p kdgame --lib keymap
cargo test -p options
cargo run -p options_ui -- --keys-md > docs/options-keys.md
UPDATE_WIKI=1 cargo test -p options wiki_files_are_in_sync
cargo test -p kdgame --lib --features scene squad_group
cargo test -p kdgame --lib --features scene undo_move
```

  Ожидание: всё PASS (тесты группы из Task 3 теперь тоже).
- [ ] **Step 7: Commit**

```bash
git add crates docs/options-keys.md docs/wiki
git commit -m "YOLO группа: Ctrl+A / Shift+цифра; на macOS Cmd+буква = Ctrl+буква (Cmd+Z — отмена хода)"
```

---

### Task 5: HUD — портреты и кольца группы

**Files:**
- Modify: `crates/kdgame/src/level/scene/ui/hud_state.rs:77,103-111`
- Modify: `crates/kdgame/src/level/scene/tactical/selection.rs` (`selection_ring_sprites` :~150)

- [ ] **Step 1: Падающий тест** (в `tests/squad_group.rs`):

```rust
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_group_member_gets_a_selection_ring() {
    let (mut scene, members) = trio(true);
    let one = scene.selection_ring_sprites().len();
    assert!(one > 0, "у одиночного выбора кольцо есть");
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    assert_eq!(scene.selection_ring_sprites().len(), one * members.len());
    done();
}
```

- [ ] **Step 2:** `cargo test -p kdgame --lib --features scene squad_group` — FAIL у колец и у
  портретов (`ctrl_a_selects…`).
- [ ] **Step 3: Портреты.** В `hud_state.rs` введите перед `let monitors`:

```rust
        // YOLO «группа отряда»: подсвечен каждый член группы (у оригинала флаг выделения на каждом теле, `ctx+0x30`).
        let highlighted = |index: usize| self.world.selected == Some(index) || self.world.group.contains(&index);
```

  и замените `selected: self.world.selected == Some(index),` → `selected: highlighted(index),`,
  `if self.world.selected == Some(index) {` → `if highlighted(index) {`.
- [ ] **Step 4: Кольца.** В `selection.rs` переименовать тело `selection_ring_sprites` в
  `fn ring_sprites_of(&self, selected: usize) -> Vec<…>` (без первых трёх строк с
  `let Some(selected) = self.world.selected`), и новый `selection_ring_sprites`:

```rust
    pub(in crate::level::scene) fn selection_ring_sprites(
        &self,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        // YOLO «группа отряда»: кольцо под каждым членом группы.
        let owners: Vec<usize> = if self.world.group.is_empty() {
            self.world.selected.into_iter().collect()
        } else {
            self.world.group.clone()
        };
        owners
            .into_iter()
            .flat_map(|owner| self.ring_sprites_of(owner))
            .collect()
    }
```

- [ ] **Step 5:** `cargo test -p kdgame --lib --features scene squad_group` — PASS;
  `cargo test -p kdgame --lib --features scene selection` — PASS.
- [ ] **Step 6: Commit**

```bash
git add crates/kdgame/src/level/scene
git commit -m "YOLO группа: подсвечены аватарки и кольца всех членов группы"
```

---

### Task 6: Групповой приказ идти

**Files:**
- Modify: `crates/kdgame/src/level/scene/state/movement_state.rs` + `load/fresh_scene.rs:461` (`group_walkers: Vec::new(), group_halt: false,`)
- Modify: `crates/kdgame/src/level/scene/tactical/click.rs` (`order_player_move` → обёртка; ветка `Move`)
- Modify: `crates/kdgame/src/level/scene/tactical/concurrent_orders.rs` (`reserve_concurrent_routes` + `ignore`; `concurrent_gate_locked` → `pub(in crate::level::scene)`)
- Modify: `crates/kdgame/src/level/scene/input/cursor_hints.rs:141` (`refresh_cursor_manager`)
- Modify: `crates/kdgame/src/level/scene/tactical/squad_group.rs`

- [ ] **Step 1: Поля движения.** В `MovementState`:

```rust
    /// YOLO «группа отряда»: тела, идущие по последнему групповому приказу (порядок раздачи, первый — ведущий). Снимается, когда все дошли или остановились.
    pub(in crate::level::scene) group_walkers: Vec<usize>,
    /// YOLO «группа отряда»: один из группы встал (замечен враг) — остальные встают в этом же кадре ([`GameScene::halt_pending_group_mate`]).
    pub(in crate::level::scene) group_halt: bool,
```

- [ ] **Step 2: Падающие тесты** (в `tests/squad_group.rs`):

```rust
fn click_hex(scene: &mut GameScene, hex: usize) -> CursorManager {
    scene.debug_set_cursor_hex(Some(hex));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    scene.debug_tactical_click();
    manager
}

fn run_out(scene: &mut GameScene) {
    for _ in 0..40_000 {
        if !scene.is_moving() {
            return;
        }
        scene.debug_advance_movement(FRAME);
    }
    panic!("ходьбы не кончились");
}

/// Свободная клетка в 8..=12 шагах от первого члена группы.
fn far_target(scene: &GameScene, from: usize) -> usize {
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(sealed, from, occupant_lookup(&occupancy));
    (0..sealed.hexes.len())
        .find(|&hex| field.distance(hex).is_some_and(|hops| (8..=12).contains(&hops)))
        .expect("есть клетка в 8..12 шагах")
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_group_order_sends_everyone_and_each_ends_on_his_own_cell() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert_eq!(click_hex(&mut scene, target), CursorManager::Move);
    assert_eq!(scene.movement.group_walkers, members, "пошли все, порядком панели");
    run_out(&mut scene);
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    assert_eq!(ends[0], target, "первый — в точку");
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    assert!(scene.movement.group_walkers.is_empty(), "групповой приказ закрыт");
    assert_eq!(scene.world.group, members, "группа осталась выделенной");
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_cell_held_by_a_stranger_is_not_handed_out() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    // Точка — клетка, где стоит чужое тело (любой не из отряда на карте).
    let stranger_hex = scene
        .bodies()
        .find(|(number, placement)| !members.contains(number) && !placement.is_vehicle)
        .map(|(_, placement)| placement.hex)
        .expect("на h_house есть чужие");
    scene.debug_set_cursor_hex(Some(stranger_hex));
    scene.order_group_to_hex(stranger_hex);
    run_out(&mut scene);
    for &body in &members {
        assert_ne!(scene.body(body).hex, stranger_hex, "в занятую клетку не встали");
    }
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_a_member_short_of_points_stops_on_the_way() {
    let (mut scene, members) = trio(true);
    scene.debug_pin_combat_mode(Some(true));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let poor = members[2];
    let per_hex = scene.body(poor).movement.as_ref().expect("снимок").mp_per_hex;
    scene.body_mut(poor).current_mp = Some(3 * per_hex);
    scene.refresh_movement_of(poor);
    let start = scene.body(poor).hex;
    let target = far_target(&scene, scene.body(members[0]).hex);
    scene.order_group_to_hex(target);
    run_out(&mut scene);
    assert_ne!(scene.body(poor).hex, start, "дошёл, сколько хватило");
    assert_eq!(scene.body(poor).current_mp, Some(0), "очки кончились в пути");
    assert!(scene.turn.walkers.target_of(poor).is_some(), "записан в недошедшие");
    done();
}
```

- [ ] **Step 3:** `cargo test -p kdgame --lib --features scene squad_group` — FAIL (нет
  `order_group_to_hex`, `group_walkers`).
- [ ] **Step 4: `order_player_move_ignoring`.** В `click.rs` переименовать тело
  `order_player_move` в новый метод и оставить обёртку:

```rust
    pub(in crate::level::scene) fn order_player_move(
        &mut self,
        index: usize,
        target_hex: usize,
    ) -> bool {
        self.order_player_move_ignoring(index, target_hex, &[])
    }

    /// [`Self::order_player_move`], у которого тела `ignore` (члены группы) не занимают клеток ни стоя, ни путями ([`Self::reserve_concurrent_routes`]): группа проходит сквозь своих, различаются только конечные клетки (YOLO «группа отряда»).
    pub(in crate::level::scene) fn order_player_move_ignoring(
        &mut self,
        index: usize,
        target_hex: usize,
        ignore: &[usize],
    ) -> bool {
        // …прежнее тело order_player_move, с двумя правками ниже…
    }
```

  Правки в теле: строку `self.reserve_concurrent_routes(index, &mut occupancy);` заменить на

```rust
        self.reserve_concurrent_routes(index, ignore, &mut occupancy);
        // YOLO «группа отряда»: свои стоя не занимают.
        for slot in occupancy.iter_mut() {
            if slot.is_some_and(|owner| ignore.contains(&(owner as usize))) {
                *slot = None;
            }
        }
```

  В `concurrent_orders.rs` у `reserve_concurrent_routes` добавить параметр `ignore: &[usize]`
  после `walker` и условие пропуска
  `if active.index == walker || ignore.contains(&active.index) || !self.walk_admits_other_orders(active) {`.
  `grep -rn "reserve_concurrent_routes(" crates/kdgame/src` — других вызывающих поправить на `&[]`.
  `fn concurrent_gate_locked` → `pub(in crate::level::scene) fn concurrent_gate_locked`.
- [ ] **Step 5: Приказ группе** — в `squad_group.rs`:

```rust
    /// Идёт ли групповой приказ.
    #[must_use]
    pub(in crate::level::scene) fn group_walk_in_flight(&self) -> bool {
        self.movement
            .active
            .iter()
            .any(|active| self.movement.group_walkers.contains(&active.index))
    }

    /// Заперт ли групповой приказ: как одиночный ([`Self::player_input_locked`]); второй приказ посреди групповой ходьбы не принимается (подмена приказа на ходу строит путь от клетки старта и берёт плату второй раз — doc [`Self::start_move_to_cursor`]).
    #[must_use]
    pub(in crate::level::scene) fn group_order_locked(&self) -> bool {
        self.player_input_locked()
    }

    /// Групповой приказ к `target`: клетки раздаются [`group_cells::assign_group_cells`] (по пути от точки, занятые чужими не выдаются, клетки группы свободны), каждый идёт своим [`Self::order_player_move_ignoring`]. Камера следит за ведущим. `true` — пошёл хоть один.
    pub(in crate::level::scene) fn order_group_to_hex(&mut self, target: usize) -> bool {
        if self.world.group.is_empty() || self.group_order_locked() {
            return false;
        }
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return false;
        };
        let members = self.world.group.clone();
        let mut occupancy = self.occupancy_by_hex();
        for slot in occupancy.iter_mut() {
            if slot.is_some_and(|owner| members.contains(&(owner as usize))) {
                *slot = None;
            }
        }
        let from_target = PassField::compute(sealed, target, occupant_lookup(&occupancy));
        let ranked = group_cells::ranked_cells(&from_target, |hex| {
            occupancy.get(hex).copied().flatten().is_some()
        });
        let fields: Vec<Option<PassField>> = members
            .iter()
            .map(|&body| {
                let placement = self.try_body(body)?;
                let mut own = self.walker_occupancy(body, placement);
                for slot in own.iter_mut() {
                    if slot.is_some_and(|owner| members.contains(&(owner as usize))) {
                        *slot = None;
                    }
                }
                Some(self.walker_pass_field(body, sealed, placement.hex, &own))
            })
            .collect();
        let cells = group_cells::assign_group_cells(&ranked, members.len(), |member, hex| {
            fields[member]
                .as_ref()
                .is_some_and(|field| field.distance(hex).is_some())
        });
        let mut walkers = Vec::new();
        for (&body, cell) in members.iter().zip(cells) {
            let Some(cell) = cell else {
                eprintln!(
                    "kdr level {}: group order: body #{body} gets no free cell near hex {target}",
                    self.level.name
                );
                continue;
            };
            if self.body(body).hex == cell || self.order_player_move_ignoring(body, cell, &members) {
                walkers.push(body);
            }
        }
        let leader = walkers.first().copied();
        // Камера — за ведущим: слежение остальных снимается (ходьбы идут).
        if let Some(leader) = leader {
            self.rig
                .takes
                .retain(|take| take.owner() == leader || !walkers.contains(&take.owner()));
        }
        self.movement.group_walkers = walkers
            .iter()
            .copied()
            .filter(|&body| self.movement.active.iter().any(|active| active.index == body))
            .collect();
        self.movement.group_halt = false;
        self.tag_group_undo(&self.movement.group_walkers.clone());
        !self.movement.group_walkers.is_empty()
    }

    /// Кадр: групповой приказ закрыт, когда никто из его ходоков уже не идёт.
    pub(in crate::level::scene) fn close_finished_group_walk(&mut self) {
        if !self.movement.group_walkers.is_empty() && !self.group_walk_in_flight() {
            self.movement.group_walkers.clear();
            self.movement.group_halt = false;
        }
    }

    /// Менеджер курсора при группе: над интерфейсом — как был; над своим бойцом — выбор (щелчок выделит только его); над клеткой — ход; иначе — ничего.
    #[must_use]
    pub(in crate::level::scene) fn group_cursor_manager(&self, chosen: CursorManager) -> CursorManager {
        if self.world.group.is_empty() || chosen == CursorManager::Menu {
            return chosen;
        }
        match self.cursor.pick {
            Some(Pick::Body { id, .. })
                if self
                    .try_body(id as usize)
                    .is_some_and(|placement| placement.team == squad::PLAYER_TEAM) =>
            {
                CursorManager::Select
            }
            _ if self.cursor_target_hex().is_some() => CursorManager::Move,
            _ => CursorManager::Null,
        }
    }
```

  Импорты в начало файла (если не приходят через `crate::level::scene::*`):
  `use crate::logic::group_cells;`. Проверить тип `id` в `Pick::Body` (в `click.rs` ветка
  `Select` его разбирает) и привести к `usize` так же, как там.
  Метод `tag_group_undo` появится в Task 8 — до тех пор временно в `undo_move.rs`:

```rust
    /// Сшить верхние снимки отмены тел `bodies` в один групповой приказ (YOLO «группа отряда»).
    pub(in crate::level::scene) fn tag_group_undo(&mut self, _bodies: &[usize]) {}
```

- [ ] **Step 6: Подключение.**
  - `cursor_hints.rs` `refresh_cursor_manager`: после `let manager = cursor_manager::select_manager(…);`
    вставить `let manager = self.group_cursor_manager(manager);`.
  - `click.rs` ветка `CursorManager::Move` — первой строкой:

```rust
                // YOLO «группа отряда»: щелчок по полу при группе — групповой приказ.
                if !self.world.group.is_empty() {
                    if let Some(target) = self.cursor_target_hex() {
                        self.order_group_to_hex(target);
                    }
                    return;
                }
```

  - ветка `CursorManager::Select` в `handle_tactical_click` при группе зовёт обычный выбор
    тела — `try_select` → `select` снимет группу сам (проверить тестом ниже).
  - в `gpu_scene.rs:10` рядом с `prune_squad_group()` добавить `self.close_finished_group_walk();`
    (и в `debug_advance_movement`, если тестовый шаг кадра не идёт через `gpu_scene` —
    проверить: тест `a_group_order_sends_everyone…` проверяет `group_walkers.is_empty()`).
- [ ] **Step 7: Тест клика по своему при группе** (в `tests/squad_group.rs`):

```rust
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn clicking_one_member_while_grouped_selects_only_him() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    scene.debug_click_body(members[1]);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[1]));
    done();
}
```

- [ ] **Step 8:**

```bash
cargo test -p kdgame --lib --features scene squad_group
cargo test -p kdgame --lib --features scene concurrent_orders
cargo test -p kdgame --lib --features scene undo_move
cargo test -p kdgame --lib --features scene movement
```

  Ожидание: PASS.
- [ ] **Step 9: Commit**

```bash
git add crates/kdgame/src
git commit -m "YOLO группа: групповой приказ идти — каждому своя клетка у точки, свои не мешают в пути, камера за ведущим"
```

---

### Task 7: Стоп всей группы по врагу и мгновенный доход

**Files:**
- Modify: `crates/kdgame/src/level/scene/tactical/movement.rs` (`interrupt_walk_at_hex` :1037, `advance_active_movement` :436, `activity_input_press` :413)
- Modify: `crates/kdgame/src/level/scene/tactical/squad_group.rs`

- [ ] **Step 1: Падающие тесты:**

```rust
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn when_one_spots_an_enemy_the_whole_group_stops() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    for _ in 0..10 {
        scene.debug_advance_movement(FRAME);
    }
    let enemy = scene
        .bodies()
        .find(|(number, placement)| !members.contains(number) && !placement.is_vehicle)
        .map(|(number, _)| number)
        .expect("чужой");
    let spotter = members[1];
    let hex = scene
        .movement
        .active
        .iter()
        .find(|active| active.index == spotter)
        .and_then(|active| active.body.reached_hex())
        .unwrap_or_else(|| scene.body(spotter).hex);
    let lines = scene.messages.lines.len();
    scene.interrupt_walk_at_hex(spotter, enemy, hex);
    scene.debug_advance_movement(FRAME);
    assert!(!scene.is_moving(), "встали все");
    assert!(scene.messages.lines.len() <= lines + 1, "сообщение одно");
    for &body in &members {
        assert_ne!(scene.body(body).hex, target, "до точки никто не дошёл");
    }
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_double_click_finishes_the_whole_group_walk_at_once() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    scene.activity_input_press(true);
    scene.debug_advance_movement(FRAME);
    assert!(!scene.is_moving(), "все дошли за кадр");
    assert_eq!(scene.body(members[0]).hex, target);
    done();
}
```

  Если на h_house «чужой» — не враг, `interrupt_walk_at_hex` всё равно снимает ходьбу (он не
  проверяет враждебность; проверяет `interrupt_walk_on_new_enemy`). Если `is_moving()` учитывает
  хвосты слежения камеры (`rig.takes`), перед проверкой очистить `scene.rig.takes.clear()`, как
  в `tests/concurrent_orders.rs::end_turn_waits_for_every_walk`.
- [ ] **Step 2:** `cargo test -p kdgame --lib --features scene squad_group` — FAIL у обоих
  (второй — только при включённых `concurrent_orders`; при выключенных `activity_input_press`
  уже трогает все ходьбы игрока — тогда он пройдёт сразу; добавить вариант с
  `set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, Some(true))` и снять в конце).
- [ ] **Step 3: Стоп группы.** В конце `interrupt_walk_at_hex` (после всей прежней работы):

```rust
        // YOLO «группа отряда»: заметил один — встают все ходоки группового приказа (в этом же кадре, [`Self::halt_pending_group_mate`]).
        if self.movement.group_walkers.contains(&walker) {
            self.movement.group_halt = true;
        }
```

  В `squad_group.rs`:

```rust
    /// Слот `slot` — ходок группового приказа, а группа уже встала: снять ходьбу на клетке, куда он вошёл (тот же финиш, что у обрыва, без сообщения). `true` — слот снят.
    pub(in crate::level::scene) fn halt_pending_group_mate(&mut self, slot: usize) -> bool {
        if !self.movement.group_halt {
            return false;
        }
        let Some(active) = self.movement.active.get(slot) else {
            return false;
        };
        if !self.movement.group_walkers.contains(&active.index) {
            return false;
        }
        let active = self.movement.active.remove(slot);
        let walker = active.index;
        let hex = active.body.reached_hex().unwrap_or_else(|| self.body(walker).hex);
        if active.run_accuracy {
            self.apply_run_accuracy_fall(walker, active.body.hexes_traveled());
        }
        eprintln!(
            "kdr level {}: body #{walker}: group mate spotted an enemy -- halting at hex {hex} (YOLO squad_group)",
            self.level.name
        );
        self.halt_walk_at_hex(walker, hex, active.body.position(), active.body.facing());
        true
    }
```

  В `advance_active_movement`, в цикле `while slot < …` первой строкой тела:

```rust
            if self.halt_pending_group_mate(slot) {
                continue;
            }
```

- [ ] **Step 4: Мгновенный доход.** В `activity_input_press` заменить строку `let only = …;` на:

```rust
        // YOLO «группа отряда»: двойной щелчок при групповом приказе доводит всю группу.
        let group = self.movement.group_walkers.clone();
        let only = (self.concurrent_orders_on() && group.is_empty()).then_some(self.world.selected);
```

  и внутри цикла — пропуск чужих при групповом приказе:

```rust
            if !group.is_empty() && !group.contains(&active.index) {
                continue;
            }
```

- [ ] **Step 5:** `cargo test -p kdgame --lib --features scene squad_group movement concurrent_orders` — PASS.
- [ ] **Step 6: Commit**

```bash
git add crates/kdgame/src
git commit -m "YOLO группа: заметил врага один — встают все; двойной щелчок доводит всю группу"
```

---

### Task 8: Отложенный конец хода и групповая отмена

**Files:**
- Modify: `crates/kdgame/src/level/scene/tactical/concurrent_orders.rs` (`press_end_turn`)
- Modify: `crates/kdgame/src/level/scene/tactical/undo_move.rs`
- Modify: `crates/kdgame/src/level/scene/state/turn_state.rs` + `load/fresh_scene.rs:303` (`move_undo_group_seq: 0,`)

- [ ] **Step 1: Падающие тесты:**

```rust
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn end_turn_during_a_group_walk_waits_for_everyone() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    scene.press_end_turn();
    assert!(scene.turn.end_turn_deferred, "конец хода отложен");
    run_out(&mut scene);
    scene.rig.takes.clear();
    scene.pump_deferred_end_turn();
    assert!(!scene.turn.end_turn_deferred);
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn undo_rolls_the_whole_group_order_back() {
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, Some(true));
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let before: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    run_out(&mut scene);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyZ);
    let after: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    assert_eq!(after, before, "все вернулись одним нажатием");
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, None);
    done();
}
```

- [ ] **Step 2:** `cargo test -p kdgame --lib --features scene squad_group` — FAIL у обоих.
- [ ] **Step 3: Конец хода.** В `press_end_turn` заменить условие:

```rust
        // YOLO «приказы нескольким бойцам» и «группа отряда»: посреди ходьб конец хода откладывается.
        let parallel = self.concurrent_orders_on() || self.group_walk_in_flight();
        if parallel && !self.concurrent_gate_locked() && self.activity_in_flight() {
```

  (`concurrent_gate_locked` при включённых параллельных приказах равен
  `selection_input_locked` — поведение той опции не меняется.)
- [ ] **Step 4: Групповая отмена.**
  - `TurnState`: поле `pub(in crate::level::scene) move_undo_group_seq: u32,` с doc
    `/// YOLO «группа отряда»: номер последнего группового приказа для снимков отмены ([`MoveUndo::group`]).`
  - `MoveUndo`: поле `pub(in crate::level::scene) group: Option<u32>,` с doc
    `/// Номер группового приказа: снимки с одним номером откатываются вместе.`;
    в `snapshot_for_undo` — `group: None,`.
  - Заменить заглушку `tag_group_undo`:

```rust
    /// Сшить верхние снимки отмены тел `bodies` в один групповой приказ (YOLO «группа отряда»).
    pub(in crate::level::scene) fn tag_group_undo(&mut self, bodies: &[usize]) {
        if bodies.len() < 2 {
            return;
        }
        self.turn.move_undo_group_seq += 1;
        let id = self.turn.move_undo_group_seq;
        for body in bodies {
            if let Some(top) = self.turn.move_undo.get_mut(body).and_then(|stack| stack.last_mut()) {
                top.group = Some(id);
            }
        }
    }
```

  - В `undo_last_move`: вынести всё после успешной проверки (от `if let Some(stack) = …
    stack.pop()` до `eprintln!` включительно) в `fn apply_undo(&mut self, undo: MoveUndo)`;
    выбор тела и групповая ветка:

```rust
        let body = match self.world.selected {
            Some(body) => body,
            // При группе — член группы с самым свежим снимком.
            None => match self
                .world
                .group
                .iter()
                .copied()
                .filter(|body| self.turn.move_undo.get(body).is_some_and(|stack| !stack.is_empty()))
                .max_by_key(|body| self.turn.move_undo[body].last().map(|undo| undo.epoch))
            {
                Some(body) => body,
                None => return false,
            },
        };
        let Some(undo) = …как было… ;
        // Групповой снимок: все тела, чей верхний снимок того же приказа.
        let batch: Vec<MoveUndo> = match undo.group {
            Some(id) => self
                .turn
                .move_undo
                .values()
                .filter_map(|stack| stack.last())
                .filter(|top| top.group == Some(id))
                .cloned()
                .collect(),
            None => vec![undo],
        };
        for undo in &batch {
            if let Some(refusal) = self.undo_refusal(undo) {
                if refusal == UndoRefusal::Sealed {
                    for undo in &batch {
                        self.turn.move_undo.remove(&undo.body);
                    }
                }
                self.post_message(refusal.line());
                return false;
            }
        }
        for undo in batch {
            self.apply_undo(undo);
        }
        true
```

  ⚠️ `undo_refusal` пункт 7 («прежнее место занято»): при групповой отмене место одного может
  быть занято ДРУГИМ членом той же группы, который вернётся с него. Для группового снимка
  проверять занятость, исключив тела `batch` (добавить параметр `ignore: &[usize]` в
  `undo_refusal`; одиночный вызов — `&[]`).
- [ ] **Step 5:** `cargo test -p kdgame --lib --features scene squad_group undo_move concurrent_orders` — PASS.
- [ ] **Step 6: Commit**

```bash
git add crates/kdgame/src
git commit -m "YOLO группа: конец хода ждёт всю группу; отмена хода откатывает групповой приказ целиком"
```

---

### Task 9: R / S / W для группы

**Files:**
- Modify: `crates/kdgame/src/level/scene/tactical/squad_group.rs`
- Modify: `crates/kdgame/src/level/scene/input/events.rs` (`run_native_hotkey`)

- [ ] **Step 1: Падающие тесты:**

```rust
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn stance_keys_change_everyone_in_the_group() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    tap(&mut scene, KeyCode::KeyS);
    assert!(members.iter().all(|&b| scene.body(b).stance.is_crouching()), "S — сели все");
    tap(&mut scene, KeyCode::KeyS);
    assert!(members.iter().all(|&b| !scene.body(b).stance.is_crouching()), "S ещё раз — встали все");
    tap(&mut scene, KeyCode::KeyR);
    assert!(
        members.iter().all(|&b| !scene.body(b).can_run || scene.body(b).gait == movepoints::Gait::Run),
        "R — бегут все, кто умеет"
    );
    tap(&mut scene, KeyCode::KeyS);
    tap(&mut scene, KeyCode::KeyW);
    assert!(members.iter().all(|&b| !scene.body(b).stance.is_crouching()), "W — встали все");
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_a_member_without_points_keeps_his_stance() {
    let (mut scene, members) = trio(true);
    scene.debug_pin_combat_mode(Some(true));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    scene.body_mut(members[2]).current_mp = Some(0);
    tap(&mut scene, KeyCode::KeyS);
    assert!(scene.body(members[0]).stance.is_crouching());
    assert!(!scene.body(members[2]).stance.is_crouching(), "без очков не сел");
    done();
}
```

  Проверить имя поля `can_run` у `PopulationPlacement` (используется в `selection.rs`
  диагностике — `placement.can_run`).
- [ ] **Step 2:** `cargo test -p kdgame --lib --features scene squad_group::stance squad_group::in_combat_a_member_without` — FAIL.
- [ ] **Step 3: Код** — в `squad_group.rs`:

```rust
    /// R/S/W при группе: каждому члену по обычным правилам ([`Self::switch_posture`]: в бою каждый платит свои очки, кому не хватает — без изменений). R: хоть один не бежит — бегут все, иначе все на шаг. S: хоть один стоит — садятся все, иначе встают все. W: встают все. `false` — группы нет, клавишу разбирает одиночный путь.
    pub(in crate::level::scene) fn group_stance_key(&mut self, key: HotKey) -> bool {
        if self.world.group.is_empty() {
            return false;
        }
        if self.player_input_locked() {
            return true;
        }
        let members = self.world.group.clone();
        match key {
            HotKey::Run => {
                let all_run = members
                    .iter()
                    .all(|&body| self.body(body).gait == movepoints::Gait::Run);
                for body in members {
                    if all_run {
                        self.switch_to_stand(body);
                    } else {
                        self.switch_to_run(body);
                    }
                }
            }
            HotKey::Crouch => {
                let any_standing = members
                    .iter()
                    .any(|&body| !self.body(body).stance.is_crouching());
                for body in members {
                    if any_standing {
                        self.switch_to_sit(body);
                    } else {
                        self.switch_to_stand(body);
                    }
                }
            }
            HotKey::StandUp => {
                for body in members {
                    self.switch_to_stand(body);
                }
            }
            _ => return false,
        }
        true
    }
```

  Если `HotKey` не виден из `tactical` через `crate::level::scene::*`, импортировать его путь
  из `input/events.rs` (он объявлен `pub(in crate::level::scene)`).
  В `events.rs` `run_native_hotkey`, первой строкой:

```rust
        // YOLO «группа отряда»: стойки — всей группе.
        if matches!(hotkey, HotKey::Run | HotKey::Crouch | HotKey::StandUp) && self.group_stance_key(hotkey) {
            return;
        }
```

- [ ] **Step 4:** `cargo test -p kdgame --lib --features scene squad_group items_and_stance` — PASS.
- [ ] **Step 5: Commit**

```bash
git add crates/kdgame/src
git commit -m "YOLO группа: R/S/W меняют стойку всей группе, каждый по своим очкам"
```

---

### Task 10: Документация, проверки, сдача

**Files:**
- Modify: `docs/ENGINE-FEATURES.md` (если в нём есть раздел YOLO — строка про группу; `grep -n "concurrent_orders" docs/ENGINE-FEATURES.md`)
- Modify: [список задач](../../notebook-todo.md) (пункт 1 YOLO — пометить «сделано, ждёт проверки владельца»; пункт про параллельные приказы — по итогу Task 0)

- [ ] **Step 1:** Документация по образцу строк `concurrent_orders`.
- [ ] **Step 2: Проверки перед сдачей:**

```bash
cargo test -p kdgame --lib
cargo test -p kdgame --lib --features scene squad_group concurrent_orders undo_move movement selection items_and_stance input keymap
cargo test -p options
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
python3 tools/check_wiring.py
python3 tools/check_layers.py
python3 tools/portmap_gen.py
```

  Ожидание: всё зелёное, `check_wiring` exit 0, `wired=false` в portmap не вырос.
  Проверить вызывающих ключевых функций (память `kdr-check-wiring-is-module-level`):

```bash
grep -rn "select_whole_squad\|toggle_squad_slot_in_group\|order_group_to_hex\|group_stance_key\|prune_squad_group\|close_finished_group_walk\|halt_pending_group_mate\|group_cursor_manager" crates/kdgame/src | grep -v "fn \|tests/"
```

  У каждой — хотя бы один вызывающий вне тестов.
- [ ] **Step 3: Commit**

```bash
git add docs notebook-todo.md crates
git commit -m "YOLO группа отряда: документация и очередь"
```

- [ ] **Step 4: Что увидит владелец** (в отчёт):
  - включить «YOLO mode» и «Выделение отряда группой» на вкладке YOLO;
  - `KDR_GAME_DIR=<папка игры> cargo run -p kdr-game --bin kdrport --release -- -nointro -nofilms -windowed -level h_house`
    (или любая карта с отрядом больше одного);
  - Cmd+A (Mac) / Ctrl+A: все аватарки подсвечены, внизу слева пусто, в ленте «Выделено бойцов: N»;
  - 1, затем Shift+3 — группа из двух;
  - щелчок по дальней клетке — все идут одновременно, встают кучкой вокруг точки;
  - двойной щелчок по ходу — все дошли сразу; R/S/W — стойка меняется у всех; Cmd/Ctrl+Z — все вернулись.
