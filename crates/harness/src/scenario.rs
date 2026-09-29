//! Парсер DSL внешних сценариев. Построчные команды, `#`-комментарии, имена с пробелами —
//! в кавычках. Синтаксис держится ПРАГМАТИЧНЫМ: пробел-разделитель, `=` для точных фильтров,
//! `~` для подстрок, `>=/<=/>/</==/!=` для сравнений.
//!
//! Полная спека команд — в `crates/harness/README.md`; парсер и исполнитель согласованы
//! юнит-тестами внизу этого модуля.
use std::fmt;

/// Один шаг сценария — разобранная команда.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// `launch <флаги>` — запуск игры с CLI-флагами (`-level h_house`, `-rngseed 7`, …).
    Launch(Vec<String>),
    /// `click ui <имя>` — клик по кнопке меню или виджету интерфейса по имени.
    ClickUi(String),
    /// `click world <hex>` — клик по гексу карты (проекция гекса на экран).
    ClickWorld(u32),
    /// ⭐ KDR-145: `hover world <hex>` — навести мышь на гекс БЕЗ клика: проекция гекса
    /// на экран + [`Host::move_mouse`]; после этого `press V` бросает гранату в точку
    /// под курсором, не трогая тактический клик.
    HoverWorld(u32),
    /// `click body <имя> [alt]` — клик по телу; `alt` держит Alt (курсор «использовать»).
    ClickBody { name: String, alt: bool },
    /// ⭐ KDR-79: `click object <имя>` — полный клик-тракт над ОБЪЕКТОМ карты: курсор на
    /// гекс размещения, кадровая цепочка выбора менеджера, тактический клик
    /// (`GameScene::debug_click_object`). Без камеры и луча — та же замена пикинга меша,
    /// что у `sandbox use_object`, но с настоящим ВХОДОМ (выбор `Use`/`Hack`-менеджера
    /// над контейнером).
    ClickObject(String),
    /// `click icon <n>` — клик по `n`-му значку врага над интерфейсом.
    ClickIcon(u32),
    /// `click screen <x> <y>` — сырой клик в физические пиксели кадра.
    ClickScreen(i32, i32),
    /// `press <клавиша>` — нажать и отпустить.
    Press(winit::keyboard::KeyCode),
    /// ⭐ KDR-89: `press <клавиша> down|up` — нажать БЕЗ отпускания / отпустить. Для
    /// клавиш-удержаний оригинала: слой оригинала перевычисляется каждый кадр из состояния
    /// клавиши, полный `press` держит её один кадр.
    /// (KDR-95: `gs_tip_visibility` «Зоны видимости (Заж. L)» у оригинала — hold БЕЛЫХ
    /// КОНУСОВ, которых у порта нет; сценарием kdr89_hexgrid down/up закрепляется, что L
    /// НЕ трогает сетку тактических меток — у той клавиши нет вообще.)
    KeyHold {
        code: winit::keyboard::KeyCode,
        pressed: bool,
    },
    /// `wheel <n>` — прокрутить колесо на `n` делений (отрицательное — от себя).
    Wheel(f32),
    /// `wait <n> ticks` — прокрутить `n` тиков логики.
    WaitTicks(u32),
    /// `set_speed <n>` — проверять условия `wait screen`/`wait until` раз в `n` тиков
    /// вместо каждого. Ускоряет прогоны ЧЕСТНО: тик тот же, dt тот же, порядок событий
    /// тот же; реже опрашивается только наблюдатель (чистое чтение), точка «исполнилось»
    /// определяется с точностью до `n` тиков.
    SetSpeed(u32),
    /// `wait screen <имя> [timeout <n>]` — тикать, пока сцена/экран не станет `имя`.
    WaitScreen { name: String, timeout: u32 },
    /// `wait until <условие> [timeout <n>]` — тикать, пока условие не станет истиной.
    WaitUntil { cond: Cond, timeout: u32 },
    /// `expect <условие>` — проверить условие немедленно; провал валит сценарий.
    Expect(Cond),
    /// `sandbox …` — отладочные швы (бог, телепорт, спавн, отношения, ОД, ИИ, выделение).
    Sandbox(SandboxCmd),
    /// `end_turn` — передать ход (та же клавиша Enter).
    EndTurn,
    /// `dump bodies` — напечатать таблицу тел.
    DumpBodies,
    /// `dump cursor` — что под курсором сейчас (диагностика кликов).
    DumpCursor,
    /// ⭐ KDR-145: `dump objects` — реестр разрушаемых объектов текущей карты
    /// (имя/материал/прочность/гекс/разрушен?) — калибровка взрывов в сценариях.
    DumpObjects,
    /// `dump trade` — партнёр/прилавок/кошелёк и последние сообщения экрана.
    DumpTrade,
    /// ⭐ `R9`: `dump exits` — зоны выхода текущей карты (слот → гексы), чтобы сценарий не
    /// хардкодил координаты стыка.
    DumpExits,
    /// ⭐ п.4 аудита 28.09: `dump layers` — сколько гексов несёт каждый тактический слой
    /// текущего кадра (`path/front/joint/land`), тем же счётом, что рисует
    /// `GridPass::stats` (до GPU).
    DumpLayers,
    /// `dump trace tail <n>` — напечатать последние `n` событий трассы.
    DumpTrace(usize),
    /// `screenshot <путь>` — offscreen-рендер кадра в PNG (единственный рендер прогона).
    Screenshot(String),
    /// `skip_film` — промотать текущий ролик (тот же клик, что у игрока).
    SkipFilm,
}

/// `sandbox`-команды — тонкие обёртки над `#[doc(hidden)]`-швами [`kdgame::level::scene::GameScene`].
#[derive(Debug, Clone, PartialEq)]
pub enum SandboxCmd {
    /// `sandbox god <team|имя> on|off` — тело/команда перестаёт умирать от пуль.
    God { who: String, on: bool },
    /// `sandbox teleport <имя> <hex>`.
    Teleport { name: String, hex: u32 },
    /// `sandbox teleport_near <имя> <рядом с кем>` — поставить тело вплотную (позиция
    /// «друг + 1.0»), та же геометрия, которой тесты зрения проверяют видимость.
    TeleportNear { name: String, other: String },
    /// `sandbox spawn <sys_name> <hex>`.
    Spawn { sys: String, hex: u32 },
    /// `sandbox relation <a> <b> <friend|enemy|neutral>`.
    Relation {
        a: String,
        b: String,
        relation: String,
    },
    /// `sandbox mp <n>` — ОД всем живым телам отряда игрока; `sandbox mp <n> <имя>` — одному
    /// телу, независимо от его строки команды (у порта слово и строка команды — два хозяина).
    Mp { mp: i32, name: Option<String> },
    /// `sandbox freeze_ai on|off` — пин небоевого режима (ИИ не думает).
    FreezeAi(bool),
    /// `sandbox select <имя>` — выделить тело.
    Select(String),
    /// ⭐ KDR-145: `sandbox arm <имя> <граната>` — положить гранату в активную руку
    /// тела ([`kdgame::level::scene::GameScene::debug_arm_grenade`]); после этого
    /// `press V` бросает её в точку под курсором (клик по объекту ставит курсор на
    /// его гекс размещения).
    Arm { name: String, grenade: String },
    /// ⭐ KDR-145: `sandbox camera_to <hex>` — поставить камеру над гексом
    /// ([`kdgame::level::scene::GameScene::debug_camera_to`]); наведение и клики по
    /// миру требуют, чтобы гекс проецировался в кадр.
    CameraTo(u32),
    /// `sandbox use_body <имя>` — тестовый шов клика по телу без курсора
    /// ([`kdgame::level::scene::GameScene::debug_use_body`]).
    UseBody(String),
    /// ⭐ KDR-72: `sandbox hack <цель>` — шов [`kdgame::level::scene::GameScene::debug_hack`];
    /// актёр — кто выделен (`sandbox select …` перед этим).
    Hack { target: String },
    /// ⭐ KDR-72: `sandbox wisdom <имя> <n>` — шов
    /// [`kdgame::level::scene::GameScene::debug_set_wisdom`]; `n >= 100` гарантирует успех
    /// броска взлома при закреплённом зерне.
    Wisdom { name: String, value: i32 },
    /// ⭐ KDR-76: `sandbox use_object <имя>` — шов
    /// [`kdgame::level::scene::GameScene::debug_use_object`]: щелчок-«использовать» по
    /// ОБЪЕКТУ карты (дверь, банкомат, сейф) без камеры и луча; актёр — кто выделен.
    UseObject(String),
    /// ⭐ KDR-86: подъём первого предмета полки окна-хранилища в рюкзак названного тела
    /// ([`kdgame::level::scene::GameScene::debug_take_from_box`]); деньги — в кошелёк.
    TakeFromBox(String),
    /// ⭐ KDR-117: `sandbox take_shelf <имя> <подстрока>` — «забрать» с полки трупа
    /// предмет, чьё описание содержит подстроку
    /// ([`kdgame::level::scene::GameScene::debug_take_from_corpse_shelf`]); деньги —
    /// в кошелёк отряда, вещь — на курсор.
    TakeShelf { name: String, what: String },
    /// ⭐ KDR-117: `sandbox put_backpack <имя> money<N>` — положить ДЕНЬГИ в рюкзак
    /// названного тела ([`kdgame::level::scene::GameScene::debug_put_in_backpack`],
    /// порт-онли выдача, прецедент `debug_give_set_to`): жертва уносит деньги с собой,
    /// и смерть рассыпает их на землю. Только `money<N>` — вещевые наборы даёт
    /// `give_set`; деньги туда ведут в кошелёк отряда, а не в слот тела.
    PutBackpack { name: String, money: i32 },
    /// ⭐ KDR-100: `sandbox pick_ground <имя>` — клавиша `Z` названного бойца: поднять
    /// ПЕРВЫЙ предмет СВОЕГО гекса ([`kdgame::level::scene::GameScene::debug_pick_up_from_ground`],
    /// `sub_5B0FB0`). Подъём обязан уносить модель из кадра тем же жестом, что и запись
    /// реестра (`sub_545B60` -> `sub_401720`).
    PickGround(String),
    /// `sandbox open_trade` — capture-шов [`kdgame::level::scene::GameScene::debug_open_screen`]
    /// с экраном торговли (диагностика: называет первого торговца С ТОВАРОМ).
    OpenTrade,
    /// `sandbox open_trade_with <имя>` — открыть прилавок с конкретным телом.
    OpenTradeWith(String),
    /// `sandbox seam_click <x> <y>` — L1-швы `debug_screen_click`/`debug_screen_release`
    /// (диагностика: отличает «клик не дошёл по конвейеру событий» от «экран отказал»).
    SeamClick(i32, i32),
    /// ⭐ `R9`: `sandbox board <пассажир> <носитель>` — посадка (`debug_board_carrier`, слот 3
    /// оригинала со всеми его гейтами).
    Board { passenger: String, carrier: String },
    /// ⭐ `R9`: `sandbox unboard <пассажир>` — высадка (`debug_leave_carrier`), если носитель
    /// не доехал или пассажира надо вернуть на карту.
    Unboard { passenger: String },
    /// ⭐ `R9`: `sandbox teleport_exit <имя> [слот]` — телепорт тела на первый гекс зоны выхода
    /// `слот` (или первой существующей зоны).
    TeleportExit { name: String, slot: Option<u32> },
    /// ⭐ `R9`: `sandbox team <имя> <player|enemy|civilian>` — переписать байт команды тела (та же
    /// операция, которой оригинал вербует, `[ДИЗ 0x528A3C]`).
    Team { name: String, team: String },
    /// ⭐ `R9`: `sandbox hp <имя> <n>` — выставить живое HP тела (максимум не трогается) — чтобы
    /// сценарий мог РАНИТЬ бойца и проверить лечение выходом из боя.
    Hp { name: String, hp: i32 },
    /// ⭐ KDR-77: `sandbox give_set <набор> [кому]` — положить предметы НАБОРА
    /// `item_sets.txt` (вещи — в рюкзак адресата, `money(N)` — в кошелёк отряда).
    /// Без `кому` — телу игрока, как у `give` сцены.
    GiveSet { name: String, to: Option<String> },
    /// ⭐ KDR-9: `sandbox kill <жертва> [убийца]` — штатная дверь гибели
    /// ([`kdgame::level::scene::GameScene::debug_kill_body`], тот же путь, которым доходит
    /// смерть от выстрела): тело снимается, оповещение `3` шины менеджера уходит грузом
    /// `{жертва, убийца, 0}`. Убийца нужен проверкам опыта/морали — без него опыт никому
    /// не начисляется (`sub_50F7F0` раздаёт только при стороне убийцы 4).
    Kill {
        victim: String,
        killer: Option<String>,
    },
    /// ⭐ KDR-88: `sandbox rounds <имя> <n>` — счётчик магазина АКТИВНОГО ствола тела
    /// ([`kdgame::level::scene::GameScene::debug_set_rounds`], `carried::set_rounds` ≙
    /// `sub_5BA990` `AmmoDec`: меняется только счётчик). Ствол без магазина шов не
    /// наполняет — калибр придумать нельзя.
    Rounds { name: String, value: i32 },
    /// ⭐ KDR-113: `sandbox face <имя> toward <цель>` — развернуть тело ЛИЦОМ К ЦЕЛИ
    /// ([`kdgame::level::scene::GameScene::debug_face_toward`], тот же вопрос
    /// `facing_from_body_to`, которым доворот и выстрел мерят угол). Хореографиям,
    /// которым нужен детерминированный «уже смотрит на цель» без многоходового доворота.
    Face { name: String, toward: String },
    /// ⭐ Диагностика п.2 аудита 28.09: `sandbox watch <имя> [имя>…]` — вооружить ПОКАДРОВЫЙ
    /// смотритель хоста: после каждого тика сравнивает живые ОЗ названных тел и кладёт в
    /// трассу синтетическое событие `hp_watch` на КАЖДОЕ изменение (данные несут прежнее и
    /// новое ОЗ, гекс, сторону хода, экран и флаг «очередь актов держит игру»), а каждую
    /// смену `script_holds_the_game` — событие `script_hold`. `sandbox watch off` — снять.
    /// Смотритель живёт в хосте (не в сцене): сцена не меняется, источник изменения виден
    /// по соседним событиям того же тика (`shot_hit`, `death`, …).
    Watch { names: Vec<String> },
}

/// Условие `expect`/`wait until`.
#[derive(Debug, Clone, PartialEq)]
pub enum Cond {
    /// `screen <имя>`: `game`, `menu`, `loading`, `film`, `diagnostic`, имя формы меню
    /// (`MainMenu`, `GameMenu`, …) или имя экрана игры (`TradeScreen`, `Inventory`, `none`).
    /// ⭐ KDR-71: `screen <имя> no` — экран ЗАКРЫТ (например, окно конца игры после `cancel`).
    Screen { name: String, present: bool },
    /// `bodies [where ф=з …] предикат…` — фильтры сужают список тел, предикаты его проверяют.
    Bodies {
        filters: Vec<BodyFilter>,
        preds: Vec<BodyPred>,
    },
    /// `trace has <вид> [within <n> ticks] [actor~<подстрока>] [target~<подстрока>]
    /// [distinct>=<n>]`.
    /// ⭐ 2026-09-23: `trace has <вид> no` — события НЕТ (отрицательная форма, как у
    /// `screen … no`): проверка «лифт не юзается сам от приказа зайти».
    /// ⭐ Диагностика п.2 аудита 28.09: `target~X` — фильтр по ВТОРОЙ стороне события
    /// (у `death` это жертва) — «умерло ли тело под именем X», когда другие смерти
    /// в том же окне легитимны (например, убитый по квесту Лор).
    TraceHas {
        kind: String,
        within: Option<u32>,
        actor: Option<String>,
        target: Option<String>,
        distinct: Option<(Cmp, i32)>,
        present: bool,
    },
    /// `hp <имя|side> <cmp> <n>` — ОЗ тела или минимум по стороне.
    Hp { who: String, cmp: Cmp, value: i32 },
    /// `camera at <hex>`.
    CameraAt(u32),
    /// ⭐ KDR-68: `camera pivot <hex>` — ТОЧКА НАВЕДЕНИЯ камеры (pivot) легла на гекс
    /// (`camera at` — это проекция ГЛАЗА, отстоящая от цели на ~7.8 м при наклоне -45°).
    CameraPivot(u32),
    /// ⭐ KDR-68: `camera at body <имя>` — камера навелась на тело с этим `sys_name`
    /// (точка наведения легла на позицию тела).
    CameraAtBody { name: String },
    /// ⭐ KDR-68: `camera flying [to body <имя>]` — полёт камеры в воздухе, с уточнением
    /// «направлен на тело с этим `sys_name`». Читает пункт назначения мгновенно, поэтому не
    /// гонится с исчезновением тела по скриптовому `disappear`.
    CameraFliesTo { name: Option<String> },
    /// ⭐ KDR-68: `selected <имя>` — игрок выделил тело с этим `sys_name`.
    Selected { name: String },
    /// `trade [partner~<подстрока>]` — торговля открыта; с `partner~` — ещё и партнёр по
    /// подстроке имени (⭐ KDR-70-соседство: экран открылся на ТОМ торговце, к которому подошли).
    Trade { partner: Option<String> },
    /// `say` — открыто окно реплики. ⭐ KDR-96: `say line~<префикс>` — окно открыто И строка
    /// реплики начинается с `<префикса>` (у оригинала реплика всегда «Имя: текст»,
    /// [ДИЗ] `0x550FFD…0x55102A`: `запись+16` → `<< имя` → `push 0x692bcc` (`": "`) → `<< текст`).
    Say { line: Option<String> },
    /// `message <подстрока>` — подстрока в последних сообщениях экрана (панель сообщений).
    Message(String),
    /// `turn <player|enemy|civilian>` — чей ход.
    Turn(String),
    /// ⭐ `R9`: `level <имя>` — имя текущей карты (`debug_level_name`).
    Level(String),
    /// ⭐ `R9`: `exit_question` / `exit_question no` — поднят ли модальный вопрос «выйти на
    /// уровень?» (`debug_exit_question_pending`).
    ExitQuestion { raised: bool },
    /// ⭐ KDR-71: `game_ended [win|lose|no]` — флаг конца игры ([`kdgame::level::scene::
    /// GameScene::debug_game_ended`]): поднят ли (`wingame`/`loosegame`), с уточнением исхода;
    /// `no` — игра ещё идёт.
    GameEnded { raised: bool, win: Option<bool> },
    /// ⭐ KDR-77: `bring_question` / `bring_question no` — поднят ли модальный вопрос
    /// «Вы желаете отдать предметы?» (`debug_bring_question_pending`).
    BringQuestion { raised: bool },
    /// ⭐ Диагностика п.2 аудита 28.09: `recruit_question` / `recruit_question no` — поднят
    /// ли вопрос вербовки «Взять %s в команду?» (`debug_recruit_question`, акт add_hero).
    RecruitQuestion { raised: bool },
    /// ⭐ KDR-77: `quest <имя> <состояние>` — состояние квеста в реестре кампании
    /// (`NotStarted|Started|ReadyToPass|Passed|Failed|TaskDone|Completed`).
    Quest { name: String, state: String },
    /// ⭐ KDR-77: `money <cmp> <n>` — кошелёк отряда (`debug_money`).
    Money { cmp: Cmp, value: i32 },
    /// ⭐ KDR-94: `icons <cmp> <n>` — сколько значков ЗАМЕЧЕННЫХ ВРАГОВ в кадре сейчас
    /// (колонка врагов [`kdgame::level::scene::GameScene::debug_icon_frame`] — список-
    /// состояние [`kdgame::level::scene::GameScene::enemy_icon_roster`], а не «видимые
    /// сейчас»: у меню-condition тот же смысл, что у счётчика, который смотрит владелец).
    Icons { cmp: Cmp, value: i32 },
    /// ⭐ KDR-72: `consistent` — шесть инвариантов целостности состояния
    /// ([`kdgame::level::scene::GameScene::debug_consistency_violations`]); провал несёт сам
    /// список нарушений.
    Consistent,
    /// ⭐ KDR-76: `ground <подстрока> count<CMP><n>` — на полу лежит столько предметов, чьё
    /// описание содержит подстроку (`money(1000)`, `penta2_normal`, …); описания
    /// [`kdgame::level::scene::GameScene::debug_ground_descriptions`].
    Ground {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
    /// ⭐ KDR-93: `picture <подстрока> count<CMP><n>` — столько картинок с подстрокой в ключе
    /// НАРИСОВАНО на текущем кадре интерфейса
    /// ([`kdgame::level::scene::GameScene::debug_interface_picture_keys`]). Это условие про
    /// ВИДИМЫЙ слой: состояние может лежать в `world_drops`/`storebox`, но если иконки в кадре
    /// нет — игрок её не видит, и условие красное.
    Picture {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
    /// ⭐ KDR-100: `scatter <подстрока> count<CMP><n>` — столько моделей лежащих предметов
    /// с подстрокой в ключе скина НАРИСОВАНО в 3D-мире этим кадром
    /// ([`kdgame::level::scene::GameScene::debug_scattered_items`]). Тот же принцип
    /// «мерить нарисованный слой», что у [`Cond::Picture`], но для мира: дроп с трупа у
    /// оригинала рисуется моделью `ScatteredItem` (`Animations/skins/items/<item_model>.skin`).
    Scatter {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
    /// ⭐ KDR-88: `rounds <имя> <cmp> <n>` — счётчик магазина активного ствола тела
    /// ([`kdgame::level::scene::GameScene::debug_rounds`]).
    Rounds { name: String, cmp: Cmp, value: i32 },
    /// ⭐ KDR-88: что ждать от курсора drag&drop ([`Cond::Held`]).
    Held(HeldWant),
    /// ⭐ KDR-89 → KDR-95: `grid on|off` — сетка тактических меток
    /// ([`kdgame::level::scene::GameScene::debug_grid_overlay_visible`]). Слои рисуются
    /// всегда (выключателя в оригинале нет), поэтому шов отвечает `on`; команда
    /// закрепляет, что ввод — прежде всего L — сетку не меняет.
    Grid(bool),
    /// ⭐ KDR-90: `door <имя> <open|shut|moving> [no]` — состояние двери карты
    /// ([`kdgame::level::scene::GameScene::debug_door_state`]). `open`/`shut` — флаг
    /// состояния; `moving` — окно движения (дедлайн `клип + 0.2` из возврата
    /// `DoorProperty::Toggle`, [ДИЗ 0x426740]); `no` после `moving` — окно уже закрылось.
    /// ⭐ KDR-97: `door <имя> phase<CMP><n>` — фаза створки в ПРОЦЕНТАХ 0..100
    /// ([`kdgame::level::scene::GameScene::debug_door_part`], фаза ≙ `+2200` оригинала,
    /// её ведёт `sub_427EE0`): створка едет по ключам, пока фаза растёт.
    Door {
        name: String,
        open: Option<bool>,
        moving: Option<bool>,
        phase: Option<(Cmp, i32)>,
    },
    /// ⭐ KDR-86: `box <подстрока> count<CMP><n>` — на полке АКТИВНОГО окна-хранилища
    /// (`StoreBoxGround2`) столько предметов с такой подстрокой; описания
    /// [`kdgame::level::scene::GameScene::debug_storebox_items`].
    Box {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
    /// ⭐ KDR-117: `shelf <подстрока> count<CMP><n>` — на полке АКТИВНОГО ОКНА ТРУПА
    /// (`UsualGround` вокруг трупа) столько предметов с такой подстрокой; описания
    /// [`kdgame::level::scene::GameScene::debug_corpse_shelf_items`]. Пусто, когда окно
    /// закрыто — тем же правилом, каким `box` пуст без активного ящика.
    CorpseShelf {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
}

/// ⭐ KDR-88: что ждать от курсора drag&drop ([`Cond::Held`]).
#[derive(Debug, Clone, PartialEq)]
pub enum HeldWant {
    /// `held no` — курсор пуст.
    Empty,
    /// `held` — курсор непуст, содержимое не важно.
    Something,
    /// `held <подстрока>` — описание предмета курсора содержит подстроку.
    Contains(String),
}

/// Фильтр тел `поле=значение` (точное) или `поле~=значение` (подстрока).
#[derive(Debug, Clone, PartialEq)]
pub struct BodyFilter {
    pub field: String,
    pub substring: bool,
    pub value: String,
}

/// Предикат над отфильтрованным списком тел.
#[derive(Debug, Clone, PartialEq)]
pub enum BodyPred {
    /// `count<CMP><n>` — число ЖИВЫХ тел списка.
    Count(Cmp, i32),
    /// `target!=none` / `target=none` — у всех живых тел списка есть/нет цель ИИ.
    TargetIsNone(bool),
    /// `hp<CMP><n>` — у всех живых тел списка ОЗ соотносится с `n`.
    Hp(Cmp, i32),
    /// ⭐ `R9`: `mp<CMP><n>` — у всех живых тел списка очки хода соотносится с `n`
    /// (тела без баланса — техника/торговец — предикат пропускают).
    Mp(Cmp, i32),
}

/// Оператор сравнения.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

impl Cmp {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "<" => Some(Self::Lt),
            "<=" => Some(Self::Le),
            ">" => Some(Self::Gt),
            ">=" => Some(Self::Ge),
            "==" | "=" => Some(Self::Eq),
            "!=" => Some(Self::Ne),
            _ => None,
        }
    }

    /// Слева — измеренное число, справа — значение из сценария.
    #[must_use]
    pub fn check(self, left: i64, value: i64) -> bool {
        match self {
            Self::Lt => left < value,
            Self::Le => left <= value,
            Self::Gt => left > value,
            Self::Ge => left >= value,
            Self::Eq => left == value,
            Self::Ne => left != value,
        }
    }
}

/// Умолчательный таймаут ожиданий, в тиках (16 мс каждый → ~10 с).
pub const DEFAULT_TIMEOUT_TICKS: u32 = 600;

/// Ошибка разбора строки сценария.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line_no: usize,
    pub line: String,
    pub why: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "строка {}: {}: {}",
            self.line_no,
            self.why,
            self.line.trim()
        )
    }
}

/// Разобранный сценарий.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scenario {
    pub steps: Vec<Step>,
}

/// Шаг с исходной строкой — для отчётов и ошибок.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub line_no: usize,
    pub line: String,
    pub cmd: Cmd,
}

/// Разобрать текст сценария. `#`-комментарии и пустые строки пропускаются.
///
/// # Errors
/// Первая же строка, которую не удалось разобрать, возвращает [`ParseError`] с номером
/// строки и причиной.
pub fn parse(text: &str) -> Result<Scenario, ParseError> {
    let mut steps = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.split('#').next().unwrap_or("").trim().to_owned();
        if line.is_empty() {
            continue;
        }
        let tokens = tokenize(&line);
        let cmd = parse_line(&tokens).map_err(|why| ParseError {
            line_no,
            line: line.clone(),
            why,
        })?;
        steps.push(Step { line_no, line, cmd });
    }
    Ok(Scenario { steps })
}

/// Разбить строку на токены, склеивая `"…"` в один токен (кавычки снимаются).
fn tokenize(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut had_quotes = false;
    for ch in line.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                had_quotes = true;
            }
            ' ' | '\t' if !in_quotes => {
                if !current.is_empty() || had_quotes {
                    tokens.push(std::mem::take(&mut current));
                    had_quotes = false;
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() || had_quotes {
        tokens.push(current);
    }
    tokens
}

fn parse_line(tokens: &[String]) -> Result<Cmd, String> {
    let head = tokens.first().ok_or("пустая команда")?;
    let rest = &tokens[1..];
    match head.as_str() {
        "launch" => Ok(Cmd::Launch(rest.to_vec())),
        "click" => {
            let (kind, args) = rest.split_first().ok_or("click жду вид и адрес")?;
            match kind.as_str() {
                "ui" => Ok(Cmd::ClickUi(args.join(" "))),
                "world" => Ok(Cmd::ClickWorld(parse_u32(args.first())?)),
                "icon" => Ok(Cmd::ClickIcon(parse_u32(args.first())?)),
                "screen" => Ok(Cmd::ClickScreen(
                    parse_i32(args.first())?,
                    parse_i32(args.get(1))?,
                )),
                "body" => Ok(Cmd::ClickBody {
                    name: args.first().cloned().ok_or("click body жду имя тела")?,
                    alt: args.get(1).map(String::as_str) == Some("alt"),
                }),
                "object" => Ok(Cmd::ClickObject(
                    args.first()
                        .cloned()
                        .ok_or("click object жду имя объекта")?,
                )),
                other => Err(format!(
                    "неизвестный вид клика `{other}` (ui|world|body|object|icon|screen)"
                )),
            }
        }
        "press" => {
            let code = parse_key(rest.first().ok_or("press жду клавишу")?)?;
            match rest.get(1).map(String::as_str) {
                None => Ok(Cmd::Press(code)),
                Some("down") => Ok(Cmd::KeyHold {
                    code,
                    pressed: true,
                }),
                Some("up") => Ok(Cmd::KeyHold {
                    code,
                    pressed: false,
                }),
                Some(other) => Err(format!(
                    "после `press {code:?}` жду `down`/`up` или ничего, а не `{other}`"
                )),
            }
        }
        "wheel" => Ok(Cmd::Wheel(parse_f32(rest.first())?)),
        "hover" => {
            let (kind, args) = rest.split_first().ok_or("hover жду вид и адрес")?;
            match kind.as_str() {
                "world" => Ok(Cmd::HoverWorld(parse_u32(args.first())?)),
                other => Err(format!("hover жду `world <hex>`, а не `{other}`")),
            }
        }
        "wait" => {
            // `wait <n> ticks` -- число идёт ПЕРВЫМ (постфиксная форма спеки).
            if rest
                .first()
                .map(String::as_str)
                .is_some_and(|t| t.parse::<u32>().is_ok())
                && rest.get(1).map(String::as_str) == Some("ticks")
            {
                let n = parse_u32(rest.first())?;
                return Ok(Cmd::WaitTicks(n));
            }
            let (kind, args) = rest.split_first().ok_or("wait жду вид ожидания")?;
            match kind.as_str() {
                "ticks" => Ok(Cmd::WaitTicks(parse_u32(args.first())?)),
                "screen" => {
                    let timeout = parse_timeout_flag(args.get(1..))?;
                    Ok(Cmd::WaitScreen {
                        name: args.first().cloned().ok_or("wait screen жду имя")?,
                        timeout,
                    })
                }
                "until" => {
                    let (cond, used) = parse_cond(args)?;
                    let timeout = parse_timeout_flag(args.get(used..))?;
                    Ok(Cmd::WaitUntil { cond, timeout })
                }
                other => Err(format!(
                    "неизвестный вид ожидания `{other}` (ticks|screen|until)"
                )),
            }
        }
        "expect" => {
            let (cond, _used) = parse_cond(rest)?;
            Ok(Cmd::Expect(cond))
        }
        "set_speed" => {
            let n = parse_u32(rest.first())?;
            if n == 0 {
                return Err("скорость — целое >= 1 (1 = проверять каждый тик)".to_owned());
            }
            Ok(Cmd::SetSpeed(n))
        }
        "sandbox" => {
            let (kind, args) = rest.split_first().ok_or("sandbox жду команду")?;
            match kind.as_str() {
                "god" => Ok(Cmd::Sandbox(SandboxCmd::God {
                    who: args.first().cloned().ok_or("god жду имя|team")?,
                    on: parse_on_off(args.get(1))?,
                })),
                "teleport" => Ok(Cmd::Sandbox(SandboxCmd::Teleport {
                    name: args.first().cloned().ok_or("teleport жду имя")?,
                    hex: parse_u32(args.get(1))?,
                })),
                "teleport_near" => Ok(Cmd::Sandbox(SandboxCmd::TeleportNear {
                    name: args.first().cloned().ok_or("teleport_near жду имя")?,
                    other: args
                        .get(1)
                        .cloned()
                        .ok_or("teleport_near жду `рядом с кем`")?,
                })),
                "spawn" => Ok(Cmd::Sandbox(SandboxCmd::Spawn {
                    sys: args.first().cloned().ok_or("spawn жду sys_name")?,
                    hex: parse_u32(args.get(1))?,
                })),
                "relation" => Ok(Cmd::Sandbox(SandboxCmd::Relation {
                    a: args.first().cloned().ok_or("relation жду a")?,
                    b: args.get(1).cloned().ok_or("relation жду b")?,
                    relation: args
                        .get(2)
                        .cloned()
                        .ok_or("relation жду friend|enemy|neutral")?,
                })),
                "mp" => {
                    // `sandbox mp <n> [имя]`: без имени -- всему отряду (как раньше),
                    // с именем -- конкретному телу.
                    let mp = parse_i32(args.first())?;
                    let name = args.get(1).cloned();
                    Ok(Cmd::Sandbox(SandboxCmd::Mp { mp, name }))
                }
                "freeze_ai" => Ok(Cmd::Sandbox(SandboxCmd::FreezeAi(parse_on_off(
                    args.first(),
                )?))),
                "select" => Ok(Cmd::Sandbox(SandboxCmd::Select(
                    args.first().cloned().ok_or("select жду имя")?,
                ))),
                "arm" => Ok(Cmd::Sandbox(SandboxCmd::Arm {
                    name: args.first().cloned().ok_or("arm жду <имя> <граната>")?,
                    grenade: args.get(1).cloned().ok_or("arm жду <имя> <граната>")?,
                })),
                "camera_to" => Ok(Cmd::Sandbox(SandboxCmd::CameraTo(parse_u32(args.first())?))),
                "use_body" => Ok(Cmd::Sandbox(SandboxCmd::UseBody(
                    args.first().cloned().ok_or("use_body жду имя")?,
                ))),
                "hack" => Ok(Cmd::Sandbox(SandboxCmd::Hack {
                    target: args.first().cloned().ok_or("hack жду <цель>")?,
                })),
                "give_set" => Ok(Cmd::Sandbox(SandboxCmd::GiveSet {
                    name: args.first().cloned().ok_or("give_set жду <набор>")?,
                    to: args.get(1).cloned(),
                })),
                "wisdom" => Ok(Cmd::Sandbox(SandboxCmd::Wisdom {
                    name: args.first().cloned().ok_or("wisdom жду <имя>")?,
                    value: parse_i32(args.get(1))?,
                })),
                "use_object" => Ok(Cmd::Sandbox(SandboxCmd::UseObject(
                    args.first()
                        .cloned()
                        .ok_or("use_object жду <имя объекта>")?,
                ))),
                "take_from_box" => Ok(Cmd::Sandbox(SandboxCmd::TakeFromBox(
                    args.first()
                        .cloned()
                        .ok_or("take_from_box жду <имя тела: кто забирает>")?,
                ))),
                // ⭐ KDR-117: `sandbox take_shelf <имя> <подстрока>` — взять со полки трупа.
                "take_shelf" => Ok(Cmd::Sandbox(SandboxCmd::TakeShelf {
                    name: args.first().cloned().ok_or("take_shelf жду <имя тела>")?,
                    what: args
                        .get(1)
                        .cloned()
                        .ok_or("take_shelf жду <подстрока описания предмета>")?,
                })),
                // ⭐ KDR-117: `sandbox put_backpack <имя> money<N>` — деньги в рюкзак тела.
                "put_backpack" => {
                    let name = args.first().cloned().ok_or("put_backpack жду <имя тела>")?;
                    let money = args
                        .get(1)
                        .and_then(|token| token.strip_prefix("money"))
                        .and_then(|digits| digits.parse::<i32>().ok())
                        .ok_or("put_backpack жду вторым токеном `money<N>`")?;
                    Ok(Cmd::Sandbox(SandboxCmd::PutBackpack { name, money }))
                }
                // ⭐ KDR-100: `sandbox pick_ground <имя>` — клавиша `Z`, подъём с пола гекса.
                "pick_ground" => Ok(Cmd::Sandbox(SandboxCmd::PickGround(
                    args.first().cloned().ok_or("pick_ground жду <имя>")?,
                ))),
                "open_trade" => Ok(Cmd::Sandbox(SandboxCmd::OpenTrade)),
                "open_trade_with" => Ok(Cmd::Sandbox(SandboxCmd::OpenTradeWith(
                    args.first().cloned().ok_or("open_trade_with жду имя")?,
                ))),
                "seam_click" => Ok(Cmd::Sandbox(SandboxCmd::SeamClick(
                    parse_i32(args.first())?,
                    parse_i32(args.get(1))?,
                ))),
                "board" => Ok(Cmd::Sandbox(SandboxCmd::Board {
                    passenger: args.first().cloned().ok_or("board жду <пассажир>")?,
                    carrier: args.get(1).cloned().ok_or("board жду <носитель>")?,
                })),
                "unboard" => Ok(Cmd::Sandbox(SandboxCmd::Unboard {
                    passenger: args.first().cloned().ok_or("unboard жду <пассажир>")?,
                })),
                "teleport_exit" => Ok(Cmd::Sandbox(SandboxCmd::TeleportExit {
                    name: args.first().cloned().ok_or("teleport_exit жду <имя>")?,
                    slot: match args.get(1) {
                        Some(slot) => Some(parse_u32(Some(slot))?),
                        None => None,
                    },
                })),
                "team" => Ok(Cmd::Sandbox(SandboxCmd::Team {
                    name: args.first().cloned().ok_or("team жду <имя>")?,
                    team: args
                        .get(1)
                        .cloned()
                        .ok_or("team жду <player|enemy|civilian>")?,
                })),
                "hp" => Ok(Cmd::Sandbox(SandboxCmd::Hp {
                    name: args.first().cloned().ok_or("hp жду <имя>")?,
                    hp: parse_i32(args.get(1))?,
                })),
                // ⭐ KDR-88: `sandbox rounds <имя> <n>` — счётчик магазина активного ствола
                // (`debug_set_rounds` ≙ `sub_5BA990`: меняется счётчик, «обойма — предмет»
                // жива). Воспроизводит «кончились патроны» (n.log:745-752).
                "rounds" => Ok(Cmd::Sandbox(SandboxCmd::Rounds {
                    name: args.first().cloned().ok_or("rounds жду <имя>")?,
                    value: parse_i32(args.get(1))?,
                })),
                "face" => {
                    if args.len() != 3 || args[1].as_str() != "toward" {
                        return Err("face жду <имя> toward <цель>".to_owned());
                    }
                    Ok(Cmd::Sandbox(SandboxCmd::Face {
                        name: args[0].clone(),
                        toward: args[2].clone(),
                    }))
                }
                "kill" => Ok(Cmd::Sandbox(SandboxCmd::Kill {
                    victim: args.first().cloned().ok_or("kill жду <жертва>")?,
                    killer: args.get(1).cloned(),
                })),
                // ⭐ Диагностика п.2 аудита 28.09: покадровый смотритель ОЗ + занавеса.
                "watch" => {
                    if args.len() == 1 && args[0] == "off" {
                        return Ok(Cmd::Sandbox(SandboxCmd::Watch { names: Vec::new() }));
                    }
                    if args.is_empty() {
                        return Err("watch жду <имя> [имя>…] или `off`".to_owned());
                    }
                    Ok(Cmd::Sandbox(SandboxCmd::Watch {
                        names: args.to_vec(),
                    }))
                }
                other => Err(format!(
                    "неизвестная sandbox-команда `{other}` \
                     (god|teleport|teleport_near|teleport_exit|spawn|relation|mp|hp|kill|wisdom|\
                     use_object|take_from_box|take_shelf|put_backpack|freeze_ai|select|board|\
                     team|hack|use_body|open_trade|open_trade_with|seam_click|rounds|watch)"
                )),
            }
        }
        "end_turn" => Ok(Cmd::EndTurn),
        "dump" => {
            let (kind, args) = rest.split_first().ok_or("dump жду что печатать")?;
            match kind.as_str() {
                "bodies" => Ok(Cmd::DumpBodies),
                "cursor" => Ok(Cmd::DumpCursor),
                "objects" => Ok(Cmd::DumpObjects),
                "trade" => Ok(Cmd::DumpTrade),
                // ⭐ `R9`: зоны выхода текущей карты — слот 1..=8 и его гексы.
                "exits" => Ok(Cmd::DumpExits),
                // ⭐ п.4 аудита 28.09: слои тактических меток текущего кадра — сколько
                // гексов несёт каждый (path/front/joint/land), до GPU.
                "layers" => Ok(Cmd::DumpLayers),
                "trace" => {
                    if args.first().map(String::as_str) != Some("tail") {
                        return Err("dump trace ожидает `tail <n>`".to_owned());
                    }
                    Ok(Cmd::DumpTrace(parse_usize(args.get(1))?))
                }
                other => Err(format!(
                    "неизвестный dump `{other}` (bodies|trade|exits|trace tail <n>)"
                )),
            }
        }
        "screenshot" => Ok(Cmd::Screenshot(rest.join(" "))),
        "skip_film" => Ok(Cmd::SkipFilm),
        other => Err(format!("неизвестная команда `{other}`")),
    }
}

fn parse_u32(text: Option<&String>) -> Result<u32, String> {
    let text = text.ok_or("жду число")?;
    text.parse::<u32>()
        .map_err(|_| format!("`{text}` — не число"))
}

fn parse_i32(text: Option<&String>) -> Result<i32, String> {
    let text = text.ok_or("жду число")?;
    text.parse::<i32>()
        .map_err(|_| format!("`{text}` — не число"))
}

fn parse_f32(text: Option<&String>) -> Result<f32, String> {
    let text = text.ok_or("жду число")?;
    text.parse::<f32>()
        .map_err(|_| format!("`{text}` — не число"))
}

fn parse_usize(text: Option<&String>) -> Result<usize, String> {
    let text = text.ok_or("жду число")?;
    text.parse::<usize>()
        .map_err(|_| format!("`{text}` — не число"))
}

fn parse_on_off(text: Option<&String>) -> Result<bool, String> {
    match text.map(String::as_str) {
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        _ => Err("жду on|off".to_owned()),
    }
}

/// `timeout <n>` в хвосте или умолчание.
fn parse_timeout_flag(tail: Option<&[String]>) -> Result<u32, String> {
    match tail {
        None | Some([]) => Ok(DEFAULT_TIMEOUT_TICKS),
        Some([flag, value]) if flag == "timeout" => value
            .parse::<u32>()
            .map_err(|_| format!("`{value}` — не число")),
        Some(other) => Err(format!("лишние токены `{other:?}` — жду `timeout <n>`")),
    }
}

/// Разобрать условие; вернуть его и сколько токенов съедено.
fn parse_cond(tokens: &[String]) -> Result<(Cond, usize), String> {
    let head = tokens.first().ok_or("пустое условие")?;
    match head.as_str() {
        "screen" => {
            let Some(name) = tokens.get(1) else {
                return Err("screen жду с именем".to_owned());
            };
            // ⭐ KDR-71: `screen <имя> no` — экран ЗАКРЫТ (отрицательная форма).
            let present = tokens.get(2).map(String::as_str) != Some("no");
            let used = if present { 2 } else { 3 };
            Ok((
                Cond::Screen {
                    name: name.clone(),
                    present,
                },
                used,
            ))
        }
        "bodies" => parse_bodies_cond(tokens),
        "trace" => {
            if tokens.get(1).map(String::as_str) != Some("has") {
                return Err("жду `trace has <вид> …`".to_owned());
            }
            let Some(kind) = tokens.get(2) else {
                return Err("не назван вид события".to_owned());
            };
            let mut used = 3;
            let mut within = None;
            let mut actor = None;
            let mut target = None;
            let mut distinct = None;
            // ⭐ 2026-09-23: `no` сразу за видом — отрицательная форма («события нет»).
            let mut present = true;
            if tokens.get(used).map(String::as_str) == Some("no") {
                present = false;
                used += 1;
            }
            while used < tokens.len() {
                if tokens[used] == "timeout" {
                    break;
                }
                if let Some(rest) = tokens[used].strip_prefix("distinct") {
                    distinct = Some(parse_cmp_value(rest)?);
                    used += 1;
                    continue;
                }
                match tokens[used].as_str() {
                    "within" => {
                        let Some(value) = tokens.get(used + 1) else {
                            return Err("within жду с числом".to_owned());
                        };
                        let ticks: u32 =
                            value.parse().map_err(|_| format!("`{value}` — не число"))?;
                        within = Some(ticks);
                        used += 2;
                        // необязательное слово `ticks`
                        if tokens.get(used).map(String::as_str) == Some("ticks") {
                            used += 1;
                        }
                    }
                    other if let Some(value) = other.strip_prefix("actor~") => {
                        actor = Some(value.to_owned());
                        used += 1;
                    }
                    // ⭐ Диагностика п.2 аудита 28.09: фильтр по второй стороне события
                    // (у `death` — жертва), зеркалом `actor~`.
                    other if let Some(value) = other.strip_prefix("target~") => {
                        target = Some(value.to_owned());
                        used += 1;
                    }
                    other => return Err(format!("лишний токен условия `{other}`")),
                }
            }
            Ok((
                Cond::TraceHas {
                    kind: kind.clone(),
                    within,
                    actor,
                    target,
                    distinct,
                    present,
                },
                used,
            ))
        }
        "hp" => {
            if tokens.len() < 4 {
                return Err("жду `hp <имя|side> <cmp> <n>`".to_owned());
            }
            let cmp = Cmp::parse(&tokens[2]).ok_or("жду оператор >=|<=|>|<|==|!=")?;
            let value: i32 = tokens[3]
                .parse()
                .map_err(|_| format!("`{}` — не число", tokens[3]))?;
            Ok((
                Cond::Hp {
                    who: tokens[1].clone(),
                    cmp,
                    value,
                },
                4,
            ))
        }
        "camera" => {
            // ⭐ KDR-68: `camera pivot <hex>` — точка наведения, `camera at body <имя>` —
            // навелась ли камера на тело; классика — `camera at <hex>` (проекция глаза).
            if tokens.get(1).map(String::as_str) == Some("flying") {
                if tokens.get(2).map(String::as_str) == Some("to")
                    && tokens.get(3).map(String::as_str) == Some("body")
                {
                    let name = tokens
                        .get(4)
                        .cloned()
                        .ok_or("жду `camera flying to body <имя>`")?;
                    return Ok((Cond::CameraFliesTo { name: Some(name) }, 5));
                }
                return Ok((Cond::CameraFliesTo { name: None }, 2));
            }
            if tokens.get(1).map(String::as_str) == Some("pivot") {
                let hex = parse_u32(tokens.get(2))?;
                return Ok((Cond::CameraPivot(hex), 3));
            }
            if tokens.get(1).map(String::as_str) != Some("at") || tokens.len() < 3 {
                return Err("жду `camera at <hex>`, `camera pivot <hex>` или `camera at body <имя>`"
                    .to_owned());
            }
            if tokens[2] == "body" {
                let name = tokens.get(3).cloned().ok_or("жду `camera at body <имя>`")?;
                return Ok((Cond::CameraAtBody { name }, 4));
            }
            Ok((Cond::CameraAt(parse_u32(Some(&tokens[2]))?), 3))
        }
        "selected" => {
            let name = tokens.get(1).cloned().ok_or("жду `selected <имя>`")?;
            Ok((Cond::Selected { name }, 2))
        }
        "trade" => {
            // `trade` или `trade partner~<подстрока>` — тем же стилем, что `trace has actor~X`.
            let partner = match tokens.get(1) {
                None => None,
                Some(tok) => {
                    let Some(name) = tok.strip_prefix("partner~") else {
                        return Err("жду `trade` или `trade partner~<подстрока>`".to_owned());
                    };
                    Some(name.to_owned())
                }
            };
            let consumed = 1 + usize::from(partner.is_some());
            Ok((Cond::Trade { partner }, consumed))
        }
        "say" => {
            // `say` или `say line~<префикс>` — тем же стилем, что `trade partner~<подстрока>`.
            let line = match tokens.get(1) {
                None => None,
                Some(tok) => {
                    let Some(prefix) = tok.strip_prefix("line~") else {
                        return Err("жду `say` или `say line~<префикс>`".to_owned());
                    };
                    Some(prefix.to_owned())
                }
            };
            let consumed = 1 + usize::from(line.is_some());
            Ok((Cond::Say { line }, consumed))
        }
        // ⭐ KDR-76: `ground <подстрока> count<CMP><n>`.
        "ground" => {
            let Some(substring) = tokens.get(1) else {
                return Err("ground жду подстроку описания предмета".to_owned());
            };
            let Some(count) = tokens.get(2) else {
                return Err("жду `ground <подстрока> count<CMP><n>`".to_owned());
            };
            let Some(rest) = count.strip_prefix("count") else {
                return Err(format!("второй токен ground жду `count<CMP><n>`, а не `{count}`"));
            };
            let (cmp, value) = parse_cmp_value(rest)?;
            Ok((
                Cond::Ground {
                    substring: substring.clone(),
                    cmp,
                    value,
                },
                3,
            ))
        }
        "box" => {
            let Some(substring) = tokens.get(1) else {
                return Err("box жду подстроку описания предмета полки".to_owned());
            };
            let Some(count) = tokens.get(2) else {
                return Err("жду `box <подстрока> count<CMP><n>`".to_owned());
            };
            let Some(rest) = count.strip_prefix("count") else {
                return Err(format!("второй токен box жду `count<CMP><n>`, а не `{count}`"));
            };
            let (cmp, value) = parse_cmp_value(rest)?;
            Ok((
                Cond::Box {
                    substring: substring.clone(),
                    cmp,
                    value,
                },
                3,
            ))
        }
        // ⭐ KDR-117: `shelf <подстрока> count<CMP><n>` — полка АКТИВНОГО окна трупа.
        "shelf" => {
            let Some(substring) = tokens.get(1) else {
                return Err("shelf жду подстроку описания предмета полки трупа".to_owned());
            };
            let Some(count) = tokens.get(2) else {
                return Err("жду `shelf <подстрока> count<CMP><n>`".to_owned());
            };
            let Some(rest) = count.strip_prefix("count") else {
                return Err(format!(
                    "второй токен shelf жду `count<CMP><n>`, а не `{count}`"
                ));
            };
            let (cmp, value) = parse_cmp_value(rest)?;
            Ok((
                Cond::CorpseShelf {
                    substring: substring.clone(),
                    cmp,
                    value,
                },
                3,
            ))
        }
        // ⭐ KDR-93: `picture <подстрока> count<CMP><n>` — картинки нарисованного кадра.
        "picture" => {
            let Some(substring) = tokens.get(1) else {
                return Err("picture жду подстроку ключа картинки".to_owned());
            };
            let Some(count) = tokens.get(2) else {
                return Err("жду `picture <подстрока> count<CMP><n>`".to_owned());
            };
            let Some(rest) = count.strip_prefix("count") else {
                return Err(format!("второй токен picture жду `count<CMP><n>`, а не `{count}`"));
            };
            let (cmp, value) = parse_cmp_value(rest)?;
            Ok((
                Cond::Picture {
                    substring: substring.clone(),
                    cmp,
                    value,
                },
                3,
            ))
        }
        // ⭐ KDR-100: `scatter <подстрока> count<CMP><n>` — модели лежащих предметов в мире.
        "scatter" => {
            let Some(substring) = tokens.get(1) else {
                return Err("scatter жду подстроку ключа скина".to_owned());
            };
            let Some(count) = tokens.get(2) else {
                return Err("жду `scatter <подстрока> count<CMP><n>`".to_owned());
            };
            let Some(rest) = count.strip_prefix("count") else {
                return Err(format!(
                    "второй токен scatter жду `count<CMP><n>`, а не `{count}`"
                ));
            };
            let (cmp, value) = parse_cmp_value(rest)?;
            Ok((
                Cond::Scatter {
                    substring: substring.clone(),
                    cmp,
                    value,
                },
                3,
            ))
        }
        "message" => {
            let Some(value) = tokens.get(1) else {
                return Err("message жду подстроку".to_owned());
            };
            Ok((Cond::Message(value.clone()), 2))
        }
        // ⭐ KDR-88: `rounds <имя> <cmp> <n>` — счётчик магазина активного ствола.
        "rounds" => {
            let (Some(name), Some(cmp_token), Some(value_token)) =
                (tokens.get(1), tokens.get(2), tokens.get(3))
            else {
                return Err("жду `rounds <имя> <cmp> <n>`".to_owned());
            };
            let cmp = Cmp::parse(cmp_token).ok_or("жду оператор >=|<=|>|<|==|!=")?;
            let value: i32 = value_token
                .parse()
                .map_err(|_| format!("`{value_token}` — не число"))?;
            Ok((Cond::Rounds { name: name.clone(), cmp, value }, 4))
        }
        // ⭐ KDR-89: `grid on|off` — слой-замена конусов обзора клавиши L.
        "grid" => match tokens.get(1).map(String::as_str) {
            Some("on") => Ok((Cond::Grid(true), 2)),
            Some("off") => Ok((Cond::Grid(false), 2)),
            _ => Err("жду `grid on` или `grid off`".to_owned()),
        },
        // ⭐ KDR-88: `held` / `held no` / `held <подстрока>` — курсор drag&drop.
        "held" => match tokens.get(1).map(String::as_str) {
            None => Ok((Cond::Held(HeldWant::Something), 1)),
            Some("no") => Ok((Cond::Held(HeldWant::Empty), 2)),
            Some(substring) => Ok((
                Cond::Held(HeldWant::Contains(substring.to_owned())),
                2,
            )),
        },
        "turn" => {
            let Some(side) = tokens.get(1) else {
                return Err("turn жду со стороной".to_owned());
            };
            Ok((Cond::Turn(side.clone()), 2))
        }
        "level" => {
            let Some(name) = tokens.get(1) else {
                return Err("level жду с именем карты".to_owned());
            };
            Ok((Cond::Level(name.clone()), 2))
        }
        "exit_question" => match tokens.get(1).map(String::as_str) {
            None => Ok((Cond::ExitQuestion { raised: true }, 1)),
            Some("no") => Ok((Cond::ExitQuestion { raised: false }, 2)),
            Some(other) => Err(format!(
                "после exit_question жду `no` или ничего, а не `{other}`"
            )),
        },
        // ⭐ KDR-90: `door <имя> <open|shut|moving> [no]`.
        "door" => {
            let name = tokens
                .get(1)
                .cloned()
                .ok_or("door жду с именем двери и состоянием (open|shut|moving)")?;
            // review KDR-90: съеденное — точное число токенов условия, а не
            // `tokens.len().min(4)`: на `door X open timeout 600` то выражение
            // проглатывало `timeout` и оставляло `parse_timeout_flag` голый `600`.
            let (open, moving, phase, used) = match tokens.get(2).map(String::as_str) {
                Some("open") => (Some(true), None, None, 3),
                Some("shut") => (Some(false), None, None, 3),
                Some("moving") => match tokens.get(3).map(String::as_str) {
                    None => (None, Some(true), None, 3),
                    Some("no") => (None, Some(false), None, 4),
                    Some(other) => {
                        return Err(format!(
                            "после `door … moving` жду `no` или ничего, а не `{other}`"
                        ))
                    }
                },
                // ⭐ KDR-97: `door <имя> phase<CMP><n>` — фаза створки в процентах.
                Some(state) if state.starts_with("phase") => {
                    let (cmp, value) = parse_cmp_value(state.strip_prefix("phase").expect("phase"))?;
                    (None, None, Some((cmp, value)), 3)
                }
                Some(other) => {
                    return Err(format!(
                        "после door <имя> жду open|shut|moving|phase<CMP><n>, а не `{other}`"
                    ))
                }
                None => return Err("door жду с состоянием (open|shut|moving|phase…)".to_owned()),
            };
            Ok((
                Cond::Door {
                    name,
                    open,
                    moving,
                    phase,
                },
                used,
            ))
        }
        "game_ended" => match tokens.get(1).map(String::as_str) {
            None => Ok((
                Cond::GameEnded {
                    raised: true,
                    win: None,
                },
                1,
            )),
            Some("win") => Ok((
                Cond::GameEnded {
                    raised: true,
                    win: Some(true),
                },
                2,
            )),
            Some("lose") => Ok((
                Cond::GameEnded {
                    raised: true,
                    win: Some(false),
                },
                2,
            )),
            Some("no") => Ok((
                Cond::GameEnded {
                    raised: false,
                    win: None,
                },
                2,
            )),
            Some(other) => Err(format!(
                "после game_ended жду `win`, `lose`, `no` или ничего, а не `{other}`"
            )),
        },
        "bring_question" => match tokens.get(1).map(String::as_str) {
            // `timeout 300` не наш: его съедает parse_timeout_flag по числу потреблённых.
            None | Some("timeout") => Ok((Cond::BringQuestion { raised: true }, 1)),
            Some("no") => Ok((Cond::BringQuestion { raised: false }, 2)),
            Some(other) => Err(format!(
                "после bring_question жду `no` или ничего, а не `{other}`"
            )),
        },
        "recruit_question" => match tokens.get(1).map(String::as_str) {
            None | Some("timeout") => Ok((Cond::RecruitQuestion { raised: true }, 1)),
            Some("no") => Ok((Cond::RecruitQuestion { raised: false }, 2)),
            Some(other) => Err(format!(
                "после recruit_question жду `no` или ничего, а не `{other}`"
            )),
        },
        "quest" => {
            let Some(name) = tokens.get(1) else {
                return Err("quest жду с именем квеста".to_owned());
            };
            let Some(state) = tokens.get(2) else {
                return Err("quest жду с состоянием (Started|Completed|...)".to_owned());
            };
            Ok((Cond::Quest { name: name.clone(), state: state.clone() }, 3))
        }
        "money" => {
            let cmp = tokens
                .get(1)
                .and_then(|token| Cmp::parse(token))
                .ok_or("money жду оператор >= <= > < == !=")?;
            let value = parse_i32(tokens.get(2))?;
            Ok((Cond::Money { cmp, value }, 3))
        }
        "icons" => {
            let cmp = tokens
                .get(1)
                .and_then(|token| Cmp::parse(token))
                .ok_or("icons жду оператор >= <= > < == !=")?;
            let value = parse_i32(tokens.get(2))?;
            Ok((Cond::Icons { cmp, value }, 3))
        }
        "consistent" => Ok((Cond::Consistent, 1)),
        other => Err(format!(
            "неизвестное условие `{other}` \
             (screen|bodies|trace|hp|camera|trade|say|turn|level|exit_question|bring_question|quest|money|icons|game_ended|consistent)"
        )),
    }
}

/// `bodies [where ф=з …] предикат…` — фильтры до предикатов; предикат опознаётся по
/// `count`/`target`/`hp`/`alive`.
fn parse_bodies_cond(tokens: &[String]) -> Result<(Cond, usize), String> {
    let mut used = 1;
    let mut filters = Vec::new();
    if tokens.get(used).map(String::as_str) == Some("where") {
        used += 1;
        while used < tokens.len() {
            let token = &tokens[used];
            let is_filter =
                token.contains('=') && !starts_with_predicate(token) && !token.starts_with("count");
            if !is_filter {
                break;
            }
            filters.push(parse_filter(token)?);
            used += 1;
        }
        if filters.is_empty() {
            return Err("`where` есть, а фильтров нет".to_owned());
        }
    }
    let mut preds = Vec::new();
    while used < tokens.len() {
        let token = &tokens[used];
        if token == "timeout" {
            break;
        }
        if let Some(rest) = token.strip_prefix("count") {
            let (cmp, value) = parse_cmp_value(rest)?;
            preds.push(BodyPred::Count(cmp, value));
        } else if token == "target!=none" {
            preds.push(BodyPred::TargetIsNone(false));
        } else if token == "target=none" {
            preds.push(BodyPred::TargetIsNone(true));
        } else if let Some(rest) = token.strip_prefix("hp") {
            let (cmp, value) = parse_cmp_value(rest)?;
            preds.push(BodyPred::Hp(cmp, value));
        } else if let Some(rest) = token.strip_prefix("mp") {
            let (cmp, value) = parse_cmp_value(rest)?;
            preds.push(BodyPred::Mp(cmp, value));
        } else if token == "alive" {
            preds.push(BodyPred::Count(Cmp::Ge, 1));
        } else {
            return Err(format!("неизвестный предикат `{token}`"));
        }
        used += 1;
    }
    if preds.is_empty() {
        return Err("не назван ни один предикат (count|target|hp|alive)".to_owned());
    }
    Ok((Cond::Bodies { filters, preds }, used))
}

fn starts_with_predicate(token: &str) -> bool {
    token.starts_with("count")
        || token.starts_with("hp")
        || token.starts_with("mp")
        || token.starts_with("target")
        || token == "alive"
}

/// `subteam=police` / `sys_name~=police` — точное и подстрочное сравнение.
fn parse_filter(token: &str) -> Result<BodyFilter, String> {
    if let Some((field, value)) = token.split_once("~=") {
        return Ok(BodyFilter {
            field: field.to_owned(),
            substring: true,
            value: value.to_owned(),
        });
    }
    let (field, value) = token
        .split_once('=')
        .ok_or_else(|| format!("фильтр `{token}` без `=` или `~=`"))?;
    Ok(BodyFilter {
        field: field.to_owned(),
        substring: false,
        value: value.to_owned(),
    })
}

fn parse_cmp_value(rest: &str) -> Result<(Cmp, i32), String> {
    // rest — например `>=3`; операторы по убыванию длины
    for op in [">=", "<=", "==", "!=", ">", "<"] {
        if let Some(value) = rest.strip_prefix(op) {
            let cmp = Cmp::parse(op).expect("перечисленные операторы разбираются");
            let value: i32 = value.parse().map_err(|_| format!("`{value}` — не число"))?;
            return Ok((cmp, value));
        }
    }
    Err(format!("`{rest}` — не `оператор+число`"))
}

/// Имя клавиши → [`winit::keyboard::KeyCode`]. Однобуквенные — буквенные клавиши,
/// цифры — верхний ряд, остальное — по имени (`Enter`, `Tab`, `Escape`, `Space`,
/// `Alt`, `F5`, …).
///
/// # Errors
/// Неизвестное имя — ошибка с перечнем правил.
pub fn parse_key(name: &str) -> Result<winit::keyboard::KeyCode, String> {
    use winit::keyboard::KeyCode as K;
    if name.len() == 1 {
        let ch = name.chars().next().expect("длина 1");
        let letter = ch.to_ascii_uppercase();
        if letter.is_ascii_uppercase() {
            let code = match letter {
                'A' => K::KeyA,
                'B' => K::KeyB,
                'C' => K::KeyC,
                'D' => K::KeyD,
                'E' => K::KeyE,
                'F' => K::KeyF,
                'G' => K::KeyG,
                'H' => K::KeyH,
                'I' => K::KeyI,
                'J' => K::KeyJ,
                'K' => K::KeyK,
                'L' => K::KeyL,
                'M' => K::KeyM,
                'N' => K::KeyN,
                'O' => K::KeyO,
                'P' => K::KeyP,
                'Q' => K::KeyQ,
                'R' => K::KeyR,
                'S' => K::KeyS,
                'T' => K::KeyT,
                'U' => K::KeyU,
                'V' => K::KeyV,
                'W' => K::KeyW,
                'X' => K::KeyX,
                'Y' => K::KeyY,
                'Z' => K::KeyZ,
                _ => return Err(format!("неизвестная клавиша `{name}`")),
            };
            return Ok(code);
        }
        if let Some(index) = "123456789".chars().position(|d| d == ch) {
            return Ok([
                K::Digit1,
                K::Digit2,
                K::Digit3,
                K::Digit4,
                K::Digit5,
                K::Digit6,
                K::Digit7,
                K::Digit8,
                K::Digit9,
            ][index]);
        }
        if ch == '0' {
            return Ok(K::Digit0);
        }
    }
    Ok(match name {
        "Tab" => K::Tab,
        "Enter" => K::Enter,
        "NumpadEnter" => K::NumpadEnter,
        "Escape" | "Esc" => K::Escape,
        "Space" => K::Space,
        "Alt" | "AltLeft" => K::AltLeft,
        "AltRight" => K::AltRight,
        "Ctrl" | "ControlLeft" => K::ControlLeft,
        "Shift" | "ShiftLeft" => K::ShiftLeft,
        "Home" => K::Home,
        "Left" => K::ArrowLeft,
        "Right" => K::ArrowRight,
        "Up" => K::ArrowUp,
        "Down" => K::ArrowDown,
        "F5" => K::F5,
        "F9" => K::F9,
        _ => return Err(format!("неизвестная клавиша `{name}`")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::KeyCode;

    fn parse_one(line: &str) -> Cmd {
        parse(line).expect("разбор").steps.remove(0).cmd
    }

    #[test]
    fn comments_and_empty_lines_are_skipped() {
        let scenario = parse(
            "# заголовок\n\
             \n\
             launch -level h_house # флаги\n\
             end_turn\n",
        )
        .expect("разбор");
        let lines: Vec<usize> = scenario.steps.iter().map(|step| step.line_no).collect();
        assert_eq!(lines, vec![3, 4]);
        assert_eq!(
            scenario.steps[0].cmd,
            Cmd::Launch(vec!["-level".to_owned(), "h_house".to_owned()])
        );
    }

    #[test]
    fn quoted_names_survive_tokenizing() {
        assert_eq!(
            parse_one(r#"click ui "новая игра""#),
            Cmd::ClickUi("новая игра".to_owned())
        );
    }

    /// ⭐ KDR-97: `door <имя> phase<CMP><n>` — фаза створки в процентах; прежние
    /// формы (`open|shut|moving [no]`) не сломаны, `timeout` не проглатывается.
    #[test]
    fn door_phase_condition_parses_and_keeps_the_timeout() {
        let scenario = parse(
            "wait until door Door_02 phase>=40 timeout 5000\n\
             expect door Door_02 phase<95\n\
             expect door Door_02 open\n\
             expect door Door_02 moving no\n",
        )
        .expect("разбор");
        let mut steps = scenario.steps.into_iter();
        match steps.next().expect("шаг 1").cmd {
            Cmd::WaitUntil {
                cond:
                    Cond::Door {
                        name,
                        open: None,
                        moving: None,
                        phase: Some((cmp, value)),
                    },
                timeout,
            } => {
                assert_eq!(name, "Door_02");
                assert!(cmp.check(50, 40) && !cmp.check(30, 40));
                assert_eq!(value, 40);
                assert!(timeout > 0, "timeout не проглочен: {timeout}");
            }
            other => panic!("шаг 1: {other:?}"),
        }
        match steps.next().expect("шаг 2").cmd {
            Cmd::Expect(Cond::Door {
                phase: Some((_, value)),
                ..
            }) => assert_eq!(value, 95),
            other => panic!("шаг 2: {other:?}"),
        }
        match steps.next().expect("шаг 3").cmd {
            Cmd::Expect(Cond::Door {
                open: Some(true),
                moving: None,
                phase: None,
                ..
            }) => {}
            other => panic!("шаг 3: {other:?}"),
        }
        match steps.next().expect("шаг 4").cmd {
            Cmd::Expect(Cond::Door {
                open: None,
                moving: Some(false),
                phase: None,
                ..
            }) => {}
            other => panic!("шаг 4: {other:?}"),
        }
    }

    /// Пример условия из ТЗ владельца — он же контракт парсера.
    #[test]
    fn the_owner_example_condition_parses() {
        let cmd = parse_one("expect bodies where subteam=police count>=3 target!=none");
        let Cmd::Expect(Cond::Bodies { filters, preds }) = cmd else {
            panic!("не то условие: {cmd:?}");
        };
        assert_eq!(
            filters,
            vec![BodyFilter {
                field: "subteam".to_owned(),
                substring: false,
                value: "police".to_owned(),
            }]
        );
        assert_eq!(
            preds,
            vec![BodyPred::Count(Cmp::Ge, 3), BodyPred::TargetIsNone(false),]
        );
    }

    #[test]
    fn trace_condition_eats_within_and_actor() {
        let cmd = parse_one(
            "wait until trace has shot_start within 100 ticks actor~police distinct>=3 timeout 500",
        );
        let Cmd::WaitUntil {
            cond:
                Cond::TraceHas {
                    kind,
                    within,
                    actor,
                    distinct,
                    ..
                },
            timeout,
        } = cmd
        else {
            panic!("не то условие: {cmd:?}");
        };
        assert_eq!(kind, "shot_start");
        assert_eq!(within, Some(100));
        assert_eq!(actor.as_deref(), Some("police"));
        assert_eq!(distinct, Some((Cmp::Ge, 3)));
        assert_eq!(timeout, 500);
    }

    #[test]
    fn bodies_substring_filter_and_hp_predicate() {
        let cmd = parse_one("expect bodies where sys_name~=pol hp>=1 count>=2");
        let Cmd::Expect(Cond::Bodies { filters, preds }) = cmd else {
            panic!("не то условие: {cmd:?}");
        };
        assert_eq!(filters.len(), 1);
        assert!(filters[0].substring);
        assert_eq!(
            preds,
            vec![BodyPred::Hp(Cmp::Ge, 1), BodyPred::Count(Cmp::Ge, 2)]
        );
    }

    #[test]
    fn sandbox_and_click_grammar() {
        assert_eq!(
            parse_one("sandbox teleport job 1234"),
            Cmd::Sandbox(SandboxCmd::Teleport {
                name: "job".to_owned(),
                hex: 1234,
            })
        );
        assert_eq!(
            parse_one("click body toru alt"),
            Cmd::ClickBody {
                name: "toru".to_owned(),
                alt: true,
            }
        );
        assert_eq!(
            parse_one("sandbox relation police player enemy"),
            Cmd::Sandbox(SandboxCmd::Relation {
                a: "police".to_owned(),
                b: "player".to_owned(),
                relation: "enemy".to_owned(),
            })
        );
        assert_eq!(
            parse_one("sandbox freeze_ai on"),
            Cmd::Sandbox(SandboxCmd::FreezeAi(true))
        );
    }

    #[test]
    fn keys_parse() {
        assert_eq!(parse_key("Y").unwrap(), KeyCode::KeyY);
        assert_eq!(parse_key("Enter").unwrap(), KeyCode::Enter);
        assert_eq!(parse_key("Esc").unwrap(), KeyCode::Escape);
        assert_eq!(parse_key("5").unwrap(), KeyCode::Digit5);
        assert_eq!(parse_key("0").unwrap(), KeyCode::Digit0);
        assert!(parse_key("Nonesuch").is_err());
    }

    #[test]
    fn broken_lines_report_line_numbers() {
        let error = parse("end_turn\nfrobnicate 1").expect_err("должна быть ошибка");
        assert_eq!(error.line_no, 2);
        assert!(error.why.contains("неизвестная команда"), "{}", error.why);
    }

    #[test]
    fn wait_screen_defaults_to_a_timeout() {
        assert_eq!(
            parse_one("wait screen game"),
            Cmd::WaitScreen {
                name: "game".to_owned(),
                timeout: DEFAULT_TIMEOUT_TICKS,
            }
        );
        assert_eq!(
            parse_one("wait screen TradeScreen timeout 900"),
            Cmd::WaitScreen {
                name: "TradeScreen".to_owned(),
                timeout: 900,
            }
        );
    }

    #[test]
    fn set_speed_parses_and_rejects_zero() {
        assert_eq!(parse_one("set_speed 10"), Cmd::SetSpeed(10));
        assert!(parse("set_speed 0").is_err(), "ноль запрещён");
        assert!(parse("set_speed много").is_err());
    }

    #[test]
    fn hp_camera_turn_conditions() {
        assert_eq!(
            parse_one("expect hp player >= 10"),
            Cmd::Expect(Cond::Hp {
                who: "player".to_owned(),
                cmp: Cmp::Ge,
                value: 10,
            })
        );
        assert_eq!(
            parse_one("expect camera at 4321"),
            Cmd::Expect(Cond::CameraAt(4321))
        );
        assert_eq!(
            parse_one("expect turn enemy"),
            Cmd::Expect(Cond::Turn("enemy".to_owned()))
        );
        assert_eq!(
            parse_one("expect trade"),
            Cmd::Expect(Cond::Trade { partner: None })
        );
        assert_eq!(
            parse_one("expect trade partner~doshi"),
            Cmd::Expect(Cond::Trade {
                partner: Some("doshi".to_owned())
            })
        );
    }

    // -- KDR-96: `say line~<префикс>` — строка реплики начинается с имени спикера --------------

    #[test]
    fn say_condition_parses_with_and_without_line_prefix() {
        // голая форма — «окно открыто», как прежде.
        assert_eq!(
            parse_one("expect say"),
            Cmd::Expect(Cond::Say { line: None })
        );
        // форма KDR-96: префикс строки реплики. Пробел внутри — в кавычках токенизатора
        // («Сам Ли»), как и всюду в DSL.
        assert_eq!(
            parse_one("expect say line~\"Сам Ли\""),
            Cmd::Expect(Cond::Say {
                line: Some("Сам Ли".to_owned())
            })
        );
        assert_eq!(
            parse_one("wait until say line~Троль timeout 300"),
            Cmd::WaitUntil {
                cond: Cond::Say {
                    line: Some("Троль".to_owned())
                },
                timeout: 300,
            }
        );
        // чужой ключ — ошибка разбора, а не молчаливое «окно открыто».
        assert!(
            parse("expect say contains~Сам").is_err(),
            "ключ только line~"
        );
    }

    // -- `R9`: DSL приёмки выхода с уровня ---------------------------------------------------

    // -- KDR-68: одинарный клик против двойного -----------------------------------------------

    #[test]
    fn selected_and_camera_at_body_conditions_parse() {
        assert_eq!(
            parse_one("expect selected patrol_drone"),
            Cmd::Expect(Cond::Selected {
                name: "patrol_drone".to_owned()
            })
        );
        assert_eq!(
            parse_one("wait until camera at body patrol_drone timeout 600"),
            Cmd::WaitUntil {
                cond: Cond::CameraAtBody {
                    name: "patrol_drone".to_owned()
                },
                timeout: 600,
            }
        );
        // старая форма `camera at <hex>` не сломалась
        assert_eq!(
            parse_one("expect camera at 4321"),
            Cmd::Expect(Cond::CameraAt(4321))
        );
        assert!(parse("expect camera at body").is_err(), "жду имя тела");
        assert!(parse("expect selected").is_err(), "жду имя тела");
    }

    #[test]
    fn level_and_exit_question_conditions_parse() {
        assert_eq!(
            parse_one("expect level china_town"),
            Cmd::Expect(Cond::Level("china_town".to_owned()))
        );
        assert_eq!(
            parse_one("expect exit_question"),
            Cmd::Expect(Cond::ExitQuestion { raised: true })
        );
        assert_eq!(
            parse_one("wait until exit_question no timeout 300"),
            Cmd::WaitUntil {
                cond: Cond::ExitQuestion { raised: false },
                timeout: 300,
            }
        );
        assert!(
            parse("expect exit_question yes").is_err(),
            "жду `no` или ничего"
        );
    }

    // -- KDR-77: bring-квесты по именам наборов item_sets ----------------------------------

    #[test]
    fn bring_quest_and_money_conditions_parse() {
        assert_eq!(
            parse_one("expect bring_question"),
            Cmd::Expect(Cond::BringQuestion { raised: true })
        );
        assert_eq!(
            parse_one("wait until bring_question no timeout 300"),
            Cmd::WaitUntil {
                cond: Cond::BringQuestion { raised: false },
                timeout: 300,
            }
        );
        assert_eq!(
            parse_one("expect quest samlee___0 Completed"),
            Cmd::Expect(Cond::Quest {
                name: "samlee___0".to_owned(),
                state: "Completed".to_owned(),
            })
        );
        assert_eq!(
            parse_one("expect money <= 100"),
            Cmd::Expect(Cond::Money {
                cmp: Cmp::Le,
                value: 100,
            })
        );
        assert_eq!(
            parse_one("expect icons >= 1"),
            Cmd::Expect(Cond::Icons {
                cmp: Cmp::Ge,
                value: 1,
            })
        );
        assert_eq!(
            parse_one("sandbox give_set notebook"),
            Cmd::Sandbox(SandboxCmd::GiveSet {
                name: "notebook".to_owned(),
                to: None,
            })
        );
        // ⭐ KDR-117: деньги в рюкзак, полка трупа и взятие с неё -- новый ввод задачи.
        assert_eq!(
            parse_one("sandbox put_backpack 62 money500"),
            Cmd::Sandbox(SandboxCmd::PutBackpack {
                name: "62".to_owned(),
                money: 500,
            })
        );
        assert_eq!(
            parse_one("sandbox take_shelf stormtrooper_2 money(500)"),
            Cmd::Sandbox(SandboxCmd::TakeShelf {
                name: "stormtrooper_2".to_owned(),
                what: "money(500)".to_owned(),
            })
        );
        assert_eq!(
            parse_one("expect shelf money(500) count>=1"),
            Cmd::Expect(Cond::CorpseShelf {
                substring: "money(500)".to_owned(),
                cmp: Cmp::Ge,
                value: 1,
            })
        );
        assert_eq!(
            parse_one("sandbox give_set money500 soldier_b"),
            Cmd::Sandbox(SandboxCmd::GiveSet {
                name: "money500".to_owned(),
                to: Some("soldier_b".to_owned()),
            })
        );
        assert!(
            parse("expect bring_question yes").is_err(),
            "жду `no` или ничего"
        );
    }

    // -- KDR-71: флаг конца игры и отрицательная форма `screen` ------------------------------

    #[test]
    fn game_ended_and_screen_negation_parse() {
        assert_eq!(
            parse_one("expect game_ended"),
            Cmd::Expect(Cond::GameEnded {
                raised: true,
                win: None
            })
        );
        assert_eq!(
            parse_one("wait until game_ended lose timeout 300"),
            Cmd::WaitUntil {
                cond: Cond::GameEnded {
                    raised: true,
                    win: Some(false)
                },
                timeout: 300,
            }
        );
        assert_eq!(
            parse_one("expect game_ended win"),
            Cmd::Expect(Cond::GameEnded {
                raised: true,
                win: Some(true)
            })
        );
        assert_eq!(
            parse_one("expect game_ended no"),
            Cmd::Expect(Cond::GameEnded {
                raised: false,
                win: None
            })
        );
        assert!(parse("expect game_ended yes").is_err(), "жду win|lose|no");
        assert_eq!(
            parse_one("expect screen options2 no"),
            Cmd::Expect(Cond::Screen {
                name: "options2".to_owned(),
                present: false
            })
        );
        assert_eq!(
            parse_one("expect screen options2"),
            Cmd::Expect(Cond::Screen {
                name: "options2".to_owned(),
                present: true
            })
        );
    }

    #[test]
    fn exit_sandbox_commands_parse() {
        assert_eq!(
            parse_one("sandbox board player armored_vechicle"),
            Cmd::Sandbox(SandboxCmd::Board {
                passenger: "player".to_owned(),
                carrier: "armored_vechicle".to_owned(),
            })
        );
        assert_eq!(
            parse_one("sandbox teleport_exit player 1"),
            Cmd::Sandbox(SandboxCmd::TeleportExit {
                name: "player".to_owned(),
                slot: Some(1),
            })
        );
        assert_eq!(
            parse_one("sandbox teleport_exit player"),
            Cmd::Sandbox(SandboxCmd::TeleportExit {
                name: "player".to_owned(),
                slot: None,
            })
        );
        assert_eq!(
            parse_one("sandbox team armored player"),
            Cmd::Sandbox(SandboxCmd::Team {
                name: "armored".to_owned(),
                team: "player".to_owned(),
            })
        );
        assert_eq!(
            parse_one("sandbox hp player 5"),
            Cmd::Sandbox(SandboxCmd::Hp {
                name: "player".to_owned(),
                hp: 5,
            })
        );
        assert_eq!(parse_one("dump exits"), Cmd::DumpExits);
    }

    #[test]
    fn mp_predicate_parses_and_survives_filter_ambiguity() {
        let cmd = parse_one("expect bodies where team=player mp>=1 count>=2");
        let Cmd::Expect(Cond::Bodies { filters, preds }) = cmd else {
            panic!("не то условие");
        };
        assert_eq!(filters.len(), 1, "`team=player` — фильтр, не предикат");
        assert_eq!(
            preds,
            vec![BodyPred::Mp(Cmp::Ge, 1), BodyPred::Count(Cmp::Ge, 2)]
        );
    }

    // -- KDR-72: инварианты целостности и швы взлома ------------------------------------------

    #[test]
    fn consistency_condition_and_hack_sandbox_parse() {
        assert_eq!(
            parse_one("expect consistent"),
            Cmd::Expect(Cond::Consistent)
        );
        assert_eq!(
            parse_one("wait until consistent timeout 300"),
            Cmd::WaitUntil {
                cond: Cond::Consistent,
                timeout: 300,
            }
        );
        assert_eq!(
            parse_one("sandbox hack patrol_drone"),
            Cmd::Sandbox(SandboxCmd::Hack {
                target: "patrol_drone".to_owned(),
            })
        );
        assert_eq!(
            parse_one("sandbox wisdom player 500"),
            Cmd::Sandbox(SandboxCmd::Wisdom {
                name: "player".to_owned(),
                value: 500,
            })
        );
    }
}
