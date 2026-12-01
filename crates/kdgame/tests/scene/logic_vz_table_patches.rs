//! Задача 2 плана BrainRipper для ВЗ: слой `kdrport_update/vz/Scripts/` поверх НАСТОЯЩЕГО
//! эффективного стока (`KDR_STOCK_DIR`, паки `PoLmis` сильнее `Data`).
//!
//! Проверяются ровно согласованные записи, а не полный файл v7:
//!
//! * `pol/locale.txt` — №12 (тексты ордеров 3/4) и №19 (два существующих OGG);
//! * `pol/locale2.txt` — №2/18 (имена подкреплений, `ammo_info`, «Панда» на девять залпов,
//!   пределы/восстановление/реакция по `unit_inv.txt` и `sub_526BE0`), без робота из №13;
//! * `pol/random_phrases.txt` — №16 (фазы 10–13 у всех 76 строк);
//! * `Logic/panic.txt` — №20 (порог морали 20: 55/10/15/20);
//! * `Logic/weapons.txt` — №5 (звуки и отображаемый базовый тип «Волка 1»).
//!
//! `{ДАН}`: числа сняты с поставочных `unit_inv.txt` и `weapons.txt`; `{ДИЗ}`: пределы
//! `sub_531020`, раны снижают только точность и ловкость `sub_526BE0`, бросок реакции
//! `sub_528110`. Слой лежит только в `vz/`: КДР и 1.8 его не видят.

use crate::common::stock_dir;
use kdgame::core::game_dir::GameKind;
use kdgame::data::Assets;
use kdgame::data::locale::Locale;
use kdgame::data::locale2::Locale2;
use kdgame::data::table::Table;
use kdgame::logic::damage::shot_slots;
use kdgame::logic::items::{DamageType, ItemTables};
use kdgame::logic::panic::{PanicState, PanicTable};
use kdgame::logic::people::PeopleTables;
use kdgame::logic::random_phrases::RandomPhrases;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const LOCALE: &str = "Scripts/pol/locale.txt";
const LOCALE2: &str = "Scripts/pol/locale2.txt";
const RANDOM_PHRASES: &str = "Scripts/pol/random_phrases.txt";
const WEAPONS: &str = "Scripts/Logic/weapons.txt";
const PANIC: &str = "Scripts/Logic/panic.txt";

fn repo_update_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../kdrport_update")
}

/// Сток без слоя и с ним; `None`, когда это не установка ВЗ или в ней стоит собственный
/// `kdrport_update` (тогда тест мерил бы чужой слой).
fn assets_pair() -> Option<(Assets, Assets)> {
    let base = stock_dir()?;
    if base.join("kdrport_update").is_dir() {
        kdgame::testkit::skip::no_data(format!(
            "в каталоге ВЗ {} стоит свой kdrport_update",
            base.display()
        ));
        return None;
    }
    let without = Assets::with_mod(base.clone(), "");
    if without.game() != GameKind::PowerOfLaw {
        kdgame::testkit::skip::no_data(format!("{} — не установка ВЗ", base.display()));
        return None;
    }
    let with = Assets::with_update_dirs(base, "", &[repo_update_dir()]);
    Some((without, with))
}

fn bytes(assets: &Assets, logical: &str) -> Vec<u8> {
    assets
        .read_bytes(logical)
        .unwrap_or_else(|| panic!("{logical} не читается через VFS"))
}

/// Колонки таблицы по ключу; ключи и значения — как у `Table`, без пересборки грамматики.
fn columns(
    assets: &Assets,
    logical: &str,
    key: &str,
    names: &[&str],
) -> BTreeMap<String, Vec<String>> {
    let table = Table::parse(logical, &bytes(assets, logical)).expect("таблица разбирается");
    table
        .rows()
        .filter_map(|row| {
            let key = row.get(key)?;
            Some((
                key.to_owned(),
                names
                    .iter()
                    .map(|name| row.get(name).unwrap_or_default().to_owned())
                    .collect(),
            ))
        })
        .collect()
}

fn locale2_rows(assets: &Assets) -> BTreeMap<String, String> {
    columns(assets, LOCALE2, "sys_id", &["text"])
        .into_iter()
        .map(|(key, cells)| (key, cells.into_iter().next().unwrap_or_default()))
        .collect()
}

fn phrase_rows(assets: &Assets) -> BTreeMap<String, (String, String)> {
    columns(assets, RANDOM_PHRASES, "sys_name", &["phases", "phrases"])
        .into_iter()
        .map(|(key, cells)| (key, (cells[0].clone(), cells[1].clone())))
        .collect()
}

/// №12 и №19: тексты двух ордеров и две ссылки на реально лежащие OGG.
#[test]
fn locale_links_the_existing_ogg_files_and_swaps_drone_order_texts() {
    let Some((stock, patched)) = assets_pair() else {
        return;
    };
    let stock_locale = Locale::parse("locale.txt", &bytes(&stock, LOCALE)).expect("сток");
    let locale = Locale::parse("locale.txt", &bytes(&patched, LOCALE)).expect("слой");

    // №19: обе цели существуют в PoLmis/Sounds.pak, исходный `layer_a.ogg` — нет.
    let mad = locale.get("mad_preacher_delich_1").expect("фраза есть");
    assert_eq!(mad.sound, "sounds/missions/layer/layer_1.ogg");
    assert!(mad.has_sound());
    assert_eq!(
        mad.text,
        stock_locale
            .get("mad_preacher_delich_1")
            .expect("сток")
            .text,
        "текст не меняется"
    );
    assert_eq!(
        stock_locale
            .get("mad_preacher_delich_1")
            .expect("сток")
            .sound,
        "sounds/missions/layer/layer_a.ogg"
    );

    let katy = locale.get("katy_5floor_7").expect("фраза есть");
    assert_eq!(katy.sound, "sounds/missions/katy/katy_5floor_7.ogg");
    assert!(katy.has_sound());
    assert_eq!(katy.text, "Да пошел ты!");

    assert!(
        patched
            .read_bytes("sounds/missions/layer/layer_1.ogg")
            .is_some(),
        "layer_1.ogg читается из паков"
    );
    assert!(
        patched
            .read_bytes("sounds/missions/katy/katy_5floor_7.ogg")
            .is_some(),
        "katy_5floor_7.ogg читается из паков"
    );
    assert!(
        patched
            .read_bytes("sounds/missions/layer/layer_a.ogg")
            .is_none(),
        "опечаточного layer_a.ogg в паках нет"
    );

    // №12: ордер 3 — «Орион 12», ордер 4 — Штурмовая группа; озвучка общая.
    assert_eq!(
        locale.say("drone_use_3").text,
        "Хотите передать запрос в Управление? (Ордер на вызов группы «Орион 12»)"
    );
    assert_eq!(
        locale.say("drone_use_4").text,
        "Хотите передать запрос в Управление? (Ордер на вызов Штурмовой группы)"
    );
    for key in ["drone_use_3", "drone_use_4"] {
        assert_eq!(locale.say(key).sound, "sounds/missions/dron/use.ogg");
        assert_eq!(
            stock_locale.say(key).sound,
            "sounds/missions/dron/use.ogg",
            "{key}: озвучка не меняется"
        );
    }

    // №13 (сокращённый `salim_aqua_c_13`) в план не входит.
    assert_eq!(
        locale.say("salim_aqua_c_13").text,
        stock_locale.say("salim_aqua_c_13").text
    );
}

/// №2 и №18: слой меняет ровно 8 записей и добавляет ровно 13, без строк из v7 сверх плана.
#[test]
fn locale2_changes_only_the_agreed_records() {
    let Some((stock, patched)) = assets_pair() else {
        return;
    };
    let stock_rows = locale2_rows(&stock);
    let patched_rows = locale2_rows(&patched);

    let added: BTreeSet<&str> = patched_rows
        .keys()
        .filter(|key| !stock_rows.contains_key(*key))
        .map(String::as_str)
        .collect();
    let removed: Vec<&str> = stock_rows
        .keys()
        .filter(|key| !patched_rows.contains_key(*key))
        .map(String::as_str)
        .collect();
    let changed: BTreeSet<&str> = stock_rows
        .iter()
        .filter(|(key, text)| patched_rows.get(*key) != Some(*text))
        .map(|(key, _)| key.as_str())
        .collect();

    let expected_added: BTreeSet<&str> = [
        "people.havok_1.name",
        "people.police_r.name",
        "people.havok_r.name",
        "people.stormtrooper_r.name",
        "people.ultraops_r.name",
        "people.controller_r.name",
        "people.police_sniper_r.name",
        "people.police_driver_r.name",
        "people.some_guy.name",
        "people.layer_a.name",
        "tech.cyber_patrol_un.ammo_info",
        "tech.mark_un.ammo_info",
        "tech.drone_observer.ammo_info",
    ]
    .into_iter()
    .collect();
    let expected_changed: BTreeSet<&str> = [
        "tech.mortar_tank.description",
        "tech.mortar_tank_r.description",
        "traits_desc.accuracy.desc",
        "traits_desc.dexterity.desc",
        "traits_desc.intelligence.desc",
        "traits_desc.mechanics.desc",
        "traits_desc.reaction.desc",
        "traits_desc.strength.desc",
    ]
    .into_iter()
    .collect();

    assert_eq!(added, expected_added);
    assert_eq!(changed, expected_changed);
    assert!(removed.is_empty(), "потеряны записи: {removed:?}");

    // №13: варианта робота `cyber_patrol_un_1` в слое нет.
    let locale2 = Locale2::parse("locale2.txt", &bytes(&patched, LOCALE2)).expect("слой");
    assert_eq!(locale2.field("tech", "cyber_patrol_un_1", "name"), "");
    assert_eq!(locale2.field("tech", "cyber_patrol_un_1", "ammo_info"), "");

    // №2: подписи боеприпаса появляются у трёх штатных единиц.
    for (tech, label) in [
        ("cyber_patrol_un", "Стандартные армейские патроны"),
        ("mark_un", "Стандартные полицейские патроны"),
        ("drone_observer", "Шокер"),
    ] {
        assert_eq!(locale2.field("tech", tech, "ammo_info"), label, "{tech}");
    }

    // №18: «Панда» — девять залпов в обеих записях (v7 исправил только первую).
    for key in [
        "tech.mortar_tank.description",
        "tech.mortar_tank_r.description",
    ] {
        let text = locale2.get(key);
        assert!(text.contains("за девять залпов"), "{key}: {text}");
        assert!(!text.contains("за шесть залпов"), "{key}: {text}");
    }

    // №18: пределы и восстановление — по поставочному `unit_inv.txt`, а не по памяти патча.
    let accuracy = locale2.get("traits_desc.accuracy.desc");
    assert!(accuracy.contains("20 единиц за раунд"), "{accuracy}");
    assert!(accuracy.contains("(точность+сила)<190"), "{accuracy}");
    assert!(accuracy.contains("(точность+вождение)<250"), "{accuracy}");
    assert!(
        stock_rows
            .get("traits_desc.accuracy.desc")
            .expect("сток")
            .contains("10 единиц за раунд"),
        "до правки было 10"
    );
    assert!(
        locale2
            .get("traits_desc.dexterity.desc")
            .contains("(ловкость+сила)<190")
    );
    assert!(
        locale2
            .get("traits_desc.intelligence.desc")
            .contains("(интеллект+сила)<220")
    );
    assert!(
        locale2
            .get("traits_desc.mechanics.desc")
            .contains("(вождение+точность)<250")
    );
    let strength = locale2.get("traits_desc.strength.desc");
    assert!(strength.contains("(сила+ловкость)<190"));
    assert!(strength.contains("(сила+интеллект)<220"));
    assert!(strength.contains("(сила+точность)<190"));
    // Раны снижают только точность и ловкость (`sub_526BE0`): у реакции фразы о ранах больше нет.
    assert!(!locale2.get("traits_desc.reaction.desc").contains("ранения"));
}

/// №2: имена доходят до `PeopleTables` — источника подписи под курсором и на Tab.
#[test]
fn reinforcement_names_and_tech_ammo_info_reach_people_tables() {
    let Some((stock, patched)) = assets_pair() else {
        return;
    };
    let stock_people = PeopleTables::load(&stock).expect("сток читается");
    let people = PeopleTables::load(&patched).expect("слой читается");

    for (unit, name) in [
        ("havok_1", "Разрушитель"),
        ("police_r", "Полицейский"),
        ("havok_r", "Разрушитель"),
        ("stormtrooper_r", "Штурмовик"),
        ("ultraops_r", "Ликвидатор"),
        ("controller_r", "Контроллер"),
        ("police_sniper_r", "Снайпер"),
        ("police_driver_r", "Водитель"),
        ("some_guy", "Обыватель"),
        ("layer_a", "Известный адвокат"),
    ] {
        assert_eq!(people.people[unit].name, name, "{unit}");
        assert_eq!(
            stock_people.people[unit].name, "",
            "{unit}: до слоя имя пустое"
        );
    }

    for (tech, label) in [
        ("cyber_patrol_un", "Стандартные армейские патроны"),
        ("mark_un", "Стандартные полицейские патроны"),
        ("drone_observer", "Шокер"),
    ] {
        assert_eq!(people.tech[tech].ammo_info, label, "{tech}");
    }
}

/// №16: фазы 10–13 у всех 76 строк; ключи фраз и персонажи не тронуты.
#[test]
fn random_phrases_add_phases_10_to_13_without_touching_the_phrases() {
    let Some((stock, patched)) = assets_pair() else {
        return;
    };
    let stock_rows = phrase_rows(&stock);
    let patched_rows = phrase_rows(&patched);
    assert_eq!(stock_rows.len(), 76);
    assert_eq!(patched_rows.len(), 76);

    for (name, (phases, phrases)) in &stock_rows {
        let (new_phases, new_phrases) = patched_rows.get(name).expect("строка остаётся");
        assert_eq!(
            new_phases,
            &format!("{phases}.10.11.12.13"),
            "{name}: только фазы"
        );
        assert_eq!(new_phrases, phrases, "{name}: ключи фраз не меняются");
    }

    let table = RandomPhrases::parse("random_phrases.txt", &bytes(&patched, RANDOM_PHRASES))
        .expect("слой разбирается");
    let stock_table = RandomPhrases::parse("random_phrases.txt", &bytes(&stock, RANDOM_PHRASES))
        .expect("сток разбирается");
    for name in stock_rows.keys() {
        let Some(first) = table.bucket(name, 0).first().cloned() else {
            panic!("{name}: фаза 0 не пуста");
        };
        let same = std::slice::from_ref(&first);
        assert_eq!(table.bucket(name, 10), same, "{name}: фаза 10");
        for phase in 1..=13 {
            assert_eq!(
                table.bucket(name, phase),
                same,
                "{name}: фаза {phase} даёт ту же реплику"
            );
        }
        assert!(
            stock_table.bucket(name, 10).is_empty(),
            "{name}: до правки фазы 10 не было"
        );
    }
}

/// №20: порог морали 20 стал 55/10/15/20; строки 19 и 30 не тронуты.
#[test]
fn panic_moves_only_the_morale_20_row() {
    let Some((stock, patched)) = assets_pair() else {
        return;
    };
    let stock_table = PanicTable::parse(&bytes(&stock, PANIC)).expect("сток");
    let table = PanicTable::parse(&bytes(&patched, PANIC)).expect("слой");

    assert_eq!(stock_table.rows().len(), table.rows().len());
    for (before, after) in stock_table.rows().zip(table.rows()) {
        assert_eq!(before.morale_threshold, after.morale_threshold);
        if before.morale_threshold == 20 {
            assert_ne!(before.bounds, after.bounds, "строка 20 меняется");
        } else {
            assert_eq!(
                before.bounds, after.bounds,
                "строка {} та же",
                before.morale_threshold
            );
        }
    }

    let row = table.row_for(20).expect("строка 20");
    for (got, want) in row.bounds.iter().zip([0.55_f32, 0.65, 0.80, 1.0]) {
        assert!((*got - want).abs() < 1e-6, "bounds: {got} != {want}");
    }
    let stock_row = stock_table.row_for(20).expect("строка 20");
    for (got, want) in stock_row.bounds.iter().zip([0.45_f32, 0.55, 0.70, 0.90]) {
        assert!((*got - want).abs() < 1e-6, "сток bounds: {got} != {want}");
    }

    // Мораль 20 и 29 выбирают строку 20; 19 — строку 10; 30 — строку 30.
    assert_eq!(table.row_for(20).expect("20").morale_threshold, 20);
    assert_eq!(table.row_for(29).expect("29").morale_threshold, 20);
    assert_eq!(table.row_for(19).expect("19").morale_threshold, 10);
    assert_eq!(table.row_for(30).expect("30").morale_threshold, 30);
    for morale in [19, 30] {
        assert_eq!(
            table.row_for(morale).expect("строка").bounds,
            stock_table.row_for(morale).expect("строка").bounds,
            "мораль {morale}: строка не меняется"
        );
    }

    // Границы интервалов строки 20.
    let [normal, shock, panic, berserk] = row.bounds;
    assert_eq!(row.state_of_roll(0.0), PanicState::Normal);
    assert_eq!(row.state_of_roll(normal), PanicState::Normal);
    assert_eq!(row.state_of_roll(normal + 0.0001), PanicState::Shock);
    assert_eq!(row.state_of_roll(shock), PanicState::Shock);
    assert_eq!(row.state_of_roll(shock + 0.0001), PanicState::Panic);
    assert_eq!(row.state_of_roll(panic), PanicState::Panic);
    assert_eq!(row.state_of_roll(panic + 0.0001), PanicState::Berserk);
    assert_eq!(row.state_of_roll(berserk), PanicState::Berserk);
    assert_eq!(row.state_of_roll(0.9999), PanicState::Berserk);
    // Та же бросок на стоковой строке: сдвиг виден на границе 0.55.
    assert_eq!(
        stock_row.state_of_roll(stock_row.bounds[1]),
        PanicState::Shock
    );
    assert_eq!(row.state_of_roll(row.bounds[0]), PanicState::Normal);
    assert_eq!(
        stock_row.state_of_roll(row.bounds[0]),
        PanicState::Panic,
        "на новой границе 0.55 сток уже паникует"
    );
}

/// №5: правятся только звуки и отображаемый базовый тип «Волка 1»; числа боя те же.
#[test]
fn weapons_change_only_the_agreed_sound_fields_and_wolf1_basic_type() {
    let Some((stock, patched)) = assets_pair() else {
        return;
    };
    let stock_items = ItemTables::load(&stock).expect("сток");
    let items = ItemTables::load(&patched).expect("слой");

    let changed: BTreeSet<&str> = stock_items
        .weapons
        .iter()
        .filter(|(name, weapon)| items.weapons.get(name.as_str()) != Some(*weapon))
        .map(|(name, _)| name.as_str())
        .collect();
    let expected: BTreeSet<&str> = [
        "minimi", "minimi_a", "minimi_b", "k4", "rk8", "vortex", "wolf1",
    ]
    .into_iter()
    .collect();
    assert_eq!(changed, expected);

    for (name, shot, autoshot, reload) in [
        (
            "minimi",
            "weapons/minimi_s",
            "weapons/minimi_as",
            "weapons/minimi_r",
        ),
        (
            "minimi_a",
            "weapons/minimia_s",
            "weapons/minimia_as",
            "weapons/minimi_r",
        ),
        (
            "minimi_b",
            "weapons/minimib_s",
            "weapons/minimib_as",
            "weapons/minimib_r",
        ),
        ("k4", "weapons/k4_s", "weapons/k4_as", "weapons/Rk2_r"),
        ("rk8", "weapons/k4_as", "weapons/k4_as", "weapons/Rk2_r"),
        (
            "vortex",
            "weapons/vortex_s",
            "weapons/vortex_s",
            "weapons/vortex_r",
        ),
    ] {
        let weapon = &items.weapons[name];
        assert_eq!(weapon.shot_sound, shot, "{name}: выстрел");
        assert_eq!(weapon.autoshot_sound, autoshot, "{name}: очередь");
        assert_eq!(weapon.ammo_load_sound, reload, "{name}: перезарядка");
    }

    // Все изменённые ссылки действительно читаются из паков.
    for name in expected {
        let weapon = &items.weapons[name];
        for sound in [
            &weapon.shot_sound,
            &weapon.autoshot_sound,
            &weapon.ammo_load_sound,
        ] {
            if sound.is_empty() {
                continue;
            }
            let path = format!("sounds/{}.wav", sound.to_ascii_lowercase());
            assert!(
                patched.read_bytes(&path).is_some(),
                "{name}: {path} должен читаться"
            );
        }
    }
    // До правки этих целей не было; поэтому опечатки и чинились.
    for missing in [
        "sounds/weapons/minimia_r.wav",
        "sounds/weapons/rk12_r.wav",
        "sounds/weapons/vortex_as.wav",
    ] {
        assert!(
            patched.read_bytes(missing).is_none(),
            "{missing} нет в паках"
        );
    }

    // Числа боя не менялись ни у одной из семи строк.
    for name in [
        "minimi", "minimi_a", "minimi_b", "k4", "rk8", "vortex", "wolf1",
    ] {
        let before = &stock_items.weapons[name];
        let after = &items.weapons[name];
        assert_eq!(
            (
                before.basic_damage,
                before.additional_damage,
                before.range,
                before.basic_quality,
                before.qty_in_aim_shot,
                before.qty_in_auto_shot,
                before.mp_to_shot,
                before.mp_to_reload,
                before.basic_accuracy_percent,
                before.max_scatter,
                before.weight,
                before.caliber,
            ),
            (
                after.basic_damage,
                after.additional_damage,
                after.range,
                after.basic_quality,
                after.qty_in_aim_shot,
                after.qty_in_auto_shot,
                after.mp_to_shot,
                after.mp_to_reload,
                after.basic_accuracy_percent,
                after.max_scatter,
                after.weight,
                after.caliber,
            ),
            "{name}: боевые числа"
        );
        assert_eq!(before.hold_type, after.hold_type, "{name}: тип удержания");
        assert_eq!(
            before.additional_damage_type, after.additional_damage_type,
            "{name}: дополнительный тип"
        );
    }

    // «Волк 1»: отображаемый БАЗОВЫЙ тип стал strike; с патроном расчёт прежний.
    let before = &stock_items.weapons["wolf1"];
    let after = &items.weapons["wolf1"];
    assert_eq!(before.basic_damage_type, DamageType::None);
    assert_eq!(after.basic_damage_type, DamageType::Strike);
    assert_eq!(after.additional_damage_type, DamageType::None);
    let ammo = &items.ammunition["standart_cannon_shell"];
    assert_eq!(
        shot_slots(before, Some(ammo)),
        shot_slots(after, Some(ammo)),
        "с патроном расчёт не меняется: тип базового слота берётся у патрона"
    );
    assert_eq!(
        shot_slots(after, Some(ammo))[0].damage_type,
        DamageType::Strike
    );
}

/// Слой лежит только в `vz/` и не добавляет в поставку звуков, RAR или паков.
#[test]
fn the_layer_is_scoped_to_power_of_law_and_ships_no_audio() {
    let repo = repo_update_dir();
    for logical in [LOCALE, LOCALE2, RANDOM_PHRASES, WEAPONS, PANIC] {
        assert!(repo.join("vz").join(logical).is_file(), "vz/{logical}");
        for other in ["kdr", "pc18", "common"] {
            assert!(
                !repo.join(other).join(logical).exists(),
                "{other}/{logical} не должен существовать"
            );
        }
    }
    assert!(GameKind::PowerOfLaw.update_subdirs().contains(&"vz"));
    assert!(!GameKind::KdrRemaster.update_subdirs().contains(&"vz"));
    assert!(!GameKind::PreRemaster18.update_subdirs().contains(&"vz"));

    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(&repo, &mut files);
    for file in files {
        let extension = file
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or_default()
            .to_ascii_lowercase();
        assert!(
            !matches!(extension.as_str(), "ogg" | "wav" | "rar" | "pak"),
            "в поставке порта не должно быть {file:?}"
        );
    }
}
