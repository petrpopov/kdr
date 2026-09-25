//! ⭐ **W1** (спека `docs/superpowers/specs/2026-09-24-script-coverage-spec.md`): cue-плеер
//! UI-звуков ≙ `SndPlayerImp` `sub_558100` → `sub_558BF0(N)` → таблица cue→файл `dword_705DC8`.
//!
//! # Цепочка оригинала
//!
//! ```text
//! слот-действие (взять/положить)   ≙ SEController::slot2 sub_5B26D0 / slot3 sub_5B26F0
//!   → декоратор пары звуков        ≙ UsualSoundDecorator::Take sub_5B10B0
//!     → cue по номеру пары         ≙ фабрика sub_5B0980 (пары в StrategyDef.sounds)
//!       → плеер cue → wav           ≙ sub_558100 → sub_558BF0 → dword_705DC8
//! ```
//! Торговля (`sub_5888C0`/`sub_588B00`), levelup (`sub_514190`, `[0x5141EA]`) и журнал
//! (`GameFormImp::Do` `sub_569F30`) входят в `sub_558BF0` напрямую со своих кодов.
//!
//! # Нумерация cue — строки ДАННЫХ, заголовки секций не считаются
//!
//! `Scripts/Logic/logic_sounds.txt` (3 колонки `event`/`sound`/`description`, CP1251, 31 строка
//! с секциями) делится строками-заголовками `Drag & Drop` / `TradeMenu` / `In Game Sounds`, у
//! которых колонка `sound` ПУСТА. Доказано независимо трижды:
//!
//! * пары фабрики `sub_5B0980` (`docs/archive/audit/m8/recon-slots-engine.md` §2.6): head
//!   `(0,1)`, body `(2,3)`, hands `(4,5)`, knees `(6,7)`, ground `(10,11)`, market `(12,13)`,
//!   implants `(14,15)`, backpack `(16,17)` — это в точности индексы пар
//!   `drag_from_X`/`drop_to_X` БЕЗ трёх секционных строк;
//! * четыре прямых cue: 22 = `sell_to_trader`, 25 = `levelup`, 26 = `logic_denied`,
//!   27 = `journal_was_updated`;
//! * статическая таблица имён `sub_67C780` — все 28 имён с индексами 0..27 в том же порядке
//!   (см. ниже).
//!
//! Статическая таблица имён — `sub_67C780` (`[ПСК, идентифик]`, снято 2026-09-25): регистрирует
//! ВСЕ 28 имён с индексами 0..27 РОВНО в порядке строк данных файла (`drag_from_head`=0 …
//! `journal_was_updated`=27; записи по 20 байт от `0x705DB8` до `0x705FE8`). Читатель —
//! `sub_557790` (зывается лениво из `sub_558BF0` по флагу `dword_70FEE8`): открывает таблицу с
//! колонками `{"event", "sound"}`, каждую строку ищет В СТАТИЧЕСКОЙ ТАБЛИЦЕ ПО ИМЕНИ
//! (`char_traits::compare`) — то есть и оригинал адресуется ПО ИМЕНИ, а не по номеру строки, и
//! wav-путь берёт ИЗ ФАЙЛА (колонка `sound`). Порт читает тот же файл тем же правилом.
//!
//! # Адресация по имени, не по номеру
//!
//! Порт резолвит `sys_name → wav-путь` через [`super::sound::variant_path`] — строитель самого
//! `SndPlayerImp` (`sub_558650`): `"sounds/" + lowercase + ".wav"`. Колонка `sound` файла уже
//! даёт путь без префикса (`interface/pickup` → `sounds/interface/pickup.wav`); опечатка
//! «buy_sucseed» — в файле И в самом wav, чинить её нельзя.
//!
//! # Декоратор
//!
//! [`take_cue`]/[`drop_cue`] — пара `UsualSoundDecorator` (`0x6979A4`): слот 5 `sub_5B10B0`
//! играет пару `+8` (взять), слот 7 `sub_5B1840` — `+12` (положить); тела симметричны: СНАЧАЛА
//! внутреннее действие, `== 0` → звук ПЕРЕПРЫГНУТЬ (`[ДИЗ 0x5B10C5..0x5B10CB]` для Take, Put
//! снят тем же проходом). Плюс отказная ветка `sub_5B27D0`: отвергнутый сброс играет cue 18
//! (`unsuitable_parameter`), а коды 7/8 (пушка↔скафандр) — cue 19
//! (`incompatible_suit_and_weapon`): `v6 = 18; if (a2 == 8 || a2 == 7) v6 = 19; sub_558BF0(v6)`
//! ДО показа сообщения.
//!
//! ⚠️ **Земля играет НЕ этой таблицей.** `GroundSoundDecorator` (`0x6979C8`, слоты 5/7 =
//! `sub_5B0F80`/`sub_5B12C0`) после успешного внутреннего действия зовёт не `sub_558BF0`, а
//! слот `+16` ЧУЖОГО объекта из своего поля `+8` (аргумент 0 = взять / 1 = положить) — свой
//! механизм, не cue. Пара `(10, 11)` при этом зарегистрирована фабрикой
//! (`recon-slots-engine.md` §2.6), имена есть в статической таблице — их потребители,
//! кандидаты `sub_56E200`/`sub_56E240` (единственные непрочитанные xref'ы `sub_558BF0`), НЕ
//! разобраны. Порт играет пару земли в сценовых обработчиках земли — [ВЫВ] по §2.6 и шипнутым
//! `pickup.wav`/`ground.wav`.
//!
//! ⚠️ **Группа плеера не снята.** `sub_558BF0` → `sub_558150` (тело не декомпилируется),
//! вызов идёт слотом `+20` `SndPlayerImp`. Порт играет в [`super::sound::GROUP_LOGIC_2D`]
//! (`logic.seng: no3D`, кэш `sub_558740`) — [ВЫВ]: интерфейсный звук непозиционен, а вторая
//! кэшированная группа `onetime` — 3D-эффектовая (`distance 20/100`).

use super::slot_drag::{DropOutcome, TakeOutcome};
use super::slot_view::SlotLayout;
use super::slots::StrategyDef;
use super::sound::variant_path;
use super::table::Table;

/// «Продажа состоялась» — прямой cue `sub_588B00` → `sub_558BF0(22)`.
pub const CUE_SELL_TO_TRADER: &str = "sell_to_trader";
/// «Покупка отказана» (нет ранга / нет денег) — прямой cue `sub_5888C0` → `sub_558BF0(26)`.
pub const CUE_LOGIC_DENIED: &str = "logic_denied";
/// «Новый уровень» — прямой cue `sub_514190` → `sub_558BF0(25)`, `[0x5141EA]`.
pub const CUE_LEVELUP: &str = "levelup";
/// «В журнал добавлена запись» — прямой cue `GameFormImp::Do` `sub_569F30` → `sub_558BF0(27)`.
pub const CUE_JOURNAL_WAS_UPDATED: &str = "journal_was_updated";
/// «Предмет не подходит» — отказная ветка `sub_5B27D0` → `sub_558BF0(18)` для всех кодов,
/// кроме 7/8.
pub const CUE_UNSUITABLE_PARAMETER: &str = "unsuitable_parameter";
/// «Пушка↔скафандр несовместимы» — отказная ветка `sub_5B27D0` → `sub_558BF0(19)` для кодов
/// 7 (`CannonSpacesuit`) и 8 (`SpacesuitCannon`).
pub const CUE_INCOMPATIBLE_SUIT_AND_WEAPON: &str = "incompatible_suit_and_weapon";

/// Одна строка ДАННЫХ `logic_sounds.txt` (заголовки секций в неё не попадают).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueEntry {
    /// Колонка `event` — имя cue, по нему порт адресуется.
    pub sys_name: String,
    /// Колонка `sound`, пропущенная через `sub_558650`: `sounds/interface/pickup.wav`.
    pub variant: String,
}

/// Таблица cue плеера ≙ `dword_705DC8` (чей источник — `Scripts/Logic/logic_sounds.txt`).
#[derive(Debug, Clone, Default)]
pub struct LogicSounds {
    /// Строки данных в файлном порядке: индекс = номер cue (0-based, секции пропущены).
    entries: Vec<CueEntry>,
}

impl LogicSounds {
    /// Прочитать `Scripts/Logic/logic_sounds.txt` через оверлеи ассетов.
    ///
    /// # Errors
    /// [`super::tables::LogicError`] — файл не читается или не парсится. Уровень без таблицы
    /// молчит во всех пяти точках W1 — сцена деградирует диагностикой, как у остальных таблиц.
    pub fn load(assets: &crate::shell::Assets) -> Result<LogicSounds, super::tables::LogicError> {
        Ok(Self::parse(&super::tables::load_logic_table(
            assets,
            "logic_sounds",
        )?))
    }

    /// Разобрать уже прочитанную таблицу: строка ДАННЫХ — та, у которой непуста колонка
    /// `sound`; заголовки секций (`Drag & Drop` и соседи) эту колонку несут пустой.
    ///
    /// Правило «непустая `sound` = строка данных» — [ВЫВ] по самому файлу; нумерация, которую
    /// оно даёт, доказана парами фабрики и прямыми cue (см. доку модуля). Корпус-тест
    /// `tests/logic_tables.rs::logic_sounds_cue_numbering_skips_section_rows…` прикалывает
    /// все 28 имён.
    #[must_use]
    pub fn parse(table: &Table) -> LogicSounds {
        let mut entries = Vec::new();
        for row in table.rows() {
            let Some(sound) = row.get("sound") else {
                continue;
            };
            if sound.trim().is_empty() {
                continue;
            }
            let Some(sys_name) = row.get("event").map(str::trim) else {
                continue;
            };
            if sys_name.is_empty() {
                continue;
            }
            entries.push(CueEntry {
                sys_name: sys_name.to_owned(),
                variant: variant_path(sound.trim()),
            });
        }
        LogicSounds { entries }
    }

    /// Cue по номеру ≙ `sub_558BF0(N)`: N — индекс строки данных 0-based. Отрицательный или
    /// за пределами — `None` (молчание, не паника: у таблицы оригинала есть записи, на которые
    /// фабрика не ссылается вовсе).
    #[must_use]
    pub fn cue(&self, index: i32) -> Option<&CueEntry> {
        if index < 0 {
            return None;
        }
        self.entries.get(index as usize)
    }

    /// Вариант по имени cue — адресация порта (не по номеру): `sell_to_trader` →
    /// `sounds/interface/sell.wav`. `None` — имени в файле нет, точка молчит.
    #[must_use]
    pub fn variant(&self, sys_name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|entry| entry.sys_name == sys_name)
            .map(|entry| entry.variant.as_str())
    }

    /// Строк данных (28 у шипнутого файла). Тестовый шов.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Звук «взять» стратегии фабрики: `StrategyDef::sounds.0` → cue → вариант.
    /// Земля даёт `drag_from_ground` (`interface/pickup`).
    #[must_use]
    pub fn take_variant(&self, def: &StrategyDef) -> Option<&str> {
        self.cue(def.sounds.0).map(|entry| entry.variant.as_str())
    }

    /// Звук «положить» стратегии фабрики: `StrategyDef::sounds.1` → cue → вариант (прилавок —
    /// `drop_to_market` → `interface/market`).
    #[must_use]
    pub fn put_variant(&self, def: &StrategyDef) -> Option<&str> {
        def.sounds
            .1
            .and_then(|index| self.cue(index))
            .map(|entry| entry.variant.as_str())
    }

    /// `take_variant(strategy_for_id(id))` — для сценовых хранилищ без своей раскладки
    /// (земля `id=6`, прилавок `id=7`): их `Take` живёт в самой сцене, а не в
    /// [`super::slot_drag::take`].
    #[must_use]
    pub fn take_variant_for_id(&self, id: u8) -> Option<&str> {
        super::slots::strategy_for_id(id).and_then(|def| self.take_variant(&def))
    }

    /// `put_variant(strategy_for_id(id))` — то же для укладки в сценовое хранилище
    /// (прилавок: `drop_to_market`).
    #[must_use]
    pub fn put_variant_for_id(&self, id: u8) -> Option<&str> {
        super::slots::strategy_for_id(id).and_then(|def| self.put_variant(&def))
    }
}

/// ⭐ Декоратор взятия ≙ `UsualSoundDecorator::Take` `sub_5B10B0` (`0x6979A4` слот 5):
/// сначала внутренний `Take` (порт — [`super::slot_drag::take`]), нулевой ответ — звук
/// ПЕРЕПРЫГНУТЬ (`[ДИЗ 0x5B10C5..0x5B10CB]: call slot5; test bl,bl; je`); успех — звук пары
/// `+8` СТРАТЕГИИ ИСТОЧНИКА. Деньги (`TakeOutcome::Money`) — тоже успех: у оригинала ветка
/// кошелька сидит ВНУТРИ `Take` (`sub_52C360`) и возвращает единицу.
///
/// `def` — стратегия группы, из которой взяли (в сцене это `layout.groups[hit.group].strategy`).
#[must_use]
pub fn take_cue<'s>(
    sounds: &'s LogicSounds,
    def: &StrategyDef,
    outcome: &TakeOutcome,
) -> Option<&'s str> {
    match outcome {
        TakeOutcome::Took(_) | TakeOutcome::Money(_) => sounds.take_variant(def),
        TakeOutcome::Nothing => None,
    }
}

/// ⭐ Декоратор укладки ≙ `UsualSoundDecorator` слот 7 = `sub_5B1840` (`0x6979A4`):
/// симметрично [`take_cue`] — сначала внутренний `Drop` (порт —
/// [`super::slot_drag::drop_into`]), `== 0` → звук ПЕРЕПРЫГНУТЬ; успех — звук пары `+12`
/// СТРАТЕГИИ ПРИЁМНИКА.
///
/// ОТКАЗ — не молчание: `sub_5B27D0` (показ сообщения отказа) играет cue ДО текста — 18
/// `unsuitable_parameter` (`interface/not`), а для кодов 7/8 (пушка↔скафандр) — 19
/// `incompatible_suit_and_weapon` (`interface/buy_failed`). Загрузочный отказ
/// (`WeaponLoadRefused`) остаётся немым: `sub_5B1300` отбрасывает нулевой ответ
/// `sub_5B1890`, никакого сообщения и звука нет.
///
/// `WeaponLoad` (патроны в журнал ствола из слота рук) — успех внутреннего `Drop` рук
/// (`sub_5B1300` до общего сброса доходит только при несложившейся паре) → звук «положить»
/// группы рук. Группа рук в раскладке экрана одна (`S_HANDS`, [`super::slots::INVENTORY_SLOT_BINDINGS`]).
///
/// `NoStorage` — земля/прилавок: их укладку делает сцена (`WorldDrops`/прилавок), и звук
/// играет та ветка сцены своими [`LogicSounds::put_variant_for_id`] — здесь `None`.
#[must_use]
pub fn drop_cue<'s>(
    sounds: &'s LogicSounds,
    layout: &SlotLayout,
    outcome: &DropOutcome,
) -> Option<&'s str> {
    if let DropOutcome::Refused(refusal) = outcome {
        // sub_5B27D0: v6 = 18; if (a2 == 8 || a2 == 7) v6 = 19.
        return if matches!(
            refusal,
            super::slots::Refusal::CannonSpacesuit | super::slots::Refusal::SpacesuitCannon
        ) {
            sounds.variant(CUE_INCOMPATIBLE_SUIT_AND_WEAPON)
        } else {
            sounds.variant(CUE_UNSUITABLE_PARAMETER)
        };
    }
    let def = match outcome {
        DropOutcome::Placed { group, .. }
        | DropOutcome::Merged { group, .. }
        | DropOutcome::Swapped { group, .. } => layout.groups.get(*group).map(|view| view.strategy),
        DropOutcome::WeaponLoad { .. } => layout
            .groups
            .iter()
            .find(|view| view.strategy.kind == super::slots::StrategyKind::Hands)
            .map(|view| view.strategy),
        DropOutcome::WeaponLoadRefused { .. }
        | DropOutcome::Refused(_)
        | DropOutcome::Missed
        | DropOutcome::NoStorage { .. } => None,
    }?;
    sounds.put_variant(&def)
}

/// ⭐ Сыграть cue по имени через мост — единая точка «таблица + мост + группа `logic_2d`».
/// Нужна как свободная функция: половина сценовых мест вызова держит `self`, разобранный
/// деструктурой на поля (`let Self { entities, sound, .. } = self`), и метод сцены там
/// недоступен — а поля `sound`/`logic_sounds` доступны.
pub fn play(bridge: &mut super::sound::SoundBridge, table: &LogicSounds, cue: &str) -> bool {
    table
        .variant(cue)
        .is_some_and(|variant| bridge.play_ui_oneshot(super::sound::GROUP_LOGIC_2D, variant))
}

#[cfg(test)]
mod tests {
    use super::super::slots::strategy_for_id;
    use super::*;

    /// Шипнутая форма файла (секции + 28 строк данных), VALUES из самого файла — чтобы
    /// фикстура и корпус-гейт ловили один и тот же сдвиг.
    const FIXTURE: &[u8] = b"event\tsound\tdescription\r\n\
Drag & Drop\t\t\r\n\
drag_from_head\tinterface/pickup\t-\r\n\
drop_to_head\tinterface/head\t-\r\n\
drag_from_body\tinterface/pickup\t-\r\n\
drop_to_body\tinterface/body\t-\r\n\
drag_from_hands\tinterface/pickup\t-\r\n\
drop_to_hands\tinterface/hand\t-\r\n\
drag_from_knees\tinterface/pickup\t-\r\n\
drop_to_knees\tinterface/hand\t-\r\n\
drag_from_box\tinterface/pickup\t-\r\n\
drop_to_box\tinterface/pickup\t-\r\n\
drag_from_ground\tinterface/pickup\t-\r\n\
drop_to_ground\tinterface/ground\t-\r\n\
drag_from_market\tinterface/pickup\t-\r\n\
drop_to_market\tinterface/market\t-\r\n\
drag_from_implants\tinterface/pickup\t-\r\n\
drop_to_implants\tinterface/pickup\t-\r\n\
drag_from_backpack\tinterface/pickup\t-\r\n\
drop_to_backpack\tinterface/backpack\t-\r\n\
unsuitable_parameter\tinterface/not\t-\r\n\
incompatible_suit_and_weapon\tinterface/buy_failed\t-\r\n\
TradeMenu\t\t\r\n\
buy_from_trader_succeed\tinterface/buy_sucseed\t-\r\n\
buy_from_trader_failed\tinterface/not\t-\r\n\
sell_to_trader\tinterface/sell\t-\r\n\
In Game Sounds\t\t\r\n\
no_any_quest\tinterface/no_quest\t-\r\n\
new_quest\tinterface/j_update\t-\r\n\
levelup\tinterface/levelup\t-\r\n\
logic_denied\tinterface/j_update\t-\r\n\
journal_was_updated\tinterface/j_update\t-\r\n";

    fn fixture() -> LogicSounds {
        let table = Table::parse("logic_sounds.txt", FIXTURE).expect("fixture parses");
        LogicSounds::parse(&table)
    }

    #[test]
    fn sections_are_skipped_and_cues_are_zero_based_data_rows() {
        let sounds = fixture();
        assert_eq!(sounds.len(), 28, "31 строка минус 3 секции");
        // Четыре доказанных прямых cue — якоря нумерации.
        assert_eq!(sounds.cue(22).unwrap().sys_name, "sell_to_trader");
        assert_eq!(sounds.cue(25).unwrap().sys_name, "levelup");
        assert_eq!(sounds.cue(26).unwrap().sys_name, "logic_denied");
        assert_eq!(sounds.cue(27).unwrap().sys_name, "journal_was_updated");
        // Пары фабрики: head (0,1), backpack (16,17).
        assert_eq!(sounds.cue(0).unwrap().sys_name, "drag_from_head");
        assert_eq!(sounds.cue(1).unwrap().sys_name, "drop_to_head");
        assert_eq!(sounds.cue(16).unwrap().sys_name, "drag_from_backpack");
        assert_eq!(sounds.cue(17).unwrap().sys_name, "drop_to_backpack");
        // Выход за таблицу и мусор — молчание, не паника.
        assert!(sounds.cue(28).is_none());
        assert!(sounds.cue(-1).is_none());
    }

    #[test]
    fn variants_go_through_the_snd_player_builder() {
        let sounds = fixture();
        // sub_558650: "sounds/" + lowercase + ".wav" (колонка уже нижним регистром).
        assert_eq!(
            sounds.variant("drop_to_hands"),
            Some("sounds/interface/hand.wav"),
            "руки — hand.wav, НЕ hands.wav: так в файле"
        );
        assert_eq!(
            sounds.variant("drop_to_knees"),
            Some("sounds/interface/hand.wav"),
            "колени при укладке звучат тем же hand.wav — так в файле"
        );
        assert_eq!(
            sounds.variant("buy_from_trader_succeed"),
            Some("sounds/interface/buy_sucseed.wav"),
            "опечатка «sucseed» — свойство данных"
        );
        // Прямые эмитенты W1 адресуются по имени.
        for (cue, want) in [
            (CUE_SELL_TO_TRADER, "sounds/interface/sell.wav"),
            (CUE_LOGIC_DENIED, "sounds/interface/j_update.wav"),
            (CUE_LEVELUP, "sounds/interface/levelup.wav"),
            (CUE_JOURNAL_WAS_UPDATED, "sounds/interface/j_update.wav"),
        ] {
            assert_eq!(sounds.variant(cue), Some(want), "{cue}");
        }
        // Имени в файле нет — молчание.
        assert_eq!(sounds.variant("no_such_cue"), None);
    }

    #[test]
    fn every_factory_strategy_pair_resolves_to_its_drag_drop_files() {
        let sounds = fixture();
        // Пары фабрики sub_5B0980 (recon-slots-engine.md §2.6) против файла.
        for (id, take, put) in [
            (
                1u8,
                "sounds/interface/pickup.wav",
                Some("sounds/interface/head.wav"),
            ),
            (
                2,
                "sounds/interface/pickup.wav",
                Some("sounds/interface/body.wav"),
            ),
            (
                3,
                "sounds/interface/pickup.wav",
                Some("sounds/interface/hand.wav"),
            ),
            (
                4,
                "sounds/interface/pickup.wav",
                Some("sounds/interface/hand.wav"),
            ),
            (
                5,
                "sounds/interface/pickup.wav",
                Some("sounds/interface/hand.wav"),
            ),
            (
                7,
                "sounds/interface/pickup.wav",
                Some("sounds/interface/market.wav"),
            ),
            (
                8,
                "sounds/interface/pickup.wav",
                Some("sounds/interface/pickup.wav"),
            ),
            (
                9,
                "sounds/interface/pickup.wav",
                Some("sounds/interface/backpack.wav"),
            ),
        ] {
            let def = strategy_for_id(id).expect("factory id");
            assert_eq!(sounds.take_variant(&def), Some(take), "id {id} take");
            assert_eq!(sounds.put_variant(&def), put, "id {id} put");
        }
        // Земля: пара фабрики (10,11) по §2.6 — drag_from_ground/drop_to_ground. Декоратор
        // GroundSound играет не cue-таблицей (механизм с чужим объектом, см. доку модуля),
        // пару потребляет сценовый обработчик земли.
        let ground = strategy_for_id(6).expect("ground");
        assert_eq!(
            sounds.take_variant(&ground),
            Some("sounds/interface/pickup.wav")
        );
        assert_eq!(
            sounds.put_variant(&ground),
            Some("sounds/interface/ground.wav")
        );
        // Сценовые хранилища: прилавок id=7 — drop_to_market.
        assert_eq!(
            sounds.put_variant_for_id(7),
            Some("sounds/interface/market.wav")
        );
        assert_eq!(
            sounds.take_variant_for_id(6),
            Some("sounds/interface/pickup.wav"),
            "drag_from_ground — тоже pickup"
        );
        assert_eq!(
            sounds.put_variant_for_id(6),
            Some("sounds/interface/ground.wav"),
            "drop_to_ground — ground.wav"
        );
    }

    #[test]
    fn the_take_decorator_plays_only_on_success() {
        let sounds = fixture();
        let head = strategy_for_id(1).expect("head");
        let held = super::super::slot_drag::Held {
            item: super::super::carried::Carried::Money(Some(5)),
            from_group: 0,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (0, 0),
        };
        // Успех «взял» — звук ПАРЫ источника.
        assert_eq!(
            take_cue(&sounds, &head, &TakeOutcome::Took(held.clone())),
            Some("sounds/interface/pickup.wav")
        );
        // Деньги — тоже успех (кошелёк сидит внутри Take).
        assert_eq!(
            take_cue(&sounds, &head, &TakeOutcome::Money(5)),
            Some("sounds/interface/pickup.wav")
        );
        // Отказ (в т.ч. немой имплант) — slot5 == 0, звук перепрыгивается.
        assert_eq!(take_cue(&sounds, &head, &TakeOutcome::Nothing), None);
    }

    #[test]
    fn the_drop_decorator_plays_only_on_success_of_the_target_group() {
        use super::super::carried::Carried;
        use super::super::death::Inventory;
        use super::super::slot_drag::Held;
        use super::super::slot_view::SlotLayout;
        use super::super::slots::{Merge, Placed, SlotTable};

        let sounds = fixture();
        let table = SlotTable::parse(
            "InventorySlots.txt",
            b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\t\
one_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\t\
region0\tregion2\tregion3\r\n\
S_HEAD\t0\t0\t2\t2\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n\
S_HANDS\t100\t0\t2\t2\t0\t1\t0\t\t100\t0\t\t0\t\t\t\r\n",
        )
        .expect("fixture table");
        let layout = SlotLayout::build(
            &table,
            &[("S_HEAD", 1u8, None), ("S_HANDS", 3u8, None)],
            &Inventory::new(),
            &[],
            &super::super::items::ItemTables::default(),
        );
        let held = Held {
            item: Carried::Money(Some(1)),
            from_group: 0,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (0, 0),
        };
        let placed = DropOutcome::Placed {
            slot: 0,
            group: 0,
            cell: Placed { x: 0, y: 0 },
            mp_spent: 0,
        };
        // Группа 0 фикстуры — S_HEAD → стратегия id 1 → drop_to_head.
        let head = layout
            .groups
            .first()
            .map(|view| view.strategy)
            .expect("head group");
        assert_eq!(
            drop_cue(&sounds, &layout, &placed),
            Some("sounds/interface/head.wav"),
            "S_HEAD в первой строке InventorySlots: {head:?}"
        );
        // Загрузка оружия — успех Drop СТРАТЕГИИ РУК (S_HANDS, id 3 → drop_to_hands = hand.wav).
        let load = DropOutcome::WeaponLoad {
            mp_spent: 0,
            cursor: None,
        };
        assert_eq!(
            drop_cue(&sounds, &layout, &load),
            Some("sounds/interface/hand.wav")
        );
        // Отказ сброса — НЕ молчание: sub_5B27D0 играет cue ДО сообщения.
        assert_eq!(
            drop_cue(
                &sounds,
                &layout,
                &DropOutcome::Refused(super::super::slots::Refusal::PackIsFull)
            ),
            Some("sounds/interface/not.wav"),
            "обычный отказ — unsuitable_parameter"
        );
        assert_eq!(
            drop_cue(
                &sounds,
                &layout,
                &DropOutcome::Refused(super::super::slots::Refusal::CannonSpacesuit)
            ),
            Some("sounds/interface/buy_failed.wav"),
            "коды 7/8 — incompatible_suit_and_weapon"
        );
        assert_eq!(drop_cue(&sounds, &layout, &DropOutcome::Missed), None);
        assert_eq!(
            drop_cue(&sounds, &layout, &DropOutcome::NoStorage { group: 0 }),
            None
        );
        assert_eq!(
            drop_cue(
                &sounds,
                &layout,
                &DropOutcome::WeaponLoadRefused {
                    mp_spent: 0,
                    reason: super::super::slot_drag::LoadRefusal::UntrackedMagazine,
                }
            ),
            None
        );
        // Слипание — успех внутреннего Drop приёмника.
        let merged = DropOutcome::Merged {
            into_slot: 0,
            group: 0,
            cell: Placed { x: 0, y: 0 },
            merge: Merge {
                source: 5,
                dest: 10,
                consumed: false,
                changed: true,
            },
            mp_spent: 0,
        };
        assert_eq!(
            drop_cue(&sounds, &layout, &merged),
            Some("sounds/interface/head.wav")
        );
        // Своп — тоже успех.
        let swapped = DropOutcome::Swapped {
            evicted: held,
            slot: 0,
            group: 0,
            cell: Placed { x: 0, y: 0 },
            mp_spent: 0,
        };
        assert_eq!(
            drop_cue(&sounds, &layout, &swapped),
            Some("sounds/interface/head.wav")
        );
    }

    #[test]
    fn an_empty_or_unreadable_table_means_silence_everywhere() {
        // Пустой файл (только заголовок) — все точки молчат, ничто не паникует.
        let table = Table::parse("logic_sounds.txt", b"event\tsound\tdescription\r\n").unwrap();
        let sounds = LogicSounds::parse(&table);
        assert!(sounds.is_empty());
        assert_eq!(sounds.cue(0), None);
        assert_eq!(sounds.variant(CUE_LEVELUP), None);
        let head = strategy_for_id(1).expect("head");
        assert_eq!(sounds.take_variant(&head), None);
        assert_eq!(sounds.put_variant(&head), None);
    }
}
