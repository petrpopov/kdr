//! Записи героев после загрузки — ровно записи сейва: ни прошлая партия, ни прошлый сейв того же
//! запуска в них не протекают.

use super::*;
use crate::logic::hero_records::{self, HeroRecord};

fn record(rank: i32) -> HeroRecord {
    HeroRecord {
        implants: Vec::new(),
        items: Vec::new(),
        levelup: Default::default(),
        health_max: None,
        experience: None,
        rank: Some(rank),
    }
}

fn names() -> Vec<String> {
    hero_records::all()
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

fn load(data: &SaveData) {
    apply(data, &Assets::new("/nonexistent-kdr-hero-records".into())).expect("сейв ложится");
}

/// Загрузка A, затем B: записи ровно B. {ДИЗ} чтение хвоста `game_logic` `sub_57B220` начинается
/// с очистки хранилища — `0x57B54F call 0x57C070`, — и только потом читает записи.
#[test]
fn loading_save_b_after_save_a_gives_exactly_the_records_of_b() {
    hero_records::reset();
    let mut a = SaveData::empty_body();
    a.hero_records = Some(vec![("job".to_owned(), record(3))]);
    let mut b = SaveData::empty_body();
    b.hero_records = Some(vec![("tony".to_owned(), record(5))]);
    load(&a);
    assert_eq!(names(), ["job"]);
    load(&b);
    assert_eq!(names(), ["tony"], "ничего от сейва A");
    assert_eq!(hero_records::lookup("tony").and_then(|r| r.rank), Some(5));
    hero_records::reset();
}

/// Сейв без куска (ранняя сборка порта) не наследует записи прошлой партии: восстанавливать их
/// не из чего, загрузка оставляет хранилище пустым.
#[test]
fn a_save_without_the_records_does_not_inherit_the_previous_ones() {
    hero_records::reset();
    hero_records::replace_all(&[("katrin".to_owned(), record(7))]);
    load(&SaveData::empty_body());
    assert!(
        names().is_empty(),
        "katrin из прошлой партии осталась: {:?}",
        names()
    );
}
