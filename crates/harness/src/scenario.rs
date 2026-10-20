//! Парсер DSL внешних сценариев. Построчные команды, `#`-комментарии, имена с пробелами —
//! в кавычках. Синтаксис держится ПРАГМАТИЧНЫМ: пробел-разделитель, `=` для точных фильтров,
//! `~` для подстрок, `>=/<=/>/</==/!=` для сравнений.
//!
//! Полная спека команд — в `crates/harness/README.md`; парсер и исполнитель согласованы
//! юнит-тестами внизу этого модуля.
use crate::parse_cmd::parse_line;
use crate::syntax::SyntaxError;

/// Один шаг сценария — разобранная команда.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// `launch <флаги>` — запуск игры с CLI-флагами (`-level h_house`, `-rngseed 7`, …).
    Launch(Vec<String>),
    /// `click ui <имя>` — клик по кнопке меню или виджету интерфейса по имени.
    ClickUi(String),
    /// `click world <hex>` — клик по гексу карты (проекция гекса на экран).
    ClickWorld(u32),
    /// `hover world <hex>` — навести мышь на гекс БЕЗ клика: проекция гекса
    /// на экран + [`Host::move_mouse`](crate::host::Host::move_mouse); после этого `press V` бросает гранату в точку
    /// под курсором, не трогая тактический клик.
    HoverWorld(u32),
    /// `hover body <имя>` — курсор на экранную точку тела (как `click body`, без клика).
    HoverBody(String),
    /// `click body <имя> [alt]` — клик по телу; `alt` держит Alt (курсор «использовать»).
    ClickBody { name: String, alt: bool },
    /// `click object <имя>` — полный клик над ОБЪЕКТОМ карты: курсор на гекс размещения, кадровая
    /// цепочка выбора менеджера, тактический клик (`GameScene::debug_click_object`). Без камеры и
    /// луча (как `sandbox use_object`), но с настоящим входом: выбор `Use`/`Hack`-менеджера над
    /// контейнером.
    ClickObject(String),
    /// `click icon <n>` — клик по `n`-му значку врага над интерфейсом.
    ClickIcon(u32),
    /// `click screen <x> <y>` — сырой клик в физические пиксели кадра.
    ClickScreen(i32, i32),
    /// `press <клавиша>` — нажать и отпустить.
    Press(winit::keyboard::KeyCode),
    /// `press <клавиша> down|up` — нажать БЕЗ отпускания / отпустить. Для клавиш-удержаний
    /// оригинала: слой пересчитывается каждый кадр из состояния клавиши, полный `press` держит её
    /// один кадр. (`gs_tip_visibility` «Зоны видимости (Заж. L)» у оригинала — hold БЕЛЫХ КОНУСОВ,
    /// которых у порта нет; сценарий kdr89_hexgrid down/up закрепляет, что L сетку тактических
    /// меток не трогает.)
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
    /// `dump objects` — реестр разрушаемых объектов текущей карты
    /// (имя/материал/прочность/гекс/разрушен?) — калибровка взрывов в сценариях.
    DumpObjects,
    /// `dump trade` — партнёр/прилавок/кошелёк и последние сообщения экрана.
    DumpTrade,
    /// `dump exits` — зоны выхода текущей карты (слот → гексы), чтобы сценарий не
    /// хардкодил координаты стыка.
    DumpExits,
    /// п.4 аудита 28.09: `dump layers` — сколько гексов несёт каждый тактический слой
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
    /// `sandbox god <team|имя> on|off` — тело/команда перестаёт умирать от любого урона (ОЗ не ниже 1).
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
    /// `sandbox arm <имя> <граната>` — положить гранату в активную руку
    /// тела ([`kdgame::level::scene::GameScene::debug_arm_grenade`]); после этого
    /// `press V` бросает её в точку под курсором (клик по объекту ставит курсор на
    /// его гекс размещения).
    Arm { name: String, grenade: String },
    /// `sandbox camera_to <hex>` — поставить камеру над гексом
    /// ([`kdgame::level::scene::GameScene::debug_camera_to`]); наведение и клики по
    /// миру требуют, чтобы гекс проецировался в кадр.
    CameraTo(u32),
    /// `sandbox use_body <имя>` — тестовый шов клика по телу без курсора
    /// ([`kdgame::level::scene::GameScene::debug_use_body`]).
    UseBody(String),
    /// `sandbox hack <цель>` — шов [`kdgame::level::scene::GameScene::debug_hack`];
    /// актёр — кто выделен (`sandbox select …` перед этим).
    Hack { target: String },
    /// `sandbox wisdom <имя> <n>` — шов
    /// [`kdgame::level::scene::GameScene::debug_set_wisdom`]; `n >= 100` гарантирует успех
    /// броска взлома при закреплённом зерне.
    Wisdom { name: String, value: i32 },
    /// `sandbox add_rank <имя>` — глагол скрипта `add_rank(<имя>)` тем же входом
    /// ([`kdgame::level::scene::GameScene::debug_add_rank`]): звание +1 до предела таблицы.
    AddRank(String),
    /// `sandbox first_phrase_said <имя>` — отметить первую фразу 1.8 этого имени сказанной
    /// ([`kdgame::level::scene::GameScene::debug_mark_first_phrase_said`]), как в сейве, где она
    /// уже прозвучала: ходьба мимо такого NPC не останавливается.
    FirstPhraseSaid(String),
    /// `sandbox counter <имя> <n>` — записать счётчик кампании тем же писателем, что акты
    /// (`debug_set_campaign_counter`): у ВЗ так задаются «очки престижа» `rank`.
    Counter { name: String, value: i32 },
    /// `sandbox config <ключ> <n>` — записать целый ключ в реестр настроек процесса (как правка в окне
    /// настроек): так сценарий включает галки YOLO (`port.yolo.*`), не трогая файлы машины.
    Config { key: String, value: i32 },
    /// `sandbox act <имя>` — поставить в очередь именованный акт кампании, как его ставит
    /// сработавший триггер ([`kdgame::level::scene::GameScene::debug_run_campaign_act`]).
    Act(String),
    /// `sandbox use_object <имя>` — шов
    /// [`kdgame::level::scene::GameScene::debug_use_object`]: щелчок-«использовать» по
    /// ОБЪЕКТУ карты (дверь, банкомат, сейф) без камеры и луча; актёр — кто выделен.
    UseObject(String),
    /// Подъём первого предмета полки окна-хранилища в рюкзак названного тела
    /// ([`kdgame::level::scene::GameScene::debug_take_from_box`]); деньги — в кошелёк.
    TakeFromBox(String),
    /// `sandbox take_shelf <имя> <подстрока>` — «забрать» с полки трупа
    /// предмет, чьё описание содержит подстроку
    /// ([`kdgame::level::scene::GameScene::debug_take_from_corpse_shelf`]); деньги —
    /// в кошелёк отряда, вещь — на курсор.
    TakeShelf { name: String, what: String },
    /// `sandbox put_backpack <имя> money<N>` — положить ДЕНЬГИ в рюкзак названного тела
    /// (`debug_put_in_backpack`, порт-онли выдача): жертва уносит деньги с собой, смерть рассыпает
    /// их на землю. Только `money<N>`: вещевые наборы даёт `give_set`, и деньги там идут в кошелёк
    /// отряда.
    PutBackpack { name: String, money: i32 },
    /// `sandbox pick_ground <имя>` — клавиша `Z` названного бойца: поднять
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
    /// `sandbox board <пассажир> <носитель>` — посадка (`debug_board_carrier`, слот 3
    /// оригинала со всеми его гейтами).
    Board { passenger: String, carrier: String },
    /// `sandbox unboard <пассажир>` — высадка (`debug_leave_carrier`), если носитель
    /// не доехал или пассажира надо вернуть на карту.
    Unboard { passenger: String },
    /// `sandbox teleport_exit <имя> [слот]` — телепорт тела на первый гекс зоны выхода
    /// `слот` (или первой существующей зоны).
    TeleportExit { name: String, slot: Option<u32> },
    /// `sandbox team <имя> <player|enemy|civilian>` — переписать байт команды тела (та же
    /// операция, которой оригинал вербует, `{ДИЗ 0x528A3C}`).
    Team { name: String, team: String },
    /// `sandbox hp <имя> <n>` — выставить живое HP тела (максимум не трогается) — чтобы
    /// сценарий мог РАНИТЬ бойца и проверить лечение выходом из боя.
    Hp { name: String, hp: i32 },
    /// `sandbox give_set <набор> [кому]` — положить предметы НАБОРА
    /// `item_sets.txt` (вещи — в рюкзак адресата, `money(N)` — в кошелёк отряда).
    /// Без `кому` — телу игрока, как у `give` сцены.
    GiveSet { name: String, to: Option<String> },
    /// `sandbox kill <жертва> [убийца]` — штатная дверь гибели
    /// ([`kdgame::level::scene::GameScene::debug_kill_body`], тот же путь, которым доходит
    /// смерть от выстрела): тело снимается, оповещение `3` шины менеджера уходит грузом
    /// `{жертва, убийца, 0}`. Убийца нужен проверкам опыта/морали — без него опыт никому
    /// не начисляется (`sub_50F7F0` раздаёт только при стороне убийцы 4).
    Kill {
        victim: String,
        killer: Option<String>,
    },
    /// `sandbox rounds <имя> <n>` — счётчик магазина АКТИВНОГО ствола тела
    /// ([`kdgame::level::scene::GameScene::debug_set_rounds`], `carried::set_rounds` ≙
    /// `sub_5BA990` `AmmoDec`: меняется только счётчик). Ствол без магазина шов не
    /// наполняет — калибр придумать нельзя.
    Rounds { name: String, value: i32 },
    /// `sandbox face <имя> toward <цель>` — развернуть тело ЛИЦОМ К ЦЕЛИ
    /// ([`kdgame::level::scene::GameScene::debug_face_toward`], тот же вопрос
    /// `facing_from_body_to`, которым доворот и выстрел мерят угол). Хореографиям,
    /// которым нужен детерминированный «уже смотрит на цель» без многоходового доворота.
    Face { name: String, toward: String },
    /// `sandbox watch <имя> [имя>…]` — вооружить ПОКАДРОВЫЙ смотритель хоста: после каждого тика
    /// сравнивает ОЗ названных тел и кладёт в трассу `hp_watch` на каждое изменение (прежнее и
    /// новое ОЗ, гекс, сторона хода, экран, флаг «очередь актов держит игру»), а смену
    /// `script_holds_the_game` — `script_hold`. `sandbox watch off` — снять. Смотритель живёт в
    /// хосте, источник изменения виден по соседним событиям тика (`shot_hit`, `death`, …).
    Watch { names: Vec<String> },
}

/// Условие `expect`/`wait until`.
#[derive(Debug, Clone, PartialEq)]
pub enum Cond {
    /// `helper <имя>|none`: открыто окно «Помощника» с подсказкой `<имя>` строки `helper.txt`
    /// (`new_game`, `game_menu`, …) или окна нет (`none`).
    Helper(String),
    /// `screen <имя>`: `game`, `menu`, `loading`, `film`, `diagnostic`, имя формы меню
    /// (`MainMenu`, `GameMenu`, …) или имя экрана игры (`TradeScreen`, `Inventory`, `none`).
    /// `screen <имя> no` — экран ЗАКРЫТ (например, окно конца игры после `cancel`).
    Screen { name: String, present: bool },
    /// `bodies [where ф=з …] предикат…` — фильтры сужают список тел, предикаты его проверяют.
    Bodies {
        filters: Vec<BodyFilter>,
        preds: Vec<BodyPred>,
    },
    /// `trace has <вид> [within <n> ticks] [actor~<подстрока>] [target~<подстрока>]
    /// [distinct>=<n>]`; `trace has <вид> no` — события НЕТ (как `screen … no`): проверка «лифт не
    /// юзается сам от приказа зайти». `target~X` — фильтр по ВТОРОЙ стороне (у `death` — жертва):
    /// «умерло ли тело X», когда другие смерти в окне легитимны.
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
    /// `camera pivot <hex>` — ТОЧКА НАВЕДЕНИЯ камеры (pivot) легла на гекс
    /// (`camera at` — это проекция ГЛАЗА, отстоящая от цели на ~7.8 м при наклоне -45°).
    CameraPivot(u32),
    /// `camera at body <имя>` — камера навелась на тело с этим `sys_name`
    /// (точка наведения легла на позицию тела).
    CameraAtBody { name: String },
    /// `camera flying [to body <имя>]` — полёт камеры в воздухе, с уточнением
    /// «направлен на тело с этим `sys_name`». Читает пункт назначения мгновенно, поэтому не
    /// гонится с исчезновением тела по скриптовому `disappear`.
    CameraFliesTo { name: Option<String> },
    /// `camera spline [no]` — камера идёт (или уже не идёт) по пролёту `.cameras`
    /// (`camspline`/`cam`).
    CameraSpline(bool),
    /// `selected <имя>` — игрок выделил тело с этим `sys_name`.
    Selected { name: String },
    /// `trade [partner~<подстрока>]` — торговля открыта; с `partner~` — ещё и партнёр по
    /// подстроке имени (экран открылся на ТОМ торговце, к которому подошли).
    Trade { partner: Option<String> },
    /// `say` — открыто окно реплики. `say line~<префикс>` — окно открыто И строка
    /// реплики начинается с `<префикса>` (у оригинала реплика всегда «Имя: текст»,
    /// {ДИЗ} `0x550FFD…0x55102A`: `запись+16` → `<< имя` → `push 0x692bcc` (`": "`) → `<< текст`).
    Say { line: Option<String> },
    /// `message <подстрока>` — подстрока в последних сообщениях экрана (панель сообщений).
    Message(String),
    /// `cursor hint~<подстрока>` — подсказка курсора этого кадра РИСУЕТСЯ (шрифт `Cursors.txt`
    /// не пуст) и одна из её строк содержит подстроку.
    CursorHint(String),
    /// `cursor kind <Вид>` — вид курсора, который рисует кадр (`CursorKind` по имени: `Normal`,
    /// `CanUse`, `CanMove`…), после кадровой цепочки выбора менеджера.
    CursorKind(String),
    /// `cursor nohint` — подсказка под курсором пуста (ни одной строки).
    CursorNoHint,
    /// `turn <player|enemy|civilian>` — чей ход.
    Turn(String),
    /// `level <имя>` — имя текущей карты (`debug_level_name`).
    Level(String),
    /// `exit_question` / `exit_question no` — поднят ли модальный вопрос «выйти на
    /// уровень?» (`debug_exit_question_pending`).
    ExitQuestion { raised: bool },
    /// `script_holds` / `script_holds no` — держит ли игру очередь актов сценария
    /// (`PolRuntime::script_holds_the_game` ≙ `sub_5C2060`): пока она непуста, форма игрока не
    /// тикается ({ДИЗ 0x510260}) — клавиши и клик по карте до игры не доходят. Сценарию, который
    /// жмёт клавишу на свежей карте со стартовой катсценой, нужно `wait until script_holds no`.
    ScriptHolds { raised: bool },
    /// `game_ended [win|lose|no]` — флаг конца игры ([`kdgame::level::scene::
    /// GameScene::debug_game_ended`]): поднят ли (`wingame`/`loosegame`), с уточнением исхода;
    /// `no` — игра ещё идёт.
    GameEnded { raised: bool, win: Option<bool> },
    /// `bring_question` / `bring_question no` — поднят ли модальный вопрос
    /// «Вы желаете отдать предметы?» (`debug_bring_question_pending`).
    BringQuestion { raised: bool },
    /// Диагностика п.2 аудита 28.09: `recruit_question` / `recruit_question no` — поднят
    /// ли вопрос вербовки «Взять %s в команду?» (`debug_recruit_question`, акт add_hero).
    RecruitQuestion { raised: bool },
    /// `quest <имя> <состояние>` — состояние квеста в реестре кампании
    /// (`NotStarted|Started|ReadyToPass|Passed|Failed|TaskDone|Completed`).
    Quest { name: String, state: String },
    /// `money <cmp> <n>` — кошелёк отряда (`debug_money`).
    Money { cmp: Cmp, value: i32 },
    /// `rank <имя> <cmp> <n>` — звание тела (`debug_rank`, слово блока A `sub_5166A0`).
    Rank { name: String, cmp: Cmp, value: i32 },
    /// `counter <имя> <cmp> <n>` — счётчик кампании (`debug_campaign_counter`).
    Counter { name: String, cmp: Cmp, value: i32 },
    /// `stat <имя> <cmp> <n>` — счёт партии YOLO «статистика игры» (`debug_game_stat`): `kills`,
    /// `humans`, `robots`, `vehicles`, `quests_completed`, `quests_failed`, `faction:<команда>`,
    /// `who:<sys_name>`.
    Stat { name: String, cmp: Cmp, value: i32 },
    /// `widget <экран> <виджет> <подстрока>` — текст виджета игрового экрана после кадровой
    /// подпитки (`debug_sync_screens` + `debug_screen_widget_text`); подстрока `""` — пусто.
    Widget {
        screen: String,
        widget: String,
        substring: String,
    },
    /// `icons <cmp> <n>` — сколько значков ЗАМЕЧЕННЫХ ВРАГОВ в кадре сейчас
    /// (колонка врагов [`kdgame::level::scene::GameScene::debug_icon_frame`] — список-
    /// состояние `kdgame::level::scene::GameScene::enemy_icon_roster`, а не «видимые
    /// сейчас»: у меню-condition тот же смысл, что у счётчика, который смотрит владелец).
    Icons { cmp: Cmp, value: i32 },
    /// `consistent` — шесть инвариантов целостности состояния
    /// ([`kdgame::level::scene::GameScene::debug_consistency_violations`]); провал несёт сам
    /// список нарушений.
    Consistent,
    /// `ground <подстрока> count<CMP><n>` — на полу лежит столько предметов, чьё
    /// описание содержит подстроку (`money(1000)`, `penta2_normal`, …); описания
    /// [`kdgame::level::scene::GameScene::debug_ground_descriptions`].
    Ground {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
    /// `picture <подстрока> count<CMP><n>` — столько картинок с подстрокой в ключе
    /// НАРИСОВАНО на текущем кадре интерфейса
    /// ([`kdgame::level::scene::GameScene::debug_interface_picture_keys`]). Это условие про
    /// ВИДИМЫЙ слой: состояние может лежать в `world_drops`/`storebox`, но если иконки в кадре
    /// нет — игрок её не видит, и условие красное.
    Picture {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
    /// `scatter <подстрока> count<CMP><n>` — столько моделей лежащих предметов
    /// с подстрокой в ключе скина НАРИСОВАНО в 3D-мире этим кадром
    /// ([`kdgame::level::scene::GameScene::debug_scattered_items`]). Тот же принцип
    /// «мерить нарисованный слой», что у [`Cond::Picture`], но для мира: дроп с трупа у
    /// оригинала рисуется моделью `ScatteredItem` (`Animations/skins/items/<item_model>.skin`).
    Scatter {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
    /// `rounds <имя> <cmp> <n>` — счётчик магазина активного ствола тела
    /// ([`kdgame::level::scene::GameScene::debug_rounds`]).
    Rounds { name: String, cmp: Cmp, value: i32 },
    /// Что ждать от курсора drag&drop ([`Cond::Held`]).
    Held(HeldWant),
    /// → `grid on|off` — сетка тактических меток
    /// ([`kdgame::level::scene::GameScene::debug_grid_overlay_visible`]).
    Grid(bool),
    /// `door <имя> <open|shut|moving> [no]` — состояние двери
    /// ([`kdgame::level::scene::GameScene::debug_door_state`]): `moving` — окно движения (дедлайн
    /// `клип + 0.2` из `DoorProperty::Toggle`, {ДИЗ 0x426740}), `no` после него — окно закрылось.
    /// `door <имя> phase<CMP><n>` — фаза створки в ПРОЦЕНТАХ 0..100
    /// ([`kdgame::level::scene::GameScene::debug_door_part`], ≙ `+2200` оригинала, ведёт
    /// `sub_427EE0`).
    Door {
        name: String,
        open: Option<bool>,
        moving: Option<bool>,
        phase: Option<(Cmp, i32)>,
    },
    /// `box <подстрока> count<CMP><n>` — на полке АКТИВНОГО окна-хранилища
    /// (`StoreBoxGround2`) столько предметов с такой подстрокой; описания
    /// [`kdgame::level::scene::GameScene::debug_storebox_items`].
    Box {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
    /// `shelf <подстрока> count<CMP><n>` — на полке АКТИВНОГО ОКНА ТРУПА (`UsualGround` вокруг
    /// трупа) столько предметов с такой подстрокой; описания
    /// [`kdgame::level::scene::GameScene::debug_corpse_shelf_items`].
    CorpseShelf {
        substring: String,
        cmp: Cmp,
        value: i32,
    },
}

/// Что ждать от курсора drag&drop ([`Cond::Held`]).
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
    /// `mp<CMP><n>` — у всех живых тел списка очки хода соотносится с `n`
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
    pub(crate) fn parse(text: &str) -> Option<Self> {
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

    /// Запись оператора в сценарии и отчётах.
    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Eq => "==",
            Self::Ne => "!=",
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
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("строка {line_no}: {why}: {}", .line.trim())]
pub struct ParseError {
    pub line_no: usize,
    pub line: String,
    #[source]
    pub why: SyntaxError,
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

/// Имя клавиши → [`winit::keyboard::KeyCode`]: однобуквенные — буквы, цифры — верхний ряд,
/// остальное по имени (`Enter`, `Tab`, `Escape`, `Space`, `Alt`, `F5`, …).
///
/// # Errors
///
/// Неизвестное имя.
pub fn parse_key(name: &str) -> Result<winit::keyboard::KeyCode, SyntaxError> {
    use winit::keyboard::KeyCode as K;
    const LETTERS: [K; 26] = [
        K::KeyA,
        K::KeyB,
        K::KeyC,
        K::KeyD,
        K::KeyE,
        K::KeyF,
        K::KeyG,
        K::KeyH,
        K::KeyI,
        K::KeyJ,
        K::KeyK,
        K::KeyL,
        K::KeyM,
        K::KeyN,
        K::KeyO,
        K::KeyP,
        K::KeyQ,
        K::KeyR,
        K::KeyS,
        K::KeyT,
        K::KeyU,
        K::KeyV,
        K::KeyW,
        K::KeyX,
        K::KeyY,
        K::KeyZ,
    ];
    // `1`..`9` — верхний ряд по порядку; `0` стоит отдельно.
    const DIGITS: [K; 9] = [
        K::Digit1,
        K::Digit2,
        K::Digit3,
        K::Digit4,
        K::Digit5,
        K::Digit6,
        K::Digit7,
        K::Digit8,
        K::Digit9,
    ];
    if let [ch] = name.as_bytes() {
        let letter = ch.to_ascii_uppercase();
        if letter.is_ascii_uppercase() {
            return Ok(LETTERS[usize::from(letter - b'A')]);
        }
        if (b'1'..=b'9').contains(ch) {
            return Ok(DIGITS[usize::from(ch - b'1')]);
        }
        if *ch == b'0' {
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
        "F1" => K::F1,
        "F3" => K::F3,
        "F5" => K::F5,
        "F9" => K::F9,
        "F12" => K::F12,
        _ => return Err(SyntaxError::UnknownKey(name.to_owned())),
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

    /// `door <имя> phase<CMP><n>` — фаза створки в процентах; прежние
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
        assert_eq!(
            error.why,
            SyntaxError::UnknownCommand("frobnicate".to_owned())
        );
        assert!(error.to_string().contains("неизвестная команда"), "{error}");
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

    // `say line~<префикс>` — строка реплики начинается с имени спикера --------------

    #[test]
    fn say_condition_parses_with_and_without_line_prefix() {
        // голая форма — «окно открыто», как прежде.
        assert_eq!(
            parse_one("expect say"),
            Cmd::Expect(Cond::Say { line: None })
        );
        // форма префикс строки реплики. Пробел внутри — в кавычках токенизатора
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

    // -- DSL приёмки выхода с уровня ---------------------------------------------------

    // одинарный клик против двойного -----------------------------------------------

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

    #[test]
    fn script_holds_condition_parses() {
        assert_eq!(
            parse_one("expect script_holds"),
            Cmd::Expect(Cond::ScriptHolds { raised: true })
        );
        assert_eq!(
            parse_one("wait until script_holds no timeout 900"),
            Cmd::WaitUntil {
                cond: Cond::ScriptHolds { raised: false },
                timeout: 900,
            }
        );
        assert!(parse("expect script_holds yes").is_err());
    }

    // bring-квесты по именам наборов item_sets ----------------------------------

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
        // Деньги в рюкзак, полка трупа и взятие с неё -- отдельный ввод.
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

    // флаг конца игры и отрицательная форма `screen` ------------------------------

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

    // инварианты целостности и швы взлома ------------------------------------------

    #[test]
    fn rank_widget_conditions_and_add_rank_sandbox_parse() {
        assert_eq!(
            parse_one("expect rank player >= 5"),
            Cmd::Expect(Cond::Rank {
                name: "player".to_owned(),
                cmp: Cmp::Ge,
                value: 5,
            })
        );
        assert_eq!(
            parse_one("expect widget InventoryScreen hero_rank \"ст. сержант\""),
            Cmd::Expect(Cond::Widget {
                screen: "InventoryScreen".to_owned(),
                widget: "hero_rank".to_owned(),
                substring: "ст. сержант".to_owned(),
            })
        );
        assert_eq!(
            parse_one("expect widget InventoryScreen hero_rank \"\""),
            Cmd::Expect(Cond::Widget {
                screen: "InventoryScreen".to_owned(),
                widget: "hero_rank".to_owned(),
                substring: String::new(),
            })
        );
        assert_eq!(
            parse_one("sandbox add_rank player"),
            Cmd::Sandbox(SandboxCmd::AddRank("player".to_owned()))
        );
        assert_eq!(
            parse_one("sandbox counter rank 10"),
            Cmd::Sandbox(SandboxCmd::Counter {
                name: "rank".to_owned(),
                value: 10,
            })
        );
        assert_eq!(
            parse_one("expect counter rank == 0"),
            Cmd::Expect(Cond::Counter {
                name: "rank".to_owned(),
                cmp: Cmp::Eq,
                value: 0,
            })
        );
    }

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
