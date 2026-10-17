//! Список допущенных героев после загрузки — чистая функция сейва: ни прошлая партия, ни прошлый
//! сейв того же запуска в него не протекают.

use super::*;
use crate::logic::pol::quest::QuestState;
use crate::logic::pol::runtime::{self, PolRuntime};
use crate::logic::squad::roster;

const CAMPAIGN: &str = "\
quest add_jerom =
\ttask : talk(jerom);
\ton success : add_hero(jerom);
.
quest add_dinara =
\ttask : talk(dinara);
\ton success : add_hero(dinara);
.
";

fn campaign() -> PolRuntime {
    PolRuntime::from_sources(vec![("probe.act".to_owned(), CAMPAIGN.as_bytes().to_vec())])
}

fn assets() -> Assets {
    Assets::new("/nonexistent-kdr-roster".into())
}

/// Сейв с кампанией, где закрыты квесты `completed`, и с записанным списком `roster`.
fn save_with(completed: &[&str], roster: Option<Vec<(String, i32)>>, rev: Option<u32>) -> SaveData {
    let live = campaign();
    let mut pol = live.snapshot();
    for name in completed {
        let id = live.registry().quest_by_name(name).expect("квест кампании");
        pol.quests[id.index()].state = QuestState::Completed;
    }
    let mut data = SaveData::empty_body();
    data.pol = Some(pol);
    data.hero_roster = roster;
    data.hero_roster_rev = rev;
    data
}

fn admitted() -> Vec<String> {
    roster::peek(|roster| {
        roster
            .saved()
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .map(|(name, _)| name)
            .collect()
    })
}

fn load(data: &SaveData) {
    runtime::install(campaign());
    apply(data, &assets()).expect("сейв ложится на свою кампанию");
}

/// Загрузка заменяет список целиком: после сейва A сейв B даёт ровно список B. {ДИЗ} чтение
/// `sub_5C2A50` начинается с `sub_5C2970` → `sub_5CAC80` (очистка таблицы `+0x8C`) и только потом
/// читает пары `sub_5CAE80`.
#[test]
fn loading_save_b_after_save_a_gives_exactly_the_roster_of_b() {
    roster::reset();
    let a = save_with(
        &["add_jerom"],
        Some(vec![("jerom".to_owned(), 1)]),
        Some(HERO_ROSTER_REV),
    );
    let b = save_with(
        &["add_dinara"],
        Some(vec![("dinara".to_owned(), 1)]),
        Some(HERO_ROSTER_REV),
    );
    load(&a);
    assert_eq!(admitted(), ["jerom"]);
    load(&b);
    assert_eq!(admitted(), ["dinara"], "ничего от сейва A");
    roster::reset();
}

/// Сейв без куска не оставляет списка прошлого сейва: у оригинала чтение начинается со стёрки, а
/// список для такого сейва порт строит из его собственного состояния скриптов.
#[test]
fn a_save_without_the_roster_does_not_inherit_the_previous_one() {
    roster::reset();
    roster::with(|live| live.allow("katrin"));
    load(&save_with(&[], None, None));
    assert!(
        admitted().is_empty(),
        "ни одного закрытого квеста вербовки — никто не допущен, а не katrin из прошлой партии"
    );
    roster::reset();
}

/// Случай владельца: квест `add_jerom` закрыт (его `on success: add_hero(jerom)` отыграл), а
/// записанный ранней сборкой список Джерома не несёт. Сейв без отметки ревизии — список
/// восстанавливается по исполненным актам, и Джером снова допущен.
#[test]
fn an_early_save_with_a_completed_recruiting_quest_admits_the_hero() {
    roster::reset();
    load(&save_with(
        &["add_jerom", "add_dinara"],
        Some(vec![("dinara".to_owned(), 1)]),
        None,
    ));
    assert_eq!(admitted(), ["dinara", "jerom"]);
    roster::reset();
}

/// Сейв новой ревизии читается как есть: восстановление по скриптам его не трогает.
#[test]
fn a_current_save_is_taken_exactly_as_written() {
    roster::reset();
    load(&save_with(
        &["add_jerom", "add_dinara"],
        Some(vec![("dinara".to_owned(), 1), ("jerom".to_owned(), -1)]),
        Some(HERO_ROSTER_REV),
    ));
    assert_eq!(admitted(), ["dinara"]);
    assert_eq!(roster::peek(|roster| roster.count("jerom")), -1);
    roster::reset();
}
