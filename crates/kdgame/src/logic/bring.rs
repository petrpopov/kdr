//! Bring-квесты: что значит «отряд несёт предмет» и как предмет изымается.
//!
//! Имя предмета в `bring(item, who)` — это имя НАБОРА `Scripts/Logic/item_sets.txt`, а не
//! `sys_name` из пяти таблиц предметов: все 28 предметов живых `task : bring(...)` — строки
//! этого файла (`docs/audit/recon-bring-tract.md` §4). Оригинал разрешает имя
//! (`sub_5C6E70` → `sub_537C60`: чтение файла, точное сравнение ПЕРВОЙ колонки) и парсит
//! ЗНАЧЕНИЕ строки вещевым парсером `sub_53C890` (tolower по всей строке — порт делает то же
//! в [`super::things::ThingScript::parse`]); владелец у bring-акта равен 0, поэтому вещи не
//! материализуются — каждый вызов скрипта превращается в ОДИН вызов слота приёмника:
//!
//! * `money(N)` — слот 1: Finder накапливает сумму и сверяет с КОШЕЛЬКОМ отряда
//!   (`sub_628CB0`: `sum += N; ok = sum <= sub_52BCE0()`, знаковое `setle`), Taker вычитает
//!   сумму (`sub_628CE0`: `sub_52F9E0(sub_52BCE0() - N)`) — изъятие ЧАСТИЧНОЕ;
//! * всякая вещь — слот 11 с парой (маска класса, ИМЯ-ИЗ-ВЫЗОВА): `sub_628D50` сканирует семь
//!   разрядов хранения по хранилищам стороны игрока и сравнивает имена предметов ТОЧНО
//!   (`sub_628E90` → `sub_537F80` + `char_traits::compare`). `k52_normal` ищет оружие `k52`,
//!   `toshi_case` — ключ `case` (`item_sets.txt:216`).
//!
//! Флаг ok Finder-акта — это `v11`/`[ebp+var_1D8]` из `[ПСК]` `sub_629330`: вопрос «Вы желаете
//! отдать предметы?» гейтится им (`[ДИЗ 0x6293e8: cmp [var_1D8],0 … jz]`), тем же — импульс
//! `on pre_success` (`sub_629260`, `[ДИЗ 0x6292fb]`).
//!
//! # ⚠️ KDR-147 (баг 1): разряд 6 (гнёзда имплантов) порт из скана УБИРАЕТ — сужение владельца
//!
//! Бинарь сканирует разряд 6 и у игрока: `[ДИЗ 0x628dc0: cmp edi,8 / jz 0x628dd4]` — шестой
//! разряд пропускается только у держателя стороны 8 (гражданский), а границы разрядов — таблица
//! `0x690010` (`12..22` для разряда 6), то есть ровно [`super::death::Group::Implants`]. Строгое
//! чтение бинаря означает: оригинал предложил бы «отдать» и вынул ВСТАВЛЕННЫЙ имплант — что и
//! показал живой прогон порта 17.09 (база знаний хакера, первый квест Тору). Владелец велел
//! считать установленное непереносимым: вынимать импланты игра не даёт ни одним действием, и
//! квестовая выдача — не та дверь, которая это право должна появиться. Поэтому все обходы
//! носимости/изъятия здесь идут по [`super::death::Inventory::iter_items_outside`] — слоты вне
//! группы 6. Помечено как сужение против буквы бинаря, не как прочтение.
//!
//! [`crate::logic::carried::class`] — те же одиннадцать масок классов, снятые с конструкторов
//! `*Info` (`docs/audit/recon-fast-access-mask.md` §2); таблица §4
//! `docs/superpowers/specs/2026-09-04-kdr77-bring-item-set-carry-and-take.md` снимает их
//! вторым путём — с фабрик вещевого парсера (`sub_53D3F0`, jump table 0x53D549).

use super::carried::Carried;
use super::item_sets::ItemSets;
use super::things::ThingSpec;

/// Одна проверка набора: деньги — против кошелька отряда, вещь — против инвентарей отряда.
///
/// Вещь живёт как [`Carried`] того же вида, что ищем: вид — это маска класса из §4 спеки
/// (`key`→0x80, `weapon`→1, `implant`→8, …), имя — СЫРОЕ имя из вызова скрипта.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CarryCheck {
    /// `money(N)`; голое `money()` — N = 0 (`sub_53D8F0`: число опционально).
    Money(i32),
    /// Вещевой вызов: вид и имя. Не [`Carried::Money`] — деньги здесь никогда не предмет.
    Thing(Carried),
}

/// Разрешить имя набора в список проверок по порядку строки.
///
/// `None` — имени в `item_sets.txt` нет: у оригинала это промах `sub_537C60`, и тогда ни
/// импульса «нашёл», ни вопроса «отдать?» не бывает вовсе (`sub_629330`: `[ДИЗ 0x6293e0]`).
/// `info(...)` пропускается: при владельце 0 (у bring-актов он всегда 0,
/// `[ДИЗ 0x629386: push 0]`) гейт `*this != 0` в `sub_53D3F0` закрывает весь свитч целиком —
/// ни предмета, ни записи в реестре знаний (`dword_70F5C4`, см. ревью KDR-103 в
/// `KNOWN_DIVERGENCES.md`).
#[must_use]
pub fn resolve_set_checks(sets: &ItemSets, name: &str) -> Option<Vec<CarryCheck>> {
    let script = &sets.get(name)?.script;
    let mut checks = Vec::new();
    for spec in &script.items {
        match spec {
            ThingSpec::Money(amount) => checks.push(CarryCheck::Money(amount.unwrap_or(0))),
            ThingSpec::Info { .. } => {}
            ThingSpec::Key(name) => checks.push(CarryCheck::Thing(Carried::Key(name.clone()))),
            ThingSpec::Weapon { name, .. } => {
                checks.push(CarryCheck::Thing(Carried::Weapon {
                    weapon: name.clone(),
                    ammo: None,
                    rounds: None,
                }));
            }
            ThingSpec::Ammo { name, .. } => {
                checks.push(CarryCheck::Thing(Carried::Ammo {
                    ammo: name.clone(),
                    count: None,
                }));
            }
            ThingSpec::Armor(name) => {
                checks.push(CarryCheck::Thing(Carried::Armor(name.clone())));
            }
            ThingSpec::Implant(name) => {
                checks.push(CarryCheck::Thing(Carried::Implant(name.clone())));
            }
            ThingSpec::Camera(name) => {
                checks.push(CarryCheck::Thing(Carried::Camera(name.clone())));
            }
            ThingSpec::Shield(name) => {
                checks.push(CarryCheck::Thing(Carried::Shield(name.clone())));
            }
            ThingSpec::Scanner(name) => {
                checks.push(CarryCheck::Thing(Carried::Scanner(name.clone())));
            }
            ThingSpec::Grenade(name) => {
                checks.push(CarryCheck::Thing(Carried::Grenade(name.clone())));
            }
            ThingSpec::Medikit { name, .. } => {
                checks.push(CarryCheck::Thing(Carried::Medikit {
                    equipment: name.clone(),
                    charge: None,
                }));
            }
        }
    }
    Some(checks)
}

/// Несёт ли предмет этот вид и это имя. Вид — вариант [`Carried`] (≙ маска класса), имя —
/// `sys_name` (у ключа — само его имя): точное сравнение `sub_628E90`.
#[must_use]
pub fn carried_matches(thing: &Carried, wanted: &Carried) -> bool {
    match (thing, wanted) {
        (Carried::Key(a), Carried::Key(b))
        | (Carried::Implant(a), Carried::Implant(b))
        | (Carried::Camera(a), Carried::Camera(b))
        | (Carried::Shield(a), Carried::Shield(b))
        | (Carried::Armor(a), Carried::Armor(b))
        | (Carried::Scanner(a), Carried::Scanner(b))
        | (Carried::Grenade(a), Carried::Grenade(b)) => a == b,
        (
            Carried::Weapon {
                weapon: a,
                ammo: _,
                rounds: _,
            },
            Carried::Weapon {
                weapon: b,
                ammo: _,
                rounds: _,
            },
        ) => a == b,
        (Carried::Ammo { ammo: a, count: _ }, Carried::Ammo { ammo: b, count: _ }) => a == b,
        (
            Carried::Medikit {
                equipment: a,
                charge: _,
            },
            Carried::Medikit {
                equipment: b,
                charge: _,
            },
        ) => a == b,
        // Разные виды с одним именем НЕ совпадают: маска класса входит в скан.
        _ => false,
    }
}

/// Скан Finder-акта: И по проверкам в порядке строки.
///
/// * деньги: накопительная сумма всех money-токенов, уже встретившихся до первой неудачи,
///   не превосходит кошелёк (`sub_628CB0`: суммирование идёт только пока `ok != 0`, `setle`);
/// * вещь: несёт ХОТЬ ОДНО тело стороны игрока — `carries` отвечает за обход инвентарей.
///
/// Результат `false` — ни вопроса, ни импульса (`sub_629330`/`sub_629260`).
#[must_use]
pub fn finder_ok(
    checks: &[CarryCheck],
    purse: i32,
    mut carries: impl FnMut(&Carried) -> bool,
) -> bool {
    let mut ok = true;
    let mut money = 0;
    for check in checks {
        match check {
            CarryCheck::Money(amount) => {
                if ok {
                    money += amount;
                    ok = money <= purse;
                }
            }
            CarryCheck::Thing(wanted) => {
                if ok && !carries(wanted) {
                    ok = false;
                }
            }
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::super::table::Table;
    use super::*;

    /// Живые строки `item_sets.txt` — столбцы ровно в том виде, как их шипит игра.
    const SETS: &str = "\
sys_name\tcontent\tcaliber\tdescription
money500\tmoney(500)\t\t
notebook\tkey(notebook)\t\t
toshi_case\tkey(case)\t\t
k52_normal\tweapon (k52,standart_army_shell,10)\t1.6\t
set_backpack\tmedikit(advanced_medikit, 500) medikit(advanced_medikit) grenade(handy_grenade)\t\t
mixed\tmoney(300) key(case)\t\t
bare\tmoney()\t\t
encyclopedia\tinfo(weapon, database_06)\t\t
";

    fn sets() -> ItemSets {
        // Записи разделяет `\r\n` (`split_records`), а шипнутый файл — CP1251; в этой фикстуре
        // только ASCII, так что замена конца строки — единственная поправка на путь чтения.
        let bytes = SETS.replace('\n', "\r\n");
        ItemSets::from_table(&Table::parse("item_sets.txt", bytes.as_bytes()).expect("таблица"))
    }

    #[test]
    fn money_and_key_sets_resolve_into_checks() {
        let sets = sets();
        assert_eq!(
            resolve_set_checks(&sets, "money500"),
            Some(vec![CarryCheck::Money(500)])
        );
        assert_eq!(
            resolve_set_checks(&sets, "notebook"),
            Some(vec![CarryCheck::Thing(Carried::Key("notebook".to_owned()))])
        );
    }

    #[test]
    fn the_set_looks_for_the_key_the_call_named_not_the_set_named() {
        let sets = sets();
        // [ДАН] item_sets.txt:216 `toshi_case	key(case)` — квест bring(toshi_case)
        // обязан искать ключ `case`, а не «toshi_case».
        assert_eq!(
            resolve_set_checks(&sets, "toshi_case"),
            Some(vec![CarryCheck::Thing(Carried::Key("case".to_owned()))])
        );
    }

    #[test]
    fn a_weapon_set_searches_the_weapon_kind_by_its_first_argument() {
        let sets = sets();
        assert_eq!(
            resolve_set_checks(&sets, "k52_normal"),
            Some(vec![CarryCheck::Thing(Carried::Weapon {
                weapon: "k52".to_owned(),
                ammo: None,
                rounds: None,
            })])
        );
    }

    #[test]
    fn a_multi_call_set_keeps_the_call_order_and_one_check_per_call() {
        let sets = sets();
        // [ДАН] item_sets.txt:5 `set_backpack` — три вызова: две аптечки и граната.
        assert_eq!(
            resolve_set_checks(&sets, "set_backpack"),
            Some(vec![
                CarryCheck::Thing(Carried::Medikit {
                    equipment: "advanced_medikit".to_owned(),
                    charge: None,
                }),
                CarryCheck::Thing(Carried::Medikit {
                    equipment: "advanced_medikit".to_owned(),
                    charge: None,
                }),
                CarryCheck::Thing(Carried::Grenade("handy_grenade".to_owned())),
            ])
        );
    }

    #[test]
    fn a_mixed_set_carries_money_and_a_thing_in_call_order() {
        let sets = sets();
        assert_eq!(
            resolve_set_checks(&sets, "mixed"),
            Some(vec![
                CarryCheck::Money(300),
                CarryCheck::Thing(Carried::Key("case".to_owned())),
            ])
        );
    }

    #[test]
    fn a_bare_money_call_means_zero() {
        let sets = sets();
        // `sub_53D8F0`: число в скобках опционально, отсутствующее — 0.
        assert_eq!(
            resolve_set_checks(&sets, "bare"),
            Some(vec![CarryCheck::Money(0)])
        );
    }

    #[test]
    fn info_calls_are_skipped() {
        let sets = sets();
        // Владелец bring-акта 0: гейт `*this != 0` в `sub_53D3F0` закрывает свитч — пусто.
        assert_eq!(resolve_set_checks(&sets, "encyclopedia"), Some(vec![]));
    }

    #[test]
    fn an_unknown_name_resolves_to_none() {
        let sets = sets();
        assert_eq!(resolve_set_checks(&sets, "no_such_set"), None);
    }

    #[test]
    fn the_finder_asks_for_the_whole_money_amount_at_once() {
        // Токен один, кошелёк меньше суммы — ok=0; кошелёк ровно суммы — ok=1.
        let checks = [CarryCheck::Money(500)];
        assert!(!finder_ok(&checks, 499, |_| true));
        assert!(finder_ok(&checks, 500, |_| true));
    }

    #[test]
    fn the_finder_accumulates_money_calls_before_the_purse_check() {
        // Два money-токена: сумма 300+300=600 против кошелька 500 — не несём.
        let checks = [CarryCheck::Money(300), CarryCheck::Money(300)];
        assert!(!finder_ok(&checks, 500, |_| true));
        assert!(finder_ok(&checks, 600, |_| true));
    }

    #[test]
    fn the_finder_needs_every_thing_of_the_set() {
        let checks = [
            CarryCheck::Thing(Carried::Medikit {
                equipment: "advanced_medikit".to_owned(),
                charge: None,
            }),
            CarryCheck::Thing(Carried::Grenade("handy_grenade".to_owned())),
        ];
        // Найдена только аптечка — ok=0.
        assert!(!finder_ok(&checks, 0, |wanted| matches!(
            wanted,
            Carried::Medikit { .. }
        )));
        // Найдено всё (две одинаковые аптечки принимаются тем же предикатом — у скана
        // оригинала вопрос «сколько экземпляров» не стоит: `sub_628D50` отвечает
        // «находится ли вообще»).
        assert!(finder_ok(&checks, 0, |wanted| matches!(
            wanted,
            Carried::Medikit { .. } | Carried::Grenade(_)
        )));
    }

    #[test]
    fn a_kind_mismatch_with_the_same_name_is_not_a_match() {
        // Маска класса входит в скан: ключ `case` — это НЕ граната `case`.
        assert!(!carried_matches(
            &Carried::Grenade("case".to_owned()),
            &Carried::Key("case".to_owned())
        ));
        assert!(carried_matches(
            &Carried::Key("case".to_owned()),
            &Carried::Key("case".to_owned())
        ));
    }

    #[test]
    fn a_weapon_match_ignores_ammo_and_rounds() {
        // Скан сравнивает ТОЛЬКО имя: чем заряжен найденный ствол, скану безразлично.
        assert!(carried_matches(
            &Carried::Weapon {
                weapon: "k52".to_owned(),
                ammo: Some("standart_army_shell".to_owned()),
                rounds: Some(10),
            },
            &Carried::Weapon {
                weapon: "k52".to_owned(),
                ammo: None,
                rounds: None,
            }
        ));
    }
}
