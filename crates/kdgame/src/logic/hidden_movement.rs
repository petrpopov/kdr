//! Скрытое движение: какие действия ИИ камере позволено показывать.
//!
//! В меню десять флажков `game.hidden_movement.<category>.<move|shoot>` по пяти категориям; они зажигают биты `8..17` маски, которую держит синглтон `Cameraman`. **База `255` присутствует всегда**, а два слотовых гейта, которые модуль моделирует, лежат внутри этой базы, так что никакая комбинация флажков не выключит камеру целиком.
//! Что значат биты `0..7` по отдельности, НЕ известно (документ бага говорит это прямо), поэтому, кроме двух гейтов, модуль их не читает. `HiddenMovementConfigurator` (`sub_5104A0`) ставит маску при начале хода: ход компьютерной стороны ставит значение `sub_50DC20`, ход игрока `0`.
//!
//! # Матчеры и выставляемая ими поставляемая ошибка
//!
//! `sub_5284D0` решает, можно ли показать одно тело (прочитан побайтно):
//!
//! * тело типа `4` показывается безусловно, маска не спрашивается;
//! * тело стороны `8` (гражданской) делится по КЛАССУ, не по экипажу: слот vtable `+0x1C`, который зовёт ветка, — константный маркер `AsVehicle` (`0x514BB0` `return this` у `VehicleEntity`, `0x4ED350` `return 0` у остальных), так что ТЕХНИКА стороны 8 проверяет бит `0x4000` (`civilian_vehicles.move`),
//!   а ЖИВОЕ тело стороны 8 бит `0x10000` (`civilian_humans_traders.move`). Старое чтение «с экипажем или пустая» этих двух битов снято: экипаж не спрашивается;
//! * всё остальное берёт класс стороны и проверяет ровно один бит: враг `0x100`, друг `0x400`, нейтральный `0x1000` (сторона 1 «никто» → нейтральный класс k=0; сторона 4 → друг k=2; сторона 2 → класс AI-группы, который порт прибивает к врагу k=1).
//!
//! Это всё биты `move`. МАТЧЕР ХОДЬБЫ никогда не читает `0x200`, `0x800` и `0x2000`: три бита `shoot`. Это решило старый вопрос «если слот 4 путь стрельбы, флажки shoot ничего не гейтят»: слот 4 НЕ путь стрельбы. Соответствие слот → фабрика: слот 3 (`sub_52AB50`) ← фабрика хода `sub_5AD870`; слот 4 (`sub_52AC50`) ← фабрика ПОВОРОТА `sub_5ADFC0`;
//! слот 7 (`sub_52AD60`) ← фабрика ВЫСТРЕЛА `sub_5AE2E0`; слот 8 (`sub_52AEC0`) ← фабрика БРОСКА `sub_5AE600`. Слоты выстрела/броска спрашивают СВОЙ матчер ([`CameraMask::matches_shoot`], `sub_5285A0`), читающий ровно биты shoot; а поставляемый дублированный указатель всё равно зажигает `0x200` от ключа хода врага:
//! воспроизводимый дефект про то, какой КЛЮЧ ведёт бит, а не про мёртвый бит.
//!
//! # Как показ происходит на деле
//!
//! Не прерыванием тика хода. Совпадение строит `AIUtilsDetail::EntityFocus` и передаёт в конструктор самой активности (`sub_5AD870` -> `sub_5BB5D0`), так что камера — ДЕКОРАТОР активности хода/выстрела. Пока она не кончилась, обработчик активности отвечает «не готово», машина листа отдаёт кадр, и игрок это видит;
//! когда кончилась, остаток хода прокручивается в одном кадре, невидимо. Модуль воспроизводит МАСКУ, МАТЧЕР и собственный скан ключей конфигуратора ([`checkboxes`], [`CHECKBOX_TABLE`]) с дублированным указателем; камеру не ведёт: цепочки декораторов активности для неё у порта нет.

/// База, которую оригинал всегда добавляет ИЛИ к маске хода компьютерной стороны.
pub const BASE_MASK: u32 = 255;

/// Бит гейта, который слот хода проверяет до обращения к матчеру.
pub const MOVE_SLOT_GATE: u32 = 0x2;
/// Бит гейта слота выстрела.
pub const SHOOT_SLOT_GATE: u32 = 0x10;
/// Бит гейта камеры ВЫСТРЕЛА (слот 7 `CameramanImp`, `sub_52AD60`). Часть [`BASE_MASK`], поэтому ход компьютера всегда пропускает вопрос; флажки решают лишь ветку «та же команда» ([`CameraMask::matches_shoot`]).
pub const SHOT_GATE: u32 = 0x4;
/// Бит гейта камеры БРОСКА (слот 8). Порт пока не спрашивает: вопрос камеры фабрики броска — собственный слот 8, той же формы, что слот 7.
pub const THROW_GATE: u32 = 0x8;

/// Биты флажков, нужные модулю, названные по РОЛИ, которую даёт им матчер. Это НЕ имена config-ключей: `docs/bugs/2026-08-06-hidden-movement-enemy-shoot-checkbox.md` записывает поставляемый дефект: бит `0x200` зажигает ключ *хода врага*, а не стрельбы врага, потому что собственный конфигуратор оригинала повторяет указатель.
/// Название константы по ключу, которому она «должна» принадлежать, зашило бы дефект в словарь порта; поэтому каждое имя говорит, какой бит МАТЧЕР читает для какого кандидата. Читает [`CameraMask::matches_shoot`] (`sub_5285A0`), собственный матчер камеры ВЫСТРЕЛА/БРОСКА.
pub const ENEMY_MOVE: u32 = 0x100;
/// Читает [`CameraMask::matches_shoot`] (слот 7/8). В данных зажигается ключом хода врага: дублированный указатель ([`CHECKBOX_TABLE`]).
pub const ENEMY_SHOOT: u32 = 0x200;
pub const FRIEND_MOVE: u32 = 0x400;
/// Читает [`CameraMask::matches_shoot`].
pub const FRIEND_SHOOT: u32 = 0x800;
pub const NEUTRAL_MOVE: u32 = 0x1000;
/// Читает [`CameraMask::matches_shoot`].
pub const NEUTRAL_SHOOT: u32 = 0x2000;
/// Бит, который матчер читает для ТЕХНИКИ стороны 8 (гражданской): флажок `civilian_vehicles.move`. Ветка — `cmp eax,8` по байту СТОРОНЫ (`sub_516670`), затем вызов через собственный слот vtable `+0x1C` (`0x528572`): константный маркер «я техника», НЕ проба экипажа; счётчик экипажа `sub_598770` здесь не читается.
pub const CIVILIAN_VEHICLE_MOVE: u32 = 0x4000;
/// Бит, который матчер читает для ЖИВОГО тела стороны 8: `civilian_humans_traders.move`.
pub const CIVILIAN_HUMAN_MOVE: u32 = 0x10000;
/// Половина SHOOT пары техники стороны 8, читает `sub_5285A0`.
pub const CIVILIAN_VEHICLE_SHOOT: u32 = 0x8000;
/// Половина SHOOT пары живых стороны 8.
pub const CIVILIAN_HUMAN_SHOOT: u32 = 0x20000;

/// Скан флажков `sub_50DC20` таблицей: какой ключ настроек зажигает какой бит. Конфигуратор не называет ключи: идёт по индексам `9..=18` таблицы указателей `off_7035F8` и спрашивает `sub_522910` (`sub_522910(i)` = `sub_48F550(off_7035F8[i])`), ИЛИ-я `0x100 << (i - 9)`.
/// Массив — этот срез таблицы, снятый с образа по `0x7035F8`, с битом каждого индекса.
///
/// Запись `1` не опечатка, а поставляемый дефект: индексы `9` и `10` держат ОДИН указатель (`0x6827BC`), так что бит `0x200` зажигает ключ **хода** врага, а `game.hidden_movement.enemy_related.shoot` не читается ничем во всём образе, хотя зарегистрирован `sub_4908A0` и имеет флажок на экране настроек.
/// Порт воспроизводит дефект (запись: `docs/bugs/2026-08-06-hidden-movement-enemy-shoot-checkbox.md`).
pub const CHECKBOX_TABLE: [(&str, u32); 10] = [
    ("game.hidden_movement.enemy_related.move", 0x100),
    ("game.hidden_movement.enemy_related.move", 0x200),
    ("game.hidden_movement.friend_related.move", 0x400),
    ("game.hidden_movement.friend_related.shoot", 0x800),
    ("game.hidden_movement.neutral_related.move", 0x1000),
    ("game.hidden_movement.neutral_related.shoot", 0x2000),
    ("game.hidden_movement.civilian_vehicles.move", 0x4000),
    ("game.hidden_movement.civilian_vehicles.shoot", 0x8000),
    ("game.hidden_movement.civilian_humans_traders.move", 0x10000),
    (
        "game.hidden_movement.civilian_humans_traders.shoot",
        0x20000,
    ),
];

/// Собрать слово флажков, которое `sub_50DC20` добавляет ИЛИ к [`BASE_MASK`], имея способ читать флаг настроек по ключу. Принимает поиск, а не сам тип конфига, чтобы модуль остался свободен от `crate::core` (игра подаёт `crate::core::config::SystemConfig::flag`).
/// На данных каждый ключ разрешается в зарегистрированное умолчание `1` (`crate::core::config::DEFAULTS`), и результат — все десять битов: камера показывает ходы ИИ, как оригинал из коробки.
#[must_use]
pub fn checkboxes(flag: impl Fn(&str) -> bool) -> u32 {
    CHECKBOX_TABLE
        .iter()
        .filter(|(key, _)| flag(key))
        .fold(0, |word, (_, bit)| word | bit)
}

/// К какой стороне относится кандидат с точки зрения камеры.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Код категории `0`.
    Neutral,
    /// Код категории `1`.
    Enemy,
    /// Код категории `2`.
    Friend,
    /// Сторона 8, класс ТЕХНИКА: ветка стороны 8 `sub_5284D0` (бит `0x4000`).
    CivilianVehicle,
    /// Сторона 8, класс ЖИВОЕ: ветка стороны 8 `sub_5284D0` (бит `0x10000`).
    CivilianHuman,
    /// Любой другой код: не показывается никогда.
    Other(i32),
}

impl Category {
    /// Классифицировать собственный код категории оригинала.
    #[must_use]
    pub fn from_code(code: i32) -> Category {
        match code {
            0 => Category::Neutral,
            1 => Category::Enemy,
            2 => Category::Friend,
            other => Category::Other(other),
        }
    }

    /// Единственный бит маски, которым решается видимость категории; `None` для [`Category::Other`]. Всегда бит ХОДА: матчер ходьбы бит shoot не читает (док модуля).
    #[must_use]
    pub fn move_bit(self) -> Option<u32> {
        match self {
            Category::Neutral => Some(NEUTRAL_MOVE),
            Category::Enemy => Some(ENEMY_MOVE),
            Category::Friend => Some(FRIEND_MOVE),
            // Сторона 8 делится по КЛАССУ: техника берёт бит `civilian_vehicles`, живое тело `civilian_humans_traders` (`sub_5284D0` @0x528565..0x52858D).
            Category::CivilianVehicle => Some(CIVILIAN_VEHICLE_MOVE),
            Category::CivilianHuman => Some(CIVILIAN_HUMAN_MOVE),
            Category::Other(_) => None,
        }
    }

    /// Единственный бит флажка SHOOT, которым решается видимость выстрела категории: собственная лестница `sub_5285A0`, зеркало [`Self::move_bit`]. `None` для [`Category::Other`].
    #[must_use]
    pub fn shoot_bit(self) -> Option<u32> {
        match self {
            Category::Neutral => Some(NEUTRAL_SHOOT),
            Category::Enemy => Some(ENEMY_SHOOT),
            Category::Friend => Some(FRIEND_SHOOT),
            Category::CivilianVehicle => Some(CIVILIAN_VEHICLE_SHOOT),
            Category::CivilianHuman => Some(CIVILIAN_HUMAN_SHOOT),
            Category::Other(_) => None,
        }
    }
}

/// Что такое кандидат для матчера.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Candidate {
    /// Тело типа `4`: показывается безусловно.
    AlwaysShown,
    /// Всё остальное, по стороне (для стороны 8 ещё по классу тела). Прежняя ветка `Vehicle { crewed }` снята: бит техники матчера принадлежит ТОЛЬКО стороне 8, а техника любой другой стороны берёт класс этой стороны, как живое тело (класс группы `sub_576130` вне стороны 8 класс тела игнорирует).
    Body(Category),
}

/// Какой слот спрашивает.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Move,
    Shoot,
}

impl Slot {
    /// Бит гейта, который слот проверяет до матчера.
    #[must_use]
    pub const fn gate_bit(self) -> u32 {
        match self {
            Slot::Move => MOVE_SLOT_GATE,
            Slot::Shoot => SHOOT_SLOT_GATE,
        }
    }
}

/// Собственная маска камеры на идущий ход.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CameraMask(pub u32);

impl CameraMask {
    /// Маска, которую ставит ход компьютерной стороны: база плюс выставленные биты флажков.
    #[must_use]
    pub fn for_computer_turn(checkboxes: u32) -> Self {
        CameraMask(BASE_MASK | checkboxes)
    }

    /// Маска, которую ставит ход игрока: пустая.
    #[must_use]
    pub fn for_player_turn() -> Self {
        CameraMask(0)
    }

    /// `sub_5284D0`: можно ли показать этого кандидата вообще? Гейт слота НЕ спрашивает.
    #[must_use]
    pub fn matches(self, candidate: Candidate) -> bool {
        match candidate {
            Candidate::AlwaysShown => true,
            Candidate::Body(category) => match category.move_bit() {
                Some(bit) => self.0 & bit != 0,
                None => false,
            },
        }
    }

    /// Целиком решение: бит гейта слота, затем матчер.
    #[must_use]
    pub fn shows(self, slot: Slot, candidate: Candidate) -> bool {
        self.0 & slot.gate_bit() != 0 && self.matches(candidate)
    }

    /// `sub_5285A0`, матчер SHOOT: зеркало [`Self::matches`], читающее биты флажков SHOOT (`0x200`/`0x800`/`0x2000` и пара стороны 8 `0x8000`/`0x20000`) вместо биты хода. Его слот 7 `CameramanImp` спрашивает в ветке «та же команда» правила выстрела (`sub_52AD60`) о СТРЕЛКЕ.
    /// Поставляемый дефект флажка переносится без изменений: бит `0x200` зажигает ключ ХОДА врага (`off_7035F8[10]` повторяет `off_7035F8[9]`), так что на данных выстрел врага своей команды проходит, хотя ни один ключ бит выстрела врага не пишет.
    /// `Candidate::AlwaysShown` (тип 4) здесь тоже проходит, как в голове `sub_5285A0`, которая, как и у `sub_5284D0`, дополнительно требует у тела оружия; фабрика выстрела гарантирует это на этом пути (нет оружия, нет выстрела), поэтому порт держит одного кандидата: второго источника «вооружён» нет.
    #[must_use]
    pub fn matches_shoot(self, candidate: Candidate) -> bool {
        match candidate {
            Candidate::AlwaysShown => true,
            Candidate::Body(category) => match category.shoot_bit() {
                Some(bit) => self.0 & bit != 0,
                None => false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// В поставляемой установке ключей `system.cfg` нет вовсе, поэтому каждый флажок проваливается к зарегистрированному умолчанию `1`, и всё слово зажигается. Этот случай порт раньше ошибал: зашивал `0`, и камера не следовала ни за кем.
    #[test]
    fn the_shipped_defaults_light_every_checkbox() {
        let word = checkboxes(|key| crate::core::config::SystemConfig::parse("").flag(key));
        assert_eq!(
            word, 0x3FF00,
            "all ten bits 0x100..0x20000 must be set at the shipped defaults"
        );
        let mask = CameraMask::for_computer_turn(word);
        assert!(mask.shows(Slot::Move, Candidate::Body(Category::Enemy)));
        assert!(mask.shows(Slot::Shoot, Candidate::Body(Category::Enemy)));
    }

    /// Поставляемый дефект закреплён, чтобы никто его не «починил»: снятие ключа SHOOT врага ничего не меняет, потому что `off_7035F8[10]` повторяет указатель хода врага; снятие ключа хода врага снимает ОБА бита.
    #[test]
    fn the_enemy_shoot_checkbox_is_wired_to_nothing() {
        let shoot_off = crate::core::config::SystemConfig::parse(
            "game.hidden_movement.enemy_related.shoot \"0\"\r\n",
        );
        assert_eq!(
            checkboxes(|key| shoot_off.flag(key)),
            0x3FF00,
            "the enemy shoot key must not affect the word at all"
        );

        let move_off = crate::core::config::SystemConfig::parse(
            "game.hidden_movement.enemy_related.move \"0\"\r\n",
        );
        let word = checkboxes(|key| move_off.flag(key));
        assert_eq!(word & ENEMY_MOVE, 0);
        assert_eq!(
            word & ENEMY_SHOOT,
            0,
            "the duplicated pointer means one key clears two bits"
        );
    }

    /// Каждый бит таблицы — тот, что `sub_50DC20` добавляет для индекса: `0x100 << (i - 9)`.
    #[test]
    fn the_table_reproduces_the_configurators_bit_ladder() {
        for (index, (_, bit)) in CHECKBOX_TABLE.iter().enumerate() {
            assert_eq!(
                *bit,
                0x100u32 << index,
                "index {} of off_7035F8[9..]",
                index
            );
        }
    }

    /// Два слотовых гейта — РАЗНЫЕ биты, и тесты должны уметь их различать: с одним `0x2` слот хода проходит гейт, а слот выстрела нет, и наоборот с одним `0x10`. Без этого перестановка констант оставила бы зелёными все остальные тесты.
    #[test]
    fn the_two_slot_gates_are_not_interchangeable() {
        let move_only = CameraMask(MOVE_SLOT_GATE | ENEMY_MOVE);
        assert!(move_only.shows(Slot::Move, Candidate::Body(Category::Enemy)));
        assert!(!move_only.shows(Slot::Shoot, Candidate::Body(Category::Enemy)));

        let shoot_only = CameraMask(SHOOT_SLOT_GATE | ENEMY_MOVE);
        assert!(!shoot_only.shows(Slot::Move, Candidate::Body(Category::Enemy)));
        assert!(shoot_only.shows(Slot::Shoot, Candidate::Body(Category::Enemy)));

        assert_ne!(Slot::Move.gate_bit(), Slot::Shoot.gate_bit());
    }

    // Тип 4 показывается безусловно, даже с пустой маской.

    #[test]
    fn always_shown_passes_with_empty_mask() {
        assert!(
            CameraMask(0).matches(Candidate::AlwaysShown),
            "type 4 is shown unconditionally, mask is not consulted"
        );
    }

    // Сторона 8 делится по КЛАССУ: техника и живое, каждое по своему биту (`0x528565..0x52858D`).

    #[test]
    fn a_side8_vehicle_matches_the_civilian_vehicles_bit() {
        assert!(
            CameraMask(CIVILIAN_VEHICLE_MOVE).matches(Candidate::Body(Category::CivilianVehicle))
        );
        assert!(!CameraMask(0).matches(Candidate::Body(Category::CivilianVehicle)));
        assert!(
            !CameraMask(CIVILIAN_HUMAN_MOVE).matches(Candidate::Body(Category::CivilianVehicle)),
            "the vehicle class must not leak onto the humans bit"
        );
    }

    #[test]
    fn a_side8_living_body_matches_the_civilian_humans_bit() {
        assert!(CameraMask(CIVILIAN_HUMAN_MOVE).matches(Candidate::Body(Category::CivilianHuman)));
        assert!(!CameraMask(0).matches(Candidate::Body(Category::CivilianHuman)));
        assert!(
            !CameraMask(CIVILIAN_VEHICLE_MOVE).matches(Candidate::Body(Category::CivilianHuman)),
            "the living class must not leak onto the vehicles bit"
        );
    }

    /// Половина shoot пары стороны 8: собственные биты `sub_5285A0`.
    #[test]
    fn side8_shoot_bits_mirror_the_move_bits() {
        assert!(CameraMask(CIVILIAN_VEHICLE_SHOOT)
            .matches_shoot(Candidate::Body(Category::CivilianVehicle)));
        assert!(CameraMask(CIVILIAN_HUMAN_SHOOT)
            .matches_shoot(Candidate::Body(Category::CivilianHuman)));
        assert!(!CameraMask(CIVILIAN_VEHICLE_MOVE)
            .matches_shoot(Candidate::Body(Category::CivilianVehicle)));
    }

    /// Машина стороны ИГРОКА (носитель, принявший сторону севшего бойца) — НЕ «техника с экипажем», а обычный кандидат класса friend: камера следует за ней по флажку «свои», а не «техника на уровне».
    #[test]
    fn a_player_side_vehicle_takes_the_friend_class() {
        assert!(CameraMask(FRIEND_MOVE).matches(Candidate::Body(Category::Friend)));
        assert!(!CameraMask(CIVILIAN_VEHICLE_MOVE).matches(Candidate::Body(Category::Friend)));
    }

    // Три категории, каждая по своему биту хода.

    #[test]
    fn enemy_matches_on_enemy_move() {
        assert!(CameraMask(ENEMY_MOVE).matches(Candidate::Body(Category::Enemy)));
        assert!(!CameraMask(0).matches(Candidate::Body(Category::Enemy)));
    }

    #[test]
    fn friend_matches_on_friend_move() {
        assert!(CameraMask(FRIEND_MOVE).matches(Candidate::Body(Category::Friend)));
        assert!(!CameraMask(0).matches(Candidate::Body(Category::Friend)));
    }

    #[test]
    fn neutral_matches_on_neutral_move() {
        assert!(CameraMask(NEUTRAL_MOVE).matches(Candidate::Body(Category::Neutral)));
        assert!(!CameraMask(0).matches(Candidate::Body(Category::Neutral)));
    }

    // Биты shoot матчером хода никогда не читаются.

    #[test]
    fn shoot_bits_do_not_show_any_category() {
        let mask = CameraMask(ENEMY_SHOOT | FRIEND_SHOOT | NEUTRAL_SHOOT);
        assert!(
            !mask.matches(Candidate::Body(Category::Enemy)),
            "shoot bits are never read -- enemy must not show"
        );
        assert!(
            !mask.matches(Candidate::Body(Category::Friend)),
            "shoot bits are never read -- friend must not show"
        );
        assert!(
            !mask.matches(Candidate::Body(Category::Neutral)),
            "shoot bits are never read -- neutral must not show"
        );
    }

    #[test]
    fn move_bits_show_all_categories_even_without_shoot_bits() {
        let mask = CameraMask(ENEMY_MOVE | FRIEND_MOVE | NEUTRAL_MOVE);
        assert!(mask.matches(Candidate::Body(Category::Enemy)));
        assert!(mask.matches(Candidate::Body(Category::Friend)));
        assert!(mask.matches(Candidate::Body(Category::Neutral)));
    }

    // `Slot::Shoot` идёт через тот же матчер.

    #[test]
    fn shoot_slot_uses_enemy_move_bit() {
        let mask = CameraMask(BASE_MASK | ENEMY_MOVE);
        assert!(
            mask.shows(Slot::Shoot, Candidate::Body(Category::Enemy)),
            "shoot slot reads move bits -- this is the original's bug"
        );
        let mask_only_shoot = CameraMask(BASE_MASK | ENEMY_SHOOT);
        assert!(
            !mask_only_shoot.shows(Slot::Shoot, Candidate::Body(Category::Enemy)),
            "shoot slot does NOT read shoot bits -- this is the original's bug"
        );
    }

    // Слотовые гейты.

    #[test]
    fn move_slot_requires_move_gate_bit() {
        let mask_with_move = CameraMask(BASE_MASK | ENEMY_MOVE);
        assert!(mask_with_move.shows(Slot::Move, Candidate::Body(Category::Enemy)));
        let mask_no_base = CameraMask(ENEMY_MOVE);
        assert!(
            !mask_no_base.shows(Slot::Move, Candidate::Body(Category::Enemy)),
            "move slot requires MOVE_SLOT_GATE (0x2), which is in BASE_MASK"
        );
    }

    #[test]
    fn shoot_slot_requires_shoot_gate_bit() {
        let mask_with_base = CameraMask(BASE_MASK | ENEMY_MOVE);
        assert!(mask_with_base.shows(Slot::Shoot, Candidate::Body(Category::Enemy)));
        let mask_no_base = CameraMask(ENEMY_MOVE);
        assert!(
            !mask_no_base.shows(Slot::Shoot, Candidate::Body(Category::Enemy)),
            "shoot slot requires SHOOT_SLOT_GATE (0x10), which is in BASE_MASK"
        );
    }

    // Ход игрока: `matches(AlwaysShown)` истинно, но `shows` ложно.

    #[test]
    fn player_turn_shows_nothing() {
        let mask = CameraMask::for_player_turn();
        assert_eq!(mask.0, 0);
        // AlwaysShown проходит матчер...
        assert!(
            mask.matches(Candidate::AlwaysShown),
            "type 4 passes the matcher even on an empty mask"
        );
        // ...но ни один слотовый гейт не проходит.
        assert!(
            !mask.shows(Slot::Move, Candidate::AlwaysShown),
            "player turn gate blocks everything, including AlwaysShown"
        );
        assert!(
            !mask.shows(Slot::Shoot, Candidate::AlwaysShown),
            "player turn gate blocks everything, including AlwaysShown"
        );
    }

    // Маска хода компьютера всегда содержит базу.

    #[test]
    fn computer_turn_always_includes_base() {
        assert_eq!(
            CameraMask::for_computer_turn(0).0,
            BASE_MASK,
            "computer turn with no checkboxes still has base"
        );
        assert_eq!(
            CameraMask::for_computer_turn(ENEMY_MOVE).0,
            BASE_MASK | ENEMY_MOVE
        );
    }

    // Неизвестная категория.

    #[test]
    fn unknown_category_never_matches() {
        let cat = Category::from_code(7);
        assert_eq!(cat, Category::Other(7));
        assert!(cat.move_bit().is_none());
        assert!(
            !CameraMask(u32::MAX).matches(Candidate::Body(cat)),
            "Other category has no move bit, so no mask can show it"
        );
    }

    // `from_code` для трёх известных кодов.

    #[test]
    fn from_code_known() {
        assert_eq!(Category::from_code(0), Category::Neutral);
        assert_eq!(Category::from_code(1), Category::Enemy);
        assert_eq!(Category::from_code(2), Category::Friend);
        assert_ne!(Category::from_code(1), Category::Neutral);
    }
}
