//! Какой из тринадцати менеджеров курсора оригинала владеет мышью в этом кадре: `UsualCursorSelector::select` (`sub_56ED30`) и две половины
//! его посетителя (`sub_573360` для выбранного человека, `sub_573620` для выбранной техники), плюс `UsualCursorAdviser` — это **пять
//! клавиатурных модификаторов**, а не эвристика. Всё перечитано с образа `tools/pe_disasm.py` (`0x56ED30`, `0x573360`, `0x573620` и шесть
//! предикатов адвайзера); Hex-Rays отчёта сошёлся с инструкциями во всех ветках, кроме двух мест ниже.
//!
//! # Цепочка в порядке оригинала
//!
//! ```text
//! sub_56ED30 (UsualCursorSelector::select)
//!   device->widget(nullptr)          -> 2  Menu       ; the cursor is over the UI
//!   GameForm+0x30 == nullptr         -> 5  Select     ; nobody is selected
//!   adviser->rotate()   [Shift]      -> 6  Rotate
//!   selected->accept(visitor)                          ; result starts at 0 = Null
//!
//! sub_573360 (the selected unit is a HUMAN)
//!   sub_515EE0(info)                 -> 8  Landing    ; ...seated in a vehicle,
//!                                    -> 5  Select     ;    unless the cursor is on our own side
//!   adviser->attack()   [Ctrl]       -> 10 Treatment  ; ...with a class-32 item in hand,
//!                                    -> 7  Attack     ;    otherwise
//!   adviser->swap()     [G]          -> 11 Swap
//!   adviser->use_()     [Alt]        -> 1  Use
//!   adviser->hack()     [H]          -> 3  Hack
//!   the entity under the cursor      -> 0/7/5/9/1     ; see `visit_human`
//!   no entity, a hex                 -> 4  Move
//!   no entity, a named object        -> 4 Move or 1 Use, by `sub_5239C0`
//!
//! sub_573620 (the selected unit is a VEHICLE) -- much shorter, and NEVER offers
//!   Use, Hack, Landing or Shipment.
//! ```
//!
//! # Две поправки к прежним представлениям порта
//!
//! 1. Режим взлома НЕ проверяется до цепочки. `sub_56DA30`: бит `GameForm+40` bit 2 — одно из двух слагаемых предиката `hack()` АДВАЙЗЕРА (`byte_70DCAB`: `H`
//!    зажата, либо липкий бит плюс «кто-то выбран и может действовать»), а адвайзера спрашивают на шаге **пять посетителя человека**: после UI, «никто не
//!    выбран», Shift, посадки в машину, Ctrl и G. Как перекрытие `Hack` бил бы `Menu` и «ничего не выбрано», чего оригинал не делает; теперь это [`Modifiers::hack`].
//! 2. `CursorTarget::Nothing -> Null` для посетителя человека была выдумка (верна только для техники): без сущности и гекса оригинал спрашивает ИМЯ
//!    объекта и отвечает `Move` или `Use` (`sub_5239C0`); `Null` — когда нет и имени ([`CursorTarget::Named`]).
//!
//! # Что не достать из живых данных порта
//!
//! * [`TargetSide::Enemy`]: таблицы «строка команды -> сторона» нет ([`crate::logic::squad::side_of`]), любая не-игровая команда читается `Other`. Враждебной
//!   ветке она не нужна: её предикат — отношение пары ([`EntityTarget::hostile`]), которое единственный вызов отвечает из `alignment.txt` порта
//!   (`hostile_between` в [`crate::level::scene`]), так что наведение на врага даёт курсор атаки без Ctrl, как у оригинала;
//! * [`EntityTarget::carrier`]: `e->vtable[7]` («кто едет / что внутри»), ветка, дающая [`CursorManager::Shipment`]; занятости техники порт не моделирует,
//!   вызывающие передают `None`, `Shipment` достижим только из тестов;
//! * [`CursorManager::Debug`]: индекс 12 есть в массиве менеджеров, и **ни `sub_573360`, ни `sub_573620` его не пишут**; он в [`CursorManager::ALL`] ради массива и недостижим из [`select_manager`].

use super::cursors::CursorKind;

/// Тринадцать менеджеров курсора в порядке, в каком конструктор `GameFormImp` (`sub_55E890`) кладёт их в массив `this+24`, то есть в порядке индексов, которые возвращает
/// `UsualCursorSelector::select`. Критерий членства один: класс наследует `CursorManager` (vtable `0x6937A0`, три слота). `EntityHackManager`, `UsualCursorSelector`,
/// `UsualCursorAdviser`, `CursorDeviceImp` и `QuickSlotSelector` не члены (другие базы).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum CursorManager {
    /// `0` `GameFormDetail::NullCursorMgr`, vtable `0x693E88`. Его `test` — `sub_561140`, `xor al, al; ret`: всегда false, кадр кончается без активного менеджера, снимок
    /// сохраняет [`CursorKind::Normal`] конструктора; клик `nullsub_1`. Это то, во что разрешается наведение на выбранное тело.
    Null = 0,
    /// `1` `UseCursorMgr`, vtable `0x693EA8`; `test` `sub_5663A0`, клик `sub_569380` (заполняет синглтон `EntityUseManager`).
    Use = 1,
    /// `2` `MenuCursorMgr`, vtable `0x693E98`; `test` `sub_5633C0`, клик ничего не делает (его обрабатывает виджет под курсором).
    Menu = 2,
    /// `3` `HackCursorMgr`, vtable `0x694160`; `test` `sub_562040` ([`crate::logic::hack::test`]), клик `sub_568FB0`.
    Hack = 3,
    /// `4` `MoveCursorMgr`, vtable `0x693EF8`; `test` `sub_563700` (заодно оценивает маршрут), клик `sub_569110`.
    Move = 4,
    /// `5` `SelectCursorMgr`, vtable `0x693F40`; `test` `sub_5643A0` (только своя команда), клик `sub_5692D0` → `sub_56B0E0(target, 1)`.
    Select = 5,
    /// `6` `RotateCursorMgr`, vtable `0x693F50`; `test` `sub_563D70`, клик `sub_5691D0`. Достигается ТОЛЬКО Shift.
    Rotate = 6,
    /// `7` `AttackCursorMgr`, vtable `0x69411C`; `test` `sub_561730`, клик `sub_568EB0`.
    Attack = 7,
    /// `8` `LandingCursorMgr`, vtable `0x693F80`; `test` `sub_562B30`, клик `sub_569020` («выйти из машины здесь»).
    Landing = 8,
    /// `9` `ShipmentCursorMgr`, vtable `0x693FBC`; `test` `sub_564520`, клик `sub_5692F0`.
    Shipment = 9,
    /// `10` `TreatmentCursorMgr`, vtable `0x693FE4`; `test` `sub_5658F0`, клик `sub_569350`.
    Treatment = 10,
    /// `11` `SwapCursorMgr`, vtable `0x69403C`; `test` `sub_564D90`, клик `sub_569320`.
    Swap = 11,
    /// `12` `DebugCursorMgr`, vtable `0x69405C`; `test` `sub_561A90`, клик `nullsub_1`. Селектор этот индекс не возвращает (док модуля).
    Debug = 12,
}

impl CursorManager {
    /// Массив, который строит `sub_55E890`, в его порядке.
    pub const ALL: [CursorManager; 13] = [
        CursorManager::Null,
        CursorManager::Use,
        CursorManager::Menu,
        CursorManager::Hack,
        CursorManager::Move,
        CursorManager::Select,
        CursorManager::Rotate,
        CursorManager::Attack,
        CursorManager::Landing,
        CursorManager::Shipment,
        CursorManager::Treatment,
        CursorManager::Swap,
        CursorManager::Debug,
    ];

    /// Индекс, который `sub_56ED30` возвращает для менеджера: `mov ecx, [esi + eax*4 + 0x18]`.
    #[must_use]
    pub fn index(self) -> u8 {
        self as u8
    }

    /// Обратное к [`Self::index`]; `None` за тринадцатью элементами массива.
    #[must_use]
    pub fn from_index(index: u8) -> Option<Self> {
        Self::ALL.get(index as usize).copied()
    }

    /// [`CursorKind`], который `test` менеджера пишет в снимок кадра, когда ПРИНИМАЕТ. Слот 2 делает двойную работу: один вызов и отвечает «можно ли действовать»,
    /// и рисует картинку с четырьмя строками подсказки. `None` — разведка не прочла определённого писателя, вызывающий оставляет умолчание снимка ([`CursorKind::Normal`]), не выдумывая.
    #[must_use]
    pub fn accepted_kind(self) -> Option<CursorKind> {
        match self {
            // `sub_561140` всегда false: состояния «принято» нет.
            CursorManager::Null => None,
            // `sub_561280` / `sub_566C20` / `sub_567540`.
            CursorManager::Use => Some(CursorKind::CanUse),
            // `sub_5633C0` пишет `1` или `10` по виджету; не прочитано.
            CursorManager::Menu => None,
            // `sub_562040` пишет `6` = `CT_SPECIAL`. Отдельной картинки взлома в данных нет: `Cursors.txt` даёт `CT_SPECIAL` и `CT_PICKUP` одно изображение `pickupcursor`, так что рука подбора при взломе верна.
            CursorManager::Hack => Some(CursorKind::Special),
            // `sub_563700`; `sub_563D70` пишет тот же.
            CursorManager::Move | CursorManager::Rotate => Some(CursorKind::CanMove),
            // `sub_5643A0`.
            CursorManager::Select => Some(CursorKind::Select),
            // `sub_56F360`, половина «можно атаковать», которую зовёт `sub_561730`.
            CursorManager::Attack => Some(CursorKind::CanAttack),
            // `sub_562B30`.
            CursorManager::Landing => Some(CursorKind::Unload),
            // `sub_564520`.
            CursorManager::Shipment => Some(CursorKind::Shipment),
            // `sub_5658F0`.
            CursorManager::Treatment => Some(CursorKind::Pickup),
            // `sub_564D90`.
            CursorManager::Swap => Some(CursorKind::Swap),
            CursorManager::Debug => None,
        }
    }

    /// Что `test` (слот 2) менеджера реально оставляет в снимке кадра для цели; `None` — **не писал ничего**, снимок сохраняет умолчание конструктора [`CursorKind::Normal`] (`0x55F5C3`).
    ///
    /// Это третье состояние и есть ответ на «почему уровень открывается с курсором SELECT, когда никто не выбран»: при отсутствии выбора `sub_56ED30` отдаёт кадр
    /// `SelectCursorMgr`, но его `test` (`sub_5643A0`) выходит по `no entity || sub_516670(entity) != 4` **не записав вид**; порт, берущий [`Self::accepted_kind`] безусловно, рисовал
    /// `selectcursor.tga` над пустой землёй. Здесь только молчаливые отказывающие; остальные десять пишут [`Self::refused_kind`], чего порт пока не различает.
    #[must_use]
    pub fn written_kind(self, target: CursorTarget) -> Option<CursorKind> {
        match self {
            // `sub_5643A0`: вид пишется только над телом своей стороны игрока.
            CursorManager::Select => matches!(
                target,
                CursorTarget::Entity(EntityTarget {
                    side: TargetSide::Player,
                    ..
                })
            )
            .then_some(CursorKind::Select),
            // `sub_561140` всегда false, писатель `sub_5633C0` не прочитан; оба уже отвечают `None` выше и молчаливы, согласуется.
            _ => self.accepted_kind(),
        }
    }

    /// Пишет ли `test` менеджера ПЕРВОЙ строкой подсказки имя цели. Перебор `sub_52B5B0` (отображаемое имя, `entity+16`) по телам всех тринадцати `test` даёт ровно семь
    /// (имя рисуется для любого персонажа, с которым можно хоть как-то взаимодействовать):
    ///
    /// | менеджер | `test`, пишущий имя |
    /// |---|---|
    /// | [`CursorManager::Select`] | `sub_5643A0` |
    /// | [`CursorManager::Use`] | `sub_566C20` — ветка «под курсором сущность» из `sub_5663A0` |
    /// | [`CursorManager::Attack`] | `sub_56F360` — принимающий хвост `sub_561730` |
    /// | [`CursorManager::Hack`] | `sub_562040` |
    /// | [`CursorManager::Treatment`] | `sub_5658F0` |
    /// | [`CursorManager::Swap`] | `sub_564D90` |
    /// | [`CursorManager::Shipment`] | `sub_564520` |
    ///
    /// Остальные шесть (`Null`, `Menu`, `Move`, `Rotate`, `Landing`, `Debug`) `sub_52B5B0` не зовут.
    #[must_use]
    pub fn writes_target_name(self) -> bool {
        matches!(
            self,
            CursorManager::Select
                | CursorManager::Use
                | CursorManager::Attack
                | CursorManager::Hack
                | CursorManager::Treatment
                | CursorManager::Swap
                | CursorManager::Shipment
        )
    }

    /// [`CursorKind`], который `test` менеджера пишет, когда ОТКАЗЫВАЕТ. [`CursorKind::CannotMove`] — универсальное «нет» движка (39 мест записи). Свой образ отказа у `Attack`: `test` (`sub_561730`) пишет [`CursorKind::CannotAttack`].
    #[must_use]
    pub fn refused_kind(self) -> CursorKind {
        match self {
            CursorManager::Attack => CursorKind::CannotAttack,
            _ => CursorKind::CannotMove,
        }
    }
}

/// `UsualCursorAdviser` (vtable `0x6941B4`): **клавиатурные модификаторы**, единственная причина, по которой порт не мог дать семь из тринадцати менеджеров.
///
/// Каждый предикат — `held(key) || sticky(bit)`. Удерживаемая половина читает `byte_70DC88[DIK]` (массив «клавиша нажата» DirectInput; база доказана дважды: пары лево/право различаются
/// ровно на `0x80`, как коды DIK, и `sub_46BCE0` читает `byte_70DCC1` = `DIK_SPACE` и `byte_70DC89` = `DIK_ESCAPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    /// Слот 1, `sub_56DCE0`: `byte_70DCC0` (`DIK_LMENU 0x38`) или `byte_70DD40` (`DIK_RMENU 0xB8`), либо липкий бит `1` → [`CursorManager::Use`]. Подсказка в данных: «Использовать (заж. Alt)».
    pub use_: bool,
    /// Слот 2, `sub_56DA30`: `byte_70DCAB` (`DIK_H 0x23`) или липкий бит `4` → [`CursorManager::Hack`]. Подсказка: «Взломать (Заж. H)».
    pub hack: bool,
    /// Слот 3, `sub_56D9D0`: `byte_70DCA5` (`DIK_LCONTROL 0x1D`) или `byte_70DD25` (`DIK_RCONTROL 0x9D`), либо липкий бит `8` → [`CursorManager::Attack`], или [`CursorManager::Treatment`] с предметом
    /// класса 32 в руке. Подсказка: «Оружие в руках (Заж. Ctrl)».
    pub attack: bool,
    /// Слот 4, `sub_56DCB0`: `byte_70DCB2` (`DIK_LSHIFT 0x2A`) или `byte_70DCBE` (`DIK_RSHIFT 0x36`); липкой альтернативы НЕТ (в дизассемблере чтения `GameForm` нет) → [`CursorManager::Rotate`].
    pub rotate: bool,
    /// Слот 5, `sub_56DCD0`: `byte_70DCAA` (`DIK_G 0x22`) и ничего больше: три инструкции `xor eax, eax; cmp byte ptr [0x70DCAA], al; setne al` → [`CursorManager::Swap`].
    pub swap: bool,
}

/// Какие модификаторы физически ЗАЖАТЫ в этом кадре: половина `byte_70DC88[DIK]` каждого предиката адвайзера.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeldKeys {
    /// `DIK_LMENU 0x38` / `DIK_RMENU 0xB8`.
    pub alt: bool,
    /// Cmd на macOS, клавиша Windows в остальном. ОТСТУПЛЕНИЕ: в оригинале аналога нет, движок читает только Alt (`sub_56DCE0`); порт добавляет второй физический источник `use_` для macOS-сборки: Wine
    /// владельца доставляет Cmd как `VK_MENU`, и привычка «Cmd+клик = использовать» (лифты, двери, контейнеры) должна работать в нативном порту.
    pub logo: bool,
    /// `DIK_LCONTROL 0x1D` / `DIK_RCONTROL 0x9D`.
    pub ctrl: bool,
    /// `DIK_LSHIFT 0x2A` / `DIK_RSHIFT 0x36`.
    pub shift: bool,
    /// `DIK_H 0x23`.
    pub hack: bool,
    /// `DIK_G 0x22`.
    pub swap: bool,
}

/// Липкая половина тех же предикатов: собственные кнопки режима HUD, `GameForm+0x28`.
///
/// `sub_56DCE0`/`sub_56DA30`/`sub_56D9D0` одной формы (`0x56DCF2`, `0x56DA39`, `0x56D9E2`):
///
/// ```text
/// gf = sub_54F530(sub_54F5D0());
/// ecx = gf[0x30];                 ; the selected entity
/// if (ecx && (gf[0x28] & BIT) && ecx->vtable[5]()) return true;
/// ```
///
/// Кнопка режима считается, только пока кто-то выбран И может действовать.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StickyModes {
    /// `GameForm+0x28`: битовое поле, которое переключают кнопки HUD.
    pub bits: u8,
    /// `GameForm+0x30 != nullptr && selected->vtable[5]() != 0`.
    pub selected_can_act: bool,
}

/// `test byte ptr [eax + 0x28], 1` по `0x56DD05`: кнопка режима «использовать».
pub const STICKY_USE: u8 = 1;
/// `test byte ptr [eax + 0x28], 4` по `0x56DA4C`: кнопка режима «взломать», её `sub_56B700` снимает XOR от клавиши `H`.
pub const STICKY_HACK: u8 = 4;
/// `test byte ptr [eax + 0x28], 8` по `0x56D9F5`: кнопка режима «оружие в руках».
pub const STICKY_ATTACK: u8 = 8;

/// Пять предикатов адвайзера вместе: `sub_56DCE0`, `sub_56DA30`, `sub_56D9D0`, `sub_56DCB0`, `sub_56DCD0`.
///
/// Есть **шестой** слот `sub_56DA10` (`DIK_T 0x14` И `DIK_LCONTROL`), `sub_56ED30` его не зовёт; здесь его нет намеренно (в отчёте не решён).
#[must_use]
pub fn adviser(held: HeldKeys, sticky: StickyModes) -> Modifiers {
    let sticky_bit = |bit: u8| sticky.selected_can_act && sticky.bits & bit != 0;
    Modifiers {
        // `held.logo`: добавка порта для macOS ([`HeldKeys::logo`]).
        use_: held.alt || held.logo || sticky_bit(STICKY_USE),
        hack: held.hack || sticky_bit(STICKY_HACK),
        attack: held.ctrl || sticky_bit(STICKY_ATTACK),
        // В `sub_56DCB0`/`sub_56DCD0` чтения `GameForm` нет вовсе: клавиша или ничего.
        rotate: held.shift,
        swap: held.swap,
    }
}

/// Сторона сущности, как отвечает `sub_516670`, сведённая к трём случаям цепочки. Оригинал сравнивает сырое целое с `4` ([`crate::logic::turn::Side::Player`]) и в ветке `Shipment` маскирует
/// `0xD`; почему порт пока не даёт [`TargetSide::Enemy`] — [`crate::logic::squad::side_of`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetSide {
    Player,
    Enemy,
    Other,
}

/// Что такое ВЫБРАННЫЙ юнит, насколько важно цепочке: три вопроса `sub_573360`, до того как она смотрит на курсор.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// В какой слот посетителя диспетчеризует выбранная сущность: слот 3 `sub_573360` для человека, слот 1 `sub_573620` для остального (техника, торговец).
    pub is_human: bool,
    /// `sub_515EE0(sub_538050(sel))`: выбранное тело СИДИТ в машине. Первый тест посетителя человека, перекрывает любой модификатор.
    pub in_vehicle: bool,
    /// `sub_516A10(info, 32)`: предмет класса 32 (аптечка) в руке, превращающий Ctrl из [`CursorManager::Attack`] в [`CursorManager::Treatment`].
    pub holds_treatment_item: bool,
}

/// Ответ `e->vtable[7]` (`call dword ptr [eax + 0x1c]`, `0x5734E7`): кто едет в сущности под курсором или что внутри. Настоящее ИМЯ слота не восстановлено; ветвление по нему восстановлено.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarrierTarget {
    /// `sub_517300(sub_5B23E0(v))`: тот же предикат «робот ли», что оборачивает [`crate::logic::hack::is_robot`].
    pub is_robot: bool,
    /// `sub_517340(sub_5B23E0(v))`: соседний предикат, гейтящий ветку Shipment.
    pub is_shipment: bool,
    /// `sub_516670(v) == 4`.
    pub side: TargetSide,
    /// `sub_516670(v)` сырой, для `test al, 0xD` по `0x573542`. Маска применена к значению, которое остальная функция сравнивает на РАВЕНСТВО с `4`, похоже на остаток `switch`; смысл не решён
    /// (отчёт §11.2), воспроизведено буквально.
    pub side_code: i32,
}

/// Сущность под курсором, сведённая к пяти вопросам посетителей.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityTarget {
    /// `sub_59C750(e) == sub_59C750(sel)` (`0x5734AC`): сравнение тождества через геттер, не команд.
    pub is_selected: bool,
    /// `sub_516670(e)`, используется как `4 * (side == Player) + 1` по `0x573570`.
    pub side: TargetSide,
    /// `sub_5767A0(sub_576080(sel, e))`: «`e` враг `sel`». Отношение пары, не свойство `e`; единственный вызов кормит его предикатом, который порт уже воспроизводит
    /// (`hostile_between` в [`crate::level::scene::GameScene`]), так что наведение на врага даёт курсор атаки без Ctrl.
    pub hostile: bool,
    /// `e->vtable[7]` ([`CarrierTarget`]); `None`, когда сущности нет в реестре вовсе.
    pub carrier: Option<CarrierTarget>,
}

/// Что снимок `CursorDeviceImp` кадра нашёл под указателем, в порядке допроса посетителями: `entity()`, затем `hex()`, затем `name()`.
///
/// [`CursorTarget::Hex`] и [`CursorTarget::Named`] здесь исключают друг друга, хотя снимок оригинала мог бы нести оба флага; `hex()` проверяется ПЕРВЫМ (`0x573591`), ответ тот же для
/// любого состояния, которое даёт собственный выбор порта ([`crate::logic::pick::Pick`]: тело / гекс / промах).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorTarget {
    /// Ни сущности, ни гекса, ни имени: собственный ПРОМАХ трассы.
    Nothing,
    /// Ни сущности, ни гекса, но `device->name(&s)` ответил. `walkable` = `sub_5239C0(s)`: true → [`CursorManager::Move`], false → [`CursorManager::Use`]. `sub_5239C0` не решён (отчёт §11.3), вызывающих нет.
    Named { walkable: bool },
    /// `device->hex(nullptr)` ответил, и сущности нет.
    Hex,
    /// `device->entity()` ответил.
    Entity(EntityTarget),
}

/// `UsualCursorSelector::select` (`sub_56ED30`): три верхних гейта, затем посетитель.
///
/// ```text
/// 0x56ED43  call [eax+0x14]        ; device->widget(0)  -> 2 Menu
/// 0x56ED60  mov eax, [eax+0x30]    ; GameForm+0x30, the selection -> 5 Select when null
/// 0x56ED80  call [eax+0x10]        ; adviser->rotate()  -> 6 Rotate
/// 0x56ED95  mov [esi+8], 0         ; result = 0 (Null) unless the visitor writes one
/// 0x56EDA8  call [edx+0x10]        ; sel->accept(visitor)
/// ```
///
/// `selection == None` и есть `GameForm+0x30 == nullptr`; весь [`Selection`] — `Option`, потому что оригинал не может задать ни один из трёх вопросов без выбранной сущности.
#[must_use]
pub fn select_manager(
    over_ui: bool,
    selection: Option<Selection>,
    modifiers: Modifiers,
    target: CursorTarget,
) -> CursorManager {
    if over_ui {
        return CursorManager::Menu;
    }
    let Some(selection) = selection else {
        return CursorManager::Select;
    };
    if modifiers.rotate {
        return CursorManager::Rotate;
    }
    if selection.is_human {
        visit_human(selection, modifiers, target)
    } else {
        visit_vehicle(modifiers, target)
    }
}

/// Слот 3 EntityVisitor `UsualCursorSelector`, `sub_573360`: выбранный юнит — человек.
///
/// Порядок — порядок инструкций и важен: **каждый модификатор проверяется до классификации цели**, поэтому порт, классифицирующий первым, не достигнет `Treatment`, `Swap`, `Hack` или `Attack` от модификатора.
///
/// ```text
/// 0x573396  call 0x515EE0          ; seated in a vehicle?
/// 0x5733B2    cmp eax, 4           ;   ...cursor on our own side -> 5 Select
/// 0x5733BB    mov [edi+4], 8       ;   ...otherwise             -> 8 Landing
/// 0x5733DE  call [eax+0xC]         ; adviser->attack()  (Ctrl)
/// 0x5733E8    call 0x516A10(,0x20) ;   class-32 item in hand?
/// 0x5733ED    neg/sbb/and 3/add 7  ;   -> 10 Treatment, else 7 Attack
/// 0x573416  call [eax+0x14]        ; adviser->swap()    (G)   -> 11
/// 0x57343F  call [eax+4]           ; adviser->use_()    (Alt) -> 1
/// 0x573468  call [eax+8]           ; adviser->hack()    (H)   -> 3
/// 0x57348E  call [eax+4]           ; device->entity()
/// ```
///
/// Идиома `neg/sbb/and/add` — безветочное `has_item ? 10 : 7`: ненулевой `sub_516A10` ставит перенос, `sbb eax, eax` даёт `-1`, `and eax, 3` даёт `3`, `add eax, 7` даёт `10`.
#[must_use]
pub fn visit_human(
    selection: Selection,
    modifiers: Modifiers,
    target: CursorTarget,
) -> CursorManager {
    // `sub_515EE0`: эта ветка бьёт модификаторы, не наоборот.
    if selection.in_vehicle {
        return match target {
            CursorTarget::Entity(EntityTarget {
                side: TargetSide::Player,
                ..
            }) => CursorManager::Select,
            _ => CursorManager::Landing,
        };
    }
    if modifiers.attack {
        return if selection.holds_treatment_item {
            CursorManager::Treatment
        } else {
            CursorManager::Attack
        };
    }
    if modifiers.swap {
        return CursorManager::Swap;
    }
    if modifiers.use_ {
        return CursorManager::Use;
    }
    if modifiers.hack {
        return CursorManager::Hack;
    }
    match target {
        CursorTarget::Entity(entity) => {
            // `0x5734AE`: наведение на себя оставляет результат нулём, посетитель просто возвращается.
            if entity.is_selected {
                return CursorManager::Null;
            }
            // `0x5734BF`: sub_5767A0(sub_576080(sel, e)).
            if entity.hostile {
                return CursorManager::Attack;
            }
            if let Some(carrier) = entity.carrier {
                // `0x5734F9`: дружественный робот ВЫБИРАЕТСЯ, а не используется...
                if carrier.is_robot && carrier.side == TargetSide::Player {
                    return CursorManager::Select;
                }
                // `0x573532`/`0x573542`: ...а несущий груз предлагает курсор груза.
                if carrier.is_shipment && carrier.side_code & 0x0D != 0 {
                    return CursorManager::Shipment;
                }
            }
            // `0x573570`: lea ecx, [ecx*4 + 1] по `side == Player`.
            side_manager(entity.side)
        }
        // `0x573598`: `device->hex(nullptr)` спрашивается ДО имени.
        CursorTarget::Hex => CursorManager::Move,
        // `0x5735DF`: sub_5239C0(name) ? 4 : 1, `cmovne` по (1, 4).
        CursorTarget::Named { walkable } => {
            if walkable {
                CursorManager::Move
            } else {
                CursorManager::Use
            }
        }
        // Ни сущности, ни гекса, ни имени: результат остаётся нулём, которым его инициализировал `sub_56ED30`.
        CursorTarget::Nothing => CursorManager::Null,
    }
}

/// Слот 1 EntityVisitor `UsualCursorSelector`, `sub_573620`: выбранный юнит — ТЕХНИКА (или что угодно не человек).
///
/// Вдвое короче [`visit_human`] и никогда не предлагает `Use`, `Hack`, `Landing`, `Shipment`, `Treatment`, `Swap`: спрашивается только Ctrl, а сущность, не враждебная и не своей стороны,
/// оставляет результат `0` (техника ничего не «использует»).
///
/// ```text
/// 0x57362E  call [eax+0xC]   ; adviser->attack() -> 7
/// 0x573646  call [eax+4]     ; device->entity(); null -> 0x5736A0
/// 0x573661  cmp esi, eax     ; the selected one itself -> result stays 0
/// 0x573671  call 0x5767A0    ; hostile -> 7
/// 0x57368E  cmp eax, 4       ; own side -> 5, otherwise result stays 0
/// 0x5736AA  call [eax+0x10]  ; no entity: hex -> 4, otherwise 0
/// ```
#[must_use]
pub fn visit_vehicle(modifiers: Modifiers, target: CursorTarget) -> CursorManager {
    if modifiers.attack {
        return CursorManager::Attack;
    }
    match target {
        CursorTarget::Entity(entity) => {
            if entity.is_selected {
                CursorManager::Null
            } else if entity.hostile {
                CursorManager::Attack
            } else if entity.side == TargetSide::Player {
                CursorManager::Select
            } else {
                CursorManager::Null
            }
        }
        CursorTarget::Hex => CursorManager::Move,
        // В `sub_573620` вызова `device->name` нет вовсе: имя технике ничто.
        CursorTarget::Named { .. } | CursorTarget::Nothing => CursorManager::Null,
    }
}

/// `0x573568`..`0x573570`, безветочный хвост посетителя человека:
///
/// ```text
/// xor ecx, ecx
/// cmp eax, 4          ; sub_516670(e) == Side::Player
/// sete cl
/// lea ecx, [ecx*4 + 1]
/// ```
///
/// то есть `4 * (side == Player) + 1`: `5` (Select) для своей команды, `1` (Use) для остальных.
#[must_use]
pub fn side_manager(side: TargetSide) -> CursorManager {
    match side {
        TargetSide::Player => CursorManager::Select,
        TargetSide::Enemy | TargetSide::Other => CursorManager::Use,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUMAN: Selection = Selection {
        is_human: true,
        in_vehicle: false,
        holds_treatment_item: false,
    };
    const MEDIC: Selection = Selection {
        holds_treatment_item: true,
        ..HUMAN
    };
    const SEATED: Selection = Selection {
        in_vehicle: true,
        ..HUMAN
    };
    const VEHICLE: Selection = Selection {
        is_human: false,
        ..HUMAN
    };

    const NONE: Modifiers = Modifiers {
        use_: false,
        hack: false,
        attack: false,
        rotate: false,
        swap: false,
    };

    fn entity(is_selected: bool, side: TargetSide, hostile: bool) -> CursorTarget {
        CursorTarget::Entity(EntityTarget {
            is_selected,
            side,
            hostile,
            carrier: None,
        })
    }

    const SELF: CursorTarget = CursorTarget::Entity(EntityTarget {
        is_selected: true,
        side: TargetSide::Player,
        hostile: false,
        carrier: None,
    });
    const ENEMY: CursorTarget = CursorTarget::Entity(EntityTarget {
        is_selected: false,
        side: TargetSide::Enemy,
        hostile: true,
        carrier: None,
    });
    const FRIEND: CursorTarget = CursorTarget::Entity(EntityTarget {
        is_selected: false,
        side: TargetSide::Player,
        hostile: false,
        carrier: None,
    });
    const STRANGER: CursorTarget = CursorTarget::Entity(EntityTarget {
        is_selected: false,
        side: TargetSide::Other,
        hostile: false,
        carrier: None,
    });

    const EVERY_TARGET: [CursorTarget; 6] = [
        CursorTarget::Nothing,
        CursorTarget::Hex,
        CursorTarget::Named { walkable: true },
        SELF,
        ENEMY,
        FRIEND,
    ];

    #[test]
    fn the_array_is_thirteen_managers_and_the_index_is_the_originals_own() {
        assert_eq!(CursorManager::ALL.len(), 13);
        for (index, manager) in CursorManager::ALL.into_iter().enumerate() {
            assert_eq!(manager.index() as usize, index);
            assert_eq!(CursorManager::from_index(index as u8), Some(manager));
        }
        assert_eq!(CursorManager::from_index(13), None);
        // Индекс НОЛЬ, во что разрешается наведение на себя.
        assert_eq!(CursorManager::from_index(0), Some(CursorManager::Null));
    }

    #[test]
    fn over_the_ui_beats_everything_including_every_modifier() {
        let all = Modifiers {
            use_: true,
            hack: true,
            attack: true,
            rotate: true,
            swap: true,
        };
        for target in EVERY_TARGET {
            for selection in [None, Some(HUMAN), Some(VEHICLE)] {
                assert_eq!(
                    select_manager(true, selection, all, target),
                    CursorManager::Menu
                );
            }
        }
    }

    #[test]
    fn nothing_selected_beats_every_modifier_except_the_ui() {
        let all = Modifiers {
            use_: true,
            hack: true,
            attack: true,
            rotate: true,
            swap: true,
        };
        for target in EVERY_TARGET {
            assert_eq!(
                select_manager(false, None, all, target),
                CursorManager::Select,
                "GameForm+0x30 == nullptr is tested before the adviser"
            );
        }
    }

    #[test]
    fn shift_is_tested_before_the_visitor_runs_at_all() {
        let rotate = Modifiers {
            rotate: true,
            ..NONE
        };
        for target in EVERY_TARGET {
            for selection in [HUMAN, VEHICLE, SEATED, MEDIC] {
                assert_eq!(
                    select_manager(false, Some(selection), rotate, target),
                    CursorManager::Rotate,
                    "{selection:?} {target:?}"
                );
            }
        }
    }

    /// Регрессия, ради которой весь блок: с модификаторами достижимы все пять менеджеров, которые выбирает модификатор, и каждый бьёт классификацию цели.
    #[test]
    fn each_modifier_wins_over_whatever_the_cursor_is_on() {
        let cases = [
            (
                Modifiers {
                    attack: true,
                    ..NONE
                },
                HUMAN,
                CursorManager::Attack,
            ),
            (
                Modifiers {
                    attack: true,
                    ..NONE
                },
                MEDIC,
                CursorManager::Treatment,
            ),
            (Modifiers { swap: true, ..NONE }, HUMAN, CursorManager::Swap),
            (Modifiers { use_: true, ..NONE }, HUMAN, CursorManager::Use),
            (Modifiers { hack: true, ..NONE }, HUMAN, CursorManager::Hack),
        ];
        for (modifiers, selection, expected) in cases {
            for target in EVERY_TARGET {
                assert_eq!(
                    select_manager(false, Some(selection), modifiers, target),
                    expected,
                    "{modifiers:?} {target:?}"
                );
            }
        }
    }

    #[test]
    fn the_modifiers_are_tested_in_the_originals_own_order() {
        let all = Modifiers {
            use_: true,
            hack: true,
            attack: true,
            rotate: false,
            swap: true,
        };
        // Ctrl первым...
        assert_eq!(
            visit_human(HUMAN, all, CursorTarget::Hex),
            CursorManager::Attack
        );
        // ...затем G...
        let no_ctrl = Modifiers {
            attack: false,
            ..all
        };
        assert_eq!(
            visit_human(HUMAN, no_ctrl, CursorTarget::Hex),
            CursorManager::Swap
        );
        // ...затем Alt...
        let no_swap = Modifiers {
            swap: false,
            ..no_ctrl
        };
        assert_eq!(
            visit_human(HUMAN, no_swap, CursorTarget::Hex),
            CursorManager::Use
        );
        // ...и H последним из пяти.
        let only_hack = Modifiers {
            use_: false,
            ..no_swap
        };
        assert_eq!(
            visit_human(HUMAN, only_hack, CursorTarget::Hex),
            CursorManager::Hack
        );
    }

    /// Посадка в машину перекрывает модификаторы, не наоборот.
    #[test]
    fn a_seated_body_offers_landing_over_every_modifier() {
        let all = Modifiers {
            use_: true,
            hack: true,
            attack: true,
            rotate: false,
            swap: true,
        };
        for target in [CursorTarget::Nothing, CursorTarget::Hex, ENEMY, STRANGER] {
            assert_eq!(
                visit_human(SEATED, all, target),
                CursorManager::Landing,
                "{target:?}"
            );
        }
        // ...кроме курсора на своей СТОРОНЕ: тогда Select. Гейт `sub_516670(e) == 4` и ничего больше (байты `0x573396`):
        //
        // ```text
        // 0x573396  call 0x515EE0          ; seated?
        // 0x57339D  je   0x5733D6          ;   no -> the ordinary chain
        // 0x5733A4  call [eax+4]           ; device->entity()
        // 0x5733A9  je   0x5733BB          ;   nothing under the cursor -> 8 Landing
        // 0x5733AD  call 0x516670          ; side of that entity
        // 0x5733B2  cmp  eax, 4
        // 0x5733B5  je   0x57350E          ;   our own side -> 5 Select
        // 0x5733BB  mov  [edi+4], 8        ;   otherwise    -> 8 Landing
        // ```
        //
        // `is_selected` не участвует, так что сам ВЫБРАННЫЙ берёт ту же ветку, что любой союзник: `cmp eax, 4` — тест стороны, не тождества.
        for target in [FRIEND, SELF] {
            assert_eq!(
                visit_human(SEATED, all, target),
                CursorManager::Select,
                "{target:?}"
            );
        }
    }

    #[test]
    fn the_bare_target_classification_is_unchanged_from_before() {
        assert_eq!(visit_human(HUMAN, NONE, SELF), CursorManager::Null);
        assert_eq!(visit_human(HUMAN, NONE, ENEMY), CursorManager::Attack);
        assert_eq!(visit_human(HUMAN, NONE, FRIEND), CursorManager::Select);
        assert_eq!(visit_human(HUMAN, NONE, STRANGER), CursorManager::Use);
        assert_eq!(
            visit_human(HUMAN, NONE, CursorTarget::Hex),
            CursorManager::Move
        );
    }

    /// Без сущности и гекса оригинал спрашивает ИМЯ, и только его отсутствие — `Null`.
    #[test]
    fn a_named_object_is_move_or_use_and_only_a_nameless_miss_is_null() {
        assert_eq!(
            visit_human(HUMAN, NONE, CursorTarget::Named { walkable: true }),
            CursorManager::Move
        );
        assert_eq!(
            visit_human(HUMAN, NONE, CursorTarget::Named { walkable: false }),
            CursorManager::Use
        );
        assert_eq!(
            visit_human(HUMAN, NONE, CursorTarget::Nothing),
            CursorManager::Null
        );
    }

    #[test]
    fn a_friendly_robot_carrier_is_selected_and_a_shipment_one_offers_the_cargo_cursor() {
        let carried = |is_robot, is_shipment, side, side_code| {
            CursorTarget::Entity(EntityTarget {
                is_selected: false,
                side: TargetSide::Other,
                hostile: false,
                carrier: Some(CarrierTarget {
                    is_robot,
                    is_shipment,
                    side,
                    side_code,
                }),
            })
        };
        assert_eq!(
            visit_human(HUMAN, NONE, carried(true, false, TargetSide::Player, 4)),
            CursorManager::Select
        );
        // Робот чужой стороны проваливается в хвост `4 * (side == Player) + 1`.
        assert_eq!(
            visit_human(HUMAN, NONE, carried(true, false, TargetSide::Other, 1)),
            CursorManager::Use
        );
        assert_eq!(
            visit_human(HUMAN, NONE, carried(false, true, TargetSide::Other, 1)),
            CursorManager::Shipment,
            "1 & 0xD != 0"
        );
        // `test al, 0xD`: у кода стороны 2 нет общих битов с маской.
        assert_eq!(
            visit_human(HUMAN, NONE, carried(false, true, TargetSide::Other, 2)),
            CursorManager::Use
        );
    }

    #[test]
    fn a_selected_vehicle_offers_a_much_shorter_menu() {
        // Ctrl по-прежнему атакует...
        assert_eq!(
            visit_vehicle(
                Modifiers {
                    attack: true,
                    ..NONE
                },
                CursorTarget::Nothing
            ),
            CursorManager::Attack
        );
        // ...а остальные четыре модификатора не спрашиваются вовсе.
        for modifiers in [
            Modifiers { use_: true, ..NONE },
            Modifiers { hack: true, ..NONE },
            Modifiers { swap: true, ..NONE },
        ] {
            assert_eq!(
                visit_vehicle(modifiers, CursorTarget::Hex),
                CursorManager::Move,
                "{modifiers:?}"
            );
        }
        assert_eq!(visit_vehicle(NONE, SELF), CursorManager::Null);
        assert_eq!(visit_vehicle(NONE, ENEMY), CursorManager::Attack);
        assert_eq!(visit_vehicle(NONE, FRIEND), CursorManager::Select);
        // Единственное настоящее отличие от цепочки человека: чужой здесь НЕ `Use`.
        assert_eq!(visit_vehicle(NONE, STRANGER), CursorManager::Null);
        assert_eq!(
            visit_vehicle(NONE, CursorTarget::Named { walkable: true }),
            CursorManager::Null,
            "sub_573620 never calls device->name"
        );
    }

    /// ОТСТУПЛЕНИЕ: Cmd/Win — второй физический источник `use_`; оригинал читает только Alt (`sub_56DCE0`), Wine на macOS доставляет Cmd как `VK_MENU`.
    #[test]
    fn cmd_is_a_second_physical_source_of_use_and_of_nothing_else() {
        let held = HeldKeys {
            logo: true,
            ..HeldKeys::default()
        };
        let modifiers = adviser(held, StickyModes::default());
        assert!(modifiers.use_, "Cmd держит use_, как Alt");
        assert!(!modifiers.hack && !modifiers.attack && !modifiers.rotate && !modifiers.swap);
        // В цепочке выбора это тот же Use: над ЛЮБЫМ гексом, не только над объектом.
        assert_eq!(
            select_manager(false, Some(HUMAN), modifiers, CursorTarget::Hex),
            CursorManager::Use
        );
    }

    #[test]
    fn the_adviser_ors_the_held_key_with_the_hud_mode_button() {
        let nothing = StickyModes::default();
        assert_eq!(adviser(HeldKeys::default(), nothing), Modifiers::default());

        let held = HeldKeys {
            alt: true,
            logo: false,
            ctrl: true,
            shift: true,
            hack: true,
            swap: true,
        };
        assert_eq!(
            adviser(held, nothing),
            Modifiers {
                use_: true,
                hack: true,
                attack: true,
                rotate: true,
                swap: true,
            }
        );

        // Липкой половине нужны И бит, И выбранное тело, которое может действовать.
        let armed = StickyModes {
            bits: STICKY_USE | STICKY_HACK | STICKY_ATTACK,
            selected_can_act: true,
        };
        assert_eq!(
            adviser(HeldKeys::default(), armed),
            Modifiers {
                use_: true,
                hack: true,
                attack: true,
                // У этих двух кнопки HUD нет вовсе.
                rotate: false,
                swap: false,
            }
        );
        let idle = StickyModes {
            selected_can_act: false,
            ..armed
        };
        assert_eq!(adviser(HeldKeys::default(), idle), Modifiers::default());
    }

    /// Режим взлома — МОДИФИКАТОР, не перекрытие: он уступает UI, «ничего не выбрано», Shift, посадке в машину, Ctrl и G.
    #[test]
    fn the_hack_mode_bit_loses_to_everything_that_is_tested_before_it() {
        let hack = adviser(
            HeldKeys::default(),
            StickyModes {
                bits: STICKY_HACK,
                selected_can_act: true,
            },
        );
        assert!(hack.hack);
        assert_eq!(
            select_manager(true, Some(HUMAN), hack, CursorTarget::Hex),
            CursorManager::Menu
        );
        assert_eq!(
            select_manager(false, None, hack, CursorTarget::Hex),
            CursorManager::Select
        );
        assert_eq!(
            select_manager(
                false,
                Some(HUMAN),
                Modifiers {
                    rotate: true,
                    ..hack
                },
                CursorTarget::Hex
            ),
            CursorManager::Rotate
        );
        assert_eq!(
            select_manager(false, Some(SEATED), hack, CursorTarget::Hex),
            CursorManager::Landing
        );
        assert_eq!(
            select_manager(
                false,
                Some(HUMAN),
                Modifiers {
                    attack: true,
                    ..hack
                },
                CursorTarget::Hex
            ),
            CursorManager::Attack
        );
        // ...и с убранными всеми ими наконец побеждает.
        assert_eq!(
            select_manager(false, Some(HUMAN), hack, CursorTarget::Hex),
            CursorManager::Hack
        );
        // Техника не взламывает, что бы ни говорил бит.
        assert_eq!(
            select_manager(false, Some(VEHICLE), hack, CursorTarget::Hex),
            CursorManager::Move
        );
    }

    #[test]
    fn every_manager_the_selector_can_produce_is_actually_produced_by_some_state() {
        let mut reached = std::collections::BTreeSet::new();
        let selections = [HUMAN, MEDIC, SEATED, VEHICLE];
        let carriers = [
            None,
            Some(CarrierTarget {
                is_robot: true,
                is_shipment: false,
                side: TargetSide::Player,
                side_code: 4,
            }),
            Some(CarrierTarget {
                is_robot: false,
                is_shipment: true,
                side: TargetSide::Other,
                side_code: 1,
            }),
        ];
        for over_ui in [false, true] {
            for selection in [None].into_iter().chain(selections.map(Some)) {
                for bits in 0..32u8 {
                    let modifiers = Modifiers {
                        use_: bits & 1 != 0,
                        hack: bits & 2 != 0,
                        attack: bits & 4 != 0,
                        rotate: bits & 8 != 0,
                        swap: bits & 16 != 0,
                    };
                    for carrier in carriers {
                        for target in [
                            CursorTarget::Nothing,
                            CursorTarget::Hex,
                            CursorTarget::Named { walkable: false },
                            CursorTarget::Entity(EntityTarget {
                                is_selected: false,
                                side: TargetSide::Other,
                                hostile: false,
                                carrier,
                            }),
                            entity(true, TargetSide::Player, false),
                            entity(false, TargetSide::Enemy, true),
                            entity(false, TargetSide::Player, false),
                        ] {
                            reached.insert(select_manager(over_ui, selection, modifiers, target));
                        }
                    }
                }
            }
        }
        let mut expected: std::collections::BTreeSet<CursorManager> =
            CursorManager::ALL.into_iter().collect();
        // Единственный индекс, который цепочка выбора не может произвести (док модуля).
        expected.remove(&CursorManager::Debug);
        assert_eq!(
            reached, expected,
            "twelve of the thirteen must be reachable"
        );
    }

    #[test]
    fn the_refusal_picture_is_the_universal_no_except_for_attack() {
        assert_eq!(
            CursorManager::Attack.refused_kind(),
            CursorKind::CannotAttack
        );
        for manager in CursorManager::ALL {
            if manager != CursorManager::Attack {
                assert_eq!(manager.refused_kind(), CursorKind::CannotMove);
            }
        }
        assert_eq!(
            CursorManager::Select.accepted_kind(),
            Some(CursorKind::Select)
        );
        assert_eq!(
            CursorManager::Move.accepted_kind(),
            CursorManager::Rotate.accepted_kind()
        );
        // `NullCursorMgr::test` — `xor al, al; ret`: принимающего состояния для отрисовки нет.
        assert_eq!(CursorManager::Null.accepted_kind(), None);
    }
}
