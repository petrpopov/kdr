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
/// живущий в файле настроек. Экран роликов только ЧИТАЕТ её; пишет [`mark_watched`].
pub const MOVIES_KEY: &str = "game.movies";

/// Единственный ролик, который движок крутит САМ, вне меню роликов.
///
/// `[ДИЗ 0x477BAE..0x477BB8]` — хвост условия в `sub_477A90` (ctor состояния `Internal`, переход
/// «меню → игра»):
///
/// ```text
/// 0x00477ba9  e842adf8ff   call 0x4028f0        ; синглтон Interface (видео)
/// 0x00477bae  68302b6800   push 0x682b30        ; 'episode1.bik'
/// 0x00477bb3  e85833ffff   call 0x46af10        ; проигрыватель, плейлист из одного имени
/// ```
///
/// Запись `MOVIES[3]`, то есть бит 3 маски. Условие входа — [`plays_on_entering`].
pub const NEW_GAME_FILM: &str = MOVIES[3].file;

/// ≙ условие `sub_477A90` перед `episode1.bik`: ролик крутится, только когда запрошенный уровень
/// совпал со стартовым.
///
/// `[ДИЗ 0x477B4C..0x477BA7]`, ровно три проверки подряд:
///
/// ```text
/// 0x00477b4c  8b7054       mov esi,[eax+0x54]   ; MenuMgr+84 = ic_LoadLevelModifier
/// 0x00477b4f  8a4610       mov al,[esi+0x10]    ; modifier+16 -- «запрос уровня активен»
/// 0x00477b52  84c0         test al,al
/// 0x00477b54  7465         je 0x477bbb          ; нет запроса -- ролика нет
/// 0x00477b5d  7527         jne 0x477b86         ; однократное чтение startlevel.txt (0x70D404 бит 0)
/// 0x00477b86  8d4e04       lea ecx,[esi+4]      ; modifier+4 -- имя запрошенного уровня
/// 0x00477b95  ...          mov ecx,0x70d3f8     ; глобал стартового уровня
/// 0x00477b9c  ff1558126800 call [0x681258]      ; stricmp -- РЕГИСТРОНЕЗАВИСИМО
/// 0x00477ba7  7512         jne 0x477bbb         ; не совпало -- ролика нет
/// ```
///
/// ⇒ переход между картами кампании ролика не даёт: там запрошен не стартовый уровень.
/// `sub_478300` (читатель `scripts/startlevel.txt`) при отсутствии файла подставляет `h_house`
/// захардкоженно `[ДАН: docs/audit/recon-d1-new-game-and-squad.md §3]`.
#[must_use]
pub fn plays_on_entering(requested_level: &str, start_level: &str) -> bool {
    requested_level.eq_ignore_ascii_case(start_level)
}

/// ≙ поиск внутри `sub_40C880` (`0x40C880`): номер записи по имени файла.
///
/// `[ВЫВ по псевдокоду sub_40C880]` обход начинается с `unk_70BD14` — то есть с поля `+12`
/// НУЛЕВОЙ записи, — идёт шагом 24 и упирается в `byte_70BDD4` (`0x70BD14 + 8·24`), а счётчик
/// записей `v1` крутится рядом. Сравнение — `size() == size()` плюс
/// `_STL::char_traits<char>::compare`, то есть `memcmp`: **побайтовое и регистрозависимое**.
/// `"PUB_LOGO.BIK"` в оригинале не нашлось бы, и порт эту строгость повторяет.
///
/// Имени, которого нет в таблице, соответствует `None`: оригинал в этом случае доходит до конца
/// диапазона и возвращается, не тронув реестр.
#[must_use]
pub fn index_of(file: &str) -> Option<usize> {
    MOVIES.iter().position(|movie| movie.file == file)
}

/// ≙ `sub_40C880` целиком, по переданному снимку настроек: read-modify-write маски.
///
/// `[ВЫВ по псевдокоду sub_40C880]` хвост функции — ровно
/// `sub_48FC80("game.movies", (1 << i) | sub_48F550("game.movies"))`, где `i` — номер записи.
///
/// Плейлист, а не одно имя, — потому что вызов сидит в цикле; см. [`mark_watched`].
pub fn mark_watched_in<S: AsRef<str>>(
    config: &mut crate::core::config::SystemConfig,
    files: impl IntoIterator<Item = S>,
) {
    for file in files {
        if let Some(index) = index_of(file.as_ref()) {
            let old = config.int(MOVIES_KEY);
            config.set_int(MOVIES_KEY, (1i64 << index) | old);
        }
    }
}

/// ≙ верхний цикл `sub_46BCE0` (`0x46BCE0`) — то место, где бит взводится НА САМОМ ДЕЛЕ.
///
/// `[ДИЗ 0x46BD9E..0x46BDE0]` проигрыватель получает `std::vector<std::string>` имён и первым
/// делом, ДО настройки видеорежима и ДО открытия хоть одного файла, прогоняет по нему `sub_40C880`:
///
/// ```text
/// 0x0046bd9e  8b4b04       mov ecx,[ebx+4]      ; end
/// 0x0046bda1  2b0b         sub ecx,[ebx]        ; -- begin
/// 0x0046bda3  b8abaaaa2a   mov eax,0x2aaaaaab   ; /12 -- шаг std::string
/// 0x0046bdb3  7445         je 0x476bdfa         ; пустой плейлист -- цикла нет
/// 0x0046bdc0  8d0437       lea eax,[edi+esi]    ; &playlist[i]
/// 0x0046bdc4  e8b70afaff   call 0x40c880
/// ```
///
/// ⭐ Отсюда три следствия, и все три порт обязан повторить:
/// 1. бит взводит **любое** проигрывание — и стартовые заставки (`sub_46B020`), и `episode1.bik`
///    из `sub_477A90`, и сам экран роликов (`sub_46AF10`), потому что все они входят сюда;
/// 2. бит взводится по ЗАПРОСУ, а не по успеху: цикл стоит раньше любого открытия файла, так что
///    отсутствующий на диске ролик всё равно помечается просмотренным;
/// 3. на диск при этом ничего не пишется. `sub_48FC80` меняет только реестр `dword_70D90C`;
///    `system.cfg` дампит `sub_48F120`, а её зовут ровно двое — `sub_4811A0` (кнопка `ok`
///    настроек) и `sub_4AE740` (`Shell::~Shell`, выход из игры)
///    `[ДАН: recon/annotations/kdgame.jsonl, запись 0x48F120]`. У порта это
///    [`crate::shell::app::run`]'s `on_shutdown`.
///
/// Замок реестра берётся и отпускается здесь; вызывать под уже взятым `registry()` нельзя —
/// `Mutex` не рекурсивен.
pub fn mark_watched<S: AsRef<str>>(files: impl IntoIterator<Item = S>) {
    let mut registry = crate::core::config::registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    mark_watched_in(&mut registry, files);
}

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

    /// ⭐ Приёмка: проиграли ролик `i` — взведён бит `i` и ТОЛЬКО он.
    ///
    /// Проверяется точным значением маски, а не «бит стоит»: мутант, который поставил бы `!0`,
    /// `1 << (i+1)` или сложение вместо `|`, здесь не выживет.
    #[test]
    fn playing_one_film_raises_exactly_its_own_bit() {
        for (index, movie) in MOVIES.iter().enumerate() {
            let mut config = crate::core::config::SystemConfig::default();
            mark_watched_in(&mut config, [movie.file]);
            assert_eq!(
                config.int(MOVIES_KEY),
                1i64 << index,
                "ролик {} -- бит {index} и никакой другой",
                movie.file
            );
        }
    }

    /// Read-modify-write, а не перезапись: соседний бит переживает новое проигрывание, а повтор
    /// того же ролика маску не меняет вовсе.
    #[test]
    fn marking_keeps_the_bits_that_were_already_there_and_is_idempotent() {
        let mut config = crate::core::config::SystemConfig::default();
        config.set_int(MOVIES_KEY, 0b1);
        mark_watched_in(&mut config, ["episode1.bik"]);
        assert_eq!(config.int(MOVIES_KEY), 0b1001);
        mark_watched_in(&mut config, ["episode1.bik"]);
        assert_eq!(config.int(MOVIES_KEY), 0b1001, "повтор ничего не добавляет");
        // Плейлист целиком -- ровно так проигрыватель получает стартовые заставки.
        mark_watched_in(&mut config, ["pub_logo.bik", "mist_logo.bik", "intro.bik"]);
        assert_eq!(config.int(MOVIES_KEY), 0b1111);
    }

    /// Имени вне таблицы `sub_40C880` не находит и реестр НЕ трогает — обе стороны границы.
    #[test]
    fn a_name_outside_the_table_changes_nothing() {
        let mut config = crate::core::config::SystemConfig::default();
        // `add_final.bik` лежит в поставке и в `str_res.txt`, но в таблице КОДА его нет.
        mark_watched_in(&mut config, ["add_final.bik", "nosuch.bik", ""]);
        assert_eq!(config.int(MOVIES_KEY), 0);
        assert_eq!(index_of("add_final.bik"), None);
        assert_eq!(index_of("episode1.bik"), Some(3));
    }

    /// Сравнение имени — `memcmp`, а не `stricmp`: регистр значим.
    #[test]
    fn the_film_name_lookup_is_byte_exact() {
        assert_eq!(index_of("pub_logo.bik"), Some(0));
        assert_eq!(index_of("PUB_LOGO.BIK"), None);
        assert_eq!(index_of("pub_logo"), None);
        assert_eq!(index_of("pub_logo.bik "), None);
    }

    /// ...а вот сравнение УРОВНЕЙ перед `episode1.bik` — `stricmp`, и регистр там не значим.
    /// Обе стороны, и негативная ветка тоже: `china_town` ролика не даёт.
    #[test]
    fn the_new_game_film_plays_only_when_the_requested_level_is_the_start_level() {
        assert!(plays_on_entering("h_house", "h_house"));
        assert!(plays_on_entering("H_House", "h_house"));
        assert!(!plays_on_entering("china_town", "h_house"));
        assert!(!plays_on_entering("h_house2", "h_house"));
        assert_eq!(NEW_GAME_FILM, "episode1.bik");
        assert_eq!(index_of(NEW_GAME_FILM), Some(3));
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
