//! Честный источник песочниц в `common::shipped_corpus`: разность `Scripts/levels.txt` и
//! `levels.txt.bak` (нужна установка игры).

use crate::common::game_dir;
use crate::common::shipped_corpus::{level_table_names, KNOWN_SANDBOX_LEVELS};
use std::collections::BTreeSet;

/// Работает ли ЧЕСТНЫЙ источник, а не только запасной [`KNOWN_SANDBOX_LEVELS`].
///
/// Без этой проверки нельзя отличить «разность `levels.txt` и `levels.txt.bak` посчиталась»
/// от «`.bak` не распарсился, и всё держится на одном захардкоженном имени». Условия проверки —
/// именно те, при которых честный ответ ОБЯЗАН существовать: обе таблицы на месте и песочница
/// действительно лежит на диске. Ни одно из условий не обязательно: чистая установка (нет `.bak`
/// и/или нет песочницы) тихо пропускает тест, а не роняет его.
#[test]
fn the_stock_levels_table_is_what_actually_names_the_sandbox() {
    let base = game_dir();
    let (Some(live), Some(stock)) = (
        level_table_names(&base, "Scripts/levels.txt"),
        level_table_names(&base, "Scripts/levels.txt.bak"),
    ) else {
        eprintln!("skip: Scripts/levels.txt(.bak) unavailable under {base:?}");
        return;
    };
    // Стоковая копия — подмножество живой: песочница СТРОКИ ДОБАВЛЯЕТ, а не убирает. Если это
    // перестало быть правдой, `.bak` больше не стоковый снимок и как источник негоден.
    assert!(
        stock.difference(&live).next().is_none(),
        "levels.txt.bak has rows levels.txt does not -- it is no longer a stock snapshot"
    );
    let derived: BTreeSet<String> = live.difference(&stock).cloned().collect();

    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    for sandbox in KNOWN_SANDBOX_LEVELS {
        if !maps.join(format!("{sandbox}.mllev")).is_file() {
            continue;
        }
        assert!(
            derived.contains(&sandbox.to_ascii_lowercase()),
            "{sandbox} lies in Maps/ and in levels.txt, but the levels.txt/levels.txt.bak \
             difference did not name it -- the honest source is broken and only the fallback \
             list is holding the corpus gates up"
        );
    }
}
