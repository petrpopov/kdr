//! Подпись YOLO-автосейва по шаблону ([`super::autosave_description`]).

use super::{autosave_description, DESCRIPTION_MAX_CHARS};
use crate::core::config::{AUTOSAVE_LEVEL_NAME_DEFAULT, AUTOSAVE_TURN_NAME_DEFAULT};

fn moment() -> time::OffsetDateTime {
    time::macros::datetime!(2026-10-02 09:05:07 UTC)
}

#[test]
fn tokens_expand_with_leading_zeros() {
    assert_eq!(
        autosave_description("YYYYMMDD_HH:mm:ss", moment()),
        "20261002_09:05:07"
    );
    assert_eq!(autosave_description("YY.MM.DD", moment()), "26.10.02");
}

/// Шаблоны по умолчанию разворачиваются целиком и укладываются в строку панели без обрезки.
#[test]
fn the_defaults_fit_the_panel_row() {
    for template in [AUTOSAVE_TURN_NAME_DEFAULT, AUTOSAVE_LEVEL_NAME_DEFAULT] {
        let name = autosave_description(template, moment());
        assert!(
            name.chars().count() < DESCRIPTION_MAX_CHARS,
            "{template:?} -> {name:?} упирается в ширину строки"
        );
        assert!(
            name.contains("09:05"),
            "{template:?} -> {name:?}: время не развернулось"
        );
        assert_ne!(name, template, "шаблон не развернулся");
    }
}

#[test]
fn a_long_name_is_cut_to_the_row_width() {
    let name = autosave_description("автосейв_ход_YYYYMMDD_HH:mm", moment());
    assert_eq!(name.chars().count(), DESCRIPTION_MAX_CHARS);
    assert_eq!(name, "автосейв_ход_20261");
}

#[test]
fn text_without_tokens_stays_and_case_matters() {
    // `mm` — минуты, `MM` — месяц; одиночные буквы не токены.
    assert_eq!(autosave_description("Y M D H m", moment()), "Y M D H m");
    assert_eq!(autosave_description("mm/MM", moment()), "05/10");
    assert_eq!(autosave_description("", moment()), "");
}
