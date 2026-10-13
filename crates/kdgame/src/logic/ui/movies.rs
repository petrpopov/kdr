//! Таблица роликов меню «Ролики»: восемь записей, которые `VideoMenuImp` фильтрует по маске
//! `game.movies`. Экран — [`crate::shell::video_menu`].
//!
//! # Откуда таблица
//!
//! `{ДИЗ}` `unk_70BD08` — **не** данные образа: в файле пуста и наполняется статическим
//! инициализатором `sub_678F90` (`0x678F90`, 729 байт), кладущим по две `_STL::basic_string` (12
//! байт) в каждую из восьми записей по 24 байта (сняты дизассемблером, не псевдокодом):
//!
//! ```text
//! 0x00678fc4  push 0x682ac8          ; 'vmi_pub_logo'
//! 0x00678fc9  mov ecx, 0x70bd08      ; запись 0, поле +0
//! 0x00678fee  push 0x682ad8          ; 'pub_logo.bik'
//! 0x00678ff3  mov ecx, 0x70bd14      ; запись 0, поле +12
//! ```
//!
//! `{ДАН}` Те же восемь ключей и имён лежат в `strings.tsv` корпуса с единственным ссылающимся
//! `0x678F90` (`tools/recon_query.py --target kdgame strings ".bik"` и `... strings "vmi_"`).
//!
//! # Что с таблицей делает движок
//!
//! `{ДИЗ}` `sub_40C790` (`0x40C790`) обходит `[0x70BD08, 0x70BDC8)` шагом 24 — ровно восемь записей
//! — и копирует запись `i`, только если в `game.movies` взведён бит `i` (маска стартует единицей и
//! крутится `__ROL4__(v1, 1)`). `game.movies` — маска просмотренных роликов
//! (`crate::core::config::DEFAULTS`) ⇒ на чистой установке (`game.movies = 0`) список пуст —
//! устройство оригинала, а не пробел порта.
//!
//! # Две ловушки данных, обе оставлены как есть
//!
//! ⚠️ `{ДИЗ}` Ключ восьмой записи — **`mvi_final_best`, а не `vmi_final_best`**: опечатка в самом
//! `kdgame.exe` (`0x682B98`), повторённая в `Scripts/Logic/str_res.txt` (`{ДАН}`, строка 333),
//! поэтому строка находится и подписывается «Супер Финал»; исправление сломало бы совпадение с
//! данными. ⚠️ `{ДАН}` `str_res.txt` несёт ДЕВЯТУЮ строку `vmi_add_final` (`add_final.bik`), а
//! таблица кода — нет; список строит код, девятую запись не заводим. ⚠️ `{ДАН}` Третья колонка
//! `str_res.txt` (`e1_1.bik`, `win.bik`, …) **не совпадает** с именем файла из таблицы кода
//! (`episode1.bik`, `final3.bik`); проигрывается имя из ТАБЛИЦЫ КОДА: `sub_476D50` берёт `c_str()`
//! второй строки записи (`+12`).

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

/// Восемь записей `[0x70BD08, 0x70BDC8)` в порядке образа `{ДИЗ sub_678F90}`. Комментарий у строки
/// — адрес самой записи; литералы лежат по `0x682AC8..0x682BB8`.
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

/// Таблица `game.exe` 1.8 (доремастер): те же восемь записей, другие ключи и файлы. `{ДАН}`
/// строки `0x653694..0x653740` лежат парами «ключ, файл» (`vmi_buka_logo`/`buka.bik` …
/// `vmi_final`/`outro.bik`; `tools/recon_query.py --target game strings "vmi_"`), те же пары — в
/// `Scripts/Logic/str_res.txt` 1.8. `{ДИЗ}` файлы зовут: заставки `sub_4C7910` (`buka`,
/// `mistland`, `intro`), новая игра `sub_4D4100` (`e1_1.bik`), сцены `FinalVideo`
/// `sub_5B6FF0`/`sub_5B8E00`/`sub_5BA900` (`e2_1`/`e3_1`/`e4_1`), финал `sub_4F1E90` (`outro`).
pub const MOVIES_PC18: [Movie; 8] = [
    Movie {
        key: "vmi_buka_logo",
        file: "buka.bik",
    },
    Movie {
        key: "vmi_mistland_logo",
        file: "mistland.bik",
    },
    Movie {
        key: "vmi_intro",
        file: "intro.bik",
    },
    Movie {
        key: "vmi_episode1",
        file: "e1_1.bik",
    },
    Movie {
        key: "vmi_episode2",
        file: "e2_1.bik",
    },
    Movie {
        key: "vmi_episode3",
        file: "e3_1.bik",
    },
    Movie {
        key: "vmi_episode4",
        file: "e4_1.bik",
    },
    Movie {
        key: "vmi_final",
        file: "outro.bik",
    },
];

/// Доремастер ли запущен (игра процесса, [`crate::core::game_dir::game_kind`]).
fn preremaster() -> bool {
    crate::core::game_dir::game_kind() == Some(crate::core::game_dir::GameKind::PreRemaster18)
}

/// Таблица роликов игры запуска: у 1.8 — [`MOVIES_PC18`], у kdgame (ремастер, ВЗ) — [`MOVIES`].
/// Игра не задана (тесты) — таблица kdgame.
#[must_use]
pub fn movies() -> &'static [Movie; 8] {
    if preremaster() {
        &MOVIES_PC18
    } else {
        &MOVIES
    }
}

/// Стартовые заставки игры запуска (логические имена, `Assets::film`) — первые три записи
/// таблицы: kdgame `[pub_logo, mist_logo, intro]` (`sub_46B020`), 1.8 `[buka, mistland, intro]`
/// (`sub_4C7910`).
#[must_use]
pub fn boot_films() -> [&'static str; 3] {
    let table = movies();
    [0, 1, 2].map(|index| {
        let file = table[index].file;
        file.strip_suffix(".bik").unwrap_or(file)
    })
}

/// Ролик новой игры: запись 3 таблицы (`episode1.bik` у kdgame, `e1_1.bik` у 1.8).
#[must_use]
pub fn new_game_film() -> &'static str {
    movies()[3].file
}

/// Уровень, на входе в который играет ролик новой игры. kdgame сравнивает со стартовым уровнем
/// (`startlevel.txt`, см. [`plays_on_entering`]); `game.exe` 1.8 — с литералом: `{ДИЗ sub_4D4100}`
/// `_stricmp("h_house", уровень) == 0` → `sub_4C7610("e1_1.bik")`.
#[must_use]
pub fn new_game_film_level(start_level: impl FnOnce() -> Option<String>) -> Option<String> {
    if preremaster() {
        Some("h_house".to_owned())
    } else {
        start_level()
    }
}

/// Ключ реестра, в котором лежит маска просмотренного.
/// ⛔ Не настройка: `crate::core::config::DEFAULTS` помечает `game.movies` как прогресс в файле
/// настроек. Экран роликов только ЧИТАЕТ её; пишет [`mark_watched`].
pub const MOVIES_KEY: &str = "game.movies";

/// Единственный ролик, который движок крутит САМ, вне меню роликов. `{ДИЗ 0x477BAE..0x477BB8}` —
/// хвост условия в `sub_477A90` (ctor состояния `Internal`, переход «меню → игра»):
///
/// ```text
/// 0x00477ba9  e842adf8ff   call 0x4028f0        ; синглтон Interface (видео)
/// 0x00477bae  68302b6800   push 0x682b30        ; 'episode1.bik'
/// 0x00477bb3  e85833ffff   call 0x46af10        ; проигрыватель, плейлист из одного имени
/// ```
///
/// Запись `MOVIES[3]`, бит 3 маски. Условие входа — [`plays_on_entering`].
pub const NEW_GAME_FILM: &str = MOVIES[3].file;

/// `-nofilms` ({ОТСТ решение владельца}, окно запуска «Пропускать ролики в игре»): сюжетные ролики не играются. Касается ролика входа в новую игру и `movie()` сценария; видеотека меню («Ролики») — выбор игрока, она играет всегда. Стартовые заставки гасит и `-nointro` ([`crate::core::boot::BootPlan`]).
static SKIP_STORY_FILMS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Задать пропуск сюжетных роликов на сеанс (запуск зовёт один раз).
pub fn set_skip_story_films(skip: bool) {
    SKIP_STORY_FILMS.store(skip, std::sync::atomic::Ordering::Relaxed);
}

/// Пропускать ли сюжетные ролики ([`set_skip_story_films`]).
#[must_use]
pub fn skip_story_films() -> bool {
    SKIP_STORY_FILMS.load(std::sync::atomic::Ordering::Relaxed)
}

/// ≙ условие `sub_477A90` перед `episode1.bik`: ролик крутится, только когда запрошенный уровень
/// совпал со стартовым. `{ДИЗ 0x477B4C..0x477BA7}`, три проверки подряд:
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
/// ⇒ переход между картами кампании ролика не даёт. `sub_478300` (читатель
/// `scripts/startlevel.txt`) при отсутствии файла подставляет `h_house` захардкоженно `[ДАН:
/// recon-d1 §3]`.
#[must_use]
pub fn plays_on_entering(requested_level: &str, start_level: &str) -> bool {
    requested_level.eq_ignore_ascii_case(start_level)
}

/// ≙ поиск внутри `sub_40C880` (`0x40C880`): номер записи по имени файла. `[ВЫВ по псевдокоду
/// sub_40C880]` обход начинается с `unk_70BD14` (поле `+12` НУЛЕВОЙ записи), идёт шагом 24 и
/// упирается в `byte_70BDD4` (`0x70BD14 + 8·24`). Сравнение — `size() == size()` плюс
/// `_STL::char_traits<char>::compare` (`memcmp`): **побайтовое и регистрозависимое**;
/// `"PUB_LOGO.BIK"` оригинал не нашёл бы, и порт строг так же. Имени вне таблицы соответствует
/// `None`: оригинал доходит до конца диапазона и возвращается, реестр не тронув.
#[must_use]
pub fn index_of(file: &str) -> Option<usize> {
    movies().iter().position(|movie| movie.file == file)
}

/// ≙ `sub_40C880` целиком по переданному снимку настроек: read-modify-write маски.
/// `{ВЫВ по псевдокоду sub_40C880}` хвост — ровно `sub_48FC80("game.movies", (1 << i) |
/// sub_48F550("game.movies"))`, `i` — номер записи. Плейлист, а не одно имя, потому что вызов в
/// цикле ([`mark_watched`]).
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

/// ≙ верхний цикл `sub_46BCE0` (`0x46BCE0`) — место, где бит взводится НА САМОМ ДЕЛЕ. `[ДИЗ
/// 0x46BD9E..0x46BDE0]` проигрыватель получает `std::vector<std::string>` имён и первым делом, ДО
/// настройки видеорежима и ДО открытия файла, прогоняет по нему `sub_40C880`:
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
/// Три следствия, порт обязан повторить все:
/// 1. бит взводит **любое** проигрывание — стартовые заставки (`sub_46B020`), `episode1.bik` из
///    `sub_477A90` и экран роликов (`sub_46AF10`): все входят сюда;
/// 2. бит взводится по ЗАПРОСУ, а не по успеху: цикл раньше открытия файла, поэтому отсутствующий
///    на диске ролик тоже помечается просмотренным;
/// 3. на диск ничего не пишется: `sub_48FC80` меняет только реестр `dword_70D90C`; `system.cfg`
///    дампит `sub_48F120`, а её зовут двое — `sub_4811A0` (кнопка `ok` настроек) и `sub_4AE740`
///    (`Shell::~Shell`, выход) `{ДАН: recon/annotations/kdgame.jsonl, запись 0x48F120}`; у порта
///    это `on_shutdown` в [`crate::shell::app::run`]. Замок реестра берётся и отпускается здесь;
///    под уже взятым `registry()` вызывать нельзя — `Mutex` не рекурсивен.
pub fn mark_watched<S: AsRef<str>>(files: impl IntoIterator<Item = S>) {
    let mut registry = crate::core::config::registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    mark_watched_in(&mut registry, files);
}

/// ≙ `sub_40C790`: индексы записей [`MOVIES`] со взведённым битом маски, в порядке таблицы.
/// Возвращаются ИНДЕКСЫ, а не записи: оригинал складывает выбранные в плотный вектор, номер строки
/// на экране — позиция в НЁМ, а не номер ролика; диалогу нужны оба номера.
#[must_use]
pub fn watched(mask: i64) -> Vec<usize> {
    (0..movies().len())
        .filter(|index| mask >> index & 1 != 0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Точные индексы: `game.movies == 0b101` даёт РОВНО две записи — 0 и 2. Числа взяты из
    /// устройства `sub_40C790` (бит `i` ↔ запись `i`), а не из вызова проверяемой функции.
    #[test]
    fn the_mask_selects_rows_by_bit_index_and_keeps_the_table_order() {
        assert_eq!(watched(0), Vec::<usize>::new());
        assert_eq!(watched(0b101), vec![0, 2]);
        assert_eq!(watched(0b1000_0000), vec![7]);
        assert_eq!(watched(255), vec![0, 1, 2, 3, 4, 5, 6, 7]);
        // Обе стороны границы таблицы: девятого бита читать нечего, восьмой — последний.
        assert_eq!(watched(0b1_0000_0000), Vec::<usize>::new());
        assert_eq!(watched(0b1_1000_0000), vec![7]);
    }

    /// Проиграли ролик `i` — взведён бит `i` и ТОЛЬКО он. Проверка точным значением маски: мутант с
    /// `!0`, `1 << (i+1)` или сложением вместо `|` не выживет.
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

    /// Read-modify-write, а не перезапись: соседний бит переживает новое проигрывание, повтор того
    /// же ролика маску не меняет.
    #[test]
    fn marking_keeps_the_bits_that_were_already_there_and_is_idempotent() {
        let mut config = crate::core::config::SystemConfig::default();
        config.set_int(MOVIES_KEY, 0b1);
        mark_watched_in(&mut config, ["episode1.bik"]);
        assert_eq!(config.int(MOVIES_KEY), 0b1001);
        mark_watched_in(&mut config, ["episode1.bik"]);
        assert_eq!(config.int(MOVIES_KEY), 0b1001, "повтор ничего не добавляет");
        // Плейлист целиком — так проигрыватель получает стартовые заставки.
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

    /// ...а сравнение УРОВНЕЙ перед `episode1.bik` — `stricmp`, регистр не значим.
    /// Обе стороны и негативная ветка: `china_town` ролика не даёт.
    #[test]
    fn the_new_game_film_plays_only_when_the_requested_level_is_the_start_level() {
        assert!(plays_on_entering("h_house", "h_house"));
        assert!(plays_on_entering("H_House", "h_house"));
        assert!(!plays_on_entering("china_town", "h_house"));
        assert!(!plays_on_entering("h_house2", "h_house"));
        assert_eq!(NEW_GAME_FILM, "episode1.bik");
        assert_eq!(index_of(NEW_GAME_FILM), Some(3));
    }

    /// Восемь записей ровно (192 байта / 24), восьмая несёт опечатку оригинала; мутант, «чинящий»
    /// ключ, не выживет.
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

    /// Подписи всех восьми ключей ДЕЙСТВИТЕЛЬНО лежат в шипнутом `str_res.txt`: выдуманная таблица
    /// не нашла бы восьмой (`mvi_`).
    /// Ожидаемое — из независимого источника (файла данных), а не из кода порта.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn every_key_of_the_table_resolves_in_the_shipped_str_res() {
        let base = crate::test_support::paths::game_dir();
        let Some(bytes) = crate::data::Assets::new(base).read_bytes("scripts/logic/str_res.txt")
        else {
            eprintln!("skip: шипнутый str_res.txt не читается из пака");
            return;
        };
        let table = crate::data::str_res::StringTable::parse("str_res.txt", &bytes)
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
