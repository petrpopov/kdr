//! Активность (`Activity`): объект, из которого на деле сделан ход.
//!
//! Узел, решивший идти, повернуться или стрелять, строит активность, отдаёт телу и уступает кадр;
//! она тикает каждый кадр и сама отвечает, играет ли ещё (на этом полоса прогресса, коды
//! прерываний, камера).
//!
//! # Контракт тика
//!
//! **Слот 1 — тик.** Вызывающий (`sub_5B8750`, `0x5B8757..0x5B8788`):
//!
//! ```text
//! mov ecx, [node+0x10]      ; the activity
//! push 1                    ; the tick's only argument
//! call [vtable+4]           ; SLOT 1
//! test al, al
//! jne  still_playing        ; non-zero: it is still playing, the frame is spent
//! ; zero: it finished --
//! call sub_559A40           ; detach the observer (node+0x20)
//! call [vtable+0] with 1    ; destructor WITH delete
//! mov  [node+0x10], 0
//! ```
//!
//! Интерфейс — один виртуальный `bool` ([`Activity`]); владелец удаляет на `false`. Иерархия:
//! `Activity` (слот 0 dtor, слот 1 чисто виртуальный) -> `BaseActivity` (слот 2) -> десять (дамп
//! RTTI):
//!
//! | class | vtable | tick |
//! |---|---|---|
//! | `MoveActivity` | `0x697E8C` | `sub_5BB8B0` |
//! | `ShootActivity` | `0x697ED4` | `sub_5BBE30` |
//! | `RotateActivity` | `0x697F50` | `sub_5BCBC0` |
//! | `ThrowActivity` | `0x697F38` | `sub_5BC8F0` |
//! | `UseActivity` | `0x697E64` | `sub_5BB470` |
//! | `LandingActivity` | `0x697F60` | `sub_5BCFE0` |
//! | `ShipmentActivity` | `0x697F70` | `sub_5BD230` |
//! | `PoL::MultiMoveActivity` | `0x697F80` | `sub_5BD7A0` |
//! | `PoL::ParMoveActivity` | `0x6981EC` | `sub_5C1520` |
//! | `ActivityStatusSender` | `0x6981E0` | `sub_5C12B0` |
//!
//! # Камера не запрещает игру
//!
//! `sub_5AD870` собирает цепочку декораторов и спрашивает у `AIUtilsDetail::CameramanImp`
//! (`sub_52B850`) объект фокуса (пятый аргумент ctor `sub_5BB5D0`; Hex-Rays потерял `this`).
//! Фабрика (`sub_52AB50`) отдаёт `nullptr`, когда матчер скрытого движения отказывает: ctor лишь
//! пропускает слот 2 фокуса, камеры у активности нет ([`camera_focus`]). Ускорение хода ИИ даёт НЕ камера, а сами действия: мувер `sub_4507D0` проходит путь за кадр, если тело не нарисовано или мир не рисуется (`byte_70BC94`),
//! поворот `sub_4492B0` и фазы действий `sub_448B40` заканчиваются сразу при тех же условиях (`GameScene::advance_active_movement`, `turn_step`, `body_acts_instantly`); «догоняющих шагов» порта больше нет.

/// Насколько близко к желаемому углу должен стоять корпус, чтобы оригинал перестал поворачиваться и действовал.
///
/// Байты: VA `0x7088D0` = `50 77 d6 3d` = `0.104_719_76` = π/30 = 6°. `thinkAttack` проверяет `fabs(wanted - current) < this`
/// перед выстрелом, иначе ставит `RotateActivity`; `thinkLookRound` по нему решает, что ход обзора кончился.
pub const AIM_EPSILON: f32 = 0.104_719_76;

/// Первое плечо трёхшагового обзора, добавляется к направлению тела в начале; VA `0x69609C` = `92 0a 06 40` = 2π/3 = 120°.
pub const SWEEP_FIRST_LEG: f32 = 2.094_395_2;

/// Второе плечо, добавляется к ЗАПОМНЕННОМУ начальному углу (не к результату первого): 4π/3 = 240°. Третье возвращает к запомненному, поэтому обзор три плеча, а не четыре.
pub const SWEEP_SECOND_LEG: f32 = 4.188_790_3;

/// Как далеко `FixedEnemyNode` сообщает соседям, что увидел врага.
///
/// Байты: VA `0x697C20` = `00 00 08 42` = `34.0`. `thinkBase` передаёт его `sub_596A40`, который обходит соседние узлы,
/// меряет евклидово 3D-расстояние и зовёт слот 9 соседа («моя команда засекла врага!»). Это дальность ТРЕВОГИ, не патруля и не зрения.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const ALERT_RADIUS_FIXED: f32 = crate::logic::ai_node::AI_ALERT_RANGE_FIXED;

/// Та же дальность тревоги для `PatrolEnemyNode`; байты: VA `0x697C30` = `00 00 b0 41` = `22.0`.
///
/// Это не «как далеко патрулирующий ищет следующую точку»: точка патруля — равномерно случайная клетка из ограниченного
/// очками хода поля проходимости, радиус не участвует (`thinkPatrol`, `crate::logic::ai_turn::AiSide::patrol_step`).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const ALERT_RADIUS_PATROL: f32 = crate::logic::ai_node::AI_ALERT_RANGE_ASSAULT;

/// Слово флагов, которое `thinkBase`/`thinkAttack`/`thinkPatrol` передают `sub_5AD870` для обычной ходьбы.
/// Биты — переключатели декораторов этой функции (разведка `0x5AD870`): `0x200 | 0x100 | 0x80 | 0x20 | 0x4 | 0x2 | 0x1`.
pub const MASK_MOVE: u32 = 0x3A7;

/// Ход к ЗАПОМНЕННОЙ позиции врага (ветка состояния 7 `thinkBase`): `0x200 | 0x20 | 0x4 | 0x2 | 0x1`.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub const MASK_MOVE_REMEMBERED: u32 = 0x227;

/// Слово флагов, которое обработчики приказов ИГРОКА передают `sub_5AD870` для ходьбы.
///
/// {ДИЗ} все 32 вызова `sub_5AD870` дизассемблированы; `0x8FBB` ровно в трёх (`0x568426`,
/// `0x5685EA`, `0x5686D6`: слот 1 `ActionManager`, `EntityMoveManager` `sub_568480`, общая
/// `sub_5683A0`, `sub_568640`). У слов ИИ (`0x3A7`, `0x227`, `0x27`, `0x47`, `0x42`) нет
/// [`DRV_PATH_SHOW`].
pub const MASK_MOVE_PLAYER: u32 = 0x8FBB;

/// Бит декоратора `sub_5AD870` для `PathShowDrv`, владельца слоя гексов 0 (`path_grid`).
///
/// Гейт {ДИЗ} `0x5AD99C`: `test bl, 0x10` / `je 0x5AD9D1`, на взятой стороне `operator new(0x18)` + `call 0x5C0190` = `PathShowDrv::ctor`.
/// `sub_5AD870` безусловно кончается `sub_5BB5D0` (`MoveActivity::ctor`), так что этот бит — вся разница между ходьбой,
/// зажигающей серый маршрут, и без него; порт держит его аргументом своего конструктора движителя.
pub const DRV_PATH_SHOW: u32 = 0x10;

/// Бит декоратора `sub_5AD870` для `PassDrv` — ходьба СКВОЗЬ опасную землю.
///
/// {ДИЗ} `0x5AD95D`: `test bl, 0x20` / `or eax, 6` — режим 6; `PassDrv::ctor` (`sub_5BEF60`) делает
/// бит 4 (`test al, 4`), тик `sub_5BF2B0` бьёт пламенем каждый 5-й шаг только при нём. Несут все
/// ходячие слова (у поворота `0x187`, `0x87` нет, маршрута нет).
pub const DRV_ZONE_DAMAGE: u32 = 0x20;

/// Бит декоратора `sub_5AD870` для `UpdateMPDrv` — единственный класс, снимающий очки хода с тела;
/// без бита ход не тратит очков.
///
/// {ДИЗ} гейт `0x5AD9D1 test bl, 1` / `je 0x5ADA3E`, `operator new(0x14)` + `call 0x5BF9C0`;
/// vftable `0x5BF9DC` → `0x698074`, `0x5BF9E2` → `0x698088`. Слот 1 (`sub_5BFA50`) читает `+64`
/// движителя (`sub_5164F0`), пишет `sub_518E70`; слот 3 (`sub_5BFA20`):
/// `sub_518DF0(sub_516680(mover), -price)` = [`crate::logic::movepoints::spend_mp`] + событие
/// `0x0A`.
pub const DRV_UPDATE_MP: u32 = 0x1;

/// Бит декоратора `sub_5AD870` для `MPLimitDrv`: отказ в ходе, который тело не оплатит (причина
/// `7`); зависит от боя (`sub_5C3800`).
///
/// {ДИЗ} `0x5ADA73 test bl, 4` / `je 0x5ADAA6` гейтит `call 0x5BF7C0` (vftable `0x5BF7D6` →
/// `0x69804C`, `0x5BF7DC` → `0x698060`). У слова игрока бита НЕТ (`0x8FBB & 4 == 0`), у ИИ есть
/// (`0x3A7`, `0x227`, `0x47`, `0x27`; `sub_5BF8E0`): обратен [`DRV_STEP_LIMIT`].
pub const DRV_MP_LIMIT: u32 = 0x4;

/// Бит декоратора `sub_5AD870` для `StepLimitDrv`: можно ли войти в ЕЩЁ один гекс (причина `6`),
/// без боевого гейта.
///
/// {ДИЗ} `0x5ADAA6 test bl, 8` / `je 0x5ADAEF` гейтит `call 0x5C03A0` (vftable
/// `0x6980F8`/`0x69810C`). Гейт первого шага `sub_5BB8B0` спрашивает слот 2 (`sub_5C03E0` →
/// `sub_581A90` = [`crate::logic::movepoints::hex_budget`]), `sub_5BBA40` — после каждого гекса.
/// Несёт только слово ИГРОКА (`0x8FBB`); ИИ — [`DRV_MP_LIMIT`].
pub const DRV_STEP_LIMIT: u32 = 0x8;

/// Объединение ограничителей очками хода — флаг для [`crate::logic::movement::MovingBody::start`].
///
/// ОТСТУПЛЕНИЕ: [`DRV_STEP_LIMIT`] (причина `6`) и [`DRV_MP_LIMIT`] (причина `7`, только в бою,
/// `sub_5C3800`) схлопнуты в один тест `hex_budget`; разведка `sub_5BF8E0` (маршрут) против
/// `sub_5C03E0` (шаг) не сделана. У скриптового слова нет ни одного.
pub const DRV_MOVE_POINT_LIMITERS: u32 = DRV_MP_LIMIT | DRV_STEP_LIMIT;

/// Два бита декораторов `sub_5AD870` — драйверы, ПРЕРЫВАЮЩИЕ ходьбу при новом враге в поле зрения.
///
/// `0x100` — `OpponentViewDrv` (`sub_5C0CF0`, [ДИЗ 0x5AD870: (a3 & 0x100) != 0` → `operator
/// new(0x24)` + `call 0x5C0CF0`]`; через `sub_5AD6D0` на командный vismap `sub_52BB60` для команды
/// 4); `0x200` — `ReactionDrv` (`sub_5BFA80`, [ДИЗ 0x5AD870: (a3 & 0x200) != 0` → `operator
/// new(0x34)` + `call 0x5BFA80`]`; три `sub_514900` на коды шины 1/5/6, `sub_5ACAE0`). Оба
/// ОТКАЗЫВАЮТ в слоте 2 («можно ли войти в следующий гекс»), пока множество новых врагов непусто
/// (`sub_5C0F20` / `sub_5BFE10`); спрашивает `sub_5BBA40` после каждого гекса (проверка НА КАЖДЫЙ
/// ГЕКС, `sub_5BB8B0`/`sub_5BBA40`), тело паркуется. Оба несут все слова КРОМЕ скриптового
/// (`0x8FBB`, `0x3A7`, `0x227` имеют `0x100|0x200`; `0x80020` [`MASK_MOVE_SCRIPT`] нет: ходьба
/// катсцены не прерывается).
pub const DRV_SPOT_INTERRUPT: u32 = 0x100 | 0x200;

/// Бит `sub_5AD870`, включающий СООБЩЕНИЕ о замеченном враге: `{ДИЗ 0x5AD870: (a3 & 0x100) != 0 && (a3 & 0x8000) != 0 → mode 2}` — режим
/// в ctor `OpponentViewDrv`; обработчик vismap драйвера шлёт сообщение только при бите 2 режима (`{ДИЗ sub_5C0FF0: if ((mode & 2) != 0)}`
/// строит строку `"enemy_spotted"` и зовёт `sub_56E350`). Таблица строк резолвит ключ в `"%s: обнаружен враг!!!"` ({ДАН}
/// `Scripts/Logic/str_res.txt`), `%s` — имя самого ХОДОКА (`+32` драйвера). Из ходячих слов бит несёт только слово ИГРОКА
/// (`0x8FBB & 0x8000 != 0`): патруль врага останавливается молча, ходьба вашего бойца идёт с сообщением.
pub const DRV_SPOT_MESSAGE: u32 = 0x8000;

/// Бит декоратора `sub_5AD870` для `DecAccuracyDrv`: штраф за БЕГ после завершённой ходьбы.
///
/// Гейт фабрики: ЧЕЛОВЕК, слово несёт бит, режим бега (`GraphHuman+44 == 1`,
/// [`crate::logic::movepoints::Gait::Run`]). Драйвер (`sub_5C05B0`, vtable `0x698130`): слот 2
/// (`sub_5C0700`) считает ВОШЕДШИЕ гексы (шов `sub_5BBA40`), слот 1 (`sub_5C0720`) по завершении
/// (`a3 == 0`): `d = min(trunc((counter-1) * accuracy_fall_factor), effective_accuracy)`; `d` с
/// канала точности (`sub_518C80`, событие `0xF`) в долг восстановления `H[68]` (`sub_514120`),
/// ссылка на тело отвязывается (без двойного списания). Несёт `0x8FBB`; `0x3A7`, `0x227`, `0x80020`
/// нет; незавершённый бег не списывает.
pub const DRV_ACCURACY_FALL: u32 = 0x800;

/// Бит `0x400` слова фабрики — `FirstPhraseDrv` «первой фразы»; есть только у `game.exe` 1.8
/// ({ДИЗ `sub_4EEF80`}: `test 0x400` → `operator new(0x28)` + `sub_4E8150`). Из слов ходьбы его
/// несёт лишь слово игрока `0x8FBB`. У kdgame класса нет; порт включает драйвер по данным
/// (колонка `first`, [`crate::logic::first_phrase`]).
pub const DRV_FIRST_PHRASE: u32 = 0x400;

/// ПОСЛЕДНИЙ аргумент `sub_5AD870`, а не декоратор: `MoveActivity+76` (`sub_5BB5D0`: `*((_BYTE *)this + 76) = a6`, заполняется
/// `(mask & 0x80000) != 0`), флаг «принудительный ходок», выбирающий слот 7 сущности вместо слота 8.
///
/// Его ставит ровно один вызывающий: `PoL::MovePersonAct::start` (`0x633810`). Почему порт воспроизводит отсутствие флага,
/// а не защёлку за ним, см. `crate::level::scene::GameScene::start_move_along`.
pub const DRV_FORCED_MOVER: u32 = 0x8_0000;

/// Слово, которое `PoL::MovePersonAct::start` (`0x633810`) передаёт `sub_5AD870` для
/// `walk`/`run`/`crawl` и их `z`-форм.
///
/// `0x80020` = [`DRV_FORCED_MOVER`] плюс `0x20` (`PassDrv` в режим `6`, {ДИЗ} `0x5AD95D test bl,
/// 0x20` / `or eax, 6`). **Ни [`DRV_UPDATE_MP`], ни [`DRV_MP_LIMIT`], ни [`DRV_STEP_LIMIT`], ни
/// [`DRV_PATH_SHOW`]**: ничего не тратит, не получает отказа, идёт весь маршрут без серого пути.
pub const MASK_MOVE_SCRIPT: u32 = DRV_FORCED_MOVER | 0x20;

/// Ход обзора: `0x100 | 0x80 | 0x4 | 0x2 | 0x1`.
pub const MASK_ROTATE_SWEEP: u32 = 0x187;

/// Поворот на цель перед выстрелом: `0x80 | 0x4 | 0x2 | 0x1`.
pub const MASK_ROTATE_AIM: u32 = 0x87;

/// Слово Shift+click-поворота: слот 3 `EntityRotateManager` (`sub_568800`) передаёт `0x8187` в `sub_5ADFC0` как есть ({ДИЗ 0x568831}).
/// `0x187` — набор декораторов обзора ([`MASK_ROTATE_SWEEP`]) плюс бит `0x8000` неизвестного смысла (тот же бит, что отличает
/// [`MASK_SHOOT_PLAYER`] от [`MASK_SHOOT_AI`]); бит `0` оплачивает поворот.
pub const MASK_ROTATE_CLICK: u32 = 0x8187;

/// Слово, которое ИИ передаёт `sub_5AE2E0` для «стрелять в сущность id»: `sub_5B7360` (единственная команда, которой
/// `sub_5A80B0`/`sub_5A9000`/`sub_5AB170` атакуют тело) строит `0x17087`. В отличие от масок хода это собственный пульт `sub_5AE2E0`, не
/// `sub_5AD870`: `0x1 | 0x2 | 0x80` — три декоратора `Drv`, `0x1000` переводит флаг менеджера `25` в `59`, `0x2000`/`0x4000` подключают
/// наблюдатель цели и уведомитель выстрела, `0x10000` ставит бит `4` менеджера.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const MASK_SHOOT_AI: u32 = crate::logic::shoot_activity::MASK_SHOOT_ENTITY;

/// То же слово на пути ИГРОКА: `GameFormDetail::EntityShootManager` (`sub_567BC0`) передаёт `0x1F083`.
///
/// Различаются двумя битами (`0x17087 ^ 0x1F083 == 0x8004`): у игрока `0x8000`, у ИИ `0x4`. Ни тот ни другой не встречается в
/// восстановленном пульте `sub_5AE2E0`, что они украшают, неизвестно; слова записаны как есть, а не сплавлены.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const MASK_SHOOT_PLAYER: u32 = 0x1_F083;

/// ГРАЖДАНИН разворачивается на направление точки маршрута, которой достиг: `sub_598A00` с `sub_5AE170(body, facing, 3)`, `0x2 | 0x1`.
/// Самая узкая маска поворота порта: бит `0` ОПЛАЧИВАЕТ поворот, а боевые декораторы (`0x80`, `0x100`) не добавлены.
pub const MASK_ROTATE_CIVILIAN: u32 = 0x3;

/// `sub_5B7EC0`: нормализатор угла, через который идёт каждый угол ИИ перед сравнением: `fmod(a, 2*pi)` плюс `2*pi`, если ВХОД был
/// отрицателен; результат в `[0, 2*pi)`, как принято в [`crate::logic::movement`].
#[must_use]
pub fn normalize_angle(angle: f32) -> f32 {
    let two_pi = core::f32::consts::TAU;
    let m = angle % two_pi;
    if angle < 0.0 {
        m + two_pi
    } else {
        m
    }
}

/// Повёрнуто ли тело на желаемый угол достаточно близко, чтобы действовать?
///
/// `thinkAttack` и `thinkLookRound` сравнивают **обычную абсолютную разность двух нормализованных
/// углов**, не кратчайшую дугу:
///
/// ```text
/// if ( fabs(*((float *)this + 15) - normalize(current_facing)) < dword_7088D0 )
/// ```
///
/// Странность воспроизведена намеренно: операнды в `[0, 2*pi)` ([`normalize_angle`]), тело с
/// `6.28`, желающее `0.01`, считает себя НЕ наведённым (цена кадр); кратчайшая дуга была бы
/// молчаливой починкой движка.
#[must_use]
pub fn is_turned_onto(current_facing: f32, wanted: f32) -> bool {
    (normalize_angle(wanted) - normalize_angle(current_facing)).abs() < AIM_EPSILON
}

/// Собственный гейт прицеливания `ShootActivity`: три градуса, не шесть, и другой тест.
///
/// `sub_547630` — хвостовой `jmp` в слот 23 (`mov eax,[eax+0x5c]`) = `sub_446EC0`; «поле, которое
/// никто не нашёл» — артефакт Hex-Rays:
///
/// ```text
/// 0x446F6F  movsd xmm0, qword ptr [0x6849e0]   ; the threshold, as a DOUBLE
/// 0x446F7C  call  0x63FFF0                     ; cos
/// 0x446F95  cvtsd2ss xmm0, xmm0
/// 0x446FAD  comiss xmm0, xmm2                  ; cos(threshold) vs the dot product
/// 0x446FB0  seta  al                           ; -> "still needs turning"
/// ```
///
/// `0x6849E0` = `0.05235987901687622` = π/60 = 3° (`.rdata`, без писателей: литерал). Отличия от
/// [`is_turned_onto`]: `sub_446EC0` сравнивает `cos(3°)`, а не 6° (`0x7088D0` = π/30 — гейт
/// `thinkAttack`; этот решает, когда УЖЕ поставленный выстрел перестаёт вертеть тело), и скалярное
/// произведение единичных направлений (обернуться не может; `cos(wanted - current)`, без векторов —
/// нет лишнего округления). Возвращает «наведено» = ОТРИЦАНИЕ ответа слота 23 (оригинал инвертирует
/// у вызывающего).
#[must_use]
// Отрицание и есть инструкция: `comiss; seta` даёт `0` на НЕУПОРЯДОЧЕННЫХ операндах, так что NaN в произведении ведёт слот 23 к
// ответу «поворот не нужен»; `!(a > b)` воспроизводит это, `dot >= threshold` ответил бы наоборот (как `!(x > 0.0)` в `crate::logic::options::quantize`).
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn is_shot_aligned(current_facing: f32, wanted: f32) -> bool {
    // `movsd [0x6849E0]` -> `call cos` -> `cvtsd2ss`: косинус берётся в DOUBLE и сужается потом.
    let threshold = SHOT_ALIGN_RADIANS.cos() as f32;
    let dot = (wanted - current_facing).cos();
    // `comiss cos(threshold), dot; seta` говорит «ещё нужен поворот», когда косинус БОЛЬШЕ, то есть угол шире порога; «наведено» — дополнение.
    !(threshold > dot)
}

/// π/60 = 3 градуса: `0x6849E0`, `double` в `.rdata` ([`is_shot_aligned`]).
pub const SHOT_ALIGN_RADIANS: f64 = 0.052_359_879_016_876_22;

/// Фаза прогресса узла: поле оригинала `+0x0C`. Значения оригинала, прочитаны через `thinkBase`, `thinkAttack` и `thinkPatrol`;
/// [`Self::Spent`] = `3` проверяет `sub_5B8160` (`0x5B8160..0x5B81A4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum TurnPhase {
    /// `0`: ничего не заявлено; `sub_5B8750` пишет это при вызове без указателя `done`.
    #[default]
    Clear = 0,
    /// `1`: ход только начат; `thinkAttack`, прочитав это, чистит список игнорирования, так что список живёт ровно ход.
    Started = 1,
    /// `2`: работа идёт: активность поставлена или решение принято и кадр отдан.
    Working = 2,
    /// `3`: ход доигран; значение, которое `sub_5B8160` превращает в долю `1.0` и флаг `done`.
    Spent = 3,
}

impl TurnPhase {
    /// Означает ли фаза, что узел доиграл ход: тест `sub_5B8160`.
    #[must_use]
    pub const fn is_spent(self) -> bool {
        matches!(self, Self::Spent)
    }
}

/// Почему узел прерван: поле оригинала `+0x24`, читается `switch` `thinkAttack`. Коды те, на которые тела состояний подписываются
/// через `sub_5AD6D0(node+0x20, code)` (разведка `0x5AD6D0`), `thinkAttack` печатает строку для каждого.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum Interrupt {
    /// `0`: ничего не ждёт; `thinkAttack` идёт в основное тело.
    #[default]
    None = 0,
    /// `1`: «нет линии огня - добавляем врага в список игнорирования»; цель в список игнорирования узла, решение принимается заново. Единственный код, чей обработчик перенаправляется в том же кадре.
    NoLineOfFire = 1,
    /// `4`: «сработала реакция или увидел нового врага»; список игнорирования чистится, фаза обратно в [`TurnPhase::Started`] (ход с начала).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    Reaction = 4,
    /// `5`: та же печатаемая строка и та же обработка, что у [`Self::Reaction`].
    NewEnemy = 5,
    /// `7`: «закончились мувпоинты»; фаза в [`TurnPhase::Spent`].
    OutOfMovePoints = 7,
}

impl Interrupt {
    /// Числовой код, как его передают `sub_5AD6D0` и хранит поле узла.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Код как его хранит оригинал, `None` для неиспользуемого значения.
    #[must_use]
    #[cfg(test)]
    pub const fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::None),
            1 => Some(Self::NoLineOfFire),
            4 => Some(Self::Reaction),
            5 => Some(Self::NewEnemy),
            7 => Some(Self::OutOfMovePoints),
            _ => None,
        }
    }

    /// Перезапускается ли обработчик в ТОМ ЖЕ кадре, а не отдаёт кадр: только [`Self::NoLineOfFire`], единственная ветка `thinkAttack`, возвращающая диспетчеру ненулевое.
    #[must_use]
    #[cfg(test)]
    pub const fn re_dispatches(self) -> bool {
        matches!(self, Self::NoLineOfFire)
    }
}

/// Строится ли объект фокуса камеры: слот 3 `CameramanImp`, `sub_52AB50`.
///
/// ```text
/// focus = nullptr;
/// if ( (cameraman+4 & 2) != 0                        // ordinary showing is enabled
///      || ( type(entity) == 4 && slot5 != 0
///           && mood_code(entity) != 0 ) )            // ...or the body is under a mood
///     if ( sub_5284D0(cameraman, entity) )           // the hidden-movement matcher
///         focus = new EntityFocus(entity);
/// ```
///
/// `show_enabled` — бит `2`, `mood_nonzero` — код паники/шока/берсерка, `mask_allows` — матчер
/// (`crate::logic::hidden_movement`); `None` активность не отменяет.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const fn camera_focus(show_enabled: bool, mood_nonzero: bool, mask_allows: bool) -> bool {
    (show_enabled || mood_nonzero) && mask_allows
}

/// Единственный виртуальный метод активности: слот 1 её vtable.
pub trait Activity {
    /// Один кадр: `true` — ещё играет, владелец держит; `false` — закончила, владелец ВЫБРАСЫВАЕТ (оригинал зовёт деструктор с флагом delete).
    fn tick(&mut self) -> bool;

    /// Какому из десяти классов оригинала соответствует: для логов и тестов.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn kind(&self) -> Kind;
}

/// Классы активностей оригинала, которые моделирует порт.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub enum Kind {
    /// `MoveActivity`, vtable `0x697E8C`.
    Move,
    /// `RotateActivity`, vtable `0x697F50`.
    Rotate,
    /// `ShootActivity`, vtable `0x697ED4`.
    Shoot,
    /// `ThrowActivity` (ctor `sub_5BC4A0`); vtable `0x697FC8` в tsv-разметке принадлежит МЕНЕДЖЕРУ GrenadeThrowManager, у активности своя.
    Throw,
}

impl Kind {
    /// Имя класса в движке.
    #[must_use]
    #[cfg(test)]
    pub const fn class_name(self) -> &'static str {
        match self {
            Self::Move => "MoveActivity",
            Self::Rotate => "RotateActivity",
            Self::Shoot => "ShootActivity",
            Self::Throw => "ThrowActivity",
        }
    }

    /// Слово флагов, которое узел передаёт `sub_5AD870` при постановке этого вида для обычного действия (константы `MASK_*`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const fn default_mask(self) -> u32 {
        match self {
            Self::Move => MASK_MOVE,
            Self::Rotate => MASK_ROTATE_SWEEP,
            // `ShootActivity` строится не цепочкой `sub_5AD870`, а `sub_5AE2E0`, чей пульт это слово ведёт; маска у неё всё равно есть: слово `sub_5B7360`, которым пользуется ИИ.
            Self::Shoot => MASK_SHOOT_AI,
            // Бросок тоже строит своя фабрика (`sub_5AE600`), не `sub_5AD870`; слово здесь её маска «метательного» (772 = 4|256|512), ради полноты карты.
            Self::Throw => 772,
        }
    }
}

/// Поле активности узла, `+0x10`, с правилами владения `sub_5B8750`.
#[derive(Default)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub struct ActivitySlot {
    current: Option<Box<dyn Activity>>,
}

impl core::fmt::Debug for ActivitySlot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ActivitySlot")
            .field("current", &self.current.as_ref().map(|a| a.kind()))
            .finish()
    }
}

impl ActivitySlot {
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn new() -> Self {
        Self { current: None }
    }

    /// Поставить активность, заменив прежнюю: так делают тела состояний (строят новую, меняют в поле, прежнюю освобождают:
    /// `if ( v9 != v10 && v10 != nullptr ) (**v10)(v10, 1);` в `thinkBase` и родственных).
    #[cfg(test)]
    pub fn queue(&mut self, activity: Box<dyn Activity>) {
        self.current = Some(activity);
    }

    /// Играет ли активность сейчас: «предыдущее действие занято» узла.
    #[must_use]
    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.current.is_some()
    }

    /// Что в очереди, если что-то есть.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn kind(&self) -> Option<Kind> {
        self.current.as_ref().map(|a| a.kind())
    }

    /// Один кадр первой ветки `sub_5B8750`: «кадр потрачен» — `true`, когда в очереди что-то было, в том числе в кадр завершения. Оригинал
    /// возвращает `1` из всей ветки и пишет `*done = 0` независимо от ответа тика, так что активность, кончающаяся в этом кадре,
    /// всё равно стоит узлу кадра; узел продолжит в следующем.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn tick(&mut self) -> bool {
        let Some(activity) = self.current.as_mut() else {
            return false;
        };
        if !activity.tick() {
            // Закончила: отвязана и удалена здесь, где идут `sub_559A40` + `dtor(1)`.
            self.current = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// Активность, отвечающая «ещё играет» заданное число раз и считающая тики.
    struct Counted {
        left: u32,
        ticks: Rc<Cell<u32>>,
        kind: Kind,
    }

    impl Activity for Counted {
        fn tick(&mut self) -> bool {
            self.ticks.set(self.ticks.get() + 1);
            if self.left == 0 {
                return false;
            }
            self.left -= 1;
            true
        }

        fn kind(&self) -> Kind {
            self.kind
        }
    }

    fn counted(left: u32, kind: Kind) -> (Box<dyn Activity>, Rc<Cell<u32>>) {
        let ticks = Rc::new(Cell::new(0));
        (
            Box::new(Counted {
                left,
                ticks: Rc::clone(&ticks),
                kind,
            }),
            ticks,
        )
    }

    #[test]
    fn an_empty_slot_does_not_spend_the_frame() {
        let mut slot = ActivitySlot::new();
        assert!(!slot.is_busy());
        assert!(!slot.tick());
        assert_eq!(slot.kind(), None);
    }

    #[test]
    fn a_playing_activity_spends_the_frame_and_is_kept() {
        let mut slot = ActivitySlot::new();
        let (activity, ticks) = counted(2, Kind::Move);
        slot.queue(activity);

        assert!(slot.tick());
        assert_eq!(ticks.get(), 1);
        assert!(slot.is_busy());
        assert_eq!(slot.kind(), Some(Kind::Move));
    }

    #[test]
    fn the_finishing_frame_is_still_spent_and_the_activity_is_dropped() {
        let mut slot = ActivitySlot::new();
        // `left = 0`: самый первый тик отвечает `false`.
        let (activity, ticks) = counted(0, Kind::Rotate);
        slot.queue(activity);

        // Кадр потрачен, хотя активность закончилась в нём: `sub_5B8750` возвращает `1` из всей ветки, не из ответа тика.
        assert!(slot.tick());
        assert_eq!(ticks.get(), 1);
        assert!(!slot.is_busy());

        // Следующий кадр свободен: слот пуст.
        assert!(!slot.tick());
        // Ровно один тик: сброшенная активность больше не тикает.
        assert_eq!(ticks.get(), 1);
    }

    #[test]
    fn queueing_replaces_and_the_old_one_stops_being_ticked() {
        let mut slot = ActivitySlot::new();
        let (first, first_ticks) = counted(10, Kind::Move);
        let (second, second_ticks) = counted(10, Kind::Shoot);
        slot.queue(first);
        slot.tick();
        assert_eq!(first_ticks.get(), 1);

        slot.queue(second);
        slot.tick();
        assert_eq!(second_ticks.get(), 1);
        // Замененная активность освобождена, не тикает рядом.
        assert_eq!(first_ticks.get(), 1);
        assert_eq!(slot.kind(), Some(Kind::Shoot));
    }

    #[test]
    fn a_two_frame_activity_is_ticked_exactly_three_times() {
        let mut slot = ActivitySlot::new();
        let (activity, ticks) = counted(2, Kind::Move);
        slot.queue(activity);

        // Два кадра «ещё играет», затем один «закончила».
        assert!(slot.tick());
        assert!(slot.tick());
        assert!(slot.tick());
        assert_eq!(ticks.get(), 3);
        assert!(!slot.is_busy());
    }

    #[test]
    fn the_camera_never_gates_the_activity_only_the_focus() {
        // Обычный показ включён и матчер согласен: фокус строится.
        assert!(camera_focus(true, false, true));
        // Матчер отказывает: фокуса нет...
        assert!(!camera_focus(true, false, false));
        // ...и отказывает настроенному телу так же: матчер внешний гейт.
        assert!(!camera_focus(false, true, false));
        // Показ выключен, но тело под настроением: вторая дизъюнкция `sub_52AB50`.
        assert!(camera_focus(false, true, true));
        // Ни то, ни другое: фокуса нет, хотя матчер разрешил бы.
        assert!(!camera_focus(false, false, true));
    }

    #[test]
    fn interrupt_codes_are_the_originals() {
        assert_eq!(Interrupt::None.code(), 0);
        assert_eq!(Interrupt::NoLineOfFire.code(), 1);
        assert_eq!(Interrupt::Reaction.code(), 4);
        assert_eq!(Interrupt::NewEnemy.code(), 5);
        assert_eq!(Interrupt::OutOfMovePoints.code(), 7);

        // Коды, которых оригинал не пишет, смысла не имеют (обе стороны пропуска).
        assert_eq!(Interrupt::from_code(2), None);
        assert_eq!(Interrupt::from_code(3), None);
        assert_eq!(Interrupt::from_code(6), None);
        assert_eq!(Interrupt::from_code(8), None);
        assert_eq!(Interrupt::from_code(1), Some(Interrupt::NoLineOfFire));
        assert_eq!(Interrupt::from_code(7), Some(Interrupt::OutOfMovePoints));
    }

    #[test]
    fn only_no_line_of_fire_re_dispatches() {
        assert!(Interrupt::NoLineOfFire.re_dispatches());
        assert!(!Interrupt::None.re_dispatches());
        assert!(!Interrupt::Reaction.re_dispatches());
        assert!(!Interrupt::NewEnemy.re_dispatches());
        assert!(!Interrupt::OutOfMovePoints.re_dispatches());
    }

    #[test]
    fn only_phase_three_is_spent() {
        assert_eq!(TurnPhase::Clear as i32, 0);
        assert_eq!(TurnPhase::Started as i32, 1);
        assert_eq!(TurnPhase::Working as i32, 2);
        assert_eq!(TurnPhase::Spent as i32, 3);

        assert!(TurnPhase::Spent.is_spent());
        // Обе соседние границы, чтобы мутант с `>= 2` или `>= 4` умер.
        assert!(!TurnPhase::Working.is_spent());
        assert!(!TurnPhase::Started.is_spent());
        assert!(!TurnPhase::Clear.is_spent());
        assert_eq!(TurnPhase::default(), TurnPhase::Clear);
    }

    #[test]
    fn the_constants_are_the_bytes_read_out_of_the_image() {
        // VA 0x7088D0 = 50 77 d6 3d
        assert_eq!(AIM_EPSILON.to_bits(), 0x3DD6_7750);
        // VA 0x69609C = 92 0a 06 40
        assert_eq!(SWEEP_FIRST_LEG.to_bits(), 0x4006_0A92);
        // VA 0x697C20 = 00 00 08 42
        assert_eq!(ALERT_RADIUS_FIXED.to_bits(), 0x4208_0000);
        // VA 0x697C30 = 00 00 b0 41
        assert_eq!(ALERT_RADIUS_PATROL.to_bits(), 0x41B0_0000);

        // ...и это те углы, что заявлены.
        assert!((AIM_EPSILON - core::f32::consts::PI / 30.0).abs() < 1e-7);
        assert!((SWEEP_FIRST_LEG - 2.0 * core::f32::consts::PI / 3.0).abs() < 1e-6);
        assert!((SWEEP_SECOND_LEG - 4.0 * core::f32::consts::PI / 3.0).abs() < 1e-6);
    }

    /// ≙ sub_5b7ec0.
    #[test]
    fn the_activity_normalizer_matches_the_original() {
        // Положительный остаётся.
        assert_eq!(normalize_angle(0.0), 0.0);
        assert!((normalize_angle(1.0) - 1.0).abs() < 1e-6);
        // Выше полного оборота сворачивается.
        let two_pi = core::f32::consts::TAU;
        assert!((normalize_angle(two_pi + 0.5) - 0.5).abs() < 1e-5);
        // Отрицательный получает ОДИН `+2*pi` по знаку ВХОДА, диапазон [0, 2pi).
        assert!((normalize_angle(-0.5) - (two_pi - 0.5)).abs() < 1e-5);
        assert!(normalize_angle(-0.5) > 0.0);
    }

    #[test]
    fn the_aim_test_is_an_absolute_difference_and_keeps_the_shipped_quirk() {
        // Точно и чуть внутри окна в 6 градусов с обеих сторон.
        assert!(is_turned_onto(1.0, 1.0));
        assert!(is_turned_onto(1.0, 1.0 + AIM_EPSILON * 0.99));
        assert!(is_turned_onto(1.0, 1.0 - AIM_EPSILON * 0.99));
        // Обе стороны границы: сравнение строгое `<`.
        assert!(!is_turned_onto(1.0, 1.0 + AIM_EPSILON));
        assert!(!is_turned_onto(1.0, 1.0 + AIM_EPSILON * 1.01));

        // ПРИЧУДА: расстояние сотая радиана, но по разные стороны нуля; реальный зазор 0.02, движок читает 6.26 и говорит «не наведён».
        let two_pi = core::f32::consts::TAU;
        assert!(!is_turned_onto(two_pi - 0.01, 0.01));
        // Кратчайшая дуга ответила бы `true`; отвергнутое чтение названо, чтобы «починка» упала на этом тесте.
        let shortest = {
            let d = (0.01_f32 - (two_pi - 0.01)).rem_euclid(two_pi);
            d.min(two_pi - d)
        };
        assert!(shortest < AIM_EPSILON);
    }

    /// Гейт выстрела — ДРУГОЙ тест, чем гейт ИИ: три градуса, не шесть, скалярное произведение, не разность углов.
    #[test]
    fn the_shot_gate_is_three_degrees_and_cannot_wrap() {
        let three_degrees = (3.0_f32).to_radians();
        assert!(
            (SHOT_ALIGN_RADIANS as f32 - three_degrees).abs() < 1e-7,
            "0x6849E0 is pi/60 exactly: {SHOT_ALIGN_RADIANS}"
        );
        // Половина окна ИИ: что принимает шестиградусный гейт, этот обязан отвергнуть.
        assert!(is_turned_onto(1.0, 1.0 + AIM_EPSILON * 0.9));
        assert!(
            !is_shot_aligned(1.0, 1.0 + AIM_EPSILON * 0.9),
            "5.4 degrees is aimed enough to SHOOT AT but not to FIRE"
        );

        // Внутри и снаружи трёхградусного окна, оба знака.
        assert!(is_shot_aligned(1.0, 1.0));
        assert!(is_shot_aligned(1.0, 1.0 + three_degrees * 0.9));
        assert!(is_shot_aligned(1.0, 1.0 - three_degrees * 0.9));
        assert!(!is_shot_aligned(1.0, 1.0 + three_degrees * 1.1));
        assert!(!is_shot_aligned(1.0, 1.0 - three_degrees * 1.1));

        // Причуды оборота здесь нет, у скалярного произведения её не бывает: пара, которую `is_turned_onto` считает «не наведена», для гейта выстрела наведена (`sub_446EC0` сравнивает косинусы направлений).
        let two_pi = core::f32::consts::TAU;
        assert!(!is_turned_onto(two_pi - 0.01, 0.01));
        assert!(
            is_shot_aligned(two_pi - 0.01, 0.01),
            "0.02 rad apart is well inside 3 degrees; only an angle-difference test would miss it"
        );
    }

    /// `sub_5ad870`.
    #[test]
    fn the_masks_decompose_into_the_originals_own_bits() {
        assert_eq!(MASK_MOVE, 0x200 | 0x100 | 0x80 | 0x20 | 0x4 | 0x2 | 0x1);
        assert_eq!(MASK_MOVE_REMEMBERED, 0x200 | 0x20 | 0x4 | 0x2 | 0x1);
        assert_eq!(MASK_ROTATE_SWEEP, 0x100 | 0x80 | 0x4 | 0x2 | 0x1);
        assert_eq!(MASK_ROTATE_AIM, 0x80 | 0x4 | 0x2 | 0x1);

        // Поворот наведения — поворот обзора МИНУС бит `0x100`: они отличаются ровно им.
        assert_eq!(MASK_ROTATE_SWEEP & !0x100, MASK_ROTATE_AIM);
        // Ход к запомненной позиции снимает `0x100` и `0x80` с обычного.
        assert_eq!(MASK_MOVE & !(0x100 | 0x80), MASK_MOVE_REMEMBERED);
    }

    /// Скриптовая ходьба — единственный приказ игры, который ничего не платит. Всё утверждённое здесь — бит, снятый с `sub_5AD870`
    /// дизассемблером (инструкции в доке констант); тест, а не проза, чтобы «причёсывание» маски столкнулось с различием намеренно.
    #[test]
    fn only_the_scripted_walk_carries_no_movement_point_decorator() {
        // Литерал, а не выражение, которым записана константа, иначе строка ничего не утверждала бы.
        assert_eq!(MASK_MOVE_SCRIPT, 0x8_0020);
        for (name, mask) in [
            ("script", MASK_MOVE_SCRIPT),
            ("player", MASK_MOVE_PLAYER),
            ("ai", MASK_MOVE),
            ("ai-remembered", MASK_MOVE_REMEMBERED),
        ] {
            let scripted = name == "script";
            assert_eq!(
                mask & DRV_UPDATE_MP != 0,
                !scripted,
                "{name}: only the scripted order lacks the class that SPENDS points"
            );
            assert_eq!(
                mask & DRV_MOVE_POINT_LIMITERS != 0,
                !scripted,
                "{name}: only the scripted order lacks BOTH limiters"
            );
        }
        // ...и какой ограничитель стоит, разделяет игрока и ИИ, каждый раз в обратную сторону.
        assert_eq!(MASK_MOVE_PLAYER & DRV_MOVE_POINT_LIMITERS, DRV_STEP_LIMIT);
        assert_eq!(MASK_MOVE & DRV_MOVE_POINT_LIMITERS, DRV_MP_LIMIT);
        assert_eq!(MASK_MOVE_REMEMBERED & DRV_MOVE_POINT_LIMITERS, DRV_MP_LIMIT);
        // Принудительный ходок стоит ровно в одном слове всего образа.
        assert_eq!(MASK_MOVE_SCRIPT & DRV_FORCED_MOVER, DRV_FORCED_MOVER);
        assert_eq!(MASK_MOVE_PLAYER & DRV_FORCED_MOVER, 0);
        assert_eq!(MASK_MOVE & DRV_FORCED_MOVER, 0);
        // Оба драйвера прерывания едут на каждом ходячем слове КРОМЕ скриптового, а сообщение о замеченном враге — бит одного ИГРОКА ({ДИЗ 0x5AD870}).
        assert_eq!(MASK_MOVE_PLAYER & DRV_SPOT_INTERRUPT, DRV_SPOT_INTERRUPT);
        assert_eq!(MASK_MOVE & DRV_SPOT_INTERRUPT, DRV_SPOT_INTERRUPT);
        // Слово запомненной позиции несёт только `ReactionDrv` (в `0x227` нет `0x100`): ходьба остаётся прерываемой через другой драйвер, поэтому порт спрашивает OR.
        assert_eq!(MASK_MOVE_REMEMBERED & DRV_SPOT_INTERRUPT, 0x200);
        assert_eq!(MASK_MOVE_SCRIPT & DRV_SPOT_INTERRUPT, 0);
        assert_ne!(MASK_MOVE_PLAYER & DRV_SPOT_MESSAGE, 0);
        assert_eq!(MASK_MOVE & DRV_SPOT_MESSAGE, 0);
        assert_eq!(MASK_MOVE_SCRIPT & DRV_SPOT_MESSAGE, 0);
        // Декоратор точности бега едет на слове ИГРОКА одного: ходьба ИИ и скрипта штрафа за бег не списывает при любой походке («условия фабрики»).
        assert_eq!(MASK_MOVE_PLAYER & DRV_ACCURACY_FALL, DRV_ACCURACY_FALL);
        assert_eq!(MASK_MOVE & DRV_ACCURACY_FALL, 0);
        // Первая фраза (1.8) — тоже только слово игрока: ИИ и скрипт NPC не заговаривают.
        assert_eq!(MASK_MOVE_PLAYER & DRV_FIRST_PHRASE, DRV_FIRST_PHRASE);
        assert_eq!(MASK_MOVE & DRV_FIRST_PHRASE, 0);
        assert_eq!(MASK_MOVE_REMEMBERED & DRV_FIRST_PHRASE, 0);
        assert_eq!(MASK_MOVE_SCRIPT & DRV_FIRST_PHRASE, 0);
        assert_eq!(MASK_MOVE_REMEMBERED & DRV_ACCURACY_FALL, 0);
        assert_eq!(MASK_MOVE_SCRIPT & DRV_ACCURACY_FALL, 0);
    }

    #[test]
    fn kinds_carry_the_engines_own_names_and_masks() {
        assert_eq!(Kind::Move.class_name(), "MoveActivity");
        assert_eq!(Kind::Rotate.class_name(), "RotateActivity");
        assert_eq!(Kind::Shoot.class_name(), "ShootActivity");

        assert_eq!(Kind::Move.default_mask(), MASK_MOVE);
        assert_eq!(Kind::Rotate.default_mask(), MASK_ROTATE_SWEEP);
        // Слово выстрела ИИ, `0x17087` из `sub_5B7360`.
        assert_eq!(Kind::Shoot.default_mask(), MASK_SHOOT_AI);
        assert_eq!(MASK_SHOOT_AI, 0x1_7087);
        assert_eq!(MASK_SHOOT_PLAYER, 0x1_F083);
        // Два пути выстрела отличаются ровно двумя битами ([`MASK_SHOOT_PLAYER`]).
        assert_eq!(MASK_SHOOT_AI ^ MASK_SHOOT_PLAYER, 0x8004);
    }
}
