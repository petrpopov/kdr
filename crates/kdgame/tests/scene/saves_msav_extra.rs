//! Сейвы игры 2002 года (`MSAV` версии 4, 41 кусок) — личные файлы владельца, в репозиторий не
//! кладутся. Каталог берётся из `KDR_EXTRA_SAVES_DIR` (по умолчанию `/tmp/kdr-saves-user/Saves`);
//! нет файлов — тест пропускается. Те же проверки, что у сейвов ремастера: `.sav` -> JSON ->
//! загрузка уровня -> карта, деньги, отряд, вещи, двери, трупы, журнал.

use super::saves_msav_load::{assets, check_original_save};
use std::path::PathBuf;

fn extra_dir() -> PathBuf {
    std::env::var_os("KDR_EXTRA_SAVES_DIR")
        .map_or_else(|| PathBuf::from("/tmp/kdr-saves-user/Saves"), PathBuf::from)
}

#[test]
fn saves_of_the_2002_game_become_json_and_load_into_a_scene() {
    let dir = extra_dir();
    let mut checked = 0;
    let assets = assets();
    for index in 0..8 {
        let path = dir.join(format!("save{index}.sav"));
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let name = format!("save{index}.sav (2002)");
        check_original_save(&name, &bytes, &assets);
        checked += 1;
    }
    if checked == 0 {
        eprintln!(
            "пропуск: в {} нет сейвов игры 2002 года (KDR_EXTRA_SAVES_DIR)",
            dir.display()
        );
    }
}
