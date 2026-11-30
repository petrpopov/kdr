//! Фоновая музыка уровней ≙ цепочка оригинала «`ThemesManager` → `MusicChanger` → плеер»: темы по
//! картам, меняющиеся от состояния врагов. Разведка и дозоведение дизассемблером —
//! `recon/annotations/kdgame-kdr46.jsonl` (там же закрытые UNRESOLVED #1/#2/#5 отчёта).
//!
//! # Три звена, три типа
//!
//! | оригинал | здесь | что делает |
//! |---|---|---|
//! | `ThemesManager` (`sub_557980`, загрузчик `sub_558480`) | [`ThemeTable`] | читает `scripts/ThemesManager/Themes.txt`: ключ = имя карты, при промахе — номер эпизода; на ключ ТРИ пути `.ogg` под индексами 1,2,3 |
//! | `GameLogicDetail::EnemyMusicChanger` (`sub_50E110`) | `MusicDirector::danger` | индекс 1..3 от «опасности»: вне боя — 1; в бою — пик суммы `danger_points` ВИДИМЫХ врагов, пороги 50/100 |
//! | плеер (`sub_557700`, тик `sub_510280`) | `MusicDirector::player` | опрос 0.5 с, смена трека с задержкой 2.0 с при росте и 5.0 с при спаде, только если путь изменился |
//!
//! Константы и сравнения подтверждены дизассемблером (`tools/pe_disasm.py`): пороги `[0x50E230: cmp
//! ecx, 0x64]` и `[0x50E241: cmp ecx, 0x32; setg; inc eax]`, строгое `<` при подъёме пика и `hold =
//! 3` `[0x50E219..0x50E221]`, периоды `[0x557700: 0x3F000000, 0x40A00000, 0x40000000]`, вес врага —
//! колонка `danger_points` (`people.txt` → `+0x3C` `[0x519DDF]`, `tech.txt` → `+0x6C` `[0x51B0ED]`;
//! читатели `[0x516690]`/`[0x537F40]`).
//!
//! # Кого слушает счётчик опасности
//!
//! `sub_50E110` ходит по КЛЮЧАМ строки spectator'а (`sub_52BB60` — синглтон «что видит игрок»)
//! с ячейкой `1`, фильтрует отношением к фракции `player` (`sub_576130 == 1`, тот же код «враг», что у
//! `logic::alignment`) и суммирует веса. Ячейка (`sub_585720`) — «тело нарисовано для
//! стороны 4 ∩ ход игрока», та же, что у списка значков.
//!
//! Пересчёт взводят (все — биты флагов `+0x1C` changer'а):
//! - спектатор-наблюдатель (`sub_510340`, vtable `0x68FD74`) — на ЛЮБОЕ событие 1/2 ячейки
//!   (подписка `sub_50E370`: `0x5AD6D0` с кодами 1 и 2), то есть на смену набора;
//! - наблюдатель отношений (`sub_510C50`, vtable `0x68FD80`, подписка `sub_575CA0`) — смена
//!   отношения тела, чья ячейка ненулевая `[0x510C92..0x510C98]`;
//! - событие 23 «ушли из боя» (`sub_5102B0`), и КАЖДОЕ событие стороны игрока `{2, 4, x}`: оба края
//!   хода (`[0x5102D0..0x5102D9]`: `flags = (flags & ~6) | 1`).
//!
//! Пересчёт идёт ТОЛЬКО при бите 2 `[0x50E141: test al, 2]` — «ход игрока идёт»: его ставит старт
//! хода игрока (`{2, 4, 0}`, `[0x5102F2]`), снимает любое событие игрока. Старт хода игрока ещё
//! делает `--hold; hold <= 0 → peak = 0`. Итог: пик пересчитывается на каждом старте хода игрока по
//! замеченным врагам, поэтому тема не стихает, пока враг жив и замечен; из боя тема уходит только
//! событием 23. Вход В бой (событие 24) пересчёт не взводит (его сопровождает смена набора); порт
//! взводит на оба края. `crate::level::scene::GameScene::observe_squad_sight` отдаёт сумму и
//! сообщает смену набора.
//!
//! Пик только растёт по ходу хода; спадает он лишь на старте хода игрока по истечении `hold` (три хода) или сразу при выходе из боя. Прежнее отступление «пик спадает в реальном времени» снято 2026-10-07 по жалобе владельца на дёрганую музыку.
//!
//! # Звук
//!
//! Запрос директора — имя ФАЙЛА; играет его сцена через
//! `crate::muffle::Sound::play_theme_variant` ("THEME", файл) — форма вызова слота +32 оригинала
//! (группа, путь; закрыт UNRESOLVED #1). Зацикливание даёт `repeat` блока `theme THEME` в
//! `music.seng`, кроссфейд — `muffle::ThemeManager`. Без звуковой системы `Sound::with` = `None`, и
//! решение директора остаётся только в шве [`crate::level::scene::GameScene::debug_theme`]:
//! проверки и headless-прогоны молчат.

use mll_core::text::decode_cp1251;
use std::collections::BTreeMap;

/// Имя группы в `music.seng`, из которой движок берёт форму темы (`repeat; no3D`) — единственный из
/// шести блоков файла, который использует оригинал.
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

/// Таблица `scripts/ThemesManager/Themes.txt` ≙ `ThemesManager` (`sub_557980`). Построчная машина
/// загрузчика `sub_558480` `{ПСК}`: заголовок пропускается; строка с непустой колонкой 0 объявляет
/// КЛЮЧ (имя карты или номер эпизода), СЛЕДУЮЩИЕ ТРИ строки дают колонкой 1 пути тем под индексами
/// 1,2,3 (заголовок данных врёт «четырех тем», индекс 0 не используется). Повторный ключ
/// перезаписывает прежний (`map::insert`): в поставке `spacetrade` достаётся `orbitalstation01`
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

    /// ≙ `sub_558B90`: сначала имя карты, при промахе — строка номера эпизода (`"0"`\[0\] += эпизод
    /// `{ПСК 0x5589E0}`).
    /// Пустой набор = «на этой карте не играть».
    pub fn set_for(&self, level: &str, episode: i32) -> Option<[String; 3]> {
        self.sets
            .get(level)
            .or_else(|| self.sets.get(&episode.to_string()))
            .cloned()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.sets.len()
    }
}

/// Что директор просит сыграть.
/// `index` — ступень напряжения 1..3, `file` — путь из `Themes.txt` (аргумент-вариант слота +32
/// `ISound`).
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeCue {
    pub index: usize,
    pub file: String,
}

/// Счётчик опасности ≙ `GameLogicDetail::EnemyMusicChanger` (vtable `0x68FD4C`, слот +4 = `sub_50E110`).
/// Поля — три слова записи changer'а: `+0x14` пик, `+0x18` удержание, `+0x1C` флаги (бит 0
/// «пересчитать», бит 1 «наблюдатель подписан»).
#[derive(Debug, Default)]
struct DangerCounter {
    peak: i32,
    hold: i32,
    recalc: bool,
    /// Бит 2 флагов: ход игрока идёт, пересчёту разрешено считать `[0x50E141]`.
    turn_live: bool,
    /// Последний фактический пересчёт для диагностики сцены (`take_recalc_note`).
    note: Option<RecalcNote>,
}

/// Итог одного пересчёта `sub_50E110`: что просуммировано и что стало с пиком.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecalcNote {
    pub sum: i32,
    pub peak: i32,
    pub hold: i32,
}

impl DangerCounter {
    /// ≙ тело `sub_50E110`.
    /// Вне боя — сброс и ступень 1 (`[0x50E11E..0x50E13D]`); в бою пересчёт только по взведённому
    /// флагу, пик поднимается СТРОГИМ `<`, ступень по порогам 50/100.
    fn index(&mut self, in_combat: bool, danger_sum: i32) -> usize {
        if !in_combat {
            self.recalc = false;
            self.peak = 0;
            self.hold = 0;
            return 1;
        }
        // `[0x50E141..0x50E14B]`: считает только при битах 2 («ход игрока идёт») И 1 («пересчитать»). Пик только РАСТЁТ: `[0x50E219: cmp [edi+0x14], ebx; jge]` — сумма больше пика → пик = сумма, `hold = 3` (`[0x50E21E..0x50E221]`); меньшая сумма пик не трогает. Падает пик только на старте хода игрока, когда `hold` дошёл до нуля ([`Self::on_player_turn_start`]).
        // Прежнее отступление «пик следует за суммой вниз в реальном времени» снято: владелец на живой игре — музыка дёргалась (убил врага → мирная, увидел нового → снова боевая), «в оригинале было плавнее».
        if self.turn_live && self.recalc {
            if self.peak < danger_sum {
                self.peak = danger_sum;
                self.hold = PEAK_HOLD_TURNS;
            }
            self.recalc = false;
            self.note = Some(RecalcNote {
                sum: danger_sum,
                peak: self.peak,
                hold: self.hold,
            });
        }
        if self.peak > 100 {
            3
        } else if self.peak > 50 {
            2
        } else {
            1
        }
    }

    /// ≙ ветка `a4[1] == 0` наблюдателя `sub_5102B0` (`[0x5102D0..0x5102F5]`): взвод пересчёта, `--hold`,
    /// дошёл до нуля — пик обнулён, ход игрока «идёт».
    fn on_player_turn_start(&mut self) {
        self.recalc = true;
        self.hold -= 1;
        if self.hold <= 0 {
            self.peak = 0;
        }
        self.turn_live = true;
    }

    /// ≙ ветка `a4[1] == 1` (`[0x5102F8..0x5102FE]`): взвод пересчёта, окно хода закрыто.
    fn on_player_turn_end(&mut self) {
        self.recalc = true;
        self.turn_live = false;
    }
}

/// {ОТСТ решение владельца} YOLO: потолок ступени темы. «Всегда мирная» (`port.yolo.music_peace_only`) — ступень 1 и перекрывает «без тяжёлой» (`port.yolo.music_no_heavy`: не выше 2). Счётчик опасности (`sub_50E110`) не трогается — режется только итоговый индекс; обе галки выключены — индекс прежний.
fn yolo_cap(index: usize) -> usize {
    use crate::core::config::{MUSIC_NO_HEAVY_KEY, MUSIC_PEACE_ONLY_KEY};
    cap_index(
        index,
        crate::core::yolo::flag(MUSIC_PEACE_ONLY_KEY),
        crate::core::yolo::flag(MUSIC_NO_HEAVY_KEY),
    )
}

/// Чистая часть [`yolo_cap`]: `peace` перекрывает `no_heavy`.
const fn cap_index(index: usize, peace: bool, no_heavy: bool) -> usize {
    if peace {
        1
    } else if no_heavy && index > 2 {
        2
    } else {
        index
    }
}

/// Итог [`MusicDirector::set_disabled`].
#[derive(Debug, Clone, PartialEq)]
pub enum ThemeSwitch {
    /// Выключатель не сменился или играть нечего.
    Unchanged,
    /// Тему погасить.
    Stop,
    /// Тему запустить.
    Start(ThemeCue),
}

/// Плеер ≙ `sub_557700` + тик `sub_510280`.
/// Живёт на [`crate::level::scene::GameScene`] и тикается из кадра рядом с насосом кольца ходов (у
/// оригинала оба в одном `sub_510280` — слоте 3 кадра логики).
#[derive(Debug, Default)]
pub struct MusicDirector {
    /// `system.sound.themes == 0` — не играть ничего ≙ байт `ThemesManager+8` (загрузчик
    /// `sub_558480` читает его первым делом).
    disabled: bool,
    table: ThemeTable,
    /// Активные три темы текущего уровня ≙ `ThemesManager+40`.
    active: [String; 3],
    /// Путь СЕЙЧАС играющего файла ≙ `ThemesManager+12`; пуст — «не играет».
    current_file: String,
    /// Тема, заглушённая сюжетным роликом ([`Self::film_cut_theme`]) и ждущая возврата
    /// ([`Self::resume_after_film`]).
    /// `None` — фильм ничего не глушил.
    film_cut: Option<String>,
    /// Текущий индекс темы ≙ `ThemesManager+24` / `player+0x14`, умолчание 1.
    current_index: usize,
    /// Часы следующего опроса ≙ `player+0`; дедлайн отложенной смены ≙ `player+4` (`None` = нет).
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

    /// Загрузить таблицу и уровень.
    /// `bytes` — шипнутый `Themes.txt`; `disabled` — `system.sound.themes == 0`. Возвращает
    /// немедленный запрос на старт темы (≙ `sub_558AE0`: привязка changer'а и сразу
    /// `sub_558C60(индекс, 1)`). При смене уровня путь СЕЙЧАС играющего файла стирается (≙
    /// `sub_5589E0`), поэтому тема перезапускается даже при совпадении с прежней картой.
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

    /// Выключатель `system.sound.themes` посреди уровня ({ОТСТ решение владельца}: правка файла или консоли
    /// действует сразу; оригинал читает байт `ThemesManager+8` один раз при входе). Выключение стирает
    /// играющий путь и отложенную смену; включение запускает тему текущей ступени.
    pub fn set_disabled(&mut self, disabled: bool) -> ThemeSwitch {
        if disabled == self.disabled {
            return ThemeSwitch::Unchanged;
        }
        self.disabled = disabled;
        if disabled {
            self.current_file.clear();
            self.film_cut = None;
            self.deadline = None;
            return ThemeSwitch::Stop;
        }
        self.next_poll = 0.0;
        // Настройки боя могли измениться, пока плеер не тикал.
        self.current_index = yolo_cap(self.current_index);
        self.switch_to(self.current_index)
            .map_or(ThemeSwitch::Unchanged, ThemeSwitch::Start)
    }

    /// Взвести пересчёт опасности ≙ оповещение spectator'а (`sub_510340`) или событие 23/24 смены
    /// боя (`sub_5102B0`).
    /// Сцена зовёт на смену набора видимых врагов и боевого режима.
    pub fn notice_danger_change(&mut self) {
        self.danger.recalc = true;
    }

    /// Старт хода игрока ≙ событие `{2, 4, 0}` драйвера кольца (`sub_557150`): спад пика и взвод пересчёта.
    pub fn on_player_turn_start(&mut self) {
        self.danger.on_player_turn_start();
    }

    /// Пик и удержание сейчас — для строки диагностики старта хода.
    #[must_use]
    pub fn danger_state(&self) -> (i32, i32) {
        (self.danger.peak, self.danger.hold)
    }

    /// Забрать итог последнего пересчёта (один раз): сцена печатает его в лог `kdr music`.
    pub fn take_recalc_note(&mut self) -> Option<RecalcNote> {
        self.danger.note.take()
    }

    /// Конец хода игрока ≙ событие `{2, 4, 1}`: пересчёт взведён, но считать до следующего старта нельзя.
    pub fn on_player_turn_end(&mut self) {
        self.danger.on_player_turn_end();
    }

    /// Кадр плеера ≙ `sub_510280`.
    /// `now` — игровые часы (`dword_70D960`; у порта `clock_seconds` того же кадра). Ответ — запрос
    /// смены файла, и только когда путь ДЕЙСТВИТЕЛЬНО изменился (таблицы вида `orbitalstation04 ×3`
    /// не перезапускаются никогда). Пересчёт опасности — только по взведённому
    /// [`Self::notice_danger_change`], как у оригинала по флагу наблюдателя.
    pub fn tick(&mut self, now: f32, in_combat: bool, danger_sum: i32) -> Option<ThemeCue> {
        if self.disabled {
            return None;
        }
        if now > self.next_poll {
            self.next_poll = now + POLL_SECONDS;
            let index = yolo_cap(self.danger.index(in_combat, danger_sum));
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

    /// ≙ `sub_558C60`: выбрать путь индекса и, если он отличается от играющего, начать играть.
    /// `None` — выключатель, пустой набор или тот же путь.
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

    /// Диагностический снимок: что плеер решил играть сейчас (`None` — ничего).
    /// Шов [`crate::level::scene::GameScene::debug_theme`]: проверка меряет решение, а не ухо.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_theme(&self) -> Option<(usize, &str)> {
        if self.disabled || self.current_file.is_empty() {
            None
        } else {
            Some((self.current_index, &self.current_file))
        }
    }

    /// Сюжетный ролик глушит тему уровня на время плёнки (stop_theme), и плеер обязан ОБ ЭТОМ
    /// ЗНАТЬ: без стирания `current_file` следующий `switch_to` решил бы «та же тема уже играет» и
    /// не перезапустил её. Играющий путь переезжает в `Self::film_cut`: `debug_theme` честно
    /// отвечает «ничего не играет», а возврат знает, ЧТО возвращать. Вызывается вместе с настоящим
    /// `stop_theme` при подъёме фильма.
    pub fn film_cut_theme(&mut self) {
        if !self.current_file.is_empty() {
            self.film_cut = Some(std::mem::take(&mut self.current_file));
        }
    }

    /// Плёнка доиграла (или пропущена) — вернуть тему уровня.
    /// Ответ — запрос на перезапуск заглушённой темы (`None` — фильм ничего не глушил: темы не
    /// было, выключатель, пустой набор). Тема начинается с начала: у оригинала Bink-цикл тему
    /// уровня не хранил, бесшовного продолжения там нет.
    pub fn resume_after_film(&mut self) -> Option<ThemeCue> {
        self.film_cut.take()?;
        self.switch_to(self.current_index)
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
    fn the_themes_switch_works_in_the_middle_of_a_level() {
        let mut player = director(table(), "h_house");
        assert_eq!(
            player.debug_theme().map(|(_, file)| file),
            Some("sounds/themes/h_house_a.ogg")
        );
        assert_eq!(player.set_disabled(false), ThemeSwitch::Unchanged);
        assert_eq!(player.set_disabled(true), ThemeSwitch::Stop);
        assert_eq!(player.debug_theme(), None, "музыка выключена целиком");
        assert_eq!(player.tick(100.0, false, 0), None);
        // Включение возвращает тему текущей ступени с начала.
        match player.set_disabled(false) {
            ThemeSwitch::Start(cue) => assert_eq!(cue.file, "sounds/themes/h_house_a.ogg"),
            other => panic!("ждали запуск темы, пришло {other:?}"),
        }
    }

    #[test]
    fn re_enabling_themes_never_starts_a_battle_theme_the_current_options_forbid() {
        use crate::core::config::{MUSIC_NO_HEAVY_KEY, MUSIC_PEACE_ONLY_KEY};
        use crate::core::yolo::set_thread_flag;

        for (peace, no_heavy, wanted) in [(false, true, 2), (true, true, 1)] {
            let mut player = director(table(), "h_house");
            player.current_index = 3;
            assert!(player.switch_to(3).is_some());
            assert_eq!(player.set_disabled(true), ThemeSwitch::Stop);
            set_thread_flag(MUSIC_PEACE_ONLY_KEY, Some(peace));
            set_thread_flag(MUSIC_NO_HEAVY_KEY, Some(no_heavy));
            let result = player.set_disabled(false);
            set_thread_flag(MUSIC_PEACE_ONLY_KEY, None);
            set_thread_flag(MUSIC_NO_HEAVY_KEY, None);
            assert!(
                matches!(&result, ThemeSwitch::Start(cue) if cue.index == wanted),
                "peace={peace}, no_heavy={no_heavy}: {result:?}"
            );
        }
    }

    #[test]
    fn yolo_caps_cut_the_theme_and_peace_beats_no_heavy() {
        for index in 1..=3 {
            assert_eq!(cap_index(index, false, false), index, "выкл. — как было");
        }
        assert_eq!(
            cap_index(3, false, true),
            2,
            "без тяжёлой: третья -> вторая"
        );
        assert_eq!(cap_index(2, false, true), 2);
        assert_eq!(cap_index(1, false, true), 1);
        for index in 1..=3 {
            assert_eq!(cap_index(index, true, false), 1, "мирная: всегда первая");
            assert_eq!(
                cap_index(index, true, true),
                1,
                "мирная перекрывает потолок"
            );
        }
    }

    #[test]
    fn yolo_music_keys_are_registered_off() {
        use crate::core::config::{registered_default, Setting};
        for key in [
            crate::core::config::MUSIC_NO_HEAVY_KEY,
            crate::core::config::MUSIC_PEACE_ONLY_KEY,
        ] {
            assert_eq!(registered_default(key), Some(Setting::Int(0)), "{key}");
        }
        for index in 1..=3 {
            assert_eq!(yolo_cap(index), index, "по умолчанию тема не режется");
        }
    }

    #[test]
    fn the_table_reads_three_tracks_per_key_and_last_duplicate_wins() {
        // Реальный файл поставки: ключ `spacetrade` встречен ДВАЖДЫ, побеждает последнее вхождение
        // (`orbitalstation01`, а не `orbitalstation02`) — `{ДАН}`.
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
        // Повторный вход на ту же карту перезапускает трек: `sub_5589E0` стирает currentFile,
        // сравнение «путь изменился» проходит.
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

    /// Пороги `[0x50E230: cmp 0x64]` / `[0x50E241: cmp 0x32; setg; inc]`: ≤50 → 1, 51..100 → 2,
    /// >100 → 3; все шесть граничных значений.
    #[test]
    fn the_danger_thresholds_are_50_and_100_exactly() {
        // (сумма, вне/в бою, ожидаемая ступень) — ступень, которую опрос поставил в current_index
        // (файл догоняет позже, по дедлайну).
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
            director.on_player_turn_start();
            director.tick(1.0, in_combat, sum);
            director.tick(2.0, in_combat, sum);
            let got = director.debug_theme().map(|(index, _)| index).unwrap_or(0);
            assert_eq!(got, want, "опасность {sum}, в бою {in_combat}");
        }
    }

    /// Враг остаётся замеченным 6 ходов подряд: каждый старт хода игрока взводит пересчёт
    /// (`sub_5102B0`), пик подхватывается заново, тема не падает (баг: музыка мирная при живом враге).
    #[test]
    fn a_still_seen_enemy_keeps_the_theme_through_many_turns() {
        let mut director = director(table(), "h_house");
        director.on_player_turn_start();
        director.tick(1.0, true, 110);
        assert_eq!(
            director.tick(3.5, true, 110).unwrap().file,
            "sounds/themes/h_house_c.ogg"
        );
        let mut now = 4.0;
        for _ in 0..6 {
            director.on_player_turn_end();
            director.tick(now, true, 110); // ход врагов: считать нельзя
            now += 1.0;
            director.on_player_turn_start(); // hold уже мог дойти до нуля: пик 0, но пересчёт взведён
            director.tick(now, true, 110);
            now += 20.0;
            director.tick(now, true, 110);
            assert_eq!(director.debug_theme().unwrap().0, 3, "ступень не падает");
            assert_eq!(
                director.debug_theme().unwrap().1,
                "sounds/themes/h_house_c.ogg"
            );
        }
    }

    /// Пик сгорает (`hold` три старта), если на пересчёте врагов нет: тема падает через 5 с.
    #[test]
    fn the_peak_falls_when_the_resample_finds_nobody() {
        let mut director = director(table(), "h_house");
        director.on_player_turn_start();
        director.tick(1.0, true, 110);
        director.tick(3.5, true, 110);
        for turn in 0..3u8 {
            director.on_player_turn_start();
            director.tick(4.0 + f32::from(turn), true, 0);
        }
        director.tick(8.0, true, 0);
        assert_eq!(
            director.debug_theme().unwrap().1,
            "sounds/themes/h_house_c.ogg",
            "спад 5 с не сгорел"
        );
        director.tick(11.5, true, 0); // опрос на третьем старте дал дедлайн 11.0
        assert_eq!(
            director.debug_theme().unwrap().1,
            "sounds/themes/h_house_a.ogg"
        );
        // Новая смена набора на открытом ходе поднимает снова.
        director.notice_danger_change();
        director.tick(12.1, true, 110);
        director.tick(15.0, true, 110);
        assert_eq!(
            director.debug_theme().unwrap().1,
            "sounds/themes/h_house_c.ogg"
        );
    }

    /// Бит 2 `[0x50E141]`: вне окна хода игрока (до первого старта и между концом и стартом) пересчёт
    /// не считает, как бы ни менялся набор.
    #[test]
    fn nothing_is_counted_outside_the_player_turn_window() {
        let mut director = director(table(), "h_house");
        director.notice_danger_change();
        director.tick(1.0, true, 110);
        assert_eq!(
            director.debug_theme().unwrap().0,
            1,
            "хода игрока ещё не было"
        );
        director.on_player_turn_start();
        director.tick(2.0, true, 110);
        assert_eq!(director.debug_theme().unwrap().0, 3);
        director.on_player_turn_end();
        director.notice_danger_change();
        director.tick(3.0, true, 0);
        assert_eq!(
            director.debug_theme().unwrap().0,
            3,
            "ход врагов не пересчитывает"
        );
    }

    /// Спад суммы внутри хода игрока ступень НЕ снижает: пик только растёт (`[0x50E219: jge]`). Ступень падает на старте хода, когда `hold` (3 хода) истёк; рост — сразу (2 с). Владелец: прежний «спад в реальном времени» дёргал музыку боевая → мирная → боевая.
    #[test]
    fn falling_danger_keeps_the_stage_until_the_hold_runs_out() {
        let mut director = director(table(), "h_house");
        director.on_player_turn_start();
        director.tick(1.0, true, 180);
        director.tick(3.5, true, 180);
        assert_eq!(director.debug_theme().unwrap().0, 3);
        // Враг убит: набор сменился, пересчёт взведён, сумма упала.
        director.notice_danger_change();
        director.tick(10.0, true, 60);
        assert_eq!(director.tick(20.0, true, 60), None);
        assert_eq!(
            director.debug_theme().unwrap().0,
            3,
            "пик держится внутри хода"
        );
        // Два следующих старта хода: hold 3 -> 2 -> 1, пик держится.
        for turn in 0..2 {
            director.on_player_turn_end();
            director.on_player_turn_start();
            director.tick(30.0 + turn as f32 * 10.0, true, 60);
            director.tick(36.0 + turn as f32 * 10.0, true, 60);
            assert_eq!(director.debug_theme().unwrap().0, 3, "hold ещё не истёк");
        }
        // Третий старт: hold 0 -> пик обнулён, пересчёт по текущей сумме 60 -> ступень 2 через 5 с.
        director.on_player_turn_end();
        director.on_player_turn_start();
        director.tick(60.0, true, 60);
        assert_eq!(
            director.tick(65.1, true, 60).unwrap().file,
            "sounds/themes/h_house_b.ogg"
        );
        assert_eq!(director.debug_theme().unwrap().0, 2);
        // Рост по-прежнему быстрый.
        director.notice_danger_change();
        director.tick(70.0, true, 180);
        assert!(director.tick(72.1, true, 180).is_some());
        assert_eq!(director.debug_theme().unwrap().0, 3);
    }

    /// Ход врагов (окно хода игрока закрыто) пик не пересчитывает и не снижает.
    #[test]
    fn the_peak_is_frozen_during_the_enemy_turn() {
        let mut director = director(table(), "h_house");
        director.on_player_turn_start();
        director.tick(1.0, true, 180);
        director.tick(3.5, true, 180);
        director.on_player_turn_end();
        director.tick(10.0, true, 0);
        director.tick(20.0, true, 0);
        assert_eq!(director.debug_theme().unwrap().0, 3);
        assert_eq!(director.danger_state(), (180, 3));
    }

    /// Диагностика: пересчёт отдаёт сумму, пик и `hold`; без пересчёта записки нет.
    #[test]
    fn a_recalculation_leaves_a_note_with_sum_peak_and_hold() {
        let mut director = director(table(), "h_house");
        assert_eq!(director.take_recalc_note(), None);
        director.on_player_turn_start();
        director.tick(1.0, true, 60);
        assert_eq!(
            director.take_recalc_note(),
            Some(RecalcNote {
                sum: 60,
                peak: 60,
                hold: 3
            })
        );
        assert_eq!(director.take_recalc_note(), None);
    }

    #[test]
    fn leaving_combat_resets_and_the_theme_falls_back_after_five_seconds() {
        let mut director = director(table(), "h_house");
        director.on_player_turn_start();
        director.tick(1.0, true, 110); // ступень 3, дедлайн 1+2
        let lifted = director.tick(3.5, true, 110);
        assert_eq!(lifted.unwrap().file, "sounds/themes/h_house_c.ogg");
        // Вне боя индекс считается 1 сразу (гейт `sub_5C3800` на входе `sub_50E110`), но файл
        // меняется только после 5.0 с спада.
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
        director.on_player_turn_start();
        director.tick(10.0, true, 240);
        assert_eq!(director.tick(11.9, true, 240), None);
        assert!(director.tick(12.01, true, 240).is_some());
        // Спад 3 -> 1: НЕ раньше 5.0 с.
        director.notice_danger_change();
        director.tick(20.0, false, 0);
        assert_eq!(director.tick(24.9, false, 0), None);
        assert!(director.tick(25.01, false, 0).is_some());
    }

    /// Таблица `orbitalstation04 ×3`: что бы ни творилось с опасностью, путь не меняется и трек не
    /// перезапускается (`sub_558C60` сравнивает ПУТИ).
    #[test]
    fn a_single_track_never_restarts_between_stages() {
        let single = "head\t\r\n\
            reactor\t\r\n\
            \tonesame.ogg\r\n\tonesame.ogg\r\n\tonesame.ogg\r\n";
        let mut director = MusicDirector::new();
        director.enter_level(ThemeTable::parse(single.as_bytes()), "reactor", 0, false);
        assert_eq!(director.debug_theme().unwrap().1, "onesame.ogg");
        director.on_player_turn_start();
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
