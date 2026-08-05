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

use kdgame::logic::damage;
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
        let got = Lehmer::new(seed).next_f32();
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
