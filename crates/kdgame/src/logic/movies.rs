//! Таблица роликов меню «Ролики» — восемь записей, которые `VideoMenuImp` фильтрует по маске
//! `game.movies`.
//!
//! Разбор — `docs/audit/recon-b5-video-credits-tip.md`, спека — раунд 12, задача B.
//! Экран, который эту таблицу показывает, — [`crate::shell::video_menu`].
//!
//! # Откуда таблица
//!
//! `[ДИЗ]` Таблица `unk_70BD08` — **не** данные образа: она пуста в файле и наполняется статическим
//! инициализатором `sub_678F90` (`0x678F90`, 729 байт), который кладёт по два `_STL::basic_string`
//! (по 12 байт каждый) в каждую из восьми записей по 24 байта. Пары «адрес записи ← строка» сняты
//! дизассемблером, а не псевдокодом:
//!
//! ```text
//! 0x00678fc4  push 0x682ac8          ; 'vmi_pub_logo'
//! 0x00678fc9  mov ecx, 0x70bd08      ; запись 0, поле +0
//! 0x00678fee  push 0x682ad8          ; 'pub_logo.bik'
//! 0x00678ff3  mov ecx, 0x70bd14      ; запись 0, поле +12
//! ```
//!
//! `[ДАН]` Те же восемь ключей и восемь имён файлов лежат в `strings.tsv` корпуса с единственным
//! ссылающимся на них `0x678F90` (`tools/recon_query.py --target kdgame strings ".bik"` и
//! `... strings "vmi_"`).
//!
//! # Что с этой таблицей делает движок
//!
//! `[ДИЗ]` `sub_40C790` (`0x40C790`) обходит `[0x70BD08, 0x70BDC8)` шагом 24 — ровно восемь
//! записей — и копирует запись `i` в результат, только если в ключе реестра `game.movies` взведён
//! бит `i` (маска стартует единицей и крутится `__ROL4__(v1, 1)` на каждом шаге). То, что
//! `game.movies` — маска просмотренных роликов, порт знал и раньше:
//! `crate::core::config::DEFAULTS` (комментарий над таблицей).
//!
//! ⇒ на чистой установке (`game.movies = 0`) список пуст, и это устройство оригинала, а не пробел
//! порта.
//!
//! # Две ловушки шипнутых данных, обе оставлены как есть
//!
//! ⚠️ `[ДИЗ]` Ключ восьмой записи — **`mvi_final_best`, а не `vmi_final_best`**: опечатка в самом
//! `kdgame.exe` (`0x682B98`). Она же повторена в `Scripts/Logic/str_res.txt` (`[ДАН]`, строка 333),
//! поэтому строка всё-таки находится и подписывается «Супер Финал». Исправлять её нельзя: лечение
//! опечатки сломало бы совпадение с данными.
//!
//! ⚠️ `[ДАН]` `str_res.txt` несёт ДЕВЯТУЮ строку `vmi_add_final` (`add_final.bik`), а таблица кода —
//! нет. Меню её не показывает: список строит код, а не `str_res.txt`. Девятая запись здесь не
//! заводится.
//!
//! ⚠️ `[ДАН]` Третья колонка `str_res.txt` (`e1_1.bik`, `win.bik`, …) **не совпадает** с именем
//! файла из таблицы кода (`episode1.bik`, `final3.bik`). Проигрывается имя из ТАБЛИЦЫ КОДА —
//! `sub_476D50` берёт `c_str()` второй строки записи (`+12`), а `str_res` вообще не читает.

/// Одна запись таблицы: ключ подписи в `str_res.txt` и имя файла ролика.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Movie {
    /// Первая `std::string` записи (`+0`): ключ `str_res.txt`, который `sub_5230E0` превращает в
    /// подпись строки списка.
    pub key: &'static str,
    /// Вторая `std::string` записи (`+12`): имя `.bik`, которое `sub_476D50` отдаёт проигрывателю
    /// (`sub_46AF10`).
    pub file: &'static str,
}

/// Восемь записей `[0x70BD08, 0x70BDC8)` в порядке образа `[ДИЗ sub_678F90]`.
///
/// Комментарий у каждой строки — адрес самой записи; строки-литералы лежат по `0x682AC8..0x682BB8`.
pub const MOVIES: [Movie; 8] = [
    // 0x70BD08 / 0x70BD14
    Movie {
        key: "vmi_pub_logo",
        file: "pub_logo.bik",
    },
    // 0x70BD20 / 0x70BD2C
    Movie {
        key: "vmi_mist_logo",
        file: "mist_logo.bik",
    },
    // 0x70BD38 / 0x70BD44
    Movie {
        key: "vmi_intro",
        file: "intro.bik",
    },
    // 0x70BD50 / 0x70BD5C
    Movie {
        key: "vmi_episode1",
        file: "episode1.bik",
    },
    // 0x70BD68 / 0x70BD74
    Movie {
        key: "vmi_episode2",
        file: "episode2.bik",
    },
    // 0x70BD80 / 0x70BD8C
    Movie {
        key: "vmi_episode3",
        file: "episode3.bik",
    },
    // 0x70BD98 / 0x70BDA4
    Movie {
        key: "vmi_final3",
        file: "final3.bik",
    },
    // 0x70BDB0 / 0x70BDBC -- ключ с опечаткой ОРИГИНАЛА, см. док модуля
    Movie {
        key: "mvi_final_best",
        file: "final_best.bik",
    },
];

/// Ключ реестра, в котором лежит маска просмотренного.
///
/// ⛔ Не настройка: `crate::core::config::DEFAULTS` уже помечает `game.movies` как прогресс,
/// живущий в файле настроек. Экран роликов только ЧИТАЕТ её.
pub const MOVIES_KEY: &str = "game.movies";

/// ≙ `sub_40C790`: индексы записей [`MOVIES`], у которых взведён свой бит маски, в порядке таблицы.
///
/// Возвращаются именно ИНДЕКСЫ, а не записи: оригинал складывает выбранные записи в плотный
/// вектор, и номер строки на экране — это позиция в ЭТОМ векторе, а не номер ролика. Диалогу нужны
/// оба номера сразу.
#[must_use]
pub fn watched(mask: i64) -> Vec<usize> {
    (0..MOVIES.len())
        .filter(|index| mask >> index & 1 != 0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Приёмка спеки, точные индексы: `game.movies == 0b101` даёт РОВНО две записи, и это записи
    /// 0 и 2. Числа взяты из устройства `sub_40C790` (бит `i` ↔ запись `i`), а не из вызова
    /// проверяемой функции.
    #[test]
    fn the_mask_selects_rows_by_bit_index_and_keeps_the_table_order() {
        assert_eq!(watched(0), Vec::<usize>::new());
        assert_eq!(watched(0b101), vec![0, 2]);
        assert_eq!(watched(0b1000_0000), vec![7]);
        assert_eq!(watched(255), vec![0, 1, 2, 3, 4, 5, 6, 7]);
        // Обе стороны границы таблицы: девятого бита читать нечего, восьмой -- последний.
        assert_eq!(watched(0b1_0000_0000), Vec::<usize>::new());
        assert_eq!(watched(0b1_1000_0000), vec![7]);
    }

    /// Таблица — восемь записей ровно (192 байта / 24), и восьмая несёт опечатку оригинала.
    /// Мутанту, который «починит» ключ, тест не выжить.
    #[test]
    fn the_table_is_eight_rows_and_keeps_the_originals_typo() {
        assert_eq!(MOVIES.len(), 8);
        assert_eq!(MOVIES[0].key, "vmi_pub_logo");
        assert_eq!(MOVIES[0].file, "pub_logo.bik");
        assert_eq!(MOVIES[7].key, "mvi_final_best");
        assert_eq!(MOVIES[7].file, "final_best.bik");
        assert!(
            MOVIES
                .iter()
                .take(7)
                .all(|movie| movie.key.starts_with("vmi_")),
            "первые семь ключей начинаются с vmi_, восьмой -- с mvi_"
        );
    }

    /// Подписи всех восьми ключей ДЕЙСТВИТЕЛЬНО лежат в шипнутом `str_res.txt`: если бы таблица
    /// была выдумана, восьмой ключ (`mvi_`) не нашёлся бы. Ожидаемое — из независимого источника
    /// (файла данных), а не из кода порта.
    #[test]
    fn every_key_of_the_table_resolves_in_the_shipped_str_res() {
        let base = std::path::PathBuf::from(
            std::env::var_os("KDR_GAME_DIR")
                .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
        );
        let path = base.join("Data_unpacked/kdr_scripts/Scripts/Logic/str_res.txt");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skip: {} не смонтирован", path.display());
            return;
        };
        let table = crate::logic::str_res::StringTable::parse("str_res.txt", &bytes)
            .expect("шипнутый str_res.txt должен разбираться");
        assert_eq!(table.get("vmi_pub_logo"), "Paradise Team Лого");
        assert_eq!(table.get("vmi_episode1"), "Эпизод 1");
        assert_eq!(table.get("mvi_final_best"), "Супер Финал");
        for movie in &MOVIES {
            assert!(
                !table.get(movie.key).is_empty(),
                "ключ {} должен разрешаться в str_res.txt",
                movie.key
            );
        }
    }
}
