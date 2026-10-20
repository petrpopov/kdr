//! «Помощник» доремастера (`game.exe`): окна-подсказки по десяти событиям. Живёт ТОЛЬКО у КДР 1.8 ([`engine_has_helper`]); у ремастера и «Власти Закона» (`kdgame.exe` 1.64 и 2.1) его нет: подсистема в образе осталась мёртвым кодом, окно не показывается никогда. Разведка — `docs/spec-b3a-helper.md`.
//!
//! # `kdgame.exe` 1.64: помощника нет
//!
//! `{ДИЗ/корпус}` Классы автоматов в образе есть (`AIUtilsDetail::MenuHelper` … `FirstEnemyHelper`, те же тела, что у `game.exe`), форма `HelperScreen` строится в конструкторе `GameScreen` (`sub_461C70` → `sub_45D2F0`, метка 5 — по центру), но:
//! * менеджера нет: ни `HelperManager`/`HelperManagerImp`/`HelperFactory` в RTTI, ни куска сейва `logic_helper` (список кусков `sub_50EC10` без него; у `game.exe` он в `sub_55DBF0`);
//! * объекты помощников создают только фабрики десериализации по имени класса (`sub_67BDE0`…`sub_67BEA0` → `sub_50BD50`), а сейвы `kdgame` их не пишут; прямых вызовов конструкторов нет;
//! * показ (`sub_52FA00` → `sub_550670` → `sub_45E0C0`) зовут только методы самих помощников; `Screens::show(6)` (`sub_4816D0`, лист `HelperScreen`) не зовёт никто — все девять вызывающих передают другие коды.
//!
//! ⇒ На ремастере (2.04/2.05/2.1) и у «Власти Закона» окна «Помощника» в оригинале не бывает ни при каких событиях; `game.helper` там только регистрируется (`sub_4908A0`, `1`) и пишется новой игрой (`sub_47A1F0`). Картинки `Pictures/Interface/HelperScreen/` у ВЗ не поставляются вовсе (каталог в `Pictures.pak` пуст), у ремастера — частично: форме они не нужны.
//!
//! # Оригинал (доремастерный `game.exe`)
//!
//! `{ДИЗ}` менеджер `HelperManagerImp` строит помощников по строкам `helper.txt`: для каждого из десяти имён ([`NAMES`], `sub_508CC0`) — по одному объекту на каждую строку файла с этим `sys_name` (`sub_50AA80` → фабрика `sub_50AE30`; у `new_hero` две строки — два помощника). Каждый кадр менеджер зовёт `vt[2]` помощника (`sub_50B130`), аргумент — `byte_6CAB8B` = «F1 нажата». Показ — `sub_509150(строка, индекс)`.
//!
//! Слово флагов `+4` ([`Helper::flags`]): стартует `3` (`sub_5092F0` и братья); бит 2 — «показывать это сообщение» (первая галка), бит 1 — «ни разу не показывалось». `{ДИЗ 0x5091B9..0x5091D5}` `sub_509150`: `test byte [esi+4], 1 / je / mov [esi+4], 0` — при первом показе флаги сбрасываются в `0` ДО того, как из бита 2 берётся начальное состояние галки, поэтому первая галка при первом показе СНЯТА; вторая галка берёт общий байт `byte_6B1B63` ([`Helpers::global`], по умолчанию `1`, `.data` `0x6B1B63`). После окна `{ДИЗ 0x50928A..0x5092A1}`: `byte_6B1B63 = вторая галка; flags = первая галка ? 2 : 0`. ⇒ подсказка по умолчанию показывается ОДИН раз; чтобы видеть её снова, игрок оставляет галку.
//!
//! Показ гейтится конфигом `game.helper` (`sub_5A9F30` в начале `sub_509150`); новая игра пишет туда `1` (`sub_4D4000`).
//!
//! # Шесть классов и их автоматы
//!
//! | индекс | имя | класс | условие `{ДИЗ/ПСК}` |
//! |---|---|---|---|
//! | 0 | `new_hero` | `NewHeroHelper` | слово `s` (`+16`): код 0 спавнера → `0`, код 5 → `\|= 2`, код 3 (герой добавлен) при `s & 2` → `\|= 1`; тик: `s & 1` и обе галки → показ, `s &= !1` (`sub_509C70`) |
//! | 1, 2 | `new_game`, `new_quest` | `NewEventHelper` | событие шины игры 8 / 9 → `pending = 1` (`sub_5098C0`); тик: `pending` и обе галки → показ, `pending = 0` (`sub_5097C0`) |
//! | 3..6 | `game_menu`, `trade_menu`, `journal_menu`, `inventory_menu` | `MenuHelper` | событие 11 при входе в форму, код формы: 1 — игровая (`GameFormImp`, `sub_5420A0`), 2 — торговля (`ShopFormImp`, `sub_542340`), 3 — ход компьютера (`HMForm`, `sub_542BD0`), 4 — журнал (`JournalFormImp3`, `sub_542210`), 5 — лист персонажа (`InventoryFormImp3`, `sub_5424E0`). Совпал код → `s \|= 1`, и если не (`s & 4` и `s & 8`) → `s \|= 2`; не совпал → `s = 0` (`sub_509530`). Тик с `force` (F1): `(s & 2 и обе галки) или (s & 1 и force)` → показ, `s = (s & !6) \| 4` (`sub_5094E0`). Начальное `s`: `8` у `game_menu`, `0` у остальных. ⚠️ `game_menu` («Основы управления камерой») — подсказка ИГРОВОЙ формы (тактический экран), а не внутриигрового меню: она приходит при первом входе на уровень, F1 на тактическом экране её повторяет |
//! | 7 | `first_enemy` | `FirstEnemyHelper` | `s` (`+28`): отношения «война» (`bit 8`), враг замечен (`bit 1`); тик (`sub_50A1C0`, дизассемблер): `галки и s & 1 и s & 8` → `s = (s & !1) \| 2`, отписка, показ |
//! | 8 | `bartolomiu_talk` | `ScriptSceneHelper` | событие 6 «разговор» с партнёром `bartolomiu` → `s \|= 1`; событие 10 → `s \|= 2`; `s == 3` и обе галки → показ сразу (`sub_509FF0`); тик СБРАСЫВАЕТ `s = 0` (`sub_509FE0`): оба события должны прийти между двумя тиками |
//! | 9 | `china_town_load` | `LevelLoadHelper("china_town")` | загрузка уровня: флаг = «имя уровня == china_town» (`sub_509A90`); тик: флаг и обе галки → показ, флаг сброшен (`sub_509A60`) |
//!
//! # Что у порта иначе
//!
//! * `{ВЫВ}` Шесть шин оригинала не воспроизводятся: места порта, где событие уже известно, зовут ОДНУ точку [`Helpers::event`] ([`HelperEvent`]); автоматы выше — буквально те же. Вход в форму (событие 11) порт ловит сменой состояния экранов между кадрами (`GameScene::helper_frame`), а не в каждом месте, где экран открывается.
//! * `{ВЫВ}` `new_hero`: события спавнера 0/5 сведены в [`HelperEvent::LevelLoaded`] (сброс и взведение: `s = 2`).
//! * `{ВЫВ}` Источник кода 10 шины игры в образе не найден (отправителей с литералом 10 нет); порт шлёт [`HelperEvent::SceneStarted`] в начале скриптовой сцены (`sscene`).
//! * Состояние едет в сейве порта (`SaveHelper`), аналог куска `logic_helper` (`sub_55DBF0`, `sub_5090F0`: флаги `+4` и `byte_6B1B63` + поля класса).

use crate::data::table::{Table, TableError};
use crate::data::tables::LogicError;
use crate::data::Assets;
use serde::{Deserialize, Serialize};

/// `{ДИЗ 0x6561CC}` путь таблицы, как пишет образ.
pub const HELPER_PATH: &str = "scripts/logic/helper.txt";

/// Десять имён помощников по индексу (`sub_508CC0`).
pub const NAMES: [&str; 10] = [
    "new_hero",
    "new_game",
    "new_quest",
    "game_menu",
    "trade_menu",
    "journal_menu",
    "inventory_menu",
    "first_enemy",
    "bartolomiu_talk",
    "china_town_load",
];

/// Есть ли «Помощник» в движке игры: только у `game.exe` КДР 1.8. У `kdgame.exe` (ремастер, 2.1, «Власть Закона») подсистема мертва — см. докблок модуля.
#[must_use]
pub fn engine_has_helper(game: crate::core::game_dir::GameKind) -> bool {
    game == crate::core::game_dir::GameKind::PreRemaster18
}

/// Уровень, на котором срабатывает `china_town_load` (`sub_50AE30`, случай 9: `"china_town"`).
pub const CHINA_TOWN: &str = "china_town";

/// Имя партнёра, разговор с которым взводит `bartolomiu_talk` (`sub_509FF0`).
pub const BARTOLOMIU: &str = "bartolomiu";

/// Строка `helper.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelperRow {
    pub sys_name: String,
    pub message: String,
    /// Основа имени картинки `help_N` (`Pictures/Interface/HelperScreen/Images/<image>.tga`).
    pub image: String,
}

/// Таблица `helper.txt`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HelperTable {
    rows: Vec<HelperRow>,
}

impl HelperTable {
    /// Разбор файла.
    ///
    /// # Errors
    /// То, что отвергает [`Table::parse`].
    pub fn parse(bytes: &[u8]) -> Result<HelperTable, TableError> {
        let table = Table::parse("helper.txt", bytes)?;
        let rows = table
            .rows()
            .map(|row| HelperRow {
                sys_name: row.get("sys_name").unwrap_or("").to_owned(),
                message: row.get("message").unwrap_or("").to_owned(),
                image: row.get("image").unwrap_or("").to_owned(),
            })
            .collect();
        Ok(HelperTable { rows })
    }

    /// Файл через VFS игры.
    ///
    /// # Errors
    /// Файла нет или он не разбирается.
    pub fn load(assets: &Assets) -> Result<HelperTable, LogicError> {
        let path = assets.asset(HELPER_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(HelperTable::parse(&bytes)?)
    }

    #[must_use]
    pub fn row(&self, index: usize) -> Option<&HelperRow> {
        self.rows.get(index)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// Форма, вход в которую рассылает событие 11 шины игры (код — его аргумент; четыре `MenuHelper` слушают коды 1, 2, 4, 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuForm {
    /// Код 1 (`sub_5420A0`, `GameFormImp`): игровая (тактическая) форма — HUD без открытых экранов.
    Game,
    /// Код 2 (`sub_542340`, `ShopFormImp`): торговля.
    Trade,
    /// Код 3 (`sub_542BD0`, `HMForm`): ход компьютера. Помощника у неё нет: вход только обнуляет остальных.
    HiddenMovement,
    /// Код 4 (`sub_542210`, `JournalFormImp3`): журнал.
    Journal,
    /// Код 5 (`sub_5424E0`, `InventoryFormImp3`): лист персонажа.
    Inventory,
}

impl MenuForm {
    /// `{ДИЗ sub_5420A0..sub_5424E0}` код формы в событии 11; `{ПСК sub_50AE30}` тот же код — аргумент `a4` конструктора `MenuHelper`.
    fn code(self) -> u32 {
        match self {
            MenuForm::Game => 1,
            MenuForm::Trade => 2,
            MenuForm::HiddenMovement => 3,
            MenuForm::Journal => 4,
            MenuForm::Inventory => 5,
        }
    }
}

/// Событие, которое места порта шлют в [`Helpers::event`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelperEvent {
    /// Новая игра (шина игры, код 8).
    NewGame,
    /// Новый квест (код 9).
    NewQuest,
    /// Вход в форму (событие 11 с кодом формы). Чужой код обнуляет слово остальных `MenuHelper` (`sub_509530`, ветка «не совпал»).
    FormEntered(MenuForm),
    /// Герой добавлен в отряд (спавнер, код 3).
    HeroJoined,
    /// Уровень загружен, расстановка кончилась (спавнер, коды 0 и 5; код 1 для `china_town_load`).
    LevelLoaded(String),
    /// Начался разговор с `partner` (код 6; `sys_name` собеседника).
    Talked(String),
    /// Началась скриптовая сцена (код 10).
    SceneStarted,
    /// Отряд заметил врага (`FirstEnemyHelper`, бит 1).
    EnemySpotted,
    /// Отношения вошли/вышли из «войны» (`RelationsObserver`, бит 8).
    HostileMode(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    NewHero,
    NewEvent(u8),
    Menu(MenuForm),
    FirstEnemy,
    ScriptScene,
    LevelLoad,
}

/// Один помощник.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helper {
    kind: Kind,
    /// Индекс в [`NAMES`].
    pub idx: usize,
    /// Номер строки `helper.txt`.
    pub row: usize,
    /// Слово `+4`: бит 2 — «показывать это сообщение», бит 1 — «ещё не показывалось».
    pub flags: u32,
    /// Слово состояния класса (`s` в таблице модуля).
    pub s: u32,
    /// `NewEventHelper::pending` / `LevelLoadHelper::флаг`.
    pub pending: bool,
}

/// Что показать окну.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    pub idx: usize,
    pub row: usize,
}

/// Состояние окна, с которым его открывают ([`Helpers::begin_show`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowChecks {
    /// «Показывать это сообщение».
    pub this_message: bool,
    /// «Показывать помощника».
    pub helper: bool,
}

/// Менеджер: десять (и больше, по строкам) автоматов и общий байт.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helpers {
    list: Vec<Helper>,
    /// `byte_6B1B63`: «показывать помощника» (вторая галка), общий для всех.
    pub global: bool,
    queue: Vec<Show>,
    /// Последнее показанное окно — то, что повторяет F1 у `MenuHelper` в открытой форме.
    last: Option<Show>,
}

impl Helpers {
    /// ≙ `sub_50AA80`: по таблице строит помощников; общий байт — `1`.
    #[must_use]
    pub fn new(table: &HelperTable) -> Helpers {
        Helpers {
            list: Helpers::build(table),
            global: true,
            queue: Vec::new(),
            last: None,
        }
    }

    fn build(table: &HelperTable) -> Vec<Helper> {
        let mut list = Vec::new();
        for (idx, name) in NAMES.iter().enumerate() {
            for row in 0..table.len() {
                if table.row(row).is_none_or(|r| r.sys_name != *name) {
                    continue;
                }
                let kind = match idx {
                    0 => Kind::NewHero,
                    1 => Kind::NewEvent(8),
                    2 => Kind::NewEvent(9),
                    3 => Kind::Menu(MenuForm::Game),
                    4 => Kind::Menu(MenuForm::Trade),
                    5 => Kind::Menu(MenuForm::Journal),
                    6 => Kind::Menu(MenuForm::Inventory),
                    7 => Kind::FirstEnemy,
                    8 => Kind::ScriptScene,
                    _ => Kind::LevelLoad,
                };
                list.push(Helper {
                    kind,
                    idx,
                    row,
                    flags: 3,
                    // `sub_5092F0(.., 1, 8)`: у `game_menu` начальное слово `8`.
                    s: u32::from(idx == 3) * 8,
                    pending: false,
                });
            }
        }
        list
    }

    /// Новая игра: помощники строятся заново (`flags = 3`), общий байт переживает (`byte_6B1B63` — глобал процесса).
    pub fn restart(&mut self, table: &HelperTable) {
        self.list = Helpers::build(table);
        self.queue.clear();
        self.last = None;
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn helpers(&self) -> &[Helper] {
        &self.list
    }

    /// Единая точка событий.
    pub fn event(&mut self, event: &HelperEvent) {
        let global = self.global;
        let mut ready = Vec::new();
        for helper in &mut self.list {
            match (helper.kind, event) {
                (Kind::NewEvent(8), HelperEvent::NewGame)
                | (Kind::NewEvent(9), HelperEvent::NewQuest) => helper.pending = true,
                (Kind::Menu(form), HelperEvent::FormEntered(entered)) => {
                    // `sub_509530`.
                    if form.code() == entered.code() {
                        helper.s |= 1;
                        if helper.s & 4 == 0 || helper.s & 8 == 0 {
                            helper.s |= 2;
                        }
                    } else {
                        helper.s = 0;
                    }
                }
                (Kind::NewHero, HelperEvent::LevelLoaded(_)) => helper.s = 2,
                (Kind::NewHero, HelperEvent::HeroJoined) => {
                    if helper.s & 2 != 0 {
                        helper.s |= 1;
                    }
                }
                (Kind::LevelLoad, HelperEvent::LevelLoaded(name)) => {
                    helper.pending = name.eq_ignore_ascii_case(CHINA_TOWN);
                }
                (Kind::ScriptScene, HelperEvent::Talked(partner)) => {
                    if partner.eq_ignore_ascii_case(BARTOLOMIU) {
                        helper.s |= 1;
                    }
                }
                (Kind::ScriptScene, HelperEvent::SceneStarted) => helper.s |= 2,
                (Kind::FirstEnemy, HelperEvent::EnemySpotted) => {
                    if helper.s & 2 == 0 {
                        helper.s |= 1;
                    }
                }
                (Kind::FirstEnemy, HelperEvent::HostileMode(on)) => {
                    if *on {
                        helper.s |= 8;
                    } else {
                        helper.s &= !8;
                    }
                }
                _ => {}
            }
            // `sub_509FF0`: показ сразу, когда оба события пришли.
            if helper.kind == Kind::ScriptScene && helper.s == 3 && helper.flags & 2 != 0 && global
            {
                ready.push(Show {
                    idx: helper.idx,
                    row: helper.row,
                });
            }
        }
        self.queue.extend(ready);
    }

    /// ≙ `sub_50B130`: один кадр. `force` — F1. Возвращает окна, которые пора показать (по порядку).
    pub fn tick(&mut self, force: bool) -> Vec<Show> {
        let global = self.global;
        let mut shows: Vec<Show> = std::mem::take(&mut self.queue);
        for helper in &mut self.list {
            let enabled = helper.flags & 2 != 0 && global;
            let show = Show {
                idx: helper.idx,
                row: helper.row,
            };
            match helper.kind {
                Kind::NewHero => {
                    // `sub_509C70`.
                    if helper.s & 1 != 0 && enabled {
                        helper.s &= !1;
                        shows.push(show);
                    }
                }
                Kind::NewEvent(_) | Kind::LevelLoad => {
                    // `sub_5097C0` / `sub_509A60`.
                    if helper.pending && enabled {
                        helper.pending = false;
                        shows.push(show);
                    }
                }
                Kind::Menu(_) => {
                    // `sub_5094E0`.
                    if (helper.s & 2 != 0 && enabled) || (helper.s & 1 != 0 && force) {
                        helper.s = (helper.s & !6) | 4;
                        shows.push(show);
                    }
                }
                Kind::FirstEnemy => {
                    // `sub_50A1C0` (дизассемблер).
                    if enabled && helper.s & 1 != 0 && helper.s & 8 != 0 {
                        helper.s = (helper.s & !1) | 2;
                        shows.push(show);
                    }
                }
                Kind::ScriptScene => {
                    // `sub_509FE0`.
                    helper.s = 0;
                }
            }
        }
        shows
    }

    /// Начало показа (после гейта конфигом): первый показ сбрасывает флаги (`sub_509150`); отдаёт начальные галки окна.
    pub fn begin_show(&mut self, show: Show) -> WindowChecks {
        if let Some(helper) = self.find_mut(show) {
            if helper.flags & 1 != 0 {
                helper.flags = 0;
            }
        }
        let this_message = self.find(show).is_some_and(|helper| helper.flags & 2 != 0);
        self.last = Some(show);
        WindowChecks {
            this_message,
            helper: self.global,
        }
    }

    /// Конец показа: галки возвращаются в состояние (`0x50928A..0x5092A1`).
    pub fn finish_show(&mut self, show: Show, checks: WindowChecks) {
        self.global = checks.helper;
        if let Some(helper) = self.find_mut(show) {
            helper.flags = if checks.this_message { 2 } else { 0 };
        }
    }

    /// Последнее показанное окно.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn last_shown(&self) -> Option<Show> {
        self.last
    }

    fn find(&self, show: Show) -> Option<&Helper> {
        self.list
            .iter()
            .find(|helper| helper.idx == show.idx && helper.row == show.row)
    }

    fn find_mut(&mut self, show: Show) -> Option<&mut Helper> {
        self.list
            .iter_mut()
            .find(|helper| helper.idx == show.idx && helper.row == show.row)
    }

    /// Снимок для сейва (`sub_5090F0` и поля классов).
    #[must_use]
    pub fn to_save(&self) -> SaveHelper {
        SaveHelper {
            global: self.global,
            helpers: self
                .list
                .iter()
                .map(|helper| SaveHelperEntry {
                    idx: helper.idx,
                    row: helper.row,
                    flags: helper.flags,
                    s: helper.s,
                    pending: helper.pending,
                })
                .collect(),
        }
    }

    /// Восстановить из сейва: записи ложатся на помощников по `(idx, row)`; помощники, которых в сейве нет, остаются как построены.
    pub fn apply_save(&mut self, save: &SaveHelper) {
        self.global = save.global;
        self.queue.clear();
        for entry in &save.helpers {
            let show = Show {
                idx: entry.idx,
                row: entry.row,
            };
            if let Some(helper) = self.find_mut(show) {
                helper.flags = entry.flags;
                helper.s = entry.s;
                helper.pending = entry.pending;
            }
        }
    }
}

// Синглтон процесса ≙ менеджер помощников (`dword_6CBDE0`-семейство) и `byte_6B1B63`: живёт дольше сцены уровня (сцена строится на каждую карту, а помощники помнят «уже показывали» через переходы).

struct Live {
    table: HelperTable,
    helpers: Helpers,
    /// Новая игра ждёт, пока сцена даст доступ к данным ([`ensure`]).
    new_game_pending: bool,
}

thread_local! {
    static LIVE: std::cell::RefCell<Option<Live>> = const { std::cell::RefCell::new(None) };
    /// Событие «новая игра» пришло раньше, чем помощники построены.
    static NEW_GAME_FIRST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn live<R>(body: impl FnOnce(&mut Live) -> R) -> Option<R> {
    LIVE.with(|cell| cell.borrow_mut().as_mut().map(body))
}

/// Строит помощников из `helper.txt` при первом обращении (сцена зовёт на загрузке уровня). Нет файла — помощников нет, игра идёт. Игра без помощника в движке ([`engine_has_helper`]: ремастер, 2.1, «Власть Закона») не строит их вовсе, хотя `helper.txt` у неё лежит: события пропадают, окон не бывает, F1 молчит, в сейв кусок не пишется — как у `kdgame.exe`.
pub fn ensure(assets: &Assets) {
    if !engine_has_helper(assets.game()) {
        return;
    }
    let built = LIVE.with(|cell| cell.borrow().is_some());
    if !built {
        let table = match HelperTable::load(assets) {
            Ok(table) => table,
            Err(error) => {
                eprintln!("kdrport helper: {HELPER_PATH} не прочитан ({error}); помощника нет");
                HelperTable::default()
            }
        };
        let helpers = Helpers::new(&table);
        let pending = NEW_GAME_FIRST.with(|flag| flag.replace(false));
        LIVE.with(|cell| {
            *cell.borrow_mut() = Some(Live {
                table,
                helpers,
                new_game_pending: pending,
            });
        });
    }
    live(|live| {
        if live.new_game_pending {
            live.new_game_pending = false;
            let table = live.table.clone();
            live.helpers.restart(&table);
            live.helpers.event(&HelperEvent::NewGame);
        }
    });
}

/// Новая игра ≙ `sub_4D4000` (`game.helper = 1`) и пересборка помощников: игрок снова видит подсказки, если выключал их ключом. Общий байт «показывать помощника» переживает (глобал процесса). Ключ пишет и `kdgame.exe` (`sub_47A1F0`), хотя помощника у него нет; пересборка там пустая ([`ensure`]).
pub fn new_game() {
    // Реестр трогается, только когда запущена оболочка (иначе `registry()` грузил бы `system.cfg` с диска машины).
    if SHELL.with(std::cell::Cell::get) {
        crate::core::config::registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_int("game.helper", 1);
    }
    let known = live(|live| live.new_game_pending = true).is_some();
    if !known {
        NEW_GAME_FIRST.with(|flag| flag.set(true));
    }
}

/// Единая точка событий порта. Нет помощников (до [`ensure`]) — событие пропадает, как у оригинала шина без подписчиков.
pub fn event(event: &HelperEvent) {
    live(|live| live.helpers.event(event));
}

/// Кадр менеджера; `force` — F1. Окна, которые пора показать.
#[must_use]
pub fn tick(force: bool) -> Vec<Show> {
    live(|live| live.helpers.tick(force)).unwrap_or_default()
}

thread_local! {
    /// Подмена гейта для проверок этого потока ([`force_for_tests`]).
    static FORCED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// Оболочка игры запущена в этом потоке ([`shell_started`]).
    static SHELL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Зовёт `shell::app::run`: с этого момента в потоке игры подсказки живые.
pub fn shell_started() {
    SHELL.with(|cell| cell.set(true));
}

/// Гейт `game.helper` ≙ `sub_5A9F30` в начале `sub_509150`. {ВЫВ} Окна показываются, только когда в потоке запущена оболочка игры ([`shell_started`]): тесты, стенды и снимки без неё живут без подсказок, которые перехватили бы ввод; проверки самого помощника включают гейт для своего потока ([`force_for_tests`]). Процессный реестр настроек для этого не годится: его засевает любой тест конфига, и он общий на все потоки.
#[must_use]
pub fn enabled() -> bool {
    if let Some(forced) = FORCED.with(std::cell::Cell::get) {
        return forced;
    }
    SHELL.with(std::cell::Cell::get) && crate::core::config::registry_flag("game.helper")
}

/// Для проверок: включить или выключить гейт в ЭТОМ потоке независимо от реестра.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn force_for_tests(on: bool) {
    FORCED.with(|cell| cell.set(Some(on)));
}

/// Начало показа: строка таблицы и начальные галки; `None` — строки нет или помощников нет.
#[must_use]
pub fn begin_show(show: Show) -> Option<(HelperRow, WindowChecks)> {
    live(|live| {
        let row = live.table.row(show.row)?.clone();
        Some((row, live.helpers.begin_show(show)))
    })
    .flatten()
}

/// Конец показа.
pub fn finish_show(show: Show, checks: WindowChecks) {
    live(|live| live.helpers.finish_show(show, checks));
}

/// Последнее показанное окно.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn last_shown() -> Option<Show> {
    live(|live| live.helpers.last_shown()).flatten()
}

/// Кусок сейва.
#[must_use]
pub fn saved() -> Option<SaveHelper> {
    live(|live| live.helpers.to_save())
}

/// Восстановление из сейва; `None` — сейв без куска: помощники строятся заново, общий байт сохраняется.
pub fn apply_saved(saved: Option<&SaveHelper>) {
    live(|live| match saved {
        Some(saved) => live.helpers.apply_save(saved),
        None => {
            let table = live.table.clone();
            live.helpers.restart(&table);
        }
    });
}

/// Для тестов: забыть всё (помощников и ожидающую новую игру).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn reset_for_tests() {
    FORCED.with(|cell| cell.set(None));
    SHELL.with(|cell| cell.set(false));
    LIVE.with(|cell| *cell.borrow_mut() = None);
    NEW_GAME_FIRST.with(|flag| flag.set(false));
}

/// Кусок сейва порта: аналог `logic_helper`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveHelper {
    /// `byte_6B1B63`.
    pub global: bool,
    pub helpers: Vec<SaveHelperEntry>,
}

/// Состояние одного помощника в сейве.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveHelperEntry {
    pub idx: usize,
    pub row: usize,
    pub flags: u32,
    pub s: u32,
    pub pending: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> HelperTable {
        let mut text = String::from("sys_name\tmessage\timage\tdesc\r\n");
        for (i, name) in NAMES.iter().enumerate() {
            text.push_str(&format!("{name}\tm{i}\thelp_{i}\t\r\n"));
        }
        text.push_str("new_hero\tm0b\thelp_3\t\r\n");
        HelperTable::parse(text.as_bytes()).unwrap()
    }

    fn row_of(name: &str, which: usize) -> Show {
        let idx = NAMES.iter().position(|n| *n == name).unwrap();
        let table = table();
        let row = (0..table.len())
            .filter(|&r| table.row(r).unwrap().sys_name == name)
            .nth(which)
            .unwrap();
        Show { idx, row }
    }

    #[test]
    fn two_new_hero_rows_build_two_helpers() {
        let helpers = Helpers::new(&table());
        assert_eq!(helpers.helpers().len(), 11);
    }

    #[test]
    fn a_new_game_shows_once_and_the_first_checkbox_starts_unticked() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::NewGame);
        let shows = helpers.tick(false);
        assert_eq!(shows, vec![row_of("new_game", 0)]);
        let checks = helpers.begin_show(shows[0]);
        assert_eq!(
            checks,
            WindowChecks {
                this_message: false,
                helper: true
            }
        );
        helpers.finish_show(shows[0], checks);
        // Галка не поднята: событие повторится, а окно — нет.
        helpers.event(&HelperEvent::NewGame);
        assert!(helpers.tick(false).is_empty());
        // Игрок оставил галку: показывается снова.
        let again = WindowChecks {
            this_message: true,
            helper: true,
        };
        helpers.finish_show(shows[0], again);
        helpers.event(&HelperEvent::NewGame);
        assert_eq!(helpers.tick(false).len(), 1);
    }

    #[test]
    fn unticking_show_helper_silences_everything() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::NewQuest);
        let shows = helpers.tick(false);
        let checks = helpers.begin_show(shows[0]);
        helpers.finish_show(
            shows[0],
            WindowChecks {
                this_message: true,
                helper: false,
            },
        );
        let _ = checks;
        helpers.event(&HelperEvent::NewGame);
        assert!(helpers.tick(false).is_empty());
        // Новая игра байт не сбрасывает (глобал процесса).
        helpers.restart(&table());
        helpers.event(&HelperEvent::NewGame);
        assert!(helpers.tick(false).is_empty());
    }

    #[test]
    fn a_hero_joining_shows_both_new_hero_windows_only_after_the_level_is_populated() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::HeroJoined);
        assert!(
            helpers.tick(false).is_empty(),
            "до LevelLoaded герой не считается новым"
        );
        helpers.event(&HelperEvent::LevelLoaded("h_house".into()));
        helpers.event(&HelperEvent::HeroJoined);
        let shows = helpers.tick(false);
        assert_eq!(shows, vec![row_of("new_hero", 0), row_of("new_hero", 1)]);
    }

    #[test]
    fn a_menu_helper_fires_on_entry_and_f1_repeats_it_only_inside_that_form() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::FormEntered(MenuForm::Trade));
        let shows = helpers.tick(false);
        assert_eq!(shows, vec![row_of("trade_menu", 0)]);
        let checks = helpers.begin_show(shows[0]);
        helpers.finish_show(shows[0], checks);
        // Форма всё ещё открыта: F1 повторяет, без F1 — тишина.
        assert!(helpers.tick(false).is_empty());
        assert_eq!(helpers.tick(true), vec![row_of("trade_menu", 0)]);
        // Вышли в журнал: торговый помощник сброшен и F1 ему больше не отвечает.
        helpers.event(&HelperEvent::FormEntered(MenuForm::Journal));
        let shows = helpers.tick(true);
        assert_eq!(shows, vec![row_of("journal_menu", 0)]);
    }

    #[test]
    fn leaving_a_menu_form_rearms_the_helper_for_the_next_entry() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::FormEntered(MenuForm::Journal));
        let shows = helpers.tick(false);
        let checks = helpers.begin_show(shows[0]);
        // Игрок оставил галку «показывать это сообщение».
        helpers.finish_show(
            shows[0],
            WindowChecks {
                this_message: true,
                ..checks
            },
        );
        assert!(helpers.tick(true).len() == 1, "F1 внутри формы повторяет");
        // Ход компьютера (код 3): своей подсказки нет, журнальная сброшена — F1 молчит.
        helpers.event(&HelperEvent::FormEntered(MenuForm::HiddenMovement));
        assert!(helpers.tick(true).is_empty(), "вне формы F1 молчит");
        helpers.event(&HelperEvent::FormEntered(MenuForm::Journal));
        assert_eq!(helpers.tick(false), vec![row_of("journal_menu", 0)]);
    }

    /// `game_menu` — подсказка ИГРОВОЙ формы (код 1): первый вход показывает, F1 в ней повторяет, уход в журнал и возврат без галки — тишина.
    #[test]
    fn the_game_form_hint_comes_on_the_first_entry_and_f1_repeats_it() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::FormEntered(MenuForm::Game));
        let shows = helpers.tick(false);
        assert_eq!(shows, vec![row_of("game_menu", 0)]);
        let checks = helpers.begin_show(shows[0]);
        helpers.finish_show(shows[0], checks);
        assert!(helpers.tick(false).is_empty());
        assert_eq!(helpers.tick(true), vec![row_of("game_menu", 0)]);
        helpers.event(&HelperEvent::FormEntered(MenuForm::Journal));
        let journal = helpers.tick(false);
        let checks = helpers.begin_show(journal[0]);
        helpers.finish_show(journal[0], checks);
        helpers.event(&HelperEvent::FormEntered(MenuForm::Game));
        assert!(
            helpers.tick(false).is_empty(),
            "галка снята — не возвращается"
        );
    }

    #[test]
    fn bartolomiu_needs_both_events_between_two_ticks() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::Talked("bartolomiu".into()));
        assert!(helpers.tick(false).is_empty(), "тик сбросил слово");
        helpers.event(&HelperEvent::SceneStarted);
        assert!(helpers.tick(false).is_empty());
        helpers.event(&HelperEvent::Talked("bartolomiu".into()));
        helpers.event(&HelperEvent::SceneStarted);
        assert_eq!(helpers.tick(false), vec![row_of("bartolomiu_talk", 0)]);
        helpers.event(&HelperEvent::Talked("someone".into()));
        helpers.event(&HelperEvent::SceneStarted);
        assert!(helpers.tick(false).is_empty());
    }

    #[test]
    fn china_town_load_fires_only_on_that_level() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::LevelLoaded("h_house".into()));
        assert!(helpers.tick(false).is_empty());
        helpers.event(&HelperEvent::LevelLoaded("china_town".into()));
        assert_eq!(helpers.tick(false), vec![row_of("china_town_load", 0)]);
    }

    #[test]
    fn the_first_enemy_needs_war_and_a_sighting_and_fires_once() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::EnemySpotted);
        assert!(helpers.tick(false).is_empty());
        helpers.event(&HelperEvent::HostileMode(true));
        assert_eq!(helpers.tick(false), vec![row_of("first_enemy", 0)]);
        helpers.event(&HelperEvent::EnemySpotted);
        assert!(helpers.tick(false).is_empty());
    }

    #[test]
    fn the_state_roundtrips_through_the_save() {
        let mut helpers = Helpers::new(&table());
        helpers.event(&HelperEvent::NewGame);
        let shows = helpers.tick(false);
        let checks = helpers.begin_show(shows[0]);
        helpers.finish_show(
            shows[0],
            WindowChecks {
                this_message: false,
                helper: false,
            },
        );
        let _ = checks;
        let saved = helpers.to_save();
        let json = serde_json::to_string(&saved).unwrap();
        let loaded: SaveHelper = serde_json::from_str(&json).unwrap();
        let mut fresh = Helpers::new(&table());
        fresh.apply_save(&loaded);
        assert!(!fresh.global);
        assert_eq!(fresh.to_save(), saved);
    }
}
