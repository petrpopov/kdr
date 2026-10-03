//! Сам фильтр «шипнутого корпуса» (`common::shipped_corpus`): работает на синтетических
//! именах, без диска игры.

use crate::common::shipped_corpus::{is_apple_double, is_shipped_level, is_shipped_path};
use std::path::Path;

/// Сам фильтр, на синтетических именах — без тома с данными и без песочницы на диске.
///
/// Проверяет ровно то, ради чего он написан: AppleDouble уходит всегда, файлы песочницы уходят,
/// обычные шипнутые имена остаются, и отсутствие песочницы ничего не ломает.
#[test]
fn the_filter_drops_apple_double_and_sandbox_but_keeps_shipped_names() {
    assert!(is_apple_double(Path::new("/data/Maps/._h_sandbox.mllev")));
    assert!(is_apple_double(Path::new("/data/Maps/._h_house.mllev")));
    assert!(!is_apple_double(Path::new("/data/Maps/h_house.mllev")));
    // `._` только в НАЧАЛЕ имени файла; каталог с такой буквой в середине пути ни при чём.
    assert!(!is_apple_double(Path::new("/data/._maps/h_house.mllev")));
    assert!(!is_apple_double(Path::new("/data/Maps/foo._bar.mllev")));

    // Шипнутые уровни остаются — включая те два, что шипятся с заглавной буквы.
    for shipped in [
        "h_house",
        "club_out",
        "suburbia_night",
        "Cityhall",
        "Freezone",
    ] {
        assert!(
            is_shipped_level(shipped),
            "{shipped} must stay in the corpus"
        );
    }
    // Песочница уходит, в любом регистре.
    assert!(!is_shipped_level("h_sandbox"));
    assert!(!is_shipped_level("H_Sandbox"));

    let listing = [
        "/data/Maps/._h_sandbox.mllev",
        "/data/Maps/._h_house.mllev",
        "/data/Maps/h_house.mllev",
        "/data/Maps/h_sandbox.mllev",
        "/data/Maps/club_out.mllev",
        "/data/Maps/suburbia_night.mllev",
    ];
    let kept: Vec<&str> = listing
        .iter()
        .filter(|path| is_shipped_path(Path::new(path)))
        .copied()
        .collect();
    assert_eq!(
        kept,
        [
            "/data/Maps/h_house.mllev",
            "/data/Maps/club_out.mllev",
            "/data/Maps/suburbia_night.mllev",
        ]
    );

    // Корпус БЕЗ песочницы: те же имена, тот же результат — фильтр не требует, чтобы песочница
    // существовала, и ничего из поставки не выбрасывает «за компанию».
    let stock_only = ["/data/Maps/h_house.mllev", "/data/Maps/club_out.mllev"];
    let kept_stock: Vec<&str> = stock_only
        .iter()
        .filter(|path| is_shipped_path(Path::new(path)))
        .copied()
        .collect();
    assert_eq!(kept_stock, stock_only);
}
