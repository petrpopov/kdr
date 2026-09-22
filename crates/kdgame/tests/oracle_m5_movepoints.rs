//! Дифф-оракл АРИФМЕТИКИ ОЧКОВ ДЕЙСТВИЯ: порт против того, что считает оригинал.
//!
//! Таблицы в `crates/kdgame/oracle/gold/` сняты ИСПОЛНЕНИЕМ байтов `kdgame.exe`
//! (`tools/emu_oracle.py` + `tools/gen_gold_movepoints.py`), а не нашим чтением
//! дизассемблера. Сравнение бит-в-бит, без эпсилона.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_movepoints.py`.
//!
//! | таблица | функция оригинала | что доказано исполнением |
//! |---|---|---|
//! | `mp_per_hex.tsv` | `sub_57EA80` | порядок «присед ПЕРВЫМ, бег ВТОРЫМ», зажим `1.0`, усечение |
//! | `turn_start_mp.tsv` | `sub_5165F0` | `сила*K - вес*K`, усечение, отсутствие зажима |
//! | `max_weight.tsv` | `sub_516B20` | предел переноски = сила / `max_weight_factor` |
//! | `hex_budget.tsv` | `sub_581A90` | перегруз => `0`, иначе целочисленное `MP / цена` |
//! | `spend_mp.tsv` | `sub_518DF0` | зажим остатка нулём и обе ранние ветки |
//! | `route_cost.tsv` | `sub_572470` | цена маршрута и ОТРИЦАТЕЛЬНАЯ нехватка вместо цены |
//! | `turn_cost.tsv` | `sub_527830` + плита `0x5313B8` | цена разворота и множитель порога `π/360` |
//!
//! # Три расхождения, которые эти таблицы вскрыли
//!
//! Все три — на входах, недостижимых в игре, и все три ЗАПИСАНЫ, а не замаскированы; каждое
//! проверяется отдельным тестом ниже.
//!
//! 1. **`max_weight` считает силу СУММОЙ ДВУХ полей** (`[obj+0x54] + [obj+0x2C]`), ровно как
//!    `sub_5165F0`, а [`movepoints::max_weight`] берёт одно число. Порт уже умеет второе
//!    слагаемое в [`movepoints::turn_start_mp`] (`strength_bonus`), а здесь — нет.
//! 2. **`sub_581A90` делит `idiv`-ом без всякой проверки**: отрицательные MP дают
//!    отрицательный бюджет, нулевая цена гекса — `#DE`. Порт возвращает `0` в обоих случаях.
//! 3. **`sub_518DF0` имеет ветку `owner_flags & 0x100000`**, при которой очки не списываются
//!    вовсе; порт её не воспроизводит (флага у него нет) — это уже записано в доке
//!    [`movepoints::spend_mp`], и таблица подтверждает ветку исполнением.

use kdgame::logic::movepoints::{self, Gait, Stance};
use kdgame::logic::unit_inv::UnitInv;
use std::path::Path;

fn gold(name: &str) -> Vec<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/gold")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .skip(1) // строка заголовка
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

fn f32_from_hex(text: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(text, 16).expect("шестнадцатеричный узор f32"))
}

/// Шипнутый `Scripts/pol/unit_inv.txt` в той части, которая нужна этому файлу; остальные
/// поля заполнены нулями, потому что ни одна проверяемая здесь функция их не читает.
///
/// Литерал, а не [`kdgame::logic::unit_inv::load`], намеренно: тест обязан быть жёстким
/// гейтом, а не молча пропускаться, когда тома с игрой нет.
fn unit_inv(factor1: f32, factor2: f32, factor3: f32, run: f32, crouch: f32) -> UnitInv {
    UnitInv {
        hex_cost_factor1: factor1,
        hex_cost_factor2: factor2,
        hex_cost_factor3: factor3,
        hex_cost_run_factor: run,
        hex_cost_crouch_factor: crouch,
        turn_angle_for_1mp: 90.0,
        mps_for_pose_change: 7,
        max_weight_factor: 2.5,
        mps_for_turn_strength_factor: 1.5,
        mps_for_turn_weight_factor: 1.1,
        movepoints_for_use: 3,
        movepoints_for_shipment: 0,
        movepoints_for_landing: 0,
        accuracy_common_factor: 0.0,
        accuracy_unit_factor: 0.0,
        accuracy_ammo_factor: 0.0,
        accuracy_distance_factor: 0.0,
        accuracy_distance_power: 0.0,
        accuracy_weapon_value: 0.0,
        accuracy_weapon_factor: 0.0,
        accuracy_sit_factor: 0.0,
        snapshot_accuracy_factor: 0.0,
        autoshot_accuracy_factor: 0.0,
        accuracy_fall_factor: 0.0,
        accuracy_min_scatter: 0.0,
        accuracy_max_scatter: 0.0,
        grenade_max_bounce: 0,
        grenade_throw_factor1: 0.0,
        grenade_throw_factor2: 0.0,
        grenade_throw_factor3: 0.0,
        grenade_throw_factor4: 0.0,
        grenade_accuracy_factor: 0.0,
        grenade_distance_factor: 0.0,
        explosion_damage_base: 0.0,
        damage_fall_off_factor: 10.0,
        blood: 1.0,
    }
}

// -- sub_57EA80: цена одного гекса -----------------------------------------------------

/// Цена гекса обязана совпасть с оригиналом на каждой из точек — включая наборы констант,
/// где порядок «присед, потом бег» НАБЛЮДАЕМ.
#[test]
fn the_hex_price_matches_the_original_exactly() {
    let rows = gold("mp_per_hex.tsv");
    assert!(!rows.is_empty(), "таблица цены гекса пуста");
    for row in &rows {
        let inv = unit_inv(
            f32_from_hex(&row[0]),
            f32_from_hex(&row[1]),
            f32_from_hex(&row[2]),
            f32_from_hex(&row[3]),
            f32_from_hex(&row[4]),
        );
        let dexterity: i32 = row[5].parse().expect("ловкость");
        let stance = if row[6] == "1" {
            Stance::Crouch
        } else {
            Stance::SimpleStand
        };
        let gait = if row[7] == "1" { Gait::Run } else { Gait::Walk };
        let expected: i32 = row[8].parse().expect("цена гекса");

        let actual = movepoints::mp_per_hex(dexterity, stance, gait, &inv);
        assert_eq!(
            actual, expected,
            "ловкость {dexterity}, присед {}, бег {}, константы \
             ({}, {}, {}, run {}, crouch {}): оригинал даёт {expected}, порт {actual}",
            row[6], row[7], row[0], row[1], row[2], row[3], row[4]
        );
    }
}

/// Сетка обязана накрывать и зажим, и оба множителя, и набор констант, на котором порядок
/// «присед ПЕРВЫМ» отличим от «бег ПЕРВЫМ».
///
/// Без этого предыдущий тест зелен и на порте с переставленным порядком: на шипнутом
/// `hex_cost_crouch_factor = 2.0` умножение точно, и оба порядка совпадают бит-в-бит.
#[test]
fn the_hex_price_grid_makes_the_crouch_run_order_observable() {
    let rows = gold("mp_per_hex.tsv");

    // Зажим единицей реально срабатывает.
    assert!(
        rows.iter().any(|row| row[8] == "1"),
        "в сетке обязана быть точка, где формула ушла ниже единицы и её зажало"
    );
    // И большие значения тоже есть — иначе «всегда 1» прошло бы.
    assert!(
        rows.iter()
            .any(|row| row[8].parse::<i32>().expect("цена") > 10),
        "в сетке обязаны быть точки далеко выше зажима"
    );

    // Набор с приседом НЕ степенью двойки: только на нём порядок вообще может быть наблюдаем.
    // На шипнутом `2.0` умножение точно, и оба порядка совпадают бит-в-бит ДЛЯ ЛЮБЫХ входов.
    let probe_crouch = f32_from_hex("402b2178");
    let observable: Vec<&Vec<String>> = rows
        .iter()
        .filter(|row| f32_from_hex(&row[4]) == probe_crouch && row[6] == "1" && row[7] == "1")
        .collect();
    assert!(
        !observable.is_empty(),
        "в сетке обязан быть набор констант, разводящий два порядка"
    );

    // И на нём порядок ДЕЙСТВИТЕЛЬНО меняет ответ хотя бы в одной точке — иначе набор
    // выбран бесполезно.
    let mut differs = 0;
    for row in &observable {
        let factor1 = f32_from_hex(&row[0]);
        let factor2 = f32_from_hex(&row[1]);
        let factor3 = f32_from_hex(&row[2]);
        let run = f32_from_hex(&row[3]);
        let crouch = f32_from_hex(&row[4]);
        let dexterity: i32 = row[5].parse().expect("ловкость");
        let base = (factor2 - dexterity as f32 / factor3) * factor1;
        let crouch_first = {
            let value = base * crouch / run;
            if value < 1.0 {
                1.0
            } else {
                value
            }
        };
        let run_first = {
            let value = base / run * crouch;
            if value < 1.0 {
                1.0
            } else {
                value
            }
        };
        if crouch_first as i32 != run_first as i32 {
            differs += 1;
        }
    }
    assert!(
        differs > 0,
        "набор констант обязан РАЗЛИЧАТЬ два порядка хотя бы в одной точке сетки, \
         иначе он ничего не проверяет"
    );
}

// -- sub_5165F0: очки действия на начало хода ------------------------------------------

/// Бюджет хода: `(сила + бонус) * K - вес * K`, усечение — и порт применяет к этому зажим
/// нулём из `sub_5C39D0`, поэтому сверяем с `max(0, raw)`.
#[test]
fn the_turn_start_mp_matches_the_original_after_the_fill_pass_clamp() {
    let rows = gold("turn_start_mp.tsv");
    assert!(!rows.is_empty(), "таблица бюджета хода пуста");
    let inv = unit_inv(10.0, 1.2, 100.0, 1.31, 2.0);
    for row in &rows {
        let strength: i32 = row[0].parse().expect("сила");
        let bonus: i32 = row[1].parse().expect("бонус силы");
        let weight = f32_from_hex(&row[2]);
        let raw: i32 = row[3].parse().expect("сырой бюджет");

        let actual = movepoints::turn_start_mp(strength, bonus, weight, &inv);
        assert_eq!(
            actual,
            raw.max(0),
            "сила {strength} + {bonus}, вес {weight}: оригинал даёт {raw} (до зажима), \
             порт {actual}"
        );
    }
}

/// Сетка обязана заходить в отрицательную область — иначе зажим нулём не проверен вовсе.
#[test]
fn the_turn_start_mp_grid_reaches_the_negative_side_of_the_clamp() {
    let rows = gold("turn_start_mp.tsv");
    let negative = rows
        .iter()
        .filter(|row| row[3].parse::<i32>().expect("сырой бюджет") < 0)
        .count();
    assert!(
        negative > 10,
        "оригинал НЕ зажимает результат сам, и таблица обязана это показывать; \
         отрицательных точек всего {negative}"
    );
}

// -- sub_516B20: предел переноски ------------------------------------------------------

/// Предел переноски: `сила / max_weight_factor`, бит-в-бит.
///
/// Сверяются строки БЕЗ бонуса силы — см. следующий тест о том, почему остальные сверить
/// нечем.
#[test]
fn the_max_weight_matches_the_original_bit_for_bit() {
    let rows = gold("max_weight.tsv");
    assert!(!rows.is_empty(), "таблица предела переноски пуста");
    let inv = unit_inv(10.0, 1.2, 100.0, 1.31, 2.0);
    let mut checked = 0;
    for row in &rows {
        if row[1] != "0" {
            continue;
        }
        let strength: i32 = row[0].parse().expect("сила");
        let expected = f32_from_hex(&row[2]);
        let actual = movepoints::max_weight(strength, 0, &inv);
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "сила {strength}: оригинал даёт {expected:?} ({}), порт {actual:?} ({:08x})",
            row[2],
            actual.to_bits()
        );
        checked += 1;
    }
    assert!(checked >= 10, "проверено всего {checked} точек");
}

/// ✅ РАСХОЖДЕНИЕ, НАЙДЕННОЕ ЭТИМ ОРАКУЛОМ И ИСПРАВЛЕННОЕ В ТОТ ЖЕ ДЕНЬ (2026-08-08).
///
/// `sub_516B20` читает `[obj+0x54] + [obj+0x2C]` — те же два слагаемых, что и `sub_5165F0`,
/// у которого порт второе слагаемое уже принимал (`turn_start_mp(strength, strength_bonus, …)`).
/// [`movepoints::max_weight`] принимала ОДНО число, поэтому тело с бонусом силы получало
/// заниженный предел переноски и **ложный перегруз**, а перегруженное тело не двигается вовсе.
///
/// Ни один тест, написанный по дизассемблеру, этого не видел — расхождение поймало ИСПОЛНЕНИЕ
/// байтов оригинала. Теперь тест сторожит починку: он падает, если бонус снова уронят.
#[test]
fn the_carry_limit_folds_in_the_strength_bonus_exactly_as_the_original_does() {
    let rows = gold("max_weight.tsv");
    let inv = unit_inv(10.0, 1.2, 100.0, 1.31, 2.0);
    let mut checked = 0;
    for row in rows.iter().filter(|row| row[1] != "0") {
        let strength: i32 = row[0].parse().expect("сила");
        let bonus: i32 = row[1].parse().expect("бонус силы");
        let expected = f32_from_hex(&row[2]);

        let actual = movepoints::max_weight(strength, bonus, &inv);
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "сила {strength} + бонус {bonus}: оригинал складывает ДО деления"
        );
        // Отвергнутое чтение: бонус выброшен. Если оно снова вернётся, тест обязан упасть.
        let dropped = movepoints::max_weight(strength, 0, &inv);
        assert_ne!(
            dropped.to_bits(),
            expected.to_bits(),
            "сила {strength} + бонус {bonus}: без бонуса предел ОБЯЗАН расходиться"
        );
        checked += 1;
    }
    assert!(
        checked > 0,
        "таблица обязана содержать точки с ненулевым бонусом, иначе расхождение не показано"
    );
}

// -- sub_581A90: бюджет шага в гексах --------------------------------------------------

/// Бюджет шага: перегруз даёт `0`, иначе целочисленное `MP / цена`.
///
/// Сверяются строки с неотрицательными MP — единственные, что игра порождает
/// (`sub_5C39D0` зажимает поле MP нулём при заполнении).
#[test]
fn the_hex_budget_matches_the_original_on_reachable_inputs() {
    let rows = gold("hex_budget.tsv");
    assert!(!rows.is_empty(), "таблица бюджета шага пуста");
    let mut checked = 0;
    for row in &rows {
        let weight = f32_from_hex(&row[0]);
        let limit = f32_from_hex(&row[1]);
        let mp: i32 = row[2].parse().expect("MP");
        let price: i32 = row[3].parse().expect("цена гекса");
        let expected: i32 = row[4].parse().expect("бюджет");
        if mp < 0 {
            continue;
        }
        // Предел задан таблицей напрямую, поэтому перегруз считается тем же строгим `>`,
        // которым его считает `comiss`/`jbe` оригинала — и которым его считает
        // [`movepoints::is_overloaded`], проверяемая отдельно на `max_weight.tsv`.
        let overloaded = weight > limit;
        let actual = movepoints::hex_budget(mp, price, overloaded);
        assert_eq!(
            i64::from(actual),
            i64::from(expected),
            "вес {weight} против {limit}, MP {mp}, цена {price}: \
             оригинал даёт {expected}, порт {actual}"
        );
        checked += 1;
    }
    assert!(checked >= 100, "проверено всего {checked} точек");
}

/// Точное равенство веса и предела перегрузом НЕ считается: сравнение строгое (`jbe`).
#[test]
fn a_weight_exactly_at_the_limit_is_not_an_overload() {
    let rows = gold("hex_budget.tsv");
    let exact: Vec<&Vec<String>> = rows
        .iter()
        .filter(|row| {
            f32_from_hex(&row[0]) == f32_from_hex(&row[1]) && row[2] == "12" && row[3] == "7"
        })
        .collect();
    assert_eq!(exact.len(), 1, "точка равенства обязана быть ровно одна");
    assert_eq!(
        exact[0][4], "1",
        "при равном пределу весе оригинал всё ещё делит MP на цену"
    );
    // И соседняя точка, где вес чуть больше, действительно даёт ноль.
    let over = rows
        .iter()
        .find(|row| {
            f32_from_hex(&row[0]) > f32_from_hex(&row[1]) && row[2] == "12" && row[3] == "7"
        })
        .expect("точка перегруза");
    assert_eq!(over[4], "0");
}

/// ⚠️ РАСХОЖДЕНИЕ (недостижимое): при отрицательных MP `idiv` оригинала даёт отрицательный
/// бюджет, а порт возвращает `0`.
///
/// В игре недостижимо — поле MP пишется заполняющим проходом `sub_5C39D0`, который уже
/// зажимает его нулём, — но записано, потому что порт этот зажим ПОВТОРЯЕТ у себя, и без
/// таблицы неоткуда узнать, что он не оригинальный.
#[test]
fn negative_mp_divides_in_the_original_and_is_clamped_in_the_port() {
    let rows = gold("hex_budget.tsv");
    let negative: Vec<&Vec<String>> = rows
        .iter()
        .filter(|row| row[2].parse::<i32>().expect("MP") < 0 && row[4] != "0")
        .collect();
    assert!(
        !negative.is_empty(),
        "таблица обязана содержать отрицательный бюджет, иначе расхождение не показано"
    );
    for row in &negative {
        let mp: i32 = row[2].parse().expect("MP");
        let price: i32 = row[3].parse().expect("цена гекса");
        let expected: i32 = row[4].parse().expect("бюджет");
        assert_eq!(expected, mp / price, "оригинал просто делит, без проверок");
        assert_eq!(
            movepoints::hex_budget(mp, price, false),
            0,
            "порт зажимает то, чего оригинал не зажимает"
        );
    }
}

// -- sub_518DF0: списание очков --------------------------------------------------------

/// Списание очков: зажим остатка нулём, и «вне боя ничего не списывается».
///
/// Сверяются строки БЕЗ флага `0x100000` — ветку с ним порт не воспроизводит (нет поля),
/// и это уже записано в доке [`movepoints::spend_mp`]; таблица подтверждает её отдельно.
#[test]
fn the_mp_deduction_matches_the_original() {
    let rows = gold("spend_mp.tsv");
    assert!(!rows.is_empty(), "таблица списания пуста");
    let mut checked = 0;
    for row in &rows {
        if row[1] == "1" {
            continue;
        }
        let accounting_off = row[0] == "1";
        let mp: i32 = row[2].parse().expect("MP");
        let delta: i32 = row[3].parse().expect("дельта");
        let expected: i32 = row[4].parse().expect("MP после");

        // Оригинал принимает ОТРИЦАТЕЛЬНУЮ дельту, порт -- положительную цену.
        let actual = movepoints::spend_mp(mp, -delta, !accounting_off);
        assert_eq!(
            actual, expected,
            "MP {mp}, дельта {delta}, учёт {}: оригинал даёт {expected}, порт {actual}",
            !accounting_off
        );
        checked += 1;
    }
    assert!(checked >= 50, "проверено всего {checked} точек");
}

/// Ветка `owner_flags & 0x100000`: тело с этим битом не платит ВООБЩЕ, даже в бою.
///
/// Порт её не воспроизводит (заметка в доке [`movepoints::spend_mp`]); тест фиксирует, что
/// ветка реальна и что таблица её накрыла.
#[test]
fn the_exempt_flag_branch_deducts_nothing_at_all() {
    let rows = gold("spend_mp.tsv");
    let exempt: Vec<&Vec<String>> = rows.iter().filter(|row| row[1] == "1").collect();
    assert!(!exempt.is_empty(), "ветка флага обязана быть в таблице");
    let mut would_have_changed = 0;
    for row in &exempt {
        assert_eq!(
            row[4], row[2],
            "с флагом освобождения баланс не меняется вовсе"
        );
        let mp: i32 = row[2].parse().expect("MP");
        let delta: i32 = row[3].parse().expect("дельта");
        if movepoints::spend_mp(mp, -delta, true) != mp {
            would_have_changed += 1;
        }
    }
    assert!(
        would_have_changed > 0,
        "таблица обязана содержать точки, где порт СПИСАЛ БЫ, а оригинал не списывает"
    );
}

// -- sub_572470: цена маршрута ---------------------------------------------------------

/// Цена маршрута, включая подмену цены ОТРИЦАТЕЛЬНОЙ нехваткой.
#[test]
fn the_route_cost_matches_the_original() {
    let rows = gold("route_cost.tsv");
    assert!(!rows.is_empty(), "таблица цены маршрута пуста");
    for row in &rows {
        let accounting_off = row[0] == "1";
        let mp: i32 = row[1].parse().expect("MP");
        let price: i32 = row[2].parse().expect("цена гекса");
        let hexes: u32 = row[3].parse().expect("длина маршрута");
        let expected: i32 = row[4].parse().expect("цена");

        let actual = movepoints::route_cost(hexes, price, mp, !accounting_off, false);
        assert_eq!(
            actual, expected,
            "маршрут {hexes} гексов по {price} при MP {mp}, учёт {}: \
             оригинал даёт {expected}, порт {actual}",
            !accounting_off
        );
    }
}

/// Сетка обязана накрывать обе стороны решения «цена или нехватка», в обоих режимах учёта.
#[test]
fn the_route_grid_covers_both_sides_of_the_shortfall_switch() {
    let rows = gold("route_cost.tsv");
    let shortfalls = rows
        .iter()
        .filter(|row| row[4].parse::<i32>().expect("цена") < 0)
        .count();
    let plain = rows
        .iter()
        .filter(|row| row[4].parse::<i32>().expect("цена") > 0)
        .count();
    assert!(shortfalls > 10, "нехваток в сетке всего {shortfalls}");
    assert!(plain > 10, "обычных цен в сетке всего {plain}");
    // Вне боя нехватка НЕ подставляется -- ни одной отрицательной строки при выключенном учёте.
    assert!(
        rows.iter()
            .filter(|row| row[0] == "1")
            .all(|row| row[4].parse::<i32>().expect("цена") >= 0),
        "с выключенным учётом оригинал отдаёт цену, а не нехватку"
    );
}

// -- sub_527830: цена разворота --------------------------------------------------------

/// Разобрать `turn_cost.tsv`: `turn_angle_for_1mp`, порог, курс, цель, цена.
///
/// Таблица передаётся аргументом, а не читается здесь: `tools/portmap_gen.py` считает функцию
/// сверенной с БАЙТАМИ оригинала по тому, что вызов `gold(` и имя порта стоят в ОДНОМ теле, —
/// спрятав чтение в помощник, мы бы у самих себя отняли отметку `verified: gold`.
fn turn_rows(raw: Vec<Vec<String>>) -> Vec<(f32, u32, f32, f32, i32)> {
    raw.iter()
        .map(|row| {
            (
                row[0].parse::<f32>().expect("turn_angle_for_1mp"),
                u32::from_str_radix(&row[1], 16).expect("узор порога"),
                f32_from_hex(&row[2]),
                f32_from_hex(&row[3]),
                row[4].parse::<i32>().expect("цена разворота"),
            )
        })
        .collect()
}

fn with_turn_angle(angle_for_1mp: f32) -> UnitInv {
    UnitInv {
        turn_angle_for_1mp: angle_for_1mp,
        ..unit_inv(0.0, 0.0, 0.0, 0.0, 0.0)
    }
}

/// Цена разворота обязана совпасть с оригиналом на каждой точке — и порог, который она делит,
/// тоже: `threshold_f32` снят ИСПОЛНЕНИЕМ плиты парсера `0x5313B8` (`movss`/`mulss` на
/// `0x3C0EFA35`), а не пересчётом `π/360` в Python, поэтому эта же строка диффит
/// [`UnitInv::turn_threshold_radians`].
///
/// Точки с нулевым порогом пропускаются — у них оригинал делит на ноль, и это отдельный тест
/// ниже.
#[test]
fn the_turn_price_matches_the_original_bit_for_bit() {
    let rows = turn_rows(gold("turn_cost.tsv"));
    assert!(!rows.is_empty(), "таблица цены разворота пуста");
    for &(angle_for_1mp, threshold_bits, from_angle, to_angle, expected) in &rows {
        let inv = with_turn_angle(angle_for_1mp);
        assert_eq!(
            inv.turn_threshold_radians().to_bits(),
            threshold_bits,
            "порог для turn_angle_for_1mp = {angle_for_1mp}: оригинал складывает узор \
             {threshold_bits:08x}, порт {:08x}",
            inv.turn_threshold_radians().to_bits()
        );
        if threshold_bits == 0 {
            continue;
        }
        let actual = movepoints::turn_cost(from_angle, to_angle, &inv);
        assert_eq!(
            i64::from(actual),
            i64::from(expected),
            "разворот {from_angle} -> {to_angle} при пороге {} рад: \
             оригинал даёт {expected}, порт {actual}",
            inv.turn_threshold_radians()
        );
    }
}

/// Сетка обязана накрывать всё, ради чего в `sub_527830` вообще есть инструкции: `fmod`
/// (углы за пределом одного оборота), сгиб через π (обе стороны), `ceil` (соседние ULP вокруг
/// ровно одного шага порога) и нулевую цену.
///
/// Без этой проверки таблица могла бы оказаться вырожденной и дифф-тест выше был бы зелен на
/// порте, у которого нет ни `fmod`, ни сгиба (та же ловушка, что поймала `hit_zone_of_roll`).
#[test]
fn the_turn_grid_exercises_fmod_the_fold_and_the_ceiling() {
    let rows: Vec<_> = turn_rows(gold("turn_cost.tsv"))
        .into_iter()
        .filter(|row| row.1 != 0)
        .collect();

    // 1. `fmod`: строки, где разность курсов больше полного оборота, а цена всё равно мала.
    let wrapped = rows
        .iter()
        .filter(|&&(_, _, from, to, cost)| (from - to).abs() > std::f32::consts::TAU && cost <= 4)
        .count();
    assert!(wrapped > 10, "строк за полным оборотом всего {wrapped}");

    // 2. Сгиб через π: при шипнутом пороге цена НИКОГДА не превышает четырёх.
    let shipped_max = rows
        .iter()
        .filter(|&&(angle, ..)| angle == 90.0)
        .map(|&(_, _, _, _, cost)| cost)
        .max()
        .expect("шипнутый порог обязан быть в сетке");
    assert_eq!(
        shipped_max, 4,
        "со сгибом через π разворот на шипнутых данных стоит максимум 4 MP, а не {shipped_max}"
    );

    // 3. `ceil`: соседние ULP вокруг ровно одного шага порога дают РАЗНУЮ цену.
    let at_step = |bits: u32| {
        rows.iter()
            .find(|&&(angle, _, from, to, _)| angle == 90.0 && from == 0.0 && to.to_bits() == bits)
            .map(|&(_, _, _, _, cost)| cost)
            .unwrap_or_else(|| panic!("узора {bits:08x} нет в сетке"))
    };
    assert_eq!(
        at_step(0x3F49_0FDA),
        1,
        "на 1 ULP ниже порога -- ещё один шаг"
    );
    assert_eq!(at_step(0x3F49_0FDB), 1, "ровно порог -- ровно один шаг");
    assert_eq!(
        at_step(0x3F49_0FDC),
        2,
        "на 1 ULP выше порога -- уже два шага"
    );

    // 4. Нулевая цена: развернуться туда, куда уже смотришь, бесплатно.
    let free = rows.iter().filter(|&&(.., cost)| cost == 0).count();
    assert!(free > 5, "бесплатных разворотов в сетке всего {free}");
}

/// ⚠️ РАСХОЖДЕНИЕ, ЗАПИСАННОЕ, А НЕ ЗАМАСКИРОВАННОЕ: `turn_angle_for_1mp = 0`.
///
/// У оригинала нет ни одной проверки порога — `divss` делит на ноль, `ceil` пропускает
/// `inf`/`NaN` как есть, и `cvttss2si` отдаёт «неопределённое целое» `0x80000000`, то есть
/// [`i32::MIN`], на КАЖДОМ входе. Порт вместо этого возвращает `0` (ранний выход по
/// `threshold <= 0.0`), и иначе не может: в Rust `as u32` из `f32` насыщает, а не отдаёт
/// битовый узор x86.
///
/// Достижимости у этой точки нет — шипнутый `unit_inv.txt` кладёт `90.0`, — но она
/// зафиксирована исполнением, чтобы «порт возвращает ноль» не приняли когда-нибудь за
/// поведение оригинала.
#[test]
fn the_zero_threshold_is_the_ports_single_knowing_divergence() {
    let rows: Vec<_> = turn_rows(gold("turn_cost.tsv"))
        .into_iter()
        .filter(|row| row.1 == 0)
        .collect();
    assert!(!rows.is_empty(), "вырожденный порог обязан быть в сетке");
    for &(angle_for_1mp, _, from_angle, to_angle, expected) in &rows {
        assert_eq!(
            expected,
            i32::MIN,
            "при нулевом пороге оригинал отдаёт 0x80000000 на любом входе"
        );
        let inv = with_turn_angle(angle_for_1mp);
        assert_eq!(
            movepoints::turn_cost(from_angle, to_angle, &inv),
            0,
            "порт при нулевом пороге отдаёт 0 -- это и есть записанное расхождение"
        );
    }
}
