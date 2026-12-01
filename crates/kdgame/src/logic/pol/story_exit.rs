//! YOLO «финал миссии по разговору»: отсрочить проверенный сюжетный финал до разговора игрока.
//!
//! # Что делает опция
//!
//! {ВЫВ} Новое поведение порта: у оригинала такого переключателя нет.
//!
//! Обычно одноразовый триггер финала (`strigger`) срабатывает сам, как только его условие стало
//! истинным: у ВЗ («Полицейские истории») так начинаются `mayor_defence_1` после зачистки
//! западного «Гигамаркета» и `silvio_arrest` после зачистки «Тотализатора». С опцией
//! `port.yolo.manual_story_exit` триггер **не** помечается сработавшим и не ставит акт в очередь;
//! вместо этого порт запоминает ожидание. Ожидание снимает только настоящий разговор игрока с
//! названным собеседником — подход, который прошёл штатную проверку соседства
//! ([`GameScene::finish_use_approach`](crate::level::scene::GameScene)). Тогда запускается ТА ЖЕ
//! очередь актов: содержимое финала, награды и переход не меняются.
//!
//! # Почему только проверенный список
//!
//! Угадывать по `say`/`sscene`/`level`, какой финал можно откладывать, запрещено: эти команды есть и
//! в сценах, которые откладывать нельзя. Поэтому список — точные записи: игра, эффективный файл,
//! его подпись, имя триггера, именованный акт и собеседник. У КДР и КДР 1.8 список пуст; активный
//! мод или другой файл ВЗ подпись не проходит, и действует оригинальное поведение.
//!
//! # Как устроено ожидание
//!
//! Ожидание производно от `!fired` и истинного исходного условия — отдельного поля в сейве нет.
//! [`Registry::trigger_notify`](super::registry::Registry) записывает его ДО `fired = true`; после
//! загрузки сейва его восстанавливает покадровая сверка сцены
//! (`GameScene::reconcile_story_exits`), а не сериализуемое состояние. Условие стало ложным —
//! ожидание снимается. Собеседник исчез, недоступен или подойти нельзя — возвращается исходный
//! запуск (один раз). Уже начался выход или проигрыш — параллельный финал не ставится.
//!
//! # Граница безопасности
//!
//! Запись применяется, только если условие триггера построено из устойчивых листьев: `context`,
//! `alive`, `hero`, счётчики, предикаты квестов/задач и их `&`/`|`. Любой сигнальный лист
//! (`on_talk`, `on_use`, `on_dead`, `on_start_turn`, …) — отказ: импульсные события и подписки на
//! разговор не перехватываются. `trigger` (не `strigger`) тоже не откладывается.

use super::ast::ActExpr;
use super::cond::{CondId, CondKind};
use super::registry::{Registry, TriggerId};
use crate::core::game_dir::GameKind;
use crate::data::Assets;
use crate::logic::pol::ast::ActRef;

/// Ключ опции: YOLO «начать финал миссии разговором». Подчиняется общему `port.yolo.enabled`
/// ([`crate::core::yolo::flag`]).
pub const KEY: &str = crate::core::config::YOLO_MANUAL_STORY_EXIT_KEY;

/// Файл кампании ВЗ с финалом мэра.
pub const MAYOR_FILE: &str = "Scripts/acts/mayor.act";
/// Файл кампании ВЗ с финалом Сильвио.
pub const SYNDICATE_FILE: &str = "Scripts/acts/syndicate.act";

/// Подпись содержимого эффективного файла: длина и CRC-32. Подпись проверяется по тому, что
/// отдаёт VFS, поэтому подменённый модом или слоем обновления файл её не проходит.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileSignature {
    pub len: usize,
    pub crc32: u32,
}

impl FileSignature {
    /// Совпадает ли подпись с этими байтами.
    #[must_use]
    pub fn matches(self, bytes: &[u8]) -> bool {
        self.len == bytes.len() && self.crc32 == crc32fast::hash(bytes)
    }
}

/// Одна проверенная запись финала. Поля — ровно то, что подтверждено данными: игра, файл и его
/// подпись, одноразовый триггер, именованный акт и собеседник.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryExit {
    pub game: GameKind,
    pub file: &'static str,
    pub signature: FileSignature,
    pub trigger: &'static str,
    pub act: &'static str,
    pub speaker: &'static str,
}

// {ДАН} Подписи сняты с эффективных файлов стока ВЗ 1.64 (каталог `PoLmis` выше `Data`).
const MAYOR_SIGNATURE: FileSignature = FileSignature {
    len: 5101,
    // zlib.crc32 эффективного `Scripts/acts/mayor.act` стока ВЗ 1.64: каталог `PoLmis` монтируется
    // выше `Data` и побеждает (`docs/data-priority.md`).
    crc32: 0x6F44_0736,
};

const SYNDICATE_SIGNATURE: FileSignature = FileSignature {
    len: 5247,
    // zlib.crc32 эффективного `Scripts/acts/syndicate.act` стока ВЗ 1.64 (побеждает `PoLmis`).
    crc32: 0x9D4E_B3DE,
};

const VZ_RECORDS: &[StoryExit] = &[
    StoryExit {
        game: GameKind::PowerOfLaw,
        file: MAYOR_FILE,
        signature: MAYOR_SIGNATURE,
        trigger: "gigamarket_end",
        act: "mayor_defence_1",
        speaker: "mayor",
    },
    StoryExit {
        game: GameKind::PowerOfLaw,
        file: SYNDICATE_FILE,
        signature: SYNDICATE_SIGNATURE,
        trigger: "silvio_surrender_trigger",
        act: "silvio_arrest",
        speaker: "silvio",
    },
];

/// Записи игры; у КДР и КДР 1.8 — пусто (решение плана: начинать с пустого списка).
#[must_use]
pub fn records_for(game: GameKind) -> &'static [StoryExit] {
    match game {
        GameKind::PowerOfLaw => VZ_RECORDS,
        GameKind::KdrRemaster | GameKind::PreRemaster18 | GameKind::Unknown => &[],
    }
}

/// Все записи (для проверок и отчёта).
#[must_use]
pub fn records() -> &'static [StoryExit] {
    VZ_RECORDS
}

/// Проверить подписи эффективных файлов через VFS. Возвращает записи игры и имена файлов, чьи
/// подписи совпали. Ничего не пишет и не кэширует — кэш живёт в [`Registry`].
#[must_use]
pub fn verify_effective_files(assets: &Assets) -> (&'static [StoryExit], Vec<&'static str>) {
    // Активный мод — отдельная непроверенная конфигурация: пока его запись не добавлена, функция
    // сценарии не меняет. Подпись файла ниже — вторая, независимая преграда.
    if !crate::core::config::SystemConfig::load()
        .text("game.mod")
        .trim()
        .is_empty()
    {
        return (records_for(assets.game()), Vec::new());
    }
    verify_with(assets.game(), |file| assets.read_bytes(file))
}

/// Общая половина [`verify_effective_files`] без `Assets`: тест подаёт испорченные байты или игру
/// КДР и видит, что запись не активна.
fn verify_with(
    game: GameKind,
    mut read: impl FnMut(&str) -> Option<Vec<u8>>,
) -> (&'static [StoryExit], Vec<&'static str>) {
    let records = records_for(game);
    let mut verified = Vec::new();
    for record in records {
        if verified.contains(&record.file) {
            continue;
        }
        let Some(bytes) = read(record.file) else {
            continue;
        };
        if record.signature.matches(&bytes) {
            verified.push(record.file);
        }
    }
    (records, verified)
}

/// Ожидание в реестре: триггер, его запись и был ли игрок уже уведомлён. Живёт только в памяти.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hold {
    pub trigger: TriggerId,
    pub record: &'static StoryExit,
    /// Текст «поговорите с …» уже показан этому ожиданию.
    pub notified: bool,
    /// Номер сверки, на которой пора снова спросить мир (ограничитель дорогой проверки подхода).
    pub next_check: u64,
}

/// Снимок ожидания для сцены: кого ждать и надо ли на этом кадре перепроверять подход.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wait {
    pub trigger: TriggerId,
    pub speaker: &'static str,
    /// Текст уже показан.
    pub notified: bool,
    /// Пора перепроверить собеседника и подход; `false` — просто ждать.
    pub check: bool,
}

/// Сколько сверок после загрузки сейва ждать, прежде чем спрашивать достижимость подхода:
/// расстановка и тела отряда на первом кадре могут ещё доезжать.
pub const RESTORE_SETTLE_CHECKS: u64 = 20;

/// Состояние собеседника для решения сцены.
///
/// Враждебность здесь НЕ отсекается: штатный `Use`-курсор (Alt) стоит в цепочке
/// `sub_573360` РАНЬШЕ осмотра сущности и даёт разговор с любым живым телом, а сырая колонка
/// `team` у мэра и Сильвио и вовсе `enemy`. Поэтому «доступен для разговора» = жив и на карте.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcState {
    /// Живой и стоит на карте.
    Available,
    /// Тела с таким `sys_name` на карте нет.
    Missing,
    /// Тело есть, но уже мертво.
    Gone,
}

/// Что делать с ожиданием на этом шаге.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldAction {
    /// Оставить ждать разговора.
    Keep,
    /// Снять ожидание и запустить исходный финал один раз.
    Fire,
    /// Снять ожидание без запуска (условие ложно, выход/проигрыш уже начался).
    Drop,
}

/// Решение по ожиданию. Чистая функция — вся политика собрана здесь.
///
/// * условие стало ложным — снять;
/// * уже начался выход или проигрыш — снять, не ставя параллельный финал;
/// * играет другая сцена — подождать (не обрывать её и не терять финал);
/// * опция включена, собеседник жив и подход достижим — ждать разговора;
/// * иначе — исходный запуск.
#[must_use]
pub fn decide(
    option_on: bool,
    condition_true: bool,
    defeat_or_exit: bool,
    scene_busy: bool,
    npc: NpcState,
    reachable: bool,
) -> HoldAction {
    if !condition_true || defeat_or_exit {
        return HoldAction::Drop;
    }
    if scene_busy {
        return HoldAction::Keep;
    }
    if option_on && npc == NpcState::Available && reachable {
        HoldAction::Keep
    } else {
        HoldAction::Fire
    }
}

/// Построено ли условие только из устойчивых листьев. Сигнал — импульс, его нельзя откладывать.
fn stable_condition(registry: &Registry, id: CondId) -> bool {
    match &registry.conditions[id.index()].kind {
        CondKind::And { left, right } | CondKind::Or { left, right } => {
            stable_condition(registry, *left) && stable_condition(registry, *right)
        }
        CondKind::Signal(_) => false,
        CondKind::Ref {
            target: Some(target),
        } => stable_condition(registry, *target),
        // Неизвестная ссылка никогда не станет истинной — это не сцена, которую можно отложить.
        CondKind::Ref { target: None } => false,
        CondKind::Compare { .. }
        | CondKind::Context { .. }
        | CondKind::Episode { .. }
        | CondKind::Hero { .. }
        | CondKind::Alive { .. }
        | CondKind::Quest { .. }
        | CondKind::Task { .. }
        | CondKind::Const(_) => true,
    }
}

/// Совпадает ли запись с живым объявлением: имя триггера, одноразовость, устойчивое условие и
/// ровно та ссылка на именованный акт, которая подтверждена. Подпись файла проверяет вызывающий.
#[must_use]
pub fn matches_trigger(registry: &Registry, id: TriggerId, record: &StoryExit) -> bool {
    let node = &registry.triggers[id.index()];
    if !node.name.eq_ignore_ascii_case(record.trigger) || !node.single_shot {
        return false;
    }
    let Some(condition) = node.condition else {
        return false;
    };
    if !stable_condition(registry, condition) {
        return false;
    }
    let Some(act) = node.act else {
        return false;
    };
    let body = registry.act(act);
    if !body.owner.eq_ignore_ascii_case(record.trigger) {
        return false;
    }
    let ActExpr::Ref(ActRef { name, args }) = &body.body else {
        return false;
    };
    if !name.eq_ignore_ascii_case(record.act) || !args.is_empty() {
        return false;
    }
    // Именованный акт обязан быть объявлен в том же эффективном файле: запись описывает пару
    // «файл → триггер → акт», а не одно имя. Реестр хранит ИМЯ файла без каталога
    // (`runtime::load` → `file_name`), поэтому сравнивается последняя часть логического пути.
    registry.act_by_name(record.act).is_some_and(|named| {
        let named = registry.act(named);
        named.name.as_deref() == Some(record.act)
            && named
                .file
                .eq_ignore_ascii_case(script_file_name(record.file))
    })
}

/// Имя файла так, как его хранит реестр: без каталога, в нижнем регистре.
#[must_use]
pub fn script_file_name(logical: &str) -> &str {
    logical.rsplit('/').next().unwrap_or(logical)
}

/// Опция включена прямо сейчас (общий выключатель YOLO спрашивается внутри
/// [`crate::core::yolo::flag`]).
#[must_use]
pub fn enabled() -> bool {
    crate::core::yolo::flag(KEY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::pol::parse::parse_str;
    use crate::logic::pol::registry::RegistryBuilder;

    const PROBE_FILE: &str = "probe.act";
    const PROBE_RECORD: StoryExit = StoryExit {
        game: GameKind::PowerOfLaw,
        file: PROBE_FILE,
        signature: FileSignature { len: 0, crc32: 0 },
        trigger: "fin",
        act: "final_act",
        speaker: "npc",
    };

    fn registry(source: &str) -> Registry {
        let mut builder = RegistryBuilder::new();
        builder.add_file(PROBE_FILE, parse_str(source));
        builder.build()
    }

    fn matches(source: &str) -> bool {
        let registry = registry(source);
        let id = registry.trigger_by_name("fin").expect("триггер fin");
        matches_trigger(&registry, id, &PROBE_RECORD)
    }

    #[test]
    fn the_exact_shape_matches() {
        assert!(matches(
            "strigger fin = context(here) & alive(npc) : final_act.\n\
             final_act = exp(5000).\n"
        ));
    }

    #[test]
    fn a_repeatable_trigger_or_another_act_does_not_match() {
        assert!(!matches(
            "trigger fin = context(here) & alive(npc) : final_act.\n\
             final_act = exp(5000).\n"
        ));
        assert!(!matches(
            "strigger fin = context(here) & alive(npc) : other_act.\n\
             final_act = exp(5000).\n\
             other_act = exp(5000).\n"
        ));
    }

    #[test]
    fn a_signal_in_the_condition_does_not_match() {
        // Родной `on_talk` в условии: подписка на разговор, перехватывать её нельзя.
        assert!(!matches(
            "strigger fin = context(here) & on_talk(npc) : final_act.\n\
             final_act = exp(5000).\n"
        ));
        assert!(!matches(
            "strigger fin = context(here) & on_dead(npc) & alive(npc) : final_act.\n\
             final_act = exp(5000).\n"
        ));
        // Сигнал под `|` тоже виден.
        assert!(!matches(
            "strigger fin = context(here) & (alive(npc) | on_use(panel)) : final_act.\n\
             final_act = exp(5000).\n"
        ));
    }

    #[test]
    fn a_named_condition_that_reaches_a_signal_does_not_match() {
        assert!(!matches(
            "condition gate = context(here) & on_talk(npc).\n\
             strigger fin = gate : final_act.\n\
             final_act = exp(5000).\n"
        ));
        assert!(matches(
            "condition gate = context(here) & alive(npc).\n\
             strigger fin = gate : final_act.\n\
             final_act = exp(5000).\n"
        ));
    }

    #[test]
    fn the_act_must_be_declared_in_the_recorded_file() {
        let registry = registry(
            "strigger fin = context(here) & alive(npc) : final_act.\n\
             final_act = exp(5000).\n",
        );
        let id = registry.trigger_by_name("fin").expect("триггер fin");
        assert!(matches_trigger(&registry, id, &PROBE_RECORD));
        let wrong = StoryExit {
            file: "other.act",
            ..PROBE_RECORD
        };
        assert!(!matches_trigger(&registry, id, &wrong));
    }

    #[test]
    fn decision_covers_the_safety_cases() {
        use HoldAction::{Drop, Fire, Keep};
        use NpcState::{Available, Gone, Missing};

        assert_eq!(
            decide(true, true, false, false, Available, true),
            Keep,
            "включено, собеседник доступен, подход есть"
        );
        assert_eq!(
            decide(true, true, false, false, Available, false),
            Fire,
            "подойти нельзя — исходный запуск"
        );
        assert_eq!(
            decide(true, true, false, false, Gone, true),
            Fire,
            "собеседник погиб — исходный запуск"
        );
        assert_eq!(
            decide(true, true, false, false, Missing, true),
            Fire,
            "собеседника нет — исходный запуск"
        );
        assert_eq!(
            decide(false, true, false, false, Available, true),
            Fire,
            "опция выключена — исходный запуск того же условия"
        );
        assert_eq!(
            decide(true, false, false, false, Available, true),
            Drop,
            "условие ложно — ожидание снять"
        );
        assert_eq!(
            decide(true, true, true, false, Available, true),
            Drop,
            "выход/проигрыш уже начался — не ставить параллельный финал"
        );
        assert_eq!(
            decide(true, true, false, true, Available, true),
            Keep,
            "играет другая сцена — дождаться"
        );
    }

    #[test]
    fn only_the_power_of_law_has_records() {
        assert_eq!(records_for(GameKind::PowerOfLaw), VZ_RECORDS);
        assert!(records_for(GameKind::KdrRemaster).is_empty());
        assert!(records_for(GameKind::PreRemaster18).is_empty());
        assert!(records_for(GameKind::Unknown).is_empty());
    }

    #[test]
    fn a_changed_file_or_another_game_is_not_verified() {
        // Один изменённый байт — подпись не совпала, запись не активна.
        let mut mutated = vec![0_u8; MAYOR_SIGNATURE.len];
        mutated[0] = 1;
        let (_, verified) = verify_with(GameKind::PowerOfLaw, |file| {
            (file == MAYOR_FILE).then(|| mutated.clone())
        });
        assert!(verified.is_empty(), "изменённый файл не проходит подпись");
        assert!(!MAYOR_SIGNATURE.matches(&mutated));

        // КДР и КДР 1.8: список пуст, даже если байты похожи на данные ВЗ.
        for game in [GameKind::KdrRemaster, GameKind::PreRemaster18] {
            let (records, verified) = verify_with(game, |_| Some(vec![0_u8; 16]));
            assert!(records.is_empty(), "{game:?}: записей нет");
            assert!(verified.is_empty(), "{game:?}: ничего не проверяется");
        }
    }

    /// Настоящие файлы стока ВЗ 1.64: подписи, пары «триггер → акт» и собеседники совпадают с
    /// объявлениями. Без `KDR_STOCK_DIR` — законный пропуск; без `--features scene` — `ignored`.
    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn stock_power_of_law_files_match_the_records() {
        let Some(base) = crate::testkit::skip::unless(
            crate::testkit::paths::stock_dir(),
            "KDR_STOCK_DIR не задан",
        ) else {
            return;
        };
        if !crate::core::config::SystemConfig::load()
            .text("game.mod")
            .trim()
            .is_empty()
        {
            crate::testkit::skip::no_data("в system.cfg включён мод — проверяется чистый сток");
            return;
        }
        let assets = crate::data::Assets::new(base);
        assert_eq!(
            assets.game(),
            GameKind::PowerOfLaw,
            "KDR_STOCK_DIR должен указывать на сток ВЗ"
        );
        let (records, verified) = verify_effective_files(&assets);
        assert_eq!(records.len(), 2);
        assert_eq!(verified, vec![MAYOR_FILE, SYNDICATE_FILE]);

        let mut runtime = crate::logic::pol::runtime::PolRuntime::load(&assets);
        runtime.prepare_story_exits(&assets);
        let registry = runtime.registry();
        assert_eq!(
            registry.story_exit_verified_files,
            vec![MAYOR_FILE, SYNDICATE_FILE]
        );
        for record in records {
            let id = registry
                .trigger_by_name(record.trigger)
                .unwrap_or_else(|| panic!("в данных нет триггера {}", record.trigger));
            assert!(
                matches_trigger(registry, id, record),
                "{}: объявление не совпало с записью",
                record.trigger
            );
        }

        // Контрольная подпись — именно байты эффективного файла: правка одного аргумента меняет CRC.
        let bytes = assets.read_bytes(MAYOR_FILE).expect("mayor.act читается");
        assert!(MAYOR_SIGNATURE.matches(&bytes));
        let mut edited = bytes;
        let last = edited.len() - 1;
        edited[last] ^= 0x01;
        assert!(!MAYOR_SIGNATURE.matches(&edited));
    }
}
