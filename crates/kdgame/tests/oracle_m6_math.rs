//! Дифф-оракл боевой арифметики M6: порт против ТОГО, ЧТО СЧИТАЕТ ОРИГИНАЛ.
//!
//! Все прочие тесты этой вехи сверяют порт с нашим ЧТЕНИЕМ дизассемблера: формула выписана из
//! инструкций, а ожидаемое посчитано руками по этой же выписанной формуле. Неверно прочитанные
//! инструкции такой тест подтвердит. Здесь читать нечего — таблицы в
//! `crates/kdgame/oracle/gold/` сняты ИСПОЛНЕНИЕМ байтов `kdgame.exe`
//! (`tools/emu_oracle.py` + `tools/gen_gold_m6.py`, эмулятор x86 прямо на маке; ни игры, ни
//! wine, ни Parallels).
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_m6.py`. Правила и обоснование —
//! `docs/history/2026-08-05-mutations-deferred.md`.
//!
//! Числа `f32` в таблицах записаны ШЕСТНАДЦАТЕРИЧНЫМ БИТОВЫМ УЗОРОМ, и сравнение здесь
//! **бит-в-бит**, а не по эпсилону: у нас нет причин допускать расхождение — обе стороны считают
//! одну и ту же single-точность в том же порядке. Эпсилон спрятал бы ровно ту ошибку (лишнее
//! промежуточное округление, переставленные множители), ради которой оракл и заводился.

use kdgame::logic::accuracy::{self, FireMode, ShotInputs};
use kdgame::logic::damage;
use kdgame::logic::explosion;
use kdgame::logic::grenade;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::unit_inv::{self, UnitInv};
use kdgame::shell::Assets;
use std::path::{Path, PathBuf};

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// Шипнутые константы. Оракл снимался с теми же значениями, положенными в глобалы оригинала
/// явно, поэтому таблицы и порт обязаны стоять на ОДНОМ наборе чисел — иначе диффится не
/// арифметика, а конфигурация.
fn shipped() -> Option<UnitInv> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(
        unit_inv::load(&Assets::new(base))
            .expect("unit_inv.txt must parse")
            .inv,
    )
}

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

/// Угол конуса, с которым снималась `shot_accuracy.tsv`: широкий нарочно, чтобы ни ранний
/// выход, ни интерполяция не срабатывали и мерялась сама формула.
const WIDE_CONE_DEGREES: f32 = 45.0;

fn f32_from_hex(text: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(text, 16).expect("шестнадцатеричный узор f32"))
}

/// Радиус разброса гранаты, `sub_5273C0`, на сетке 13 значений ловкости x 12 дистанций.
///
/// Сетка нарочно выходит за игровой диапазон: `110` и `111` стоят по разные стороны ловкости,
/// при которой скобка формулы меняет знак, а `100.0` в дистанции — далеко за любой картой.
#[test]
fn scatter_radius_matches_the_original_bit_for_bit() {
    let Some(inv) = shipped() else { return };
    let rows = gold("grenade_scatter_radius.tsv");
    assert_eq!(rows.len(), 156, "таблица усохла — перегенерировать?");
    for row in rows {
        let dexterity: i32 = row[0].parse().expect("ловкость");
        let distance = f32_from_hex(&row[1]);
        let expected = f32_from_hex(&row[2]);
        let got = grenade::scatter_radius(&inv, dexterity, distance);
        assert_eq!(
            got.to_bits(),
            expected.to_bits(),
            "ловкость {dexterity}, дистанция {distance}: порт {got}, оригинал {expected}"
        );
    }
}

/// Точность броска, `sub_527310`, на той же сетке.
///
/// Здесь же измерен квирк деления на ноль: при нулевом радиусе оригинал отдаёт `0`, а не `100`.
/// Это не наш вывод из инструкций — это выход исполненного кода.
#[test]
fn throw_accuracy_matches_the_original() {
    let Some(inv) = shipped() else { return };
    let rows = gold("grenade_throw_accuracy.tsv");
    assert_eq!(rows.len(), 156, "таблица усохла — перегенерировать?");
    let mut saw_zero_radius = false;
    let mut saw_clamped_hundred = false;
    for row in rows {
        let dexterity: i32 = row[0].parse().expect("ловкость");
        let distance = f32_from_hex(&row[1]);
        let expected: i32 = row[2].parse().expect("точность");
        let got = grenade::throw_accuracy_percent(&inv, dexterity, distance);
        assert_eq!(
            got, expected,
            "ловкость {dexterity}, дистанция {distance}: порт {got}, оригинал {expected}"
        );
        if distance == 0.0 {
            assert_eq!(expected, 0, "нулевой радиус обязан давать 0, а не 100");
            saw_zero_radius = true;
        }
        if expected == grenade::ACCURACY_MAX {
            saw_clamped_hundred = true;
        }
    }
    assert!(saw_zero_radius, "сетка обязана включать нулевую дистанцию");
    assert!(
        saw_clamped_hundred,
        "сетка обязана доходить до верхнего зажима"
    );
}

/// Предельная дальность броска, `sub_527CC0`.
#[test]
fn max_throw_distance_matches_the_original_bit_for_bit() {
    let Some(inv) = shipped() else { return };
    let rows = gold("grenade_max_throw.tsv");
    assert_eq!(rows.len(), 12);
    for row in rows {
        let strength: i32 = row[0].parse().expect("сила");
        let expected = f32_from_hex(&row[1]);
        let got = grenade::max_throw_distance(&inv, strength);
        assert_eq!(
            got.to_bits(),
            expected.to_bits(),
            "сила {strength}: порт {got}, оригинал {expected}"
        );
    }
}

/// Вещественный бросок ГПСЧ, `sub_510BE0`, исполненный ЦЕЛИКОМ (включая метод Шрейга).
///
/// Проверяет разом рекуррентность, масштаб `2^-31` и то, что верх диапазона ЗАМКНУТ: в сетке
/// есть состояния, на которых оригинал отдаёт ровно `1.0`.
#[test]
fn the_real_rng_draw_matches_the_original_bit_for_bit() {
    let rows = gold("rng_real_draw.tsv");
    assert_eq!(rows.len(), 11);
    let mut saw_one = false;
    for row in rows {
        let seed: u32 = row[0].parse().expect("сид");
        let expected = f32_from_hex(&row[2]);
        // ⚠️ Именно `with_states`, а не `new`: с 2026-08-21 у генератора ДВА состояния, и `new`
        // сеет ЦЕЛОЧИСЛЕННОЕ (`dword_702B44`), а вещественное всегда стартует с единицы. Голден
        // снимался с `sub_510BE0`, то есть с `dword_702B4C`, — его и подставляем.
        let got = Lehmer::with_states(1, seed).next_f32();
        assert_eq!(
            got.to_bits(),
            expected.to_bits(),
            "сид {seed}: порт {got}, оригинал {expected}"
        );
        if expected == 1.0 {
            saw_one = true;
        }
    }
    assert!(
        saw_one,
        "сетка обязана включать состояния, на которых оригинал отдаёт ровно 1.0"
    );
}

/// Порог разрыва тела, хвост `sub_584D60`. В таблице записан ИСХОД САМОЙ ИНСТРУКЦИИ `jb`:
/// какая из двух развилок была достигнута.
#[test]
fn the_tear_apart_threshold_matches_the_original() {
    let Some(inv) = shipped() else { return };
    let rows = gold("damage_tears_body_apart.tsv");
    assert_eq!(rows.len(), 14);
    let mut torn = 0;
    let mut intact = 0;
    for row in rows {
        let total: i32 = row[0].parse().expect("суммарный урон");
        let expected = row[1] == "1";
        let got = damage::tears_the_body_apart(total, &inv);
        assert_eq!(
            got, expected,
            "урон {total}: порт {got}, оригинал {expected}"
        );
        if expected {
            torn += 1;
        } else {
            intact += 1;
        }
    }
    assert!(
        torn > 0 && intact > 0,
        "сетка обязана покрывать обе стороны порога"
    );
}

/// Точность СТРЕЛЬБЫ, `sub_527930`, исполненная целиком: 6912 точек по шести осям
/// (меткость бойца, меткость ствола, затухание, дистанция, режим огня, стойка).
///
/// Угол конуса в таблице широкий нарочно, поэтому меряется САМА формула — ни ранний выход,
/// ни интерполяция не срабатывают. Финальный зажим в `[0, 100]` и усечение к нулю входят в
/// измеренный ответ, поэтому порт зовётся через [`accuracy::resolve_with_cone`] с радиусом
/// заведомо больше `max_scatter`.
#[test]
fn shot_accuracy_matches_the_original() {
    let Some(inv) = shipped() else { return };
    let rows = gold("shot_accuracy.tsv");
    assert_eq!(rows.len(), 6912, "таблица усохла — перегенерировать?");
    let mut zeroes = 0;
    let mut hundreds = 0;
    for row in rows {
        let inputs = ShotInputs {
            unit_accuracy: row[0].parse::<i32>().expect("меткость бойца") as f32,
            weapon_accuracy: row[1].parse::<i32>().expect("меткость ствола") as f32,
            falloff: row[2].parse::<i32>().expect("затухание") as f32,
            distance: f32_from_hex(&row[3]),
            sitting: row[5] == "1",
            mode: match row[4].as_str() {
                "0" => FireMode::Aimed,
                "1" => FireMode::Snapshot,
                "2" => FireMode::Autoshot,
                other => panic!("неизвестный режим огня {other}"),
            },
        };
        let expected: i32 = row[6].parse().expect("точность");
        let got = accuracy::shot_accuracy(&inv, inputs, WIDE_CONE_DEGREES);
        assert_eq!(
            got, expected,
            "боец {} ствол {} затухание {} дистанция {} режим {} сидя {}: порт {got}, оригинал {expected}",
            row[0], row[1], row[2], inputs.distance, row[4], row[5]
        );
        if expected == 0 {
            zeroes += 1;
        }
        if expected == 100 {
            hundreds += 1;
        }
    }
    // Обе стороны зажима обязаны присутствовать: без них тест не отличил бы порт, который
    // зажим вообще не делает (а до этой сессии он его и не делал).
    assert!(
        zeroes > 0 && hundreds > 0,
        "нулей {zeroes}, сотен {hundreds}"
    );
}

/// Гейт конуса, та же функция при разных углах разброса. Здесь мерялся ИСХОД гейта, поэтому
/// таблица и разрешает три режима: «сразу 100», интерполяция, чистая формула.
#[test]
fn the_cone_gate_matches_the_original() {
    let Some(inv) = shipped() else { return };
    let rows = gold("shot_cone_gate.tsv");
    assert_eq!(rows.len(), 64);
    let inputs_at = |distance: f32| ShotInputs {
        unit_accuracy: 50.0,
        weapon_accuracy: 70.0,
        falloff: 1.0,
        distance,
        sitting: false,
        mode: FireMode::Aimed,
    };
    let mut inside = 0;
    let mut blended = 0;
    let mut beyond = 0;
    for row in rows {
        let angle = f32_from_hex(&row[0]);
        let distance = f32_from_hex(&row[1]);
        let expected_radius = f32_from_hex(&row[2]);
        let expected: i32 = row[3].parse().expect("точность");

        // Радиус конуса порт считает сам -- сверяем и его, чтобы расхождение в тригонометрии
        // не спряталось за совпадением итога.
        let radius = accuracy::cone_radius(distance, angle);
        assert!(
            (radius - expected_radius).abs() <= expected_radius.abs() * 1e-6 + 1e-7,
            "угол {angle}, дистанция {distance}: радиус порта {radius}, оригинала {expected_radius}"
        );

        let got = accuracy::shot_accuracy(&inv, inputs_at(distance), angle);
        assert_eq!(
            got, expected,
            "угол {angle}, дистанция {distance}, радиус {expected_radius}: порт {got}, оригинал {expected}"
        );

        if expected_radius < inv.accuracy_min_scatter {
            inside += 1;
            assert_eq!(expected, 100, "внутри конуса оригинал обязан давать 100");
        } else if expected_radius < inv.accuracy_max_scatter {
            blended += 1;
        } else {
            beyond += 1;
        }
    }
    assert!(
        inside > 0 && blended > 0 && beyond > 0,
        "сетка обязана покрыть все три режима: внутри {inside}, между {blended}, дальше {beyond}"
    );
}

// -- M6.5: площадной взрыв ---------------------------------------------------------------
//
// Обе таблицы сняты ИСПОЛНЕНИЕМ двух кусков `sub_430BD0` (ядро `ParadiseExpMan`) прямо из
// `kdgame.exe`; перегенерация -- `.venv-emu/bin/python tools/gen_gold_explosion.py`.
// Целиком функция неисполнима (живые списки сцены, аллокаторы STL, красно-чёрное дерево), но
// вся её арифметика лежит двумя сплошными кусками без вызовов, и они исполняются как есть.

/// Коробка, с которой снималась `explosion_distance.tsv`. Нарочно несимметричная и не в начале
/// координат: симметричная спрятала бы путаницу осей и минимума с максимумом.
const ORACLE_BOX_LOW: [f32; 3] = [-1.5, 2.0, 0.25];
const ORACLE_BOX_HIGH: [f32; 3] = [0.5, 6.0, 2.25];

#[test]
fn the_distance_to_a_body_matches_the_original_bit_for_bit() {
    let rows = gold("explosion_distance.tsv");
    assert!(
        rows.len() >= 100,
        "таблица подозрительно короткая: {}",
        rows.len()
    );

    let mut inside = 0;
    let mut outside = 0;
    for row in &rows {
        let point = [
            f32_from_hex(&row[0]),
            f32_from_hex(&row[1]),
            f32_from_hex(&row[2]),
        ];
        let expected = f32_from_hex(&row[3]);
        let got = explosion::distance_to_box(point, ORACLE_BOX_LOW, ORACLE_BOX_HIGH);
        assert_eq!(
            got.to_bits(),
            expected.to_bits(),
            "точка {point:?}: порт {got}, оригинал {expected}"
        );
        if expected == 0.0 {
            inside += 1;
        } else {
            outside += 1;
        }
    }
    // Сетка обязана покрыть и точки ВНУТРИ коробки (нулевой зазор по всем осям), и снаружи:
    // без первых не проверяется зажим зазора нулём, без вторых -- сама длина.
    assert!(
        inside > 0 && outside > 0,
        "сетка обязана покрыть оба случая: внутри {inside}, снаружи {outside}"
    );
}

#[test]
fn the_blast_falloff_matches_the_original_bit_for_bit() {
    let rows = gold("explosion_falloff.tsv");
    assert!(
        rows.len() >= 10,
        "таблица подозрительно короткая: {}",
        rows.len()
    );

    let mut flat = 0;
    let mut decaying = 0;
    for row in &rows {
        let distance = f32_from_hex(&row[0]);
        let expected = f32_from_hex(&row[1]);
        let got = explosion::falloff(distance);
        assert_eq!(
            got.to_bits(),
            expected.to_bits(),
            "дистанция {distance}: порт {got}, оригинал {expected}"
        );
        if expected == 1.0 {
            flat += 1;
        } else {
            decaying += 1;
        }
        // Отвергнутая гипотеза: затухание -- НЕ обратный квадрат. Проверяем это на самом
        // оригинале, а не на порте: если бы оригинал считал квадрат, тут бы совпало.
        if distance > 1.0 {
            let inverse_square = 1.0 / (distance * distance);
            assert_ne!(
                expected, inverse_square,
                "дистанция {distance}: оригинал совпал с обратным КВАДРАТОМ -- \
                 значит показатель прочитан неверно"
            );
        }
    }
    assert!(
        flat > 0 && decaying > 0,
        "сетка обязана покрыть обе ветки: плоская {flat}, затухающая {decaying}"
    );
}

#[test]
fn the_blast_falloff_on_a_body_matches_the_original_bit_for_bit() {
    let rows = gold("explosion_body_falloff.tsv");
    assert!(
        rows.len() >= 50,
        "таблица подозрительно короткая: {}",
        rows.len()
    );

    let mut flat = 0;
    let mut decaying = 0;
    let mut differs_from_object_falloff = 0;
    for row in &rows {
        let radius = f32_from_hex(&row[0]);
        let distance = f32_from_hex(&row[1]);
        let expected = f32_from_hex(&row[2]);
        let got = explosion::body_falloff(distance, radius);
        assert_eq!(
            got.to_bits(),
            expected.to_bits(),
            "радиус {radius}, дистанция {distance}: порт {got}, оригинал {expected}"
        );
        if expected == 1.0 {
            flat += 1;
        } else {
            decaying += 1;
        }
        if expected != explosion::falloff(distance) {
            differs_from_object_falloff += 1;
        }
    }
    assert!(
        flat > 0 && decaying > 0,
        "сетка обязана покрыть обе ветки: плоская {flat}, затухающая {decaying}"
    );
    // Отвергнутая гипотеза: у тел и у объектов НЕ одна формула. Если бы оригинал считал их
    // одинаково, этот счётчик остался бы нулём.
    assert!(
        differs_from_object_falloff > 0,
        "затухание по телу совпало с затуханием по объекту во всех {} точках -- \
         значит одна из двух формул прочитана неверно",
        rows.len()
    );
}
