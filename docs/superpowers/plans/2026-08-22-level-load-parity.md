# Веха `U` — сведение загрузки уровня с оригиналом: план реализации

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** привести расстановку тел, пересадку отряда, полосу загрузки и звуки уровня к поведению
оригинала, доказав каждый шаг исполнением байтов `kdgame.exe`, а не пересказом псевдокода.

**Architecture:** порядок задач продиктован одной опасностью — правка порядка секций сдвигает
ВСЕ жребии на ВСЕХ картах. Поэтому сначала снимок «как сейчас» и две золотые таблицы
(`U0`–`U2`), и только потом правки поведения (`U3`–`U8`). Каждая правка ставится ТЕМ ЖЕ
коммитом, что и её проводка (`docs/06-spec-driven-porting.md` §4).

**Tech Stack:** Rust (пакет `kdgame`), Python 3 + Unicorn + pefile (эмулятор оригинала),
`tools/pe_disasm.py` (дизассемблер), TSV-таблицы в `crates/kdgame/oracle/`.

**Спека:** `docs/superpowers/specs/2026-08-22-level-load-parity.md` — читать целиком до начала.

---

## Правила, обязательные для исполнителя

1. ⛔ **Игру не запускать.** Проверка глазами — владелец. Каждая задача отдаёт список
   «что владелец увидит, какой командой, на какой карте» (он уже есть в спеке §6).
2. ⛔ **Устройство берётся из оригинала.** Док-комментарий начинается с `[ДИЗ]` + адрес,
   данные игры идут после как подтверждение.
3. ⛔ **Упёрся в непрочитанное — остановись и напиши координатору.** «Разумный вариант»
   выбирать запрещено. В задаче `U5` это явный шаг.
4. **Коммит после КАЖДОГО шага-коммита плана**, а не в конце.
5. ⛔ **`CARGO_TARGET_DIR` не задавать.** Полный прогон по дереву — только по слову владельца.
6. `cargo test -p kdgame --lib` гонять в debug, НЕ в release.

## Проверки, которыми заканчивается каждая задача

```bash
cargo test -p kdgame --lib
cargo test -p kdgame --test <бинари по радиусу правки>
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
python3 tools/check_wiring.py          # exit 0
python3 tools/portmap_gen.py           # wired=false не должен расти
```

## Карта файлов

| файл | ответственность | задачи |
|---|---|---|
| `crates/kdgame/tests/logic_population_snapshot.rs` | СОЗДАТЬ. Слепок расстановки по всем картам | `U0` |
| `crates/kdgame/oracle/reference/population_snapshot.tsv` | СОЗДАТЬ. Сам слепок (наш выход, не оригинала) | `U0` |
| `tools/gen_gold_spawn_sections.py` | СОЗДАТЬ. Снять порядок секций исполнением | `U1` |
| `tools/gen_gold_spawn_cell.py` | СОЗДАТЬ. Снять выбор клетки зоны исполнением | `U2` |
| `crates/kdgame/oracle/gold/spawn_section_order.tsv` | СОЗДАТЬ | `U1` |
| `crates/kdgame/oracle/gold/spawn_cell_draw.tsv` | СОЗДАТЬ | `U2` |
| `crates/kdgame/tests/oracle_spawn_sections.rs` | СОЗДАТЬ. Дифф обеих таблиц с портом | `U1`, `U2` |
| `crates/kdgame/src/logic/spawn_runtime.rs` | Расстановка: три прохода по секциям | `U3` |
| `crates/kdgame/src/level/scene.rs` | Порядок «отряд → население», проводка полосы | `U4`, `U7` |
| `crates/kdgame/src/logic/squad.rs` | Посадка прибывшего отряда, три ветки входа | `U5`, `U6` |
| `crates/kdgame/src/level/load_progress.rs` | Полоса расстановки (уже написана, нужен вызывающий) | `U7` |
| `crates/kdgame/src/level/document.rs` | Разбор узла `sound` карты | `U8` |
| `crates/kdgame/oracle/UNWIRED_WAIVERS.md` | Снять долг полосы | `U7` |
| `docs/audit/recon-level-load-tree.md`, `docs/backlog.md` | Правка трёх неверных записей | `U9` |

---

## Задача U0: слепок расстановки «как сейчас»

**Зачем первой:** без него правка `U3` неотличима от поломки.

**Files:**
- Create: `crates/kdgame/tests/logic_population_snapshot.rs`
- Create: `crates/kdgame/oracle/reference/population_snapshot.tsv`

- [ ] **Шаг 1: написать тест, который ПАДАЕТ, потому что файла слепка ещё нет**

Создать `crates/kdgame/tests/logic_population_snapshot.rs`:

```rust
//! Слепок расстановки по всем картам игры: кто, в какой клетке, каким углом, в каком порядке,
//! и где после прохода стоит генератор.
//!
//! ⛔ **Это НАШ выход, а не выход оригинала.** Слепок не доказывает правоту порта ни в одной
//! строке — он ловит только то, что правка сдвинула расстановку там, где её не собирались
//! трогать. Доказательства живут в `crates/kdgame/oracle/gold/` и снимаются исполнением
//! байтов `kdgame.exe` (`crates/kdgame/oracle/EMULATOR-ORACLE.md`).
//!
//! Перезаписать слепок: `KDR_BLESS_SNAPSHOT=1 cargo test -p kdgame --test logic_population_snapshot`.

mod shipped_corpus;

use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy};
use kdgame::shell::Assets;
use std::path::{Path, PathBuf};

/// То же зерно, что у `tests/logic_population.rs`: число само по себе ничего не значит,
/// важно, что слепок и его перепроверка берут ОДНО.
const SNAPSHOT_SEED: u32 = 0xC0FF_EE42;
const SNAPSHOT_PHASE: i32 = 0;
const SNAPSHOT_PATH: &str = "oracle/reference/population_snapshot.tsv";
const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn corpus_available(base: &Path) -> bool {
    if base.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!("KDR_GAME_DIR указывает на {base:?}, а это не установка игры");
    }
    false
}

fn shipped_levels(base: &Path) -> Vec<String> {
    let unpacked = base.join("Data_unpacked");
    let mut levels: Vec<String> = Vec::new();
    for overlay in ["kdr_scripts", "datavz"] {
        for stem in
            shipped_corpus::shipped_stems(&unpacked.join(overlay).join("Scripts/Spawn"), "txt")
        {
            if stem != "ai" {
                levels.push(stem);
            }
        }
    }
    levels.sort();
    levels.dedup();
    levels
}

fn section_name(section: Section) -> &'static str {
    match section {
        Section::People => "people",
        Section::Vehicles => "vehicles",
        Section::Traders => "traders",
    }
}

/// Одна строка слепка на одно поставленное тело плюс строка `=rng` на карту: два жребия,
/// взятые ПОСЛЕ прохода. Они фиксируют, сколько поток потратил, без публичного счётчика.
fn snapshot_text(base: &Path) -> String {
    let assets = Assets::new(base.to_path_buf());
    let mut out = String::from(
        "# СЛЕПОК ПОРТА, не оригинала. Перезапись: KDR_BLESS_SNAPSHOT=1\nlevel\torder\tsection\tperson\thex\tfacing\tteam\tlabel\n",
    );
    for level in shipped_levels(base) {
        let Ok(grid_bytes) = assets.grid_bytes(&level) else {
            continue;
        };
        let Ok(grid) = Grid::parse(&level, &grid_bytes) else {
            continue;
        };
        let Ok(people) = PeopleTables::load(&assets) else {
            continue;
        };
        let Ok(table) = load_spawn_table(&assets, &level) else {
            continue;
        };
        let mut rng = Lehmer::new(SNAPSHOT_SEED);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let population = populate_into(
            &table,
            &grid,
            &people,
            SNAPSHOT_PHASE,
            &mut rng,
            &mut occupied,
        );
        for (order, body) in population.placed.iter().enumerate() {
            out.push_str(&format!(
                "{level}\t{order}\t{}\t{}\t{}\t{:.3}\t{}\t{}\n",
                section_name(body.section),
                body.person,
                body.hex,
                body.facing_degrees,
                body.team,
                body.label
            ));
        }
        let integer_probe = rng.next_below(u32::MAX);
        let real_probe = rng.next_f32();
        out.push_str(&format!(
            "{level}\t=rng\t-\t-\t{integer_probe}\t{real_probe:.9}\t-\t-\n"
        ));
    }
    out
}

#[test]
fn every_shipped_level_seats_exactly_the_bodies_the_snapshot_records() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("skip: файлы игры не подключены");
        return;
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT_PATH);
    let actual = snapshot_text(&base);
    if std::env::var_os("KDR_BLESS_SNAPSHOT").is_some() {
        std::fs::create_dir_all(path.parent().expect("у слепка есть каталог"))
            .expect("создать каталог слепка");
        std::fs::write(&path, &actual).expect("записать слепок");
        eprintln!("слепок перезаписан: {}", path.display());
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("нет слепка {}: {error}", path.display()));
    if expected != actual {
        let expected_lines: Vec<&str> = expected.lines().collect();
        let actual_lines: Vec<&str> = actual.lines().collect();
        for (number, (want, got)) in expected_lines.iter().zip(&actual_lines).enumerate() {
            assert_eq!(want, got, "строка {number} слепка разошлась");
        }
        panic!(
            "слепок разошёлся длиной: было {} строк, стало {}",
            expected_lines.len(),
            actual_lines.len()
        );
    }
}
```

- [ ] **Шаг 2: прогнать и убедиться, что тест ПАДАЕТ**

```bash
cargo test -p kdgame --test logic_population_snapshot
```

Ожидаемо: `нет слепка …/oracle/reference/population_snapshot.tsv`.

- [ ] **Шаг 3: снять слепок**

```bash
KDR_BLESS_SNAPSHOT=1 cargo test -p kdgame --test logic_population_snapshot
```

- [ ] **Шаг 4: прогнать ещё раз — теперь зелено, и дважды подряд**

```bash
cargo test -p kdgame --test logic_population_snapshot
cargo test -p kdgame --test logic_population_snapshot
```

Оба прогона PASS. Второй важен: он ловит недетерминированность (обход каталога, порядок ключей).

- [ ] **Шаг 5: коммит**

```bash
git add crates/kdgame/tests/logic_population_snapshot.rs crates/kdgame/oracle/reference/population_snapshot.tsv
git commit -m "U0: слепок расстановки по всем картам — страховка перед правкой порядка секций"
```

---

## Задача U1: золотая таблица — порядок трёх секций

**Files:**
- Create: `tools/gen_gold_spawn_sections.py`
- Create: `crates/kdgame/oracle/gold/spawn_section_order.tsv`
- Create: `crates/kdgame/tests/oracle_spawn_sections.rs`

- [ ] **Шаг 1: убедиться, что эмулятор жив**

```bash
.venv-emu/bin/python tools/emu_oracle.py --selftest
```

Ожидаемо: три функции сходятся. Если `.venv-emu` нет:
`python3 -m venv .venv-emu && .venv-emu/bin/pip install unicorn pefile`.

- [ ] **Шаг 2: написать генератор**

Создать `tools/gen_gold_spawn_sections.py`:

```python
#!/usr/bin/env python3
"""Снять ПОРЯДОК ТРЁХ СЕКЦИЙ расстановки, ИСПОЛНИВ байты `kdgame.exe`.

Ради чего. Порт до сих пор обходил таблицу расстановки в порядке СТРОК ФАЙЛА, а в файлах игры
секции лежат «люди, техника, торговцы». Дизассемблер показывает обратное (`0x549C89`,
`0x549C93`, `0x549C9D`), но утверждение «код зовёт их именно в этом порядке» — это ровно тот
класс, который чтением не закрывается: пересказ выглядит правдоподобно в обе стороны.

Здесь три загрузчика секций ЗАГЛУШЕНЫ. Заглушка ничего не делает, только записывает, кого
позвали, и возвращает управление. В таблицу попадает порядок вызовов, снятый исполнением.

    .venv-emu/bin/python tools/gen_gold_spawn_sections.py
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import Emulator  # noqa: E402

OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/kdgame/oracle/gold/spawn_section_order.tsv"
)

# Хвост `sub_549BC0`: три `call` подряд, каждый — своя секция.
SECTIONS = {
    0x54E3B0: "vehicles",
    0x54C000: "people",
    0x54D270: "traders",
}
SPAWN_ZONES = 0x549BC0
# Диапазон, внутри которого лежат три вызова; за ним начинается хвост,
# которому нужны структуры, которых в эмуляторе нет.
FIRST_CALL = 0x549C89
AFTER_LAST_CALL = 0x549CA2


def main() -> int:
    emu = Emulator()
    order: list[str] = []

    def make_stub(name: str):
        def stub(machine: Emulator) -> int:
            order.append(name)
            return 0

        return stub

    for address, name in SECTIONS.items():
        emu.stub(address, make_stub(name))

    emu.run(start=FIRST_CALL, stop=AFTER_LAST_CALL, regs={}, stack=[0, 0, 0, 0])

    OUT.parent.mkdir(parents=True, exist_ok=True)
    with OUT.open("w", encoding="utf-8") as handle:
        handle.write("# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_spawn_sections.py\n")
        handle.write("position\tsection\tcall_site\n")
        for position, name in enumerate(order):
            site = next(hex(a) for a, n in SECTIONS.items() if n == name)
            handle.write(f"{position}\t{name}\t{site}\n")
    print(f"{OUT}: {order}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
```

- [ ] **Шаг 3: снять таблицу**

```bash
.venv-emu/bin/python tools/gen_gold_spawn_sections.py
cat crates/kdgame/oracle/gold/spawn_section_order.tsv
```

Ожидаемо: три строки — `0 vehicles`, `1 people`, `2 traders`.

⛔ Если таблица вышла ПУСТОЙ или порядок другой — **остановиться и написать координатору**.
Пустая таблица означает, что вызовы не исполнились (не тот диапазон), и подгонять диапазон
«пока не сойдётся с ожиданием» запрещено: это подгонка доказательства под гипотезу.

- [ ] **Шаг 4: написать дифф-тест (сейчас он ПАДАЕТ — порт идёт по файлу)**

Создать `crates/kdgame/tests/oracle_spawn_sections.rs`:

```rust
//! Дифф расстановки с ИСПОЛНЕНИЕМ байтов оригинала: порядок трёх секций и выбор клетки зоны.
//! Таблицы снимает `tools/gen_gold_spawn_sections.py` и `tools/gen_gold_spawn_cell.py`.

use std::path::Path;

fn gold(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/gold")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("нет таблицы {}: {error}", path.display()))
}

/// Порядок, в котором ОРИГИНАЛ обходит секции, снятый заглушками: техника, люди, торговцы.
#[test]
fn the_original_seats_vehicles_then_people_then_traders() {
    let table = gold("spawn_section_order.tsv");
    let order: Vec<&str> = table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.split('\t').nth(1).expect("колонка section"))
        .collect();
    assert_eq!(order, vec!["vehicles", "people", "traders"]);
}

/// И тот же порядок в порту: список секций, который перебирает расстановка, — не порядок
/// строк файла, а порядок вызовов оригинала.
#[test]
fn the_port_walks_the_sections_in_the_original_order() {
    use kdgame::logic::spawn::Section;
    use kdgame::logic::spawn_runtime::SECTION_ORDER;

    let table = gold("spawn_section_order.tsv");
    let expected: Vec<&str> = table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.split('\t').nth(1).expect("колонка section"))
        .collect();
    let ours: Vec<&str> = SECTION_ORDER
        .iter()
        .map(|section| match section {
            Section::People => "people",
            Section::Vehicles => "vehicles",
            Section::Traders => "traders",
        })
        .collect();
    assert_eq!(ours, expected);
}
```

- [ ] **Шаг 5: прогнать — первый тест PASS, второй не компилируется**

```bash
cargo test -p kdgame --test oracle_spawn_sections
```

Ожидаемо: ошибка сборки `cannot find value SECTION_ORDER` — константы ещё нет. Это и есть
красный тест задачи `U3`.

- [ ] **Шаг 6: коммит**

```bash
git add tools/gen_gold_spawn_sections.py crates/kdgame/oracle/gold/spawn_section_order.tsv crates/kdgame/tests/oracle_spawn_sections.rs
git commit -m "U1: порядок секций расстановки снят исполнением байтов оригинала"
```

---

## Задача U2: золотая таблица — выбор клетки зоны

**Files:**
- Create: `tools/gen_gold_spawn_cell.py`
- Create: `crates/kdgame/oracle/gold/spawn_cell_draw.tsv`
- Modify: `crates/kdgame/tests/oracle_spawn_sections.rs`

- [ ] **Шаг 1: прочитать функцию своими глазами, до всякой эмуляции**

```bash
python3 tools/pe_disasm.py ~/.cache/kdr-recon/kdgame/bin/kdgame.exe 0x515B80 0x515C40
```

Выписать в блокнот: где цикл `N` попыток, где сплошной перебор, каким вызовом берётся
случайное число, каким слотом проверяется годность клетки. Дерево (`5а`) утверждает: ровно `N`
случайных попыток, затем перебор по порядку; максимум `2N` проверок.

- [ ] **Шаг 2: написать генератор**

Создать `tools/gen_gold_spawn_cell.py`:

```python
#!/usr/bin/env python3
"""Снять ВЫБОР КЛЕТКИ ЗОНЫ (`sub_515B80`, слот 8 `EntityBuilder`), ИСПОЛНИВ байты `kdgame.exe`.

Ради чего. От этой функции зависит и то, какая клетка кому достанется, и то, сколько бросков
уходит из генератора, — то есть ВСЁ, что читает числа следом. Порт написан по дизассемблеру
(`logic::spawn_runtime::draw_free_hex`), и до сих пор его правота держалась нашим чтением.

Как снимается. Зона выкладывается в свободную страницу памяти как вектор из `count` записей.
Предикат «клетка годится» (слот 9, `sub_517320` → `sub_55CB70`) заглушён: он записывает
клетку, которую у него спросили, и отвечает по заранее заданному списку ответов. Так в таблицу
попадает ПОСЛЕДОВАТЕЛЬНОСТЬ опрошенных клеток — то, что чтением не доказывается.

Три набора:
  * все ответы «занято» — видно ровно N случайных попыток и следом полный перебор;
  * годна k-я клетка — видно ранний выход;
  * зона из одной клетки — видно, тратится ли жребий (`sub_50B750` при span==0 выходит до
    генератора, и от этого зависит вся арифметика потока).

    .venv-emu/bin/python tools/gen_gold_spawn_cell.py
"""
```

⛔ **Тело генератора пишется ПОСЛЕ шага 1 и по его результату.** Расположение аргументов
(вектор зоны, приёмник результата, код габарита) снимается дизассемблером, а не угадывается.
Если после шага 1 непонятно, где лежит вектор зоны, — **остановиться и написать
координатору**: это непрочитанный участок, а не место для «разумного варианта».

- [ ] **Шаг 3: снять таблицу и убедиться, что она осмысленна**

```bash
.venv-emu/bin/python tools/gen_gold_spawn_cell.py
head -20 crates/kdgame/oracle/gold/spawn_cell_draw.tsv
```

Проверка на глаз: в наборе «всё занято» число опрошенных клеток равно `2N`, из них первые
`N` — в случайном порядке с повторами, вторые `N` — строго по возрастанию.

- [ ] **Шаг 4: дописать в `crates/kdgame/tests/oracle_spawn_sections.rs` дифф с портом**

```rust
/// Тот же жребий у порта: `draw_free_hex` опрашивает клетки ровно в том порядке, в каком их
/// опрашивает оригинал, — при одном и том же состоянии генератора.
#[test]
fn the_port_probes_the_same_zone_cells_in_the_same_order() {
    use kdgame::logic::rng::Lehmer;
    use kdgame::logic::spawn_runtime::probe_order_for_tests;

    let table = gold("spawn_cell_draw.tsv");
    for case in table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
        .filter(|line| !line.trim().is_empty())
    {
        let mut columns = case.split('\t');
        let seed: u32 = columns.next().expect("seed").parse().expect("seed — число");
        let count: usize = columns.next().expect("count").parse().expect("count — число");
        let free: usize = columns.next().expect("free").parse().expect("free — число");
        let expected: Vec<usize> = columns
            .next()
            .expect("probes")
            .split(',')
            .filter(|value| !value.is_empty())
            .map(|value| value.parse().expect("probe — число"))
            .collect();
        let mut rng = Lehmer::with_states(seed, seed);
        let ours = probe_order_for_tests(count, free, &mut rng);
        assert_eq!(ours, expected, "seed {seed}, зона {count} клеток");
    }
}
```

- [ ] **Шаг 5: добавить в порт наблюдаемую точку, которой тест меряет порядок опроса**

В `crates/kdgame/src/logic/spawn_runtime.rs` рядом с `draw_free_hex` (строка ~427):

```rust
/// Последовательность клеток, которую [`draw_free_hex`] опрашивает на синтетической зоне из
/// `count` клеток, где годной считается только `free` — ровно то, что снимает золотая таблица
/// `spawn_cell_draw.tsv` заглушкой предиката оригинала (`0x515B80`, слот 9).
///
/// Существует ради дифф-теста: сам `draw_free_hex` отдаёт только ИТОГ, а расходится с
/// оригиналом в первую очередь ПОРЯДОК опроса и число потраченных жребиев.
#[must_use]
pub fn probe_order_for_tests(count: usize, free: usize, rng: &mut Lehmer) -> Vec<usize> {
    let mut probes = Vec::new();
    let draws = u32::try_from(count).unwrap_or(u32::MAX);
    for _ in 0..count {
        let hex = rng.next_below(draws) as usize;
        probes.push(hex);
        if hex == free {
            return probes;
        }
    }
    for hex in 0..count {
        probes.push(hex);
        if hex == free {
            return probes;
        }
    }
    probes
}
```

- [ ] **Шаг 6: прогнать дифф**

```bash
cargo test -p kdgame --test oracle_spawn_sections
```

Ожидаемо: `the_port_probes_the_same_zone_cells_in_the_same_order` PASS,
`the_port_walks_the_sections_in_the_original_order` всё ещё не собирается (это `U3`).
Если первый упал — расходится ЖРЕБИЙ, и это находка важнее всей вехи: остановиться и
написать координатору.

- [ ] **Шаг 7: коммит**

```bash
git add tools/gen_gold_spawn_cell.py crates/kdgame/oracle/gold/spawn_cell_draw.tsv crates/kdgame/tests/oracle_spawn_sections.rs crates/kdgame/src/logic/spawn_runtime.rs
git commit -m "U2: выбор клетки зоны снят исполнением байтов оригинала и сверен с портом"
```

---

## Задача U3: порядок секций в порту + разбор поломки ботов

⛔ **Эта правка уже писалась 2026-08-21 и была ОТКАЧЕНА**: она останавливает всех ботов
`china_town` (0 из 5 на шести зёрнах). Разбор — `docs/history/2026-08-21-vehicle-footprint-and-shared-rand.md` §3в.
**REQUIRED SUB-SKILL: superpowers:systematic-debugging** на шагах 4–6.

**Files:**
- Modify: `crates/kdgame/src/logic/spawn_runtime.rs` (`populate_with_rules`, строка ~813)
- Modify: `crates/kdgame/oracle/reference/population_snapshot.tsv` (пересъёмка)

- [ ] **Шаг 1: ввести порядок секций как константу**

В `crates/kdgame/src/logic/spawn_runtime.rs`, рядом с `populate_with_rules`:

```rust
/// Порядок, в котором расстановка обходит секции таблицы — **техника, люди, торговцы**.
///
/// `[ДИЗ]` хвост `sub_549BC0`: три вызова подряд, `0x549C89 call 0x54E3B0` (техника),
/// `0x549C93 call 0x54C000` (люди), `0x549C9D call 0x54D270` (торговцы). Порядок держится
/// ИСПОЛНЕНИЕМ, а не чтением: `crates/kdgame/oracle/gold/spawn_section_order.tsv` снята
/// заглушками этих трёх адресов.
///
/// `[ДАН]` в файлах игры секции лежат в ОБРАТНОМ порядке (люди, техника, торговцы), и до
/// 2026-08-22 порт шёл по файлу. Разница видна там, где машина и человек делят зону: техника
/// проверяет годность на весь свой след, поэтому севшая первой она забирает другие клетки.
pub const SECTION_ORDER: [Section; 3] = [Section::Vehicles, Section::People, Section::Traders];
```

- [ ] **Шаг 2: обойти таблицу тремя проходами**

В `populate_with_rules` заменить внешний цикл

```rust
    for entry in &table.entries {
```

на

```rust
    for section in SECTION_ORDER {
        for entry in table.entries.iter().filter(|entry| entry.section == section) {
```

и закрыть вторую скобку в конце цикла (перед `Population {`). Тело цикла не менять.
Порядок строк ВНУТРИ секции остаётся прямым — `[ДИЗ]` `v156 = ++v12` в теле каждого загрузчика.

- [ ] **Шаг 3: прогнать дифф порядка**

```bash
cargo test -p kdgame --test oracle_spawn_sections
```

Ожидаемо: все три теста PASS.

- [ ] **Шаг 4: посмотреть, ЧТО именно сдвинулось, а не сразу пересъёмку**

```bash
cargo test -p kdgame --test logic_population_snapshot 2>&1 | head -40
```

Выписать в `docs/history/2026-08-22-section-order.md`: сколько карт сдвинулось, сколько тел
поменяло клетку, появились ли тела, которые ПЕРЕСТАЛИ садиться (строк стало меньше).
Тело, переставшее садиться, — не «сдвиг», а потеря, и её надо объяснить до пересъёмки.

- [ ] **Шаг 5: воспроизвести поломку ботов**

```bash
cargo test -p kdgame --lib -- a_real_civilian_turn_on_china_town_walks_the_bots_and_ends --nocapture
```

Если тест красный — **не чинить наугад**. Записать в тот же разбор четыре числа:
сколько ботов на карте, сколько сдвинулось, сколько имеют путь, сколько очков хода.

- [ ] **Шаг 6: найти причину — четыре гипотезы, каждая проверяется одним прогоном**

| гипотеза | проверка |
|---|---|
| техника заняла клетки, из которых боты выходили | сравнить занятость клеток бота до и после правки в разборе шага 4 |
| бот стоит В следе техники и считает себя запертым | напечатать `Occupancy` вокруг каждого бота |
| сдвинулся генератор, и боты получили другие цели | прогнать с `-rngseed` на шести зёрнах, как в откаченной правке |
| дефект был и раньше, а порядок только его обнажил | прогнать тот же тест на `git stash`, вручную заняв те же клетки |

⛔ Пока причина не названа одним предложением с числом — **не коммитить и написать
координатору**. Правка, чьё последствие не объяснено, откатывается второй раз.

- [ ] **Шаг 7: пересъёмка слепка и коммит**

```bash
KDR_BLESS_SNAPSHOT=1 cargo test -p kdgame --test logic_population_snapshot
cargo test -p kdgame --lib
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
python3 tools/check_wiring.py && python3 tools/portmap_gen.py
git add crates/kdgame/src/logic/spawn_runtime.rs crates/kdgame/oracle/reference/population_snapshot.tsv docs/history/2026-08-22-section-order.md
git commit -m "U3: расстановка идёт тремя проходами — техника, люди, торговцы"
```

**Что владелец увидит:** `-level h_house` — оба автобуса на месте, спецназ у второго автобуса.

---

## Задача U4: отряд садится ДО населения

**Files:**
- Modify: `crates/kdgame/src/level/scene.rs:20441-20501` (`load_population`)

- [ ] **Шаг 1: написать красный тест**

В `crates/kdgame/tests/logic_population.rs` дописать:

```rust
/// Пересаженный отряд занимает клетки ПЕРЕД проходом расстановки — `[ДИЗ]` `sub_54DD60`:
/// событие 1 (`0x54E267`, `UsualLevelEnter` = пересадка) уходит на шину РАНЬШЕ, чем
/// `0x54E294 call 0x549BC0` (сама расстановка). Значит, население садится ВОКРУГ отряда, а не
/// отряд в остатки.
///
/// Признак, по которому это видно снаружи: если отряд сажают первым, то в клетке, которую он
/// занял, не может оказаться тела из таблицы расстановки — при ЛЮБОМ зерне.
#[test]
fn a_carried_squad_takes_its_hexes_before_the_population_is_seated() {
    // тест пишется по образцу `a_scripted_spawn_never_lands_on_a_hex_the_load_pass_already_claimed`
    // (тот же файл): грузится карта с известной точкой входа, отряд подаётся через `Incoming`,
    // и проверяется, что ни одна клетка отряда не встречается среди клеток населения.
}
```

⛔ Тело теста дописывается по образцу соседнего теста
`a_scripted_spawn_never_lands_on_a_hex_the_load_pass_already_claimed`
(`crates/kdgame/tests/logic_population.rs:324`) — он уже умеет собирать `Incoming` и грузить
сцену настоящим путём. Списывать оттуда, а не изобретать свой способ.

- [ ] **Шаг 2: прогнать — тест падает**

```bash
cargo test -p kdgame --test logic_population -- a_carried_squad_takes_its_hexes_before
```

- [ ] **Шаг 3: поменять порядок в `load_population`**

Найти место:

```bash
rg -n "let this_phase = match scripted_sys_id" crates/kdgame/src/level/scene.rs
```

Заменить блок «сначала расстановка, потом посадка отряда» на обратный:

```rust
    // ⭐ `[ДИЗ]` `sub_54DD60`: событие 1 — пересадка отряда (`0x54E267`) — уходит на шину
    // РАНЬШЕ, чем `0x54E294 call 0x549BC0`, то есть раньше самой расстановки. Значит,
    // прибывший отряд занимает свои клетки первым, а население садится вокруг него.
    // До 2026-08-22 порт делал наоборот, и отряду доставались остатки.
    let landed: Vec<PlacedCharacter> = match incoming {
        Some(value) => {
            let landing_hexes = value
                .landing_point
                .map(|point| CrossingPoints::from_grid(grid).hexes(point).to_vec())
                .unwrap_or_default();
            squad::land(&value.squad, grid, &landing_hexes, &mut occupied, rng)
        }
        None => Vec::new(),
    };
    let squad_landed = landed.len();
    let this_phase = match scripted_sys_id {
        Some(sys_id) => spawn_by_sys_id(&table, grid, &people, sys_id, rng, &mut occupied),
        None => populate_into_with_difficulty(
            &table,
            grid,
            &people,
            phase,
            rng,
            &mut occupied,
            difficulty,
        ),
    };
    for problem in &this_phase.problems {
        diagnostics.insert(format!("population: {problem}"));
    }
    let trader_stock_all: BTreeMap<usize, Vec<crate::logic::trade::StockEntry>> =
        this_phase.trader_stock;
    let all_placed: Vec<PlacedCharacter> = this_phase.placed;

    let squad = match incoming {
        Some(value) => value.squad.clone(),
        None => Squad::form(&all_placed),
    };
    // Список тел: сначала прибывший отряд (он и существовал раньше), потом население карты.
    // Ключи `trader_stock` считаются по НОВОМУ индексу — торговец никогда не приезжает с
    // отрядом, поэтому сдвиг у всех один и тот же: длина отряда плюс выброшенные строки
    // «свой» из таблицы.
    let mut trader_stock: BTreeMap<usize, Vec<crate::logic::trade::StockEntry>> = BTreeMap::new();
    let mut placed_bodies: Vec<PlacedCharacter> =
        Vec::with_capacity(landed.len() + all_placed.len());
    placed_bodies.extend(landed);
    for (old_index, body) in all_placed.into_iter().enumerate() {
        if incoming.is_some() && Squad::is_member(&body) {
            continue;
        }
        if let Some(stock) = trader_stock_all.get(&old_index) {
            trader_stock.insert(placed_bodies.len(), stock.clone());
        }
        placed_bodies.push(body);
    }
```

- [ ] **Шаг 4: прогнать тест и соседей**

```bash
cargo test -p kdgame --test logic_population
cargo test -p kdgame --test logic_trade_screen --test logic_transitions
cargo test -p kdgame --lib
```

⚠️ `logic_trade_screen` обязателен: он ходит к торговцу по индексу, а индексы здесь
пересчитываются.

- [ ] **Шаг 5: пересъёмка слепка и коммит**

```bash
KDR_BLESS_SNAPSHOT=1 cargo test -p kdgame --test logic_population_snapshot
git add crates/kdgame/src/level/scene.rs crates/kdgame/tests/logic_population.rs crates/kdgame/oracle/reference/population_snapshot.tsv
git commit -m "U4: прибывший отряд занимает клетки до расстановки — [ДИЗ] 0x54E267 против 0x54E294"
```

---

## Задача U5: прибывшему бойцу клетка жребием и угол жребием

**Files:**
- Modify: `crates/kdgame/src/logic/squad.rs:415` (`land`)
- Modify: `crates/kdgame/src/level/scene.rs` (вызов `land` уже получил `rng` в `U4`)

- [ ] **Шаг 1: снять УГОЛ дизассемблером — без этого шага задача не начинается**

```bash
python3 tools/pe_disasm.py ~/.cache/kdr-recon/kdgame/bin/kdgame.exe 0x5107C0 0x510A20 > /tmp/level-enter.asm
rg -n "call 0x515b80|call 0x517360|call 0x50b750|call 0x510c20|call 0x510be0" /tmp/level-enter.asm
```

Выписать: каким вызовом берётся угол, на каком диапазоне, целочисленным потоком или
вещественным, и в каком порядке относительно выбора клетки.

⛔ **Если из дизассемблера угол не читается однозначно — остановиться и написать
координатору.** Поставить «разумные» 12 часов или `[0, 2π)` запрещено: у порта уже есть
ровно такой долг («угол 0° — a fixed, explicit default, not a measured fact»), и заменять
одну выдумку другой смысла нет.

- [ ] **Шаг 2: красный тест на клетку**

В `crates/kdgame/src/logic/squad.rs`, в блоке `#[cfg(test)] mod tests`:

```rust
    /// Прибывший боец получает клетку ТЕМ ЖЕ жребием, что и любое другое тело: `sub_5107C0`
    /// зовёт слот 8 фабрики (`sub_515B80`), а не «первую свободную по порядку».
    ///
    /// Проверяется наблюдаемым следствием: на зоне из многих свободных клеток два разных
    /// состояния генератора дают РАЗНЫЕ клетки. Порядковая выдача дала бы одну и ту же.
    #[test]
    fn a_landing_member_draws_its_hex_instead_of_taking_the_first_free_one() {
        let grid = test_grid_with_hexes(64);
        let squad = squad_of(1);
        let landing: Vec<usize> = (0..64).collect();

        let mut first = Lehmer::with_states(1, 1);
        let mut occupied_a = Occupancy::new(grid.hexes.len());
        let a = land(&squad, &grid, &landing, &mut occupied_a, &mut first);

        let mut second = Lehmer::with_states(999_331, 999_331);
        let mut occupied_b = Occupancy::new(grid.hexes.len());
        let b = land(&squad, &grid, &landing, &mut occupied_b, &mut second);

        assert_ne!(
            a[0].hex, b[0].hex,
            "клетка прибывшего бойца не зависит от генератора — значит, жребия нет"
        );
    }
```

⚠️ `test_grid_with_hexes` и `squad_of` — вспомогательные функции этого же тестового модуля;
если их нет, написать по образцу соседних тестов файла.

- [ ] **Шаг 3: прогнать — падает**

```bash
cargo test -p kdgame --lib -- squad::tests::a_landing_member_draws_its_hex
```

- [ ] **Шаг 4: переписать `land`**

```rust
/// Сажает отряд на карту так же, как это делает `sub_5107C0`: клетка выбирается ЖРЕБИЕМ через
/// тот же слот 8 фабрики (`sub_515B80` ≙ [`crate::logic::spawn_runtime::draw_free_hex`]), а не
/// берётся первой свободной по порядку.
///
/// `[ДИЗ]` `sub_5107C0..0x510A1E`: сущностей эта ветка не создаёт вовсе — она РАЗМЕЩАЕТ уже
/// существующие тела: выбор клетки, угол, постановка (слот 11, `sub_517360`).
///
/// Клетки-кандидаты — `landing_hexes` (точка входа карты); пустой список означает, что точки
/// входа нет, и тогда кандидатом становится вся сетка, как и прежде.
pub fn land(
    squad: &Squad,
    grid: &Grid,
    landing_hexes: &[usize],
    occupied: &mut Occupancy,
    rng: &mut Lehmer,
) -> Vec<PlacedCharacter> {
```

и в теле заменить порядковую выдачу на

```rust
    let candidates: Vec<usize> = if landing_hexes.is_empty() {
        (0..grid.hexes.len()).collect()
    } else {
        landing_hexes.to_vec()
    };
    let mut hexes: Vec<usize> = Vec::with_capacity(squad.len());
    for _ in 0..squad.len() {
        // Тот же жребий, что и у населения: N случайных попыток, затем сплошной перебор.
        let Some(hex) = crate::logic::spawn_runtime::draw_free_hex(&candidates, occupied, rng, grid, 0)
        else {
            break;
        };
        occupied.claim(hex);
        hexes.push(hex);
    }
    if hexes.len() < squad.len() {
        let anchor = centroid(grid, landing_hexes);
        let borrowed = nearest_unclaimed_hexes(grid, anchor, occupied, squad.len() - hexes.len());
        for &hex in &borrowed {
            occupied.claim(hex);
        }
        hexes.extend(borrowed);
    }
```

`draw_free_hex` сделать `pub(crate)` в `spawn_runtime.rs`.

- [ ] **Шаг 5: угол — ровно тем жребием, который снят на шаге 1**

Заменить `facing_degrees: 0.0` на выражение, выписанное из дизассемблера, и в
док-комментарии `PlacedCharacter::facing_degrees` этого места процитировать адрес.

- [ ] **Шаг 6: прогнать и коммит**

```bash
cargo test -p kdgame --lib
cargo test -p kdgame --test logic_population --test logic_transitions
KDR_BLESS_SNAPSHOT=1 cargo test -p kdgame --test logic_population_snapshot
git add crates/kdgame/src/logic/squad.rs crates/kdgame/src/logic/spawn_runtime.rs crates/kdgame/src/level/scene.rs crates/kdgame/oracle/reference/population_snapshot.tsv
git commit -m "U5: прибывший боец получает клетку и угол жребием, как sub_5107C0"
```

**Что владелец увидит:** переход `h_house` → `china_town`: бойцы стоят у точки входа
кучно, но смотрят в разные стороны, а не все в одну.

---

## Задача U6: три ветки входа на карту

**Files:**
- Modify: `crates/kdgame/src/logic/squad.rs` (новая `enter_level`)
- Modify: `crates/kdgame/src/level/scene.rs` (вызов перед посадкой отряда)

- [ ] **Шаг 1: красный тест на три ветки**

В `crates/kdgame/src/logic/squad.rs`, `#[cfg(test)] mod tests`:

```rust
    /// `[ДИЗ]` `sub_5107C0`: три развилки, и различает их СПИСОК ТОЧЕК ВХОДА.
    ///
    /// * список пуст = новая игра → сносятся ВСЕ тела, включая игрока (отряд потом ставит
    ///   обычная расстановка);
    /// * список непуст и эпизод сменился → чистится список посещённых уровней и удаляются
    ///   все, кто не в команде игрока;
    /// * список непуст, эпизод тот же → сразу к пересадке.
    #[test]
    fn an_empty_entry_point_list_means_a_new_game_and_wipes_everybody() {
        let outcome = enter_level(&EnterRequest {
            entry_points: Vec::new(),
            episode_changed: false,
        });
        assert_eq!(outcome, EnterOutcome::WipeEverybody);
    }

    #[test]
    fn a_changed_episode_drops_everybody_outside_the_players_team() {
        let outcome = enter_level(&EnterRequest {
            entry_points: vec![7],
            episode_changed: true,
        });
        assert_eq!(outcome, EnterOutcome::KeepPlayerTeamOnly { clear_visited: true });
    }

    #[test]
    fn the_same_episode_only_transplants() {
        let outcome = enter_level(&EnterRequest {
            entry_points: vec![7],
            episode_changed: false,
        });
        assert_eq!(outcome, EnterOutcome::Transplant);
    }
```

- [ ] **Шаг 2: прогнать — не собирается (типов нет)**

```bash
cargo test -p kdgame --lib -- squad::tests::an_empty_entry_point_list
```

- [ ] **Шаг 3: написать три ветки**

В `crates/kdgame/src/logic/squad.rs`:

```rust
/// Чем определяется, что произойдёт с телами при заходе на карту — `[ДИЗ]` `sub_5107C0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnterRequest {
    /// Клетки точки входа, через которую пришли. **Пустой список = новая игра** — это и есть
    /// признак, по которому оригинал отличает старт от перехода `[ДИЗ 0x54E1C7]`.
    pub entry_points: Vec<usize>,
    /// Сменился ли эпизод: `dword_70FD6C != episode` в payload события 1.
    pub episode_changed: bool,
}

/// Что делает заход с уже существующими телами.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnterOutcome {
    /// Новая игра: удаляются ВСЕ, включая игрока. Отряд после этого ставит обычная
    /// расстановка из таблицы уровня, а не пересадка.
    WipeEverybody,
    /// Смена эпизода: остаются только тела команды игрока; список посещённых уровней чистится.
    KeepPlayerTeamOnly { clear_visited: bool },
    /// Тот же эпизод: тела команды игрока пересаживаются как есть.
    Transplant,
}

/// ≙ `sub_5107C0` — развилка захода на карту.
///
/// `[ДИЗ]` `0x5107C0..0x510A1E`, разобрана шагом `T3` вехи `T`
/// (`docs/audit/recon-level-load-tree.md`, раздел 5б). Ни одного `operator new` в теле:
/// эта ветка ничего не создаёт, она только удаляет и размещает.
#[must_use]
pub fn enter_level(request: &EnterRequest) -> EnterOutcome {
    if request.entry_points.is_empty() {
        return EnterOutcome::WipeEverybody;
    }
    if request.episode_changed {
        return EnterOutcome::KeepPlayerTeamOnly { clear_visited: true };
    }
    EnterOutcome::Transplant
}
```

- [ ] **Шаг 4: провести — ТЕМ ЖЕ коммитом**

В `crates/kdgame/src/level/scene.rs`, в `load_population`, перед посадкой отряда (блок из
`U4`): позвать `squad::enter_level` и по результату решить, сажать ли отряд вообще
(`WipeEverybody` — не сажать, отряд придёт из таблицы), фильтровать ли население
(`KeepPlayerTeamOnly`) и чистить ли посещённые уровни через `crate::logic::campaign::with`.

⛔ Без этого шага коммит делать НЕЛЬЗЯ: модуль без вызывающего — это ровно тот дефект, из-за
которого заведён `docs/06-spec-driven-porting.md`.

- [ ] **Шаг 5: прогнать и коммит**

```bash
cargo test -p kdgame --lib
cargo test -p kdgame --test logic_transitions --test logic_population
python3 tools/check_wiring.py && python3 tools/portmap_gen.py
git add crates/kdgame/src/logic/squad.rs crates/kdgame/src/level/scene.rs
git commit -m "U6: три ветки захода на карту — новая игра, смена эпизода, пересадка"
```

---

## Задача U7: проводка полосы расстановки

Модуль написан и доказан золотой таблицей ещё 2026-08-15, но **у него нет ни одного
вызывающего**: `LogicStage` не упоминается нигде вне своего файла, а долг записан в
`crates/kdgame/oracle/UNWIRED_WAIVERS.md`.

**Files:**
- Modify: `crates/kdgame/src/level/scene.rs` (`load_population` и её вызывающий)
- Modify: `crates/kdgame/oracle/UNWIRED_WAIVERS.md`

- [ ] **Шаг 1: красный тест — событиями, а не вызовом функции**

В `crates/kdgame/src/level/scene.rs`, в тестовом модуле:

```rust
    /// Полоса второй половины загрузки едет по одному шагу на КАЖДОЕ поставленное тело —
    /// `[ДИЗ]` `sub_510530`, событие 3. До 2026-08-22 весь `LogicStage` не звался ниоткуда.
    ///
    /// Тест смотрит на приёмник полосы, а не на функцию: загружается настоящая карта, и
    /// собирается список долей, которые приёмник получил на шаге расстановки.
    #[test]
    fn loading_a_level_moves_the_spawn_bar_once_per_seated_body() {
        let mut logic_fractions: Vec<f32> = Vec::new();
        let Some(scene) = real_level_with_logic_progress(CIVIL_LEVEL, &mut logic_fractions) else {
            return;
        };
        let seated = scene.population_placements().len();
        assert!(seated > 0, "карта должна кого-то посадить");
        assert_eq!(
            logic_fractions.len(),
            seated,
            "на каждое тело — ровно один шаг полосы"
        );
        for pair in logic_fractions.windows(2) {
            assert!(pair[1] >= pair[0], "полоса не должна ехать назад");
        }
    }
```

⚠️ `real_level_with_logic_progress` — новый помощник тестового модуля по образцу
существующего `real_level`; он передаёт НЕ-пустой приёмник вместо `ignore_load_progress`.

- [ ] **Шаг 2: прогнать — падает**

```bash
cargo test -p kdgame --lib -- loading_a_level_moves_the_spawn_bar_once_per_seated_body
```

- [ ] **Шаг 3: провести полосу**

1. добавить `load_population` параметр
   `logic_progress: &mut dyn FnMut(crate::level::load_progress::LogicStage, f32)`;
2. до прохода расстановки послать `LogicStage::Begin`, `PlayersReady`, `PrepareSpawn` с их
   постоянными долями (`LogicStage::local`);
3. завести `SpawnBar::shipped()` и позвать `set_total` числом
   «сколько поставят + сколько уже живёт» — у порта это длина отряда плюс сумма `quantity`
   после правил (посчитать до цикла, тем же `SpawnRules`);
4. на каждое поставленное тело слать `LogicStage::EntitySpawned` с `bar.spawned()`;
5. после прохода — `InitEntities` и `Done`;
6. в вызывающем (`scene.rs:3364`) преобразовать долю в позицию полосы
   `crate::level::load_progress::logic_position(local)` и отдать в существующий `progress`.

⛔ Текст шага расстановки **статичен**: `[ДАН]` у ключа `lgc_entity_spawned` в `str_res.txt`
нет `%s`, и имя существа `vsprintf` молча отбрасывает (`load_progress.rs:429`). Печатать имена
запрещено — это разойдётся с оригиналом.

- [ ] **Шаг 4: снять долг из реестра отсрочек ТЕМ ЖЕ коммитом**

В `crates/kdgame/oracle/UNWIRED_WAIVERS.md` дописать к записи `level/load_progress.rs`:
«✅ СНЯТО задачей `U7`, 2026-08-22: `LogicStage` и `SpawnBar` зовёт `level::scene::load_population`,
по одному шагу на поставленное тело; путь доказан тестом СОБЫТИЯМИ».

- [ ] **Шаг 5: проверки и коммит**

```bash
cargo test -p kdgame --lib
cargo test -p kdgame --test oracle_load_progress --test screen_content
python3 tools/check_wiring.py && python3 tools/portmap_gen.py
git add crates/kdgame/src/level/scene.rs crates/kdgame/oracle/UNWIRED_WAIVERS.md
git commit -m "U7: полоса расстановки подключена — шаг на каждое поставленное тело"
```

**Что владелец увидит:** вторая половина полосы загрузки едет ступеньками; текст всё время
один и тот же.

---

## Задача U8: звуки уровня, фаза G

**Files:**
- Modify: `crates/kdgame/src/level/document.rs` (новый `SoundPlacement`)
- Modify: `crates/kdgame/src/logic/sound.rs`, `crates/kdgame/src/level/scene.rs` (проводка)

- [ ] **Шаг 1: посмотреть, что несут файлы игры**

```bash
cargo run -p kdgame --example dump_mllev -- h_house 2>/dev/null | rg -n "sound" | head -20
```

Если такого примера нет — написать разовый `examples/dump_sound_nodes.rs` по образцу
соседних примеров. Выписать: сколько записей на карту, какие типы встречаются, есть ли
разделитель `##` в именах (по разведке — ни разу).

- [ ] **Шаг 2: красный тест на разбор записи**

В `crates/kdgame/src/level/document.rs`, тестовый модуль:

```rust
    /// `[ДИЗ]` `sub_41FED0`: запись источника звука уровня — 72 байта: список имён файлов,
    /// тип, период (`Frequency`, умолчание 1.0), время следующего проигрывания, положение.
    ///
    /// `[ДИЗ 0x438B7C]` и `0x438BA1` — ОДИН литерал: третья проверка типа сравнивает
    /// `random2d` повторно, поэтому значение «зацикленный 3D» получить нечем, и порт обязан
    /// воспроизвести это как есть, а не «починить».
    #[test]
    fn a_sound_node_yields_its_files_type_and_period() {
        let node = sound_node_fixture();
        let placement = SoundPlacement::parse(&node).expect("узел звука разбирается");
        assert_eq!(placement.files, vec!["ambient/street.wav".to_owned()]);
        assert_eq!(placement.kind, SoundKind::Random2d);
        assert!((placement.period - 1.0).abs() < f32::EPSILON);
    }
```

- [ ] **Шаг 3: прогнать — падает**

```bash
cargo test -p kdgame --lib -- document::tests::a_sound_node_yields
```

- [ ] **Шаг 4: написать разбор**

```rust
/// Тип источника звука уровня — `[ДИЗ]` `sub_41FED0`: `random` = 2, `random2d` = 3,
/// `cycled2d` = 5.
///
/// ⛔ Значения «зацикленный 3D» в перечислении НЕТ, и это не упущение порта: третья проверка
/// оригинала сравнивает `random2d` повторно (`0x438B7C` и `0x438BA1` — один литерал), поэтому
/// ветка недостижима, а пресет `lodinamiccycled` мёртв.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundKind {
    Random,
    Random2d,
    Cycled2d,
}

/// Источник звука уровня из `general/floors/*/sound/*` — `[ДИЗ]` `sub_41FED0`, запись 72 байта.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundPlacement {
    /// Имена файлов; оригинал режет строку по разделителю `##`. `[ДАН]` в поставке его нет ни разу.
    pub files: Vec<String>,
    pub kind: SoundKind,
    /// `Frequency`, умолчание `1.0`.
    pub period: f32,
    pub position: [f32; 3],
}
```

- [ ] **Шаг 5: провести ТЕМ ЖЕ коммитом**

Зацикленные создаются при активации уровня, случайные играет покадровый тик:
`[ДИЗ]` `sub_420A50` — когда прошло больше `sqrt(случайное) × период`, старт фаз
разбрасывается случайно. Вызов ставится в `GameScene::tick` рядом с существующей работой
`logic::sound`.

- [ ] **Шаг 6: проверки и коммит**

```bash
cargo test -p kdgame --lib
cargo test -p kdgame --test level_document --test level_corpus
python3 tools/check_wiring.py && python3 tools/portmap_gen.py
git add crates/kdgame/src/level/document.rs crates/kdgame/src/logic/sound.rs crates/kdgame/src/level/scene.rs
git commit -m "U8: источники звука уровня из карты — разбор и проводка"
```

**Что владелец увидит:** `-level h_house` — слышен фоновой звук карты.

---

## Задача U9: сверки и правка неверных записей

Правки текста, кода почти нет — но именно они не дают следующей сессии второй раз погнаться
за задачей, которой не существует.

**Files:**
- Modify: `docs/audit/recon-level-load-tree.md`, `docs/backlog.md`, `PLAN.md`, `HANDOFF.md`
- Modify: `crates/kdgame/src/logic/spawn_runtime.rs` (устаревший док-комментарий)

- [ ] **Шаг 1: снять запись «эффекты уровня порт не читает вовсе»**

Она неверна: `crates/kdgame/src/level/document.rs:103` читает их полностью, цитируя
`sub_4385F0`. В `docs/backlog.md` раздел `T4` пункт A2 заменить на строку-поправку с
объяснением, почему сверка промахнулась (порт называет соседний адрес).

- [ ] **Шаг 2: поправить устаревший док-комментарий выбора клетки**

`crates/kdgame/src/logic/spawn_runtime.rs:729` пишет «Which hex a zone hands out is not
recovered from the original». Восстановлено шагом `T3` и снято таблицей `U2` — заменить на
ссылку на `spawn_cell_draw.tsv` и `0x515B80`.

- [ ] **Шаг 3: закрыть противоречие про текст полосы расстановки**

Дерево (`docs/audit/recon-level-load-tree.md`, находка про `sub_510530`) пишет «полоса
показывает имя каждого созданного существа»; `load_progress.rs:429` пишет обратное со
ссылкой на данные обеих сборок. Проверить самому:

```bash
rg -n "lgc_entity_spawned" /Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked -r --glob '*str_res*'
```

Победившую версию записать в оба файла, проигравшую — вычеркнуть явно.

- [ ] **Шаг 4: сверить очки хода после расстановки**

`[ДИЗ]` `sub_50DBC0` пересчитывает ход всем существам сразу после расстановки. У порта такого
шага нет, но `movepoints::turn_start_mp` считается при создании тела. Проверить, что
свежезагруженная карта уже несёт полные очки хода до первого хода:

```bash
cargo test -p kdgame --test logic_movepoints -- --nocapture
```

Если несёт — записать это выводом в док-комментарий `spawn_runtime` и НЕ заводить задачу.
Если нет — завести строку в `docs/backlog.md`.

- [ ] **Шаг 5: обновить очередь и состояние**

В `PLAN.md` заменить строку вехи `T` на веху `U` со ссылкой на эту спеку; в `HANDOFF.md`
обновить блок «следующая веха». ⛔ Разборы в эти два файла не писать — они уходят в
`docs/history/`.

- [ ] **Шаг 6: коммит**

```bash
git add docs/ PLAN.md HANDOFF.md crates/kdgame/src/logic/spawn_runtime.rs
git commit -m "U9: сняты три неверные записи очереди, очередь обновлена под веху U"
```

---

## Вне этого плана

* **Сохранение и загрузка игры** — 16 узлов, 7,4 КБ, достижимы только от `sub_402AB0`.
  Отдельная веха размера `L` вместе с `saves\levels.dat`. Пока её нет, ветка мёртвая.
* **Фаза H и внутренности отрисовки** — рендер, к загрузке отношения не имеют.
* **Камеры уровня** — файлов `.cameras` в поставке нет, ветка всегда пустая.

## Самопроверка плана

* каждая задача спеки имеет задачу плана: `U0`…`U9` — да, десять к десяти;
* заглушек «TBD»/«потом допишем» нет; два места, где тело пишется по результату замера
  (`U2` шаг 2, `U5` шаг 5), помечены явным запретом домысливать и обязанностью
  остановиться — это требование `REGLAMENT` §2, а не пропуск;
* имена сходятся между задачами: `SECTION_ORDER` (`U1` тест → `U3` код),
  `draw_free_hex` (`U2` → `U5`), `probe_order_for_tests` (`U2` шаги 4 и 5),
  `land(..., rng)` (`U4` вызов → `U5` подпись), `LogicStage`/`SpawnBar` (`U7`).
