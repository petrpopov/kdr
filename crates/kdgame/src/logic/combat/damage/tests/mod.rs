use super::*;
use crate::data::table::Table;
use crate::logic::items::ItemCommon;

fn item_common(sys_name: &str) -> ItemCommon {
    ItemCommon {
        sys_name: sys_name.to_owned(),
        name: String::new(),
        basic_cost: 0,
        item_model: String::new(),
        item_shader: String::new(),
        item_width: 0,
        item_height: 0,
        description: String::new(),
    }
}

/// Каждая колонка строки оружия, несущая урон, и НИЧЕГО больше, что читает выстрел.
fn weapon_row(
    basic_damage: i32,
    basic_damage_type: DamageType,
    additional_damage: i32,
    additional_damage_type: DamageType,
) -> WeaponInfo {
    WeaponInfo {
        common: item_common("test_weapon"),
        weight: 0.0,
        min_rank: 0,
        hold_type: String::new(),
        strength: 0,
        wisdom: 0,
        caliber: 0.0,
        qty_in_aim_shot: 1,
        qty_in_auto_shot: 1,
        mp_to_shot: 0,
        mp_to_reload: 0,
        basic_damage,
        additional_damage,
        basic_damage_type,
        additional_damage_type,
        range: 0,
        basic_quality: 0,
        basic_accuracy_percent: 0,
        shot_sound: String::new(),
        autoshot_sound: String::new(),
        ammo_load_sound: String::new(),
        hold_model: String::new(),
        flash_effect_name: String::new(),
        barrel: None,
        shell: None,
        max_scatter: 0,
    }
}

fn ammo_row(
    basic_damage: i32,
    basic_damage_type: DamageType,
    additional_damage: i32,
    additional_damage_type: DamageType,
) -> AmmoInfo {
    AmmoInfo {
        common: item_common("test_ammo"),
        caliber: 0.0,
        shells_effect: String::new(),
        basic_damage,
        additional_damage,
        basic_damage_type,
        additional_damage_type,
        range: 0,
        falloff_level: 0,
        damage_falloff: 0,
        basic_quality: 0,
        damage_radius: 0.0,
        trace_effect: String::new(),
        hit_effect: String::new(),
    }
}

/// Ни брони, ни дистанции: блок идёт на сырых числах таблицы.
fn block(slots: [DamageSlot; 3], resistances: Resistances) -> BlockOutcome {
    apply_block(slots, None, HitZone::Body, false, 0.0, 0.0, resistances)
}

/// Три слота, каждый из своей пары колонок: `sub_5BA9C0`. Каждое число и тип различны, так что мутант, меняющий два слота или читающий не ту колонку, падает.
#[test]
fn a_shot_builds_three_slots_and_only_the_base_one_is_a_sum() {
    let w = weapon_row(6, DamageType::Energy, 10, DamageType::Shock);
    let a = ammo_row(15, DamageType::Strike, 20, DamageType::Flame);
    let slots = shot_slots(&w, Some(&a));

    assert_eq!(
        slots[0],
        DamageSlot {
            amount: 21,
            damage_type: DamageType::Strike
        }
    );
    assert_eq!(
        slots[1],
        DamageSlot {
            amount: 10,
            damage_type: DamageType::Shock
        }
    );
    assert_eq!(
        slots[2],
        DamageSlot {
            amount: 20,
            damage_type: DamageType::Flame
        }
    );
    // Отвергнутое чтение, из-за которого порт не наносил урона вовсе: тип базового слота — патрона, никогда не оружия.
    assert_ne!(slots[0].damage_type, w.basic_damage_type);
}

/// Оружие с собственным `basic_damage_type` `none` (22 из 49 поставляемых строк, среди них `k16`) всё равно наносит урон своего патрона. Это ровно тот дефект, что исправили три слота.
#[test]
fn a_weapon_typed_none_still_deals_its_cartridges_damage() {
    let w = weapon_row(0, DamageType::None, 0, DamageType::None);
    let a = ammo_row(15, DamageType::Strike, 0, DamageType::None);
    let slots = shot_slots(&w, Some(&a));
    assert!(!slots[0].is_skipped(), "the base slot must survive");

    let out = block(slots, Resistances::default());
    assert_eq!(out.health_lost, 15);
    assert_eq!(out.total, 15);
    assert_ne!(out.health_lost, 0, "the whole point of the fix");
}

/// Без патрона (машина, холодное оружие) базовый слот берёт тип собственной ячейки оружия: строка `tech.txt` несёт `12,strike` сама, и урон не должен обнуляться.
#[test]
fn without_a_cartridge_the_base_slot_takes_the_weapons_own_type() {
    let w = weapon_row(12, DamageType::Strike, 0, DamageType::None);
    let slots = shot_slots(&w, None);
    assert_eq!(slots[0].amount, 12);
    assert_eq!(slots[0].damage_type, DamageType::Strike);
    assert!(!slots[0].is_skipped());
    assert_eq!(block(slots, Resistances::default()).health_lost, 12);
}

/// Пропуск проверяется как `amount != 0 && type != 0`, обе половины, и `Unknown` считается типом ноль, потому что парсер оригинала зажимает всё не из списка в `0`.
#[test]
fn a_slot_is_skipped_on_a_zero_amount_or_a_zero_type() {
    assert!(DamageSlot {
        amount: 0,
        damage_type: DamageType::Strike
    }
    .is_skipped());
    assert!(DamageSlot {
        amount: 5,
        damage_type: DamageType::None
    }
    .is_skipped());
    assert!(DamageSlot {
        amount: 5,
        damage_type: DamageType::Unknown
    }
    .is_skipped());
    assert!(!DamageSlot {
        amount: 5,
        damage_type: DamageType::Strike
    }
    .is_skipped());
    // Отрицательные величины не ноль, поэтому НЕ пропускаются: `sub_584750` отрицательной дать не может (зажимает в ноль), но тест закрепляет сравнение как `!= 0`, а не `<= 0`.
    assert!(!DamageSlot {
        amount: -5,
        damage_type: DamageType::Strike
    }
    .is_skipped());
}

/// Пропуск проверяется ПОСЛЕ брони и затухания, а не на числе таблицы: слот, уменьшенный до нуля, пропускается, хотя колонка говорит 10.
#[test]
fn a_slot_scaled_to_zero_by_range_is_skipped() {
    let slots = [
        DamageSlot {
            amount: 10,
            damage_type: DamageType::Strike,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
    ];
    // 10 - 200 * 10 / 10 = -190, зажато в 0.
    let out = apply_block(
        slots,
        None,
        HitZone::Body,
        false,
        200.0,
        10.0,
        Resistances::default(),
    );
    assert_eq!(out.slots[0].scaled, 0);
    assert_eq!(out.slots[0].outcome, DamageOutcome::Nothing);
    assert_eq!(out.health_lost, 0);
    assert_eq!(out.total, 0);
}

/// В итог блока доходят только физические виды: `sub_5844B0` возвращает ноль для остальных трёх, даже когда они наносят урон. Исчерпывающе, чтобы мутант, добавляющий ещё один вид, упал.
#[test]
fn only_strike_energy_and_explosive_reach_the_block_total() {
    for flavour in [
        DamageType::Strike,
        DamageType::Energy,
        DamageType::Explosive,
    ] {
        assert!(contributes_to_total(flavour), "{flavour:?} must count");
    }
    for flavour in [
        DamageType::Shock,
        DamageType::Electric,
        DamageType::Flame,
        DamageType::None,
        DamageType::Unknown,
    ] {
        assert!(!contributes_to_total(flavour), "{flavour:?} must not count");
    }
}

/// Асимметрия, ради которой `apply_block` и есть: ТОТ ЖЕ flame-урон не сопротивляется в слоте 1 и сопротивляется в слоте 3, и очки слота 1 доходят до итога, а слота 3 нет.
#[test]
fn the_base_slot_bypasses_resistance_while_the_additional_slots_do_not() {
    let resistances = Resistances {
        flame: 50,
        ..Default::default()
    };
    let in_base = [
        DamageSlot {
            amount: 100,
            damage_type: DamageType::Flame,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
    ];
    let base = block(in_base, resistances);
    assert_eq!(base.health_lost, 100, "slot 1 is never resisted");
    assert_eq!(base.total, 100, "slot 1 counts whatever its type");

    let in_third = [
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
        DamageSlot {
            amount: 100,
            damage_type: DamageType::Flame,
        },
    ];
    let third = block(in_third, resistances);
    assert_eq!(third.health_lost, 50, "slot 3 is resisted");
    assert_eq!(third.total, 0, "flame never reaches the total");
    // Отвергнутое симметричное чтение: два слота НЕ должны совпасть.
    assert_ne!(base.health_lost, third.health_lost);
    assert_ne!(base.total, third.total);
}

/// Целый реалистичный блок: `mag31` с shock-патроном: ударная база, shock от оружия, flame от боеприпаса. Каждый пул бьётся по-своему, и итог считает только базу.
#[test]
fn a_three_flavour_block_splits_between_the_pools() {
    let w = weapon_row(6, DamageType::None, 10, DamageType::Shock);
    let a = ammo_row(15, DamageType::Strike, 20, DamageType::Flame);
    let resistances = Resistances {
        shock: 50,
        electric: 0,
        flame: 25,
    };
    let out = block(shot_slots(&w, Some(&a)), resistances);

    // Слот 1: 6 + 15 = 21 strike, прямо из пула.
    assert_eq!(out.slots[0].outcome, DamageOutcome::Health(21));
    assert_eq!(out.slots[0].counted, 21);
    // Слот 2: 10 shock при сопротивлении 50 уходит в очки хода цели, не в HP.
    assert_eq!(out.slots[1].outcome, DamageOutcome::Shock(5));
    assert_eq!(out.slots[1].counted, 0);
    // Слот 3: 20 flame при сопротивлении 25 доходит до HP.
    assert_eq!(out.slots[2].outcome, DamageOutcome::Health(15));
    assert_eq!(out.slots[2].counted, 0);

    // HP теряет базу плюс flame и ничего от shock.
    assert_eq!(out.health_lost, 36);
    assert_ne!(out.health_lost, 41, "the shock must not reach HP");
    // Итог — одна база, поэтому это попадание в 36 очков играет ЛЁГКУЮ реакцию.
    assert_eq!(out.total, 21);
    assert_eq!(hit_reaction(out.total), HitReaction::Light);
}

/// Два физических слота СКЛАДЫВАЮТСЯ в итоге: именно это делает порог разрыва достижимым одним выстрелом.
#[test]
fn physical_slots_add_up_in_the_total() {
    let slots = [
        DamageSlot {
            amount: 40,
            damage_type: DamageType::Strike,
        },
        DamageSlot {
            amount: 35,
            damage_type: DamageType::Energy,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
    ];
    let out = block(slots, Resistances::default());
    assert_eq!(out.total, 75);
    assert_eq!(out.health_lost, 75);
    assert_eq!(hit_reaction(out.total), HitReaction::Heavy);
}

/// Костюм `type=strike`: вид, который пишут 9 из 13 поставляемых строк.
fn armor(body: f32, legs: f32, hands: f32, head: f32, rear_amplify: f32) -> ArmorInfo {
    armor_typed("strike", body, legs, hands, head, rear_amplify)
}

fn armor_typed(
    armor_type: &str,
    body: f32,
    legs: f32,
    hands: f32,
    head: f32,
    rear_amplify: f32,
) -> ArmorInfo {
    ArmorInfo {
        common: ItemCommon {
            sys_name: "test".to_owned(),
            name: "Test".to_owned(),
            basic_cost: 0,
            item_model: String::new(),
            item_shader: String::new(),
            item_width: 0,
            item_height: 0,
            description: String::new(),
        },
        weight: 0.0,
        min_rank: 0,
        armor_type: armor_type.to_owned(),
        strength: 0,
        slots: 0,
        body,
        legs,
        hands,
        head,
        rear_amplify,
        mp_to_activate: 0,
        suit: "norm".to_owned(),
    }
}

/// Четыре зоны читают четыре разные колонки: мутант, сводящий две в одно поле, ловится здесь.
#[test]
fn each_zone_reads_its_own_column() {
    let a = armor(1.0, 0.9, 0.8, 1.5, 2.0);
    assert_eq!(HitZone::Body.multiplier(&a), 1.0);
    assert_eq!(HitZone::Legs.multiplier(&a), 0.9);
    assert_eq!(HitZone::Hands.multiplier(&a), 0.8);
    assert_eq!(HitZone::Head.multiplier(&a), 1.5);
}

/// `rear_amplify` умножает значение зоны и только когда выстрел пришёл сзади. На слоте, для которого броня ЕСТЬ, ворота типа не мешают.
#[test]
fn a_shot_from_behind_multiplies_by_rear_amplify() {
    let a = armor(1.0, 0.9, 0.8, 1.5, 2.0);
    assert_eq!(
        armour_multiplier(&a, HitZone::Body, false, DamageType::Strike),
        1.0
    );
    assert_eq!(
        armour_multiplier(&a, HitZone::Body, true, DamageType::Strike),
        2.0
    );
    assert_eq!(
        armour_multiplier(&a, HitZone::Hands, true, DamageType::Strike),
        1.6
    );
}

// Ворота типа (первый `cmp` `sub_537790`) и что `sub_584750` делает с его нулём.

/// Поставляемый `armors.txt`, прочитанный прямо с диска: та же конвенция «пропуск, когда корпус не смонтирован», что у тестов видов `logic/movement.rs`. Смысл чтения настоящего файла: ожидаемые числа берутся из данных игры, а не из представления модуля о них.
fn shipped_armors() -> Option<Table> {
    let base = crate::test_support::paths::game_dir();
    let bytes = crate::data::Assets::new(base).read_bytes("scripts/logic/armors.txt")?;
    Some(Table::parse("armors.txt", &bytes).expect("armors.txt must parse"))
}

/// Одна строка настоящей таблицы в собственной форме модуля. Переносятся только колонки, которые читает шаг урона; остальное — нейтральные значения фикстуры.
fn shipped_row(table: &Table, sys_name: &str) -> ArmorInfo {
    let row = table
        .rows()
        .find(|row| {
            row.required("sys_name")
                .is_ok_and(|name| name.trim() == sys_name)
        })
        .unwrap_or_else(|| panic!("armors.txt must ship a `{sys_name}` row"));
    let column = |name: &str| {
        row.f32(name)
            .unwrap_or_else(|_| panic!("{sys_name}.{name}"))
    };
    armor_typed(
        row.required("type").expect("type").trim(),
        column("body"),
        column("legs"),
        column("hands"),
        column("head"),
        column("rear_amplify"),
    )
}

/// Обязательный случай на настоящих данных: `nohomoto_sunset` — костюм `energy`, и против слота `strike` `sub_537790` возвращает ровно `0.0`: не колонку `body`, не `1.0`.
///
/// Обе стороны границы закреплены на ОДНОЙ строке, так что единственная разница между утверждениями — вид слота.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_energy_suit_returns_exactly_zero_against_a_strike_slot() {
    let Some(table) = shipped_armors() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let sunset = shipped_row(&table, "nohomoto_sunset");
    assert_eq!(sunset.armor_type, "energy", "the row's own type cell");
    assert_eq!(sunset.body, 0.2, "the row's own body column");

    let mismatched = armour_multiplier(&sunset, HitZone::Body, false, DamageType::Strike);
    let matched = armour_multiplier(&sunset, HitZone::Body, false, DamageType::Energy);
    assert_eq!(mismatched, 0.0, "wrong flavour -- `fldz`");
    assert_eq!(matched, 0.2, "right flavour -- the body column");
    // Отвергнутое чтение, с которым порт и шёл до сих пор: колонка зоны применяется какого бы вида ни был слот.
    assert_ne!(mismatched, matched);
    assert_ne!(mismatched, 0.2);
}

/// И следствие, обратное тому, как выглядит множитель `0.0`: слот получает ПОЛНЫЙ урон, потому что `sub_584750` держит свою `1.0`, когда вызов вернул ноль.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_energy_suit_leaves_a_strike_slot_at_full_damage() {
    let Some(table) = shipped_armors() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let sunset = shipped_row(&table, "nohomoto_sunset");

    let through = amount_after_armour_and_range(
        100.0,
        DamageType::Strike,
        Some(&sunset),
        HitZone::Body,
        false,
        0.0,
        0.0,
    );
    assert_eq!(through, 100.0, "wrong-flavour armour scales by 1.0");
    // Два чтения, которых тут быть НЕ должно: `0.0` (множитель буквально) и `20.0` (колонка применена независимо от типа).
    assert_ne!(through, 0.0);
    assert_ne!(through, 20.0);

    let energy = amount_after_armour_and_range(
        100.0,
        DamageType::Energy,
        Some(&sunset),
        HitZone::Body,
        false,
        0.0,
        0.0,
    );
    assert_eq!(energy, 20.0, "the flavour it IS for is cut to a fifth");
}

/// Практический вес находки, измеренный на поставляемой таблице, а не доказанный рассуждением: НИ ОДНА строка не пишет остальные четыре вида, так что слот `shock`, `electric`, `explosive` или `flame` не встречает в игре ничего, что его уменьшает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn no_shipped_row_protects_against_anything_but_strike_or_energy() {
    let Some(table) = shipped_armors() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    assert_eq!(table.len(), 13, "the shipped row count");

    let mut strike = 0;
    let mut energy = 0;
    for row in table.rows() {
        let sys_name = row
            .required("sys_name")
            .expect("sys_name")
            .trim()
            .to_owned();
        let suit = shipped_row(&table, &sys_name);
        match suit.armor_type.as_str() {
            "strike" => strike += 1,
            "energy" => energy += 1,
            other => panic!("unexpected armour type `{other}` on `{sys_name}`"),
        }
        for flavour in [
            DamageType::Shock,
            DamageType::Electric,
            DamageType::Explosive,
            DamageType::Flame,
        ] {
            for zone in [HitZone::Head, HitZone::Body, HitZone::Hands, HitZone::Legs] {
                assert_eq!(
                    armour_multiplier(&suit, zone, true, flavour),
                    0.0,
                    "`{sys_name}` must not protect against {flavour:?} on {zone:?}"
                );
            }
        }
    }
    assert_eq!((strike, energy), (9, 4), "the shipped flavour split");
}

/// Ворота проверяются ДО переключателя зон и до `rear_amplify`, так что несовпадение даёт ноль в каждой зоне и с любой стороны: `rear_amplify` его не оживит.
#[test]
fn the_type_gate_runs_ahead_of_the_zone_and_of_rear_amplify() {
    let energy_suit = armor_typed("energy", 0.5, 0.6, 0.7, 0.8, 3.0);
    for zone in [HitZone::Head, HitZone::Body, HitZone::Hands, HitZone::Legs] {
        for from_rear in [false, true] {
            assert_eq!(
                armour_multiplier(&energy_suit, zone, from_rear, DamageType::Strike),
                0.0,
                "{zone:?} from_rear={from_rear}"
            );
        }
    }
    // Тот же костюм на своём виде всё ещё читает колонки и усиливает сзади, так что ноль выше — ворота типа, а не сломанный поиск.
    assert_eq!(
        armour_multiplier(&energy_suit, HitZone::Head, true, DamageType::Energy),
        2.4
    );
}

/// `sub_584750` проверяет ВОЗВРАЩЁННОЕ ПРОИЗВЕДЕНИЕ, а не сравнение типов: строка брони с колонкой ровно `0.0` отбрасывается так же и пропускает весь удар. Ни одна поставляемая строка сюда не попадает (наименьшее число в этих колонках `0.2`), но оверлей данных мог бы, и защита воспроизведена, а не отрицана рассуждением.
#[test]
fn a_zero_column_is_discarded_exactly_like_a_wrong_flavour() {
    let perfect = armor(0.0, 1.0, 1.0, 1.0, 1.0);
    assert_eq!(
        armour_multiplier(&perfect, HitZone::Body, false, DamageType::Strike),
        0.0
    );
    let through = amount_after_armour_and_range(
        100.0,
        DamageType::Strike,
        Some(&perfect),
        HitZone::Body,
        false,
        0.0,
        0.0,
    );
    assert_eq!(through, 100.0, "a 0.0 factor never multiplies");
    assert_ne!(through, 0.0, "the reading that would make the suit perfect");
    // `rear_amplify` ноль делает то же со строкой, что иначе защищает.
    let no_rear = armor(0.5, 0.5, 0.5, 0.5, 0.0);
    assert_eq!(
        armour_multiplier(&no_rear, HitZone::Body, true, DamageType::Strike),
        0.0
    );
    assert_eq!(
        armour_multiplier(&no_rear, HitZone::Body, false, DamageType::Strike),
        0.5
    );
}

/// Оба загрузчика сворачивают невыписанное написание на `0` у `none`, поэтому броня с типом, которого нет в лестнице оригинала, защищает от слота `none` и ни от чего больше.
#[test]
fn an_unlisted_armour_spelling_compares_equal_to_none() {
    let odd = armor_typed("plasma", 0.5, 0.5, 0.5, 0.5, 1.0);
    assert_eq!(
        armour_multiplier(&odd, HitZone::Body, false, DamageType::None),
        0.5
    );
    assert_eq!(
        armour_multiplier(&odd, HitZone::Body, false, DamageType::Unknown),
        0.5
    );
    assert_eq!(
        armour_multiplier(&odd, HitZone::Body, false, DamageType::Strike),
        0.0
    );
    // И костюм `none` — то же самое, записанное по-списочному.
    let none = armor_typed("none", 0.5, 0.5, 0.5, 0.5, 1.0);
    assert_eq!(
        armour_multiplier(&none, HitZone::Body, false, DamageType::Unknown),
        0.5
    );
}

/// Главное на уровне блока: ОДИН выстрел, один костюм, три слота разных видов, и режется только слот, для которого костюм. Каждое число точное, а числа до исправления закреплены как отвергнутое чтение.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_energy_suit_cuts_only_the_energy_slot_of_a_three_slot_shot() {
    let Some(table) = shipped_armors() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let sunset = shipped_row(&table, "nohomoto_sunset");
    let slots = [
        DamageSlot {
            amount: 100,
            damage_type: DamageType::Energy,
        },
        DamageSlot {
            amount: 50,
            damage_type: DamageType::Strike,
        },
        DamageSlot {
            amount: 30,
            damage_type: DamageType::Flame,
        },
    ];
    let out = apply_block(
        slots,
        Some(&sunset),
        HitZone::Body,
        false,
        0.0,
        0.0,
        Resistances::default(),
    );

    assert_eq!(out.slots[0].scaled, 20, "energy meets the 0.2 body column");
    assert_eq!(
        out.slots[1].scaled, 50,
        "strike passes an energy suit whole"
    );
    assert_eq!(out.slots[2].scaled, 30, "so does flame");
    assert_eq!(out.health_lost, 100);
    assert_eq!(out.total, 70, "energy + strike; flame never counts");
    assert!(tears_the_body_apart(out.total, &shipped()));
    // Что порт давал, пока броня игнорировала тип слота: каждый слот уменьшался на 0.2.
    assert_ne!(out.health_lost, 36);
    assert_ne!(out.total, 30);
}

/// Затухание вычитает ДЕСЯТУЮ долю `distance * coefficient`, а не всё произведение.
#[test]
fn falloff_divides_the_distance_term_by_ten() {
    assert_eq!(after_falloff(100.0, 20.0, 5.0), 90.0);
    assert_eq!(after_falloff(100.0, 0.0, 5.0), 100.0);
}

/// Нижний зажим — ноль: достаточно далёкий выстрел не наносит урона, а не лечит.
#[test]
fn a_shot_beyond_its_range_clamps_to_zero_rather_than_going_negative() {
    let out = amount_after_armour_and_range(
        10.0,
        DamageType::Strike,
        None,
        HitZone::Body,
        false,
        1000.0,
        5.0,
    );
    assert_eq!(out, 0.0);
}

/// Проверка порядка: броня масштабирует базу ДО того, как затухание вычитает, поэтому вдвое меньшая броня меняет результат меньше, чем намекал бы полный член затухания при обратном порядке.
#[test]
fn armour_scales_before_falloff_subtracts() {
    let half = armor(0.5, 0.5, 0.5, 0.5, 1.0);
    let got = amount_after_armour_and_range(
        100.0,
        DamageType::Strike,
        Some(&half),
        HitZone::Body,
        false,
        20.0,
        5.0,
    );
    // Верный порядок: 100*0.5 = 50, затем 50 - 20*5/10 = 40.
    assert_eq!(got, 40.0);
    // Обратный порядок дал бы (100 - 10) * 0.5 = 45, и этого быть НЕ должно.
    assert!((got - 45.0).abs() > 1.0);
}

/// Сопротивление — процент, усечённый к нулю.
#[test]
fn resistance_is_a_percentage_truncated_toward_zero() {
    assert_eq!(resisted(100.0, 0), 100);
    assert_eq!(resisted(100.0, 25), 75);
    assert_eq!(resisted(100.0, 100), 0);
    // 33% от 10 — 6.7, усечение к 6, а не округление к 7.
    assert_eq!(resisted(10.0, 33), 6);
}

/// Незажатый случай, о котором док модуля: сопротивление за 100 превращает урон в лечение. Закреплено, чтобы будущей правке «это же надо зажать» пришлось спорить с тестом.
#[test]
fn a_resistance_past_one_hundred_heals_instead_of_hurting() {
    // Поставляемое electric_res `motty` 100 плюс +90 `electric_implant`.
    assert_eq!(resisted(50.0, 190), -45);
}

/// Физические виды сопротивления не читают вовсе: у них единственная несопротивляемая ветка оригинала.
#[test]
fn strike_energy_and_explosive_ignore_every_resistance() {
    let all_resistant = Resistances {
        shock: 90,
        electric: 90,
        flame: 90,
    };
    for flavour in [
        DamageType::Strike,
        DamageType::Energy,
        DamageType::Explosive,
    ] {
        assert_eq!(
            route(60.0, flavour, all_resistant),
            DamageOutcome::Health(60),
            "{flavour:?} must be unresisted"
        );
    }
}

/// Flame — единственный сопротивляемый вид, доходящий до HP.
#[test]
fn flame_reaches_health_but_is_resisted() {
    let r = Resistances {
        flame: 40,
        ..Default::default()
    };
    assert_eq!(
        route(100.0, DamageType::Flame, r),
        DamageOutcome::Health(60)
    );
}

/// Shock и electric идут в свои пулы (очки хода, точность), а не сливаются в здоровье.
#[test]
fn shock_and_electric_go_to_their_own_pools_not_to_health() {
    let r = Resistances {
        shock: 50,
        electric: 20,
        flame: 0,
    };
    assert_eq!(route(100.0, DamageType::Shock, r), DamageOutcome::Shock(50));
    assert_eq!(
        route(100.0, DamageType::Electric, r),
        DamageOutcome::Electric(80)
    );
}

/// `none` и невыписанное написание не делают ничего.
#[test]
fn none_and_unknown_do_nothing() {
    let r = Resistances::default();
    assert_eq!(route(100.0, DamageType::None, r), DamageOutcome::Nothing);
    assert_eq!(route(100.0, DamageType::Unknown, r), DamageOutcome::Nothing);
}

/// Поставляемые константы, согласованные со значением `explosion_damage_base` в `unit_inv.rs` (файл закреплён тестом на настоящих данных в `tests/logic_movepoints.rs`). Значит только одно поле; остальные — поставляемые числа, чтобы ничто не читалось произвольным.
fn shipped() -> UnitInv {
    UnitInv {
        hex_cost_factor1: 10.0,
        hex_cost_factor2: 1.2,
        hex_cost_factor3: 100.0,
        hex_cost_run_factor: 1.31,
        hex_cost_crouch_factor: 2.0,
        turn_angle_for_1mp: 90.0,
        mps_for_pose_change: 7,
        max_weight_factor: 2.5,
        mps_for_turn_strength_factor: 1.5,
        mps_for_turn_weight_factor: 1.1,
        movepoints_for_use: 3,
        movepoints_for_shipment: 0,
        movepoints_for_landing: 0,
        accuracy_common_factor: 1.0,
        accuracy_unit_factor: 1.2,
        accuracy_ammo_factor: 1.0,
        accuracy_distance_factor: 1.0,
        accuracy_distance_power: 1.1,
        accuracy_weapon_value: 1.01,
        accuracy_weapon_factor: 100.0,
        accuracy_sit_factor: 0.25,
        snapshot_accuracy_factor: 2.0,
        autoshot_accuracy_factor: 2.5,
        accuracy_fall_factor: 1.0,
        accuracy_min_scatter: 0.3,
        accuracy_max_scatter: 0.6,
        grenade_max_bounce: 1,
        grenade_throw_factor1: 7.0,
        grenade_throw_factor2: 0.07,
        grenade_throw_factor3: 10.0,
        grenade_throw_factor4: 10.0,
        grenade_accuracy_factor: 90.0,
        grenade_distance_factor: 3.3,
        explosion_damage_base: 70.0,
        damage_fall_off_factor: 10.0,
        blood: 1.0,
        dexterity_max: 100,
        strength_dexterity_max: 190,
        strength_wisdom_max: 220,
        strength_accuracy_max: 190,
        accuracy_drive_max: 250,
        extra: crate::logic::unit_inv::UnitInvExtra::IMAGE,
    }
}

/// Непоставляемый второй член нулевой, так что всё правило — плоское `total >= 70`. Закреплено значением, потому что на нём стоит всё чтение `explosion_damage_base`.
#[test]
fn the_unshipped_factor_is_zero() {
    assert_eq!(shipped().extra.explosion_damage_factor, 0.0);
}

/// ⛔ Краснеет на зашитом нуле: `explosion_damage_factor` — строка `unit_inv.txt`. С `0.5` правило
/// `total >= total * 0.5 + 70` требует 140 очков за событие.
#[test]
fn the_explosion_factor_comes_from_unit_inv() {
    let mut inv = shipped();
    inv.extra.explosion_damage_factor = 0.5;
    assert!(!tears_the_body_apart(139, &inv));
    assert!(tears_the_body_apart(140, &inv));
    assert!(tears_the_body_apart(70, &shipped()));
}

/// Порог при поставляемых константах по обе стороны и ровно на нём: сравнение `>=`, так что 70 само разрывает тело.
#[test]
fn seventy_points_in_one_event_tears_the_body_apart() {
    let inv = shipped();
    assert!(!tears_the_body_apart(69, &inv));
    assert!(tears_the_body_apart(70, &inv));
    assert!(tears_the_body_apart(200, &inv));
    assert!(!tears_the_body_apart(0, &inv));
}

/// Урон, что ЛЕЧИТ (случай сопротивления за 100 выше), — отрицательный итог, и он далёк от порога.
#[test]
fn a_healing_event_never_tears_the_body_apart() {
    let inv = shipped();
    assert!(!tears_the_body_apart(-90, &inv));
}

/// Общее двучленное правило с множителем, которого поставляемые данные дать не могут: при `factor = 0.5` порог удваивается, потому что `total >= total/2 + base` значит `total >= 2*base`.
#[test]
fn a_nonzero_factor_moves_the_threshold() {
    assert!(!tears_the_body_apart_with(139, 70.0, 0.5));
    assert!(tears_the_body_apart_with(140, 70.0, 0.5));
    // Множитель от единицы и выше делает правило неудовлетворимым для положительного урона: от этого у оригинала тоже нет защиты.
    assert!(!tears_the_body_apart_with(1_000_000, 70.0, 1.0));
}

/// Разделение реакции по обе стороны `cmovg` и ровно на нём: 40 ещё лёгкая.
#[test]
fn over_forty_points_plays_the_heavy_reaction() {
    assert_eq!(hit_reaction(1), HitReaction::Light);
    assert_eq!(hit_reaction(40), HitReaction::Light);
    assert_eq!(hit_reaction(41), HitReaction::Heavy);
    assert_eq!(hit_reaction(1000), HitReaction::Heavy);
}

/// Коды, что толкает оригинал, и то, что они отличаются от собственной `3` смерти.
#[test]
fn the_reaction_codes_are_the_originals() {
    assert_eq!(HitReaction::Light.code(), 4);
    assert_eq!(HitReaction::Heavy.code(), 7);
    assert_ne!(HitReaction::Light.code(), 3);
    assert_ne!(HitReaction::Heavy.code(), 3);
}

/// Запасной вариант голого тела — строка `base` из `armors.txt` поле в поле (`{ДАН}`: strike 1.0/0.9/0.8/1.5, rear 2.0). Порт, «упрощающий» его до отсутствия брони, стирает штраф оригинала за голую голову.
#[test]
fn the_bare_body_row_is_the_shipped_base_line() {
    let bare = bare_body_armor();
    assert_eq!(bare.armor_type, "strike");
    assert_eq!(
        (bare.body, bare.legs, bare.hands, bare.head),
        (1.0, 0.9, 0.8, 1.5)
    );
    assert_eq!(bare.rear_amplify, 2.0);
}

/// Запасной вариант в деле: голое тело получает ещё ПОЛОВИНУ удара в голову и двойной сзади: подстановка `base` в `sub_584750` оригинала, которая и делает настоящими выстрелы в голову «убивает с первого раза в любую броню» со слов владельца.
#[test]
fn a_bare_body_takes_amplified_damage_in_the_head_and_from_behind() {
    let bare = bare_body_armor();
    let empty = || DamageSlot {
        amount: 0,
        damage_type: DamageType::None,
    };
    let slots = [
        DamageSlot {
            amount: 10,
            damage_type: DamageType::Strike,
        },
        empty(),
        empty(),
    ];

    let front = apply_block(
        slots,
        Some(&bare),
        HitZone::Head,
        false,
        0.0,
        0.0,
        Resistances::default(),
    );
    assert_eq!(front.health_lost, 15, "10 * 1.5 in a bare head");
    assert_eq!(front.slots[0].base, 10, "the raw figure stays visible");

    let rear = apply_block(
        slots,
        Some(&bare),
        HitZone::Head,
        true,
        0.0,
        0.0,
        Resistances::default(),
    );
    assert_eq!(rear.health_lost, 30, "10 * 1.5 * 2.0 from behind");
}

/// Шок и электричество слотов 2 и 3 уходят в свои суммы после сопротивления, HP не трогают.
#[test]
fn shock_and_electric_are_summed_per_pool_and_skip_health() {
    let out = block(
        [
            DamageSlot {
                amount: 7,
                damage_type: DamageType::Strike,
            },
            DamageSlot {
                amount: 40,
                damage_type: DamageType::Shock,
            },
            DamageSlot {
                amount: 20,
                damage_type: DamageType::Electric,
            },
        ],
        Resistances {
            shock: 50,
            electric: 25,
            flame: 0,
        },
    );
    assert_eq!(out.health_lost, 7);
    assert_eq!(out.shock(), 20);
    assert_eq!(out.electric(), 15);
}

/// Строка ленты «Повреждение»: пары по слотам, одинаковые типы складываются, нули и пустые слоты отсеяны; слот 1 без сопротивления, шок и огонь с ним.
#[test]
fn the_reported_pairs_merge_kinds_and_drop_zeros() {
    let out = block(
        [
            DamageSlot {
                amount: 10,
                damage_type: DamageType::Strike,
            },
            DamageSlot {
                amount: 8,
                damage_type: DamageType::Strike,
            },
            DamageSlot {
                amount: 30,
                damage_type: DamageType::Shock,
            },
        ],
        Resistances {
            shock: 50,
            ..Resistances::default()
        },
    );
    assert_eq!(
        out.reported(),
        vec![(18, DamageType::Strike), (15, DamageType::Shock)]
    );
    let empty = block(
        [DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        }; 3],
        Resistances::default(),
    );
    assert!(empty.reported().is_empty());
}

/// Короткие названия видов в `str_res.txt`: `dt_st`, `dt_sh`, `dt_en`, `dt_el`, `dt_fl`, `dt_ex`.
#[test]
fn short_kind_names_are_the_dt_keys() {
    assert_eq!(short_name_key(DamageType::Strike), "dt_st");
    assert_eq!(short_name_key(DamageType::Shock), "dt_sh");
    assert_eq!(short_name_key(DamageType::Energy), "dt_en");
    assert_eq!(short_name_key(DamageType::Electric), "dt_el");
    assert_eq!(short_name_key(DamageType::Flame), "dt_fl");
    assert_eq!(short_name_key(DamageType::Explosive), "dt_ex");
}

/// Техника (`sub_585100`): только слот 1, в ОЗ с затуханием, без брони и сопротивлений; шок/электричество слотов 2-3 не применяются.
#[test]
fn a_vehicle_takes_only_the_first_slot_into_health() {
    let slots = [
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
        DamageSlot {
            amount: 26,
            damage_type: DamageType::Electric,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
    ];
    let block = apply_tech_block(slots, 1.0, 0.0);
    assert_eq!(block.health_lost, 0);
    assert!(
        block.reported().is_empty(),
        "электричество по технике не идёт"
    );
    let slots = [
        DamageSlot {
            amount: 12,
            damage_type: DamageType::Strike,
        },
        DamageSlot {
            amount: 30,
            damage_type: DamageType::Shock,
        },
        DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        },
    ];
    let block = apply_tech_block(slots, 0.0, 0.0);
    assert_eq!(block.health_lost, 12);
    assert_eq!(block.shock(), 0);
}
