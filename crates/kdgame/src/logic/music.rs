//! Фоновая музыка уровней ≙ цепочка оригинала «`ThemesManager` → `MusicChanger` → плеер».
//!
//! Слово владельца (2026-09-07): «музыку надо делать полноценно как в оригинале — там есть
//! темы по картам, и они ещё меняются в зависимости от состояния врагов». Разведка —
//! `docs/audit/recon-music-and-movie-sound.md` + дозоведение дизассемблером
//! `recon/annotations/kdgame-kdr46.jsonl` (там же закрытые UNRESOLVED #1/#2/#5 того отчёта);
//! спека — `docs/superpowers/specs/2026-09-07-kdr46-music-themes.md`.
//!
//! # Три звена, три типа
//!
//! | оригинал | здесь | что делает |
//! |---|---|---|
//! `ThemesManager` (`sub_557980`, загрузчик `sub_558480`) | [`ThemeTable`] | читает `scripts/ThemesManager/Themes.txt`: ключ = имя карты, при промахе — строка номера эпизода; на ключ ТРИ пути `.ogg` под индексами 1,2,3 |
//! `GameLogicDetail::EnemyMusicChanger` (`sub_50E110`) | поле [`MusicDirector::danger`] | индекс 1..3 от «опасности»: вне боя — 1; в бою — пик суммы `danger_points` ВИДИМЫХ врагов, пороги 50/100 |
//! плеер (`sub_557700`, тик `sub_510280`) | [`MusicDirector::player`] | опрос 0.5 с, смена трека с задержкой 2.0 с при росте и 5.0 с при спаде, и только если путь изменился |
//!
//! Все константы и сравнения подтверждены дизассемблером (`tools/pe_disasm.py`): пороги
//! `[0x50E230: cmp ecx, 0x64]` и `[0x50E241: cmp ecx, 0x32; setg; inc eax]`, строгое
//! `<` при подъёме пика и `hold = 3` `[0x50E219..0x50E221]`, периоды `[0x557700: 0x3F000000,
//! 0x40A00000, 0x40000000]`, вес врага — колонка `danger_points` (`people.txt` → `+0x3C`
//! `[0x519DDF]`, `tech.txt` → `+0x6C` `[0x51B0ED]`; читатели `[0x516690]`/`[0x537F40]`).
//!
//! # Кого в оригинале слушает счётчик опасности
//!
//! `sub_50E110` ходит по КЛЮЧАМ ВИДИМОСТИ spectator'а (`sub_52BB60` — синглтон «что видит
//! игрок»), фильтрует отношением к фракции `player` (`sub_576130 == 1`, тот же код «враг»,
//! что у `logic::alignment`) и суммирует веса. Взвод пересчёта — ЛЮБОЕ оповещение видимости
//! (`sub_510340`) и событие 23 «ушли из боя» (`sub_5102B0`); спад пика — СТАРТ хода игрока
//! (событие `{2, 4, 0}` от драйвера кольца `sub_557150`): `--hold; hold <= 0 → peak = 0`.
//! Отсюда поведение «музыка стихает через три своих хода, даже если враг ещё виден, — пока
//! картина видимости не изменится».
//!
//! У порта тот же наблюдатель уже есть: [`crate::level::scene::GameScene::
//! observe_squad_sight`] каждый кадр считает, кого отряд видит (тем же вопросом живут
//! значки врагов KDR-94). Сцена отдаёт директору сумму `danger_points` по этому набору и
//! флаг «набор изменился».
//!
//! ⚠️ Одна намеренная симметрия (в оригинале её нет, и это названо): уход ИЗ боя (событие
//! 23) у оригинала взводит пересчёт, а вход В бой (событие 24) — нет; на практике вход в бой
//! всегда сопровождается сменой видимости или враждебности (подписан и наблюдатель
//! отношений, vtable 5), поэтому асимметрия не наблюдаема. Порт взводит пересчёт на оба
//! края смены боевого режима.
//!
//! # Звук
//!
//! Запрос директора — имя ФАЙЛА; играет его сцена через
//! [`crate::muffle::Sound::play_theme_variant`]("THEME", файл) — ровно форма вызова слота
//! +32 оригинала (две строки: группа, путь; закрыт UNRESOLVED #1). Зацикливание даёт
//! `repeat` блока `theme THEME` в `music.seng`, кроссфейд — `muffle::ThemeManager`. Без
//! звуковой системы `Sound::with` = `None`, и решение директора остаётся только в шве
//! [`crate::level::scene::GameScene::debug_theme`] — проверки и headless-прогоны молчат.

use mll_core::text::decode_cp1251;
use std::collections::BTreeMap;

/// Имя группы в `music.seng`, из которой движок берёт форму темы (`repeat; no3D`).
/// Единственный из шести блоков файла, который оригинал использует.
pub const THEME_GROUP: &str = "THEME";

/// Период опроса смены напряжения ≙ `+8 = 0x3F000000` конструктора плеера `sub_557700`.
pub const POLL_SECONDS: f32 = 0.5;
/// Задержка при СПАДЕ напряжения ≙ `+0xC = 0x40A00000`.
pub const FALL_SECONDS: f32 = 5.0;
/// Задержка при РОСТЕ напряжения ≙ `+0x10 = 0x40000000`.
pub const RISE_SECONDS: f32 = 2.0;

/// Сколько стартов хода игрока держится пик опасности ≙ `hold = 3`
/// (`[0x50E221: mov dword [edi+0x18], 3]`).
pub const PEAK_HOLD_TURNS: i32 = 3;

/// Таблица `scripts/ThemesManager/Themes.txt` ≙ `ThemesManager` (`sub_557980`).
///
/// Разбор — построчная машина загрузчика `sub_558480` `[ПСК]`: строка-заголовок
/// пропускается; строка с непустой колонкой 0 объявляет КЛЮЧ (имя карты или номер эпизода),
/// и СЛЕДУЮЩИЕ ТРИ строки дают колонкой 1 пути тем под индексами 1,2,3 (шипнутый заголовок
/// врёт «четырех тем», индекс 0 не используется никогда). Повторный ключ перезаписывает
/// прежний — `map::insert`, поэтому в поставке `spacetrade` достаётся `orbitalstation01`
/// (второе вхождение побеждает).
#[derive(Debug, Default, Clone)]
pub struct ThemeTable {
    sets: BTreeMap<String, [String; 3]>,
}

impl ThemeTable {
    pub fn parse(bytes: &[u8]) -> Self {
        let text = decode_cp1251(bytes);
        let mut sets = BTreeMap::new();
        let mut current: Option<String> = None;
        let mut slot = 3usize; // «набор не собирается»
        let mut tracks: [String; 3] = Default::default();
        for (number, line) in text.split("\r\n").enumerate() {
            if number == 0 {
                continue; // строка 0 — заголовок, загрузчик идёт с 1 (`v5 = 1`)
            }
            let (col0, col1) = match line.split_once('\t') {
                Some((key, rest)) => (key, rest.split('\t').next().unwrap_or("")),
                None => (line, ""),
            };
            if !col0.is_empty() {
                current = Some(col0.to_string());
                slot = 0;
                continue;
            }
            let Some(key) = &current else {
                continue;
            };
            if slot < 3 {
                tracks[slot] = col1.to_string();
                slot += 1;
                if slot == 3 {
                    sets.insert(key.clone(), tracks.clone());
                    current = None;
                }
            }
        }
        ThemeTable { sets }
    }

    /// ≙ `sub_558B90`: сначала имя карты, при промахе — строка номера эпизода
    /// (`"0"`[0] += эпизод `[ПСК 0x5589E0]`). Пустой набор = «на этой карте не играть».
    pub fn set_for(&self, level: &str, episode: i32) -> Option<[String; 3]> {
        self.sets
            .get(level)
            .or_else(|| self.sets.get(&episode.to_string()))
            .cloned()
    }

    pub fn len(&self) -> usize {
        self.sets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }
}

/// Что директор просит сыграть. `index` — ступень напряжения 1..3, `file` — путь из
/// `Themes.txt` (аргумент-вариант `ISound` слота +32).
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeCue {
    pub index: usize,
    pub file: String,
}

/// Счётчик опасности ≙ `GameLogicDetail::EnemyMusicChanger` (vtable `0x68FD4C`, слот +4 =
/// `sub_50E110`). Поля — три слова записи changer'а: `+0x14` пик, `+0x18` удержание,
/// `+0x1C` флаги (бит 0 «пересчитать», бит 1 «наблюдатель подписан»).
#[derive(Debug, Default)]
struct DangerCounter {
    peak: i32,
    hold: i32,
    recalc: bool,
}

impl DangerCounter {
    /// ≙ тело `sub_50E110`. Вне боя — сброс и ступень 1 (`[0x50E11E..0x50E13D]`); в бою
    /// пересчёт только по взведённому флагу, пик поднимается СТРОГИМ `<`, ступень по
    /// порогам 50/100.
    fn index(&mut self, in_combat: bool, danger_sum: i32) -> usize {
        if !in_combat {
            self.recalc = false;
            self.peak = 0;
            self.hold = 0;
            return 1;
        }
        if self.recalc {
            if danger_sum > self.peak {
                self.peak = danger_sum;
                self.hold = PEAK_HOLD_TURNS;
            }
            self.recalc = false;
        }
        if self.peak > 100 {
            3
        } else if self.peak > 50 {
            2
        } else {
            1
        }
    }

    /// ≙ ветка `a4[1] == 0` наблюдателя `sub_5102B0`: старт хода игрока — `--hold`,
    /// дошёл до нуля — пик обнулён.
    fn on_player_turn_start(&mut self) {
        self.hold -= 1;
        if self.hold <= 0 {
            self.peak = 0;
        }
    }
}

/// Плеер ≙ `sub_557700` + его тик `sub_510280`. Живёт на [`crate::level::scene::GameScene`],
/// тикается из кадра рядом с насосом кольца ходов (в оригинале оба живут в одном
/// `sub_510280` — слоте 3 кадра логики).
#[derive(Debug, Default)]
pub struct MusicDirector {
    /// `system.sound.themes == 0` — не играть ничего ≙ байт `ThemesManager+8`
    /// (читается загрузчиком `sub_558480` первым делом).
    disabled: bool,
    table: ThemeTable,
    /// Активные три темы текущего уровня ≙ `ThemesManager+40`.
    active: [String; 3],
    /// Путь СЕЙЧАС играющего файла ≙ `ThemesManager+12`; пуст — «не играет».
    current_file: String,
    /// ⭐ TD-V02: тема, заглушенная сюжетным роликом ([`Self::film_cut_theme`]) и ждущая
    /// возврата ([`Self::resume_after_film`]). `None` — фильм ничего не глушил.
    film_cut: Option<String>,
    /// Текущий индекс темы ≙ `ThemesManager+24` / `player+0x14`, умолчание 1.
    current_index: usize,
    /// Часы следующего опроса ≙ `player+0`; дедлайн отложенной смены ≙ `player+4`
    /// (`None` = нет).
    next_poll: f32,
    deadline: Option<f32>,
    danger: DangerCounter,
}

impl MusicDirector {
    pub fn new() -> Self {
        MusicDirector {
            disabled: false,
            current_index: 1,
            ..MusicDirector::default()
        }
    }

    /// Загрузить таблицу и уровень. `bytes` — шипнутый `Themes.txt`; `disabled` —
    /// `system.sound.themes == 0`. Возвращает немедленный запрос на старт темы
    /// (≙ `sub_558AE0`: привязка changer'а и сразу `sub_558C60(индекс, 1)`).
    ///
    /// При смене уровня путь СЕЙЧАС играющего файла стирается (≙ `sub_5589E0`), поэтому
    /// тема перезапускается даже когда путь совпадает с прежней картой.
    pub fn enter_level(
        &mut self,
        table: ThemeTable,
        level: &str,
        episode: i32,
        disabled: bool,
    ) -> Option<ThemeCue> {
        self.disabled = disabled;
        self.table = table;
        self.active = self.table.set_for(level, episode).unwrap_or_default();
        self.current_file.clear();
        self.current_index = 1;
        self.next_poll = 0.0;
        self.deadline = None;
        self.danger = DangerCounter::default();
        self.switch_to(1)
    }

    /// Взвести пересчёт опасности ≙ оповещение spectator'а (`sub_510340`) или событие
    /// 23/24 смены боя (`sub_5102B0`). Сцена зовёт на смену набора видимых врагов и на
    /// смену боевого режима.
    pub fn notice_danger_change(&mut self) {
        self.danger.recalc = true;
    }

    /// Старт хода игрока ≙ событие `{2, 4, 0}` драйвера кольца (`sub_557150`): спад пика.
    pub fn on_player_turn_start(&mut self) {
        self.danger.on_player_turn_start();
    }

    /// Кадр плеера ≙ `sub_510280`. `now` — игровые часы (`dword_70D960`; у порта
    /// `clock_seconds`, идущие от того же кадра). Ответ — запрос смены файла, и только
    /// когда путь ДЕЙСТВИТЕЛЬНО изменился (таблицы вида `orbitalstation04 ×3` не
    /// перезапускаются никогда). Пересчёт опасности идёт только по взведённому
    /// [`Self::notice_danger_change`] — как у оригинала по флагу наблюдателя.
    pub fn tick(&mut self, now: f32, in_combat: bool, danger_sum: i32) -> Option<ThemeCue> {
        if self.disabled {
            return None;
        }
        if now > self.next_poll {
            self.next_poll = now + POLL_SECONDS;
            let index = self.danger.index(in_combat, danger_sum);
            if index != self.current_index {
                let delay = if self.current_index >= index {
                    FALL_SECONDS
                } else {
                    RISE_SECONDS
                };
                self.current_index = index;
                self.deadline = Some(now + delay);
            }
        }
        if self.deadline.is_some_and(|deadline| now > deadline) {
            self.deadline = None;
            return self.switch_to(self.current_index);
        }
        None
    }

    /// ≙ `sub_558C60`: выбрать путь индекса и, если он отличается от играющего, начать
    /// играть. `None` — выключатель, пустой набор или тот же путь.
    fn switch_to(&mut self, index: usize) -> Option<ThemeCue> {
        if self.disabled || index == 0 || index > 3 {
            return None;
        }
        let file = self.active[index - 1].clone();
        if file.is_empty() || file == self.current_file {
            return None;
        }
        self.current_file = file.clone();
        Some(ThemeCue { index, file })
    }

    /// Диагностический снимок: что плеер решил играть сейчас (`None` — ничего) — шов
    /// [`crate::level::scene::GameScene::debug_theme`], класс KDR-93: мерь решение, а не ухо.
    pub fn debug_theme(&self) -> Option<(usize, &str)> {
        if self.disabled || self.current_file.is_empty() {
            None
        } else {
            Some((self.current_index, &self.current_file))
        }
    }

    /// ⭐ TD-V02/KDR-127: сюжетный ролик глушит тему уровня на время плёнки (stop_theme ≙
    /// KDR-126), и плеер обязан ОБ ЭТОМ ЗНАТЬ: без стирания `current_file` следующий
    /// `switch_to` решит «та же тема уже играет» и не станет её перезапускать. Играющий
    /// путь переезжает в [`Self::film_cut`] — и `debug_theme` честно отвечает «ничего не
    /// играет», и возврат знает, ЧТО возвращать. Вызывается вместе с настоящим
    /// `stop_theme` в момент подъёма фильма.
    pub fn film_cut_theme(&mut self) {
        if !self.current_file.is_empty() {
            self.film_cut = Some(std::mem::take(&mut self.current_file));
        }
    }

    /// ⭐ TD-V02: плёнка доиграла (или пропущена) — вернуть тему уровня. Ответ — запрос на
    /// перезапуск заглушенной темы (`None` — фильма ничего не глушил: темы и не было,
    /// выключатель, пустой набор). Тема начинается с начала — у оригинала Bink-цикл тему
    /// уровня не хранил, бесшовного продолжения там тоже нет.
    pub fn resume_after_film(&mut self) -> Option<ThemeCue> {
        self.film_cut.take()?;
        self.switch_to(self.current_index)
    }

    pub fn debug_danger_state(&self) -> (i32, i32) {
        (self.danger.peak, self.danger.hold)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Шипнутая форма `Themes.txt`: заголовок, ключ-строка (col0), три строки путей (col1).
    const SHAPED: &str = "Название эпизода или уровня\tНазвания четырех тем\r\n\
        0\t\r\n\
        \tsounds/themes/punkzone01.ogg\r\n\
        \tsounds/themes/punkzone02.ogg\r\n\
        \tsounds/themes/punkzone05.ogg\r\n\
        h_house\t\r\n\
        \tsounds/themes/h_house_a.ogg\r\n\
        \tsounds/themes/h_house_b.ogg\r\n\
        \tsounds/themes/h_house_c.ogg\r\n";

    fn table() -> ThemeTable {
        ThemeTable::parse(SHAPED.as_bytes())
    }

    fn director(table: ThemeTable, level: &str) -> MusicDirector {
        let mut director = MusicDirector::new();
        director.enter_level(table, level, 0, false);
        director
    }

    #[test]
    fn the_table_reads_three_tracks_per_key_and_last_duplicate_wins() {
        // Реальный файл поставки: ключ `spacetrade` встречен ДВАЖДЫ, побеждает последнее
        // вхождение (orbitalstation01, а не orbitalstation02) — `[ДАН]`.
        let shipped = "head\ttail\r\n\
            spacetrade\t\r\n\
            \tfirst_a.ogg\r\n\tfirst_b.ogg\r\n\tfirst_c.ogg\r\n\
            reactor\t\r\n\
            \treactor_a.ogg\r\n\treactor_b.ogg\r\n\treactor_c.ogg\r\n\
            spacetrade\t\r\n\
            \tlast_a.ogg\r\n\tlast_b.ogg\r\n\tlast_c.ogg\r\n";
        let table = ThemeTable::parse(shipped.as_bytes());
        assert_eq!(table.len(), 2, "дубль ключа перезаписал прежний набор");
        let set = table.set_for("spacetrade", 0).expect("ключ жив");
        assert_eq!(set[0], "last_a.ogg", "последнее вхождение побеждает");
        assert_eq!(table.set_for("reactor", 0).unwrap()[2], "reactor_c.ogg");
    }

    #[test]
    fn a_missing_level_name_falls_back_to_the_episode_number() {
        let table = table();
        assert_eq!(
            table.set_for("h_house", 0).unwrap()[0],
            "sounds/themes/h_house_a.ogg"
        );
        assert_eq!(
            table.set_for("china_town", 0).unwrap()[2],
            "sounds/themes/punkzone05.ogg"
        );
        assert!(
            table.set_for("unknown", 7).is_none(),
            "нет ни имени, ни эпизода"
        );
    }

    #[test]
    fn entering_a_level_starts_track_one_immediately() {
        let mut director = MusicDirector::new();
        let cue = director.enter_level(table(), "h_house", 0, false);
        assert_eq!(
            cue,
            Some(ThemeCue {
                index: 1,
                file: "sounds/themes/h_house_a.ogg".into()
            }),
            "вход на карту играет спокойную тему сразу"
        );
        // Повторный вход на ту же карту перезапускает трек: `sub_5589E0` стирает
        // currentFile, сравнение «путь изменился» проходит.
        let cue = director.enter_level(table(), "h_house", 0, false);
        assert!(cue.is_some(), "тот же путь на новом уровне перезапускается");
    }

    #[test]
    fn the_master_switch_silences_everything() {
        let mut director = MusicDirector::new();
        assert_eq!(director.enter_level(table(), "h_house", 0, true), None);
        assert_eq!(director.tick(10.0, false, 0), None);
        assert_eq!(director.debug_theme(), None);
    }

    /// Пороги `[0x50E230: cmp 0x64]` / `[0x50E241: cmp 0x32; setg; inc]`: ≤50 → 1,
    /// 51..100 → 2, >100 → 3. Граничные значения — все шесть.
    #[test]
    fn the_danger_thresholds_are_50_and_100_exactly() {
        // (сумма, вне/в бою, ожидаемая ступень) — ступень, которую опрос поставил в
        // current_index (файл догоняет позже, по дедлайну).
        let cases = [
            (0, false, 1usize),
            (50, true, 1),
            (51, true, 2),
            (100, true, 2),
            (101, true, 3),
            (240, true, 3),
        ];
        for (sum, in_combat, want) in cases {
            let mut director = director(table(), "h_house");
            director.notice_danger_change();
            director.tick(1.0, in_combat, sum);
            director.tick(2.0, in_combat, sum);
            let got = director.debug_theme().map(|(index, _)| index).unwrap_or(0);
            assert_eq!(got, want, "опасность {sum}, в бою {in_combat}");
        }
    }

    /// Опасность, не растущая три старта хода игрока, стихает даже при видимом враге —
    /// спад пика события `{2,4,0}` (`sub_5102B0`: `--hold; hold <= 0 → peak = 0` —
    /// hold=3 переживает два декремента и гаснет на третьем).
    #[test]
    fn the_peak_survives_three_player_turns_then_falls() {
        let mut director = director(table(), "h_house");
        director.notice_danger_change();
        director.tick(1.0, true, 110); // пик 110, hold 3 -> ступень 3, дедлайн 3.0
        assert_eq!(
            director.tick(3.5, true, 110).unwrap().file,
            "sounds/themes/h_house_c.ogg"
        );
        director.on_player_turn_start(); // hold 2
        director.tick(4.0, true, 110);
        director.on_player_turn_start(); // hold 1
        director.tick(5.0, true, 110);
        assert_eq!(
            director.debug_theme().unwrap().1,
            "sounds/themes/h_house_c.ogg"
        );
        director.on_player_turn_start(); // hold 0 -> пик обнулён
        director.tick(6.0, true, 110); // опрос: индекс 1, дедлайн спада 11.0
        assert_eq!(
            director.debug_theme().unwrap().1,
            "sounds/themes/h_house_c.ogg",
            "файл ещё прежний: спад 5 с не сгорел"
        );
        director.tick(11.5, true, 110); // дедлайн сгорел
        assert_eq!(
            director.debug_theme().unwrap().1,
            "sounds/themes/h_house_a.ogg"
        );
        // ...и новый ПЕРЕСЧЁТ (смена видимости) поднимает снова.
        director.notice_danger_change();
        director.tick(12.0, true, 110);
        director.tick(12.6, true, 110); // опрос: пик 110 -> индекс 3
        director.tick(15.0, true, 110); // дедлайн роста 14.6 сгорел
        assert_eq!(
            director.debug_theme().unwrap().1,
            "sounds/themes/h_house_c.ogg"
        );
    }

    #[test]
    fn leaving_combat_resets_and_the_theme_falls_back_after_five_seconds() {
        let mut director = director(table(), "h_house");
        director.notice_danger_change();
        director.tick(1.0, true, 110); // ступень 3, дедлайн 1+2
        let lifted = director.tick(3.5, true, 110);
        assert_eq!(lifted.unwrap().file, "sounds/themes/h_house_c.ogg");
        // Вне боя индекс считается 1 сразу (гейт `sub_5C3800` на входе `sub_50E110`),
        // но файл меняется только после 5.0 с спада.
        director.tick(4.5, false, 0); // опрос (строгое `>`): индекс 1, дедлайн 9.5
        assert_eq!(
            director.debug_theme().unwrap().1,
            "sounds/themes/h_house_c.ogg",
            "спад ещё не сгорел"
        );
        assert_eq!(director.tick(8.5, false, 0), None);
        assert_eq!(
            director.tick(9.6, false, 0).unwrap().file,
            "sounds/themes/h_house_a.ogg"
        );
        assert_eq!(director.debug_theme().unwrap().0, 1);
    }

    #[test]
    fn a_rising_theme_is_delayed_by_two_seconds_a_falling_one_by_five() {
        let mut director = director(table(), "h_house");
        // Рост 1 -> 3: смена НЕ раньше 2.0 с после опроса.
        director.notice_danger_change();
        director.tick(10.0, true, 240);
        assert_eq!(director.tick(11.9, true, 240), None);
        assert!(director.tick(12.01, true, 240).is_some());
        // Спад 3 -> 1: НЕ раньше 5.0 с.
        director.notice_danger_change();
        director.tick(20.0, false, 0);
        assert_eq!(director.tick(24.9, false, 0), None);
        assert!(director.tick(25.01, false, 0).is_some());
    }

    /// Таблица `orbitalstation04 ×3`: что бы ни творилось с опасностью, путь не меняется —
    /// трек не перезапускается (`sub_558C60` сравнивает ПУТИ).
    #[test]
    fn a_single_track_never_restarts_between_stages() {
        let single = "head\t\r\n\
            reactor\t\r\n\
            \tonesame.ogg\r\n\tonesame.ogg\r\n\tonesame.ogg\r\n";
        let mut director = MusicDirector::new();
        director.enter_level(ThemeTable::parse(single.as_bytes()), "reactor", 0, false);
        assert_eq!(director.debug_theme().unwrap().1, "onesame.ogg");
        director.notice_danger_change();
        director.tick(1.0, true, 240);
        director.tick(4.0, true, 240);
        assert_eq!(
            director.debug_theme().unwrap().1,
            "onesame.ogg",
            "тот же путь не перезапускается"
        );
        assert_eq!(director.tick(100.0, false, 0), None);
    }
}
